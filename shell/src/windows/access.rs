use super::{EDGE, Heard, OSD_ABOVE, Shell, Window};
use crate::config::{self, Corner, Edge};
use crate::keys;
use crate::view::{self, Place};
use accesskit::{
    ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId, Role,
    TreeId, TreeInfo, TreeUpdate,
};
use accesskit_unix::Adapter;
use smithay_client_toolkit::reexports::calloop::channel;
use zestshell_ui::{Frame, Size};

const ROOT: NodeId = NodeId(0);
const OVERLAY: NodeId = NodeId(1);

pub(super) enum Ask {
    Start,
    Stop,
    Do(ActionRequest),
}

struct Voice(channel::Sender<Heard>);

impl Voice {
    fn tell(&self, ask: Ask) {
        let _ = self.0.send(Heard::Reader(ask));
    }
}

impl ActivationHandler for Voice {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.tell(Ask::Start);
        None
    }
}

impl ActionHandler for Voice {
    fn do_action(&mut self, request: ActionRequest) {
        self.tell(Ask::Do(request));
    }
}

impl DeactivationHandler for Voice {
    fn deactivate_accessibility(&mut self) {
        self.tell(Ask::Stop);
    }
}

#[derive(Clone, PartialEq)]
struct Told {
    nodes: Vec<(NodeId, Node)>,
    focus: NodeId,
}

pub(super) struct Access {
    adapter: Adapter,
    is_on: bool,
    has_keys: bool,
    told: Option<Told>,
}

impl Access {
    pub fn new(heard: &channel::Sender<Heard>) -> Self {
        let voice = || Voice(heard.clone());
        Self {
            adapter: Adapter::new(voice(), voice(), voice()),
            is_on: false,
            has_keys: false,
            told: None,
        }
    }

    fn tell(&mut self, told: Told, has_keys: bool) {
        if !has_keys {
            self.use_keys(false);
        }
        if self.told.as_ref() != Some(&told) {
            self.told = Some(told.clone());
            self.adapter.update_if_active(|| {
                let mut tree = TreeInfo::new(ROOT);
                tree.toolkit_name = Some("zestshell".into());
                tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
                TreeUpdate {
                    nodes: told.nodes,
                    tree: Some(tree),
                    tree_id: TreeId::ROOT,
                    focus: told.focus,
                }
            });
        }
        if has_keys {
            self.use_keys(true);
        }
    }

    fn use_keys(&mut self, has_keys: bool) {
        if self.has_keys != has_keys {
            self.has_keys = has_keys;
            self.adapter.update_window_focus_state(has_keys);
        }
    }
}

pub(super) fn corner(
    window: &Window,
    bar: &config::Bar,
    (toast, apart): (Corner, i32),
) -> (i32, i32) {
    let (edge, thickness) = (bar.place, bar.thickness() as i32);
    let room = window.room;
    let (wide, high) = (window.size.0 as i32, window.size.1 as i32);
    let taken = |side: Edge| if edge == side { thickness } else { 0 };
    let (left, top) = (taken(Edge::Left), taken(Edge::Top));
    let (right, bottom) = (room.0 - taken(Edge::Right), room.1 - taken(Edge::Bottom));
    let middle = left + (right - left - wide) / 2;
    let along = |at: Option<i32>, long: i32, whole: i32| {
        let end = whole - long - EDGE;
        at.map_or(end, |at| (at - long / 2).clamp(EDGE, end.max(EDGE)))
    };
    match &window.place {
        Place::Bar(_) => match edge {
            Edge::Top | Edge::Left => (0, 0),
            Edge::Bottom => (0, room.1 - high),
            Edge::Right => (room.0 - wide, 0),
        },
        Place::Popup(_, _, at, _) if !keys::has_own_focus(&window.place) => match edge {
            Edge::Top => (along(*at, wide, room.0), top + EDGE),
            Edge::Bottom => (along(*at, wide, room.0), bottom - EDGE - high),
            Edge::Left => (left + EDGE, along(*at, high, room.1)),
            Edge::Right => (right - EDGE - wide, along(*at, high, room.1)),
        },
        Place::Toasts(_) => {
            let x = if toast.is_left() {
                left + window.aside
            } else if toast.is_right() {
                right - window.aside - wide
            } else {
                middle
            };
            let is_below = toast.is_below();
            (
                x,
                if is_below {
                    bottom - apart - high
                } else {
                    top + apart
                },
            )
        }
        Place::Osd(_) => (middle, bottom - OSD_ABOVE - high),
        _ => (middle, top + (bottom - top - high) / 2),
    }
}

fn name(place: &Place) -> String {
    format!("{place:?}")
}

impl Shell {
    pub(super) fn hear_reader(&mut self, ask: Ask) {
        match ask {
            Ask::Start => {
                self.access.is_on = true;
                self.access.told = None;
            }
            Ask::Stop => {
                self.access.is_on = false;
                self.access.told = None;
            }
            Ask::Do(request) => {
                let found = self
                    .windows
                    .iter_mut()
                    .enumerate()
                    .find_map(|(at, window)| {
                        let told = window.board.ask(&name(&window.place), &request)?;
                        Some((at, told))
                    });
                if let Some((at, told)) = found {
                    self.perform(at, told);
                }
            }
        }
    }

    fn origin(&self, monitor: &str) -> (i32, i32) {
        self.outputs
            .outputs()
            .filter_map(|output| self.outputs.info(&output))
            .find(|info| info.name.as_deref() == Some(monitor))
            .and_then(|info| info.logical_position)
            .unwrap_or_default()
    }

    pub(super) fn tell_reader(&mut self, is_new: bool) {
        if !self.access.is_on || !is_new && self.access.told.is_some() {
            return;
        }
        let bar = &self.state.config.bar;
        let toast = (self.state.config.notifications.place, self.apart());
        let with_keys = self.with_keys();
        let mut root = Node::new(Role::Window);
        root.set_label("zestshell");
        let mut nodes = Vec::new();
        let mut focus = ROOT;
        for (at, window) in self.windows.iter().enumerate() {
            let Some((role, title)) = view::window(&self.state, &window.place) else {
                continue;
            };
            let from = self.origin(window.place.monitor());
            let (x, y) = corner(window, bar, toast);
            let frame = Frame {
                name: &name(&window.place),
                title: &title,
                role,
                at: (f64::from(from.0 + x), f64::from(from.1 + y)),
                size: Size::new(window.size.0 as f32, window.size.1 as f32),
                scale: window.scale,
            };
            let outline = window.board.outline(&frame, &mut self.fonts);
            root.push_child(outline.id);
            if with_keys == Some(at) {
                focus = outline.focus.unwrap_or(outline.id);
            }
            nodes.extend(outline.nodes);
        }
        let words = self.capture_words();
        let has_keys = with_keys.is_some() || words.is_some();
        if let Some((title, hint)) = words {
            let mut overlay = Node::new(Role::Dialog);
            overlay.set_label(title);
            overlay.set_description(hint);
            root.push_child(OVERLAY);
            nodes.push((OVERLAY, overlay));
            if with_keys.is_none() {
                focus = OVERLAY;
            }
        }
        nodes.insert(0, (ROOT, root));
        self.access.tell(Told { nodes, focus }, has_keys);
    }
}
