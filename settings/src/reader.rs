use crate::outline::Part;
use crate::spots::Spot;
use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Invalid, Live,
    Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_unix::Adapter;
use futures_util::{Stream, StreamExt, future, stream};
use iced::Rectangle;
use iced::advanced::widget::Id;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use tokio::sync::mpsc::{self, UnboundedSender};
use zestshell_common::tr;
use zestshell_ui::typed;

const ROOT: NodeId = NodeId(0);

#[derive(Debug, Clone)]
pub enum Ask {
    Here(UnboundedSender<Ask>),
    Start,
    Stop,
    Do(ActionRequest),
}

struct Voice(UnboundedSender<Ask>);

impl Voice {
    fn tell(&self, ask: Ask) {
        let _ = self.0.send(ask);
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

pub fn asks() -> impl Stream<Item = Ask> {
    let (sender, receiver) = mpsc::unbounded_channel();
    let asks = stream::unfold(receiver, |mut receiver| async {
        Some((receiver.recv().await?, receiver))
    });
    stream::once(future::ready(Ask::Here(sender))).chain(asks)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub nodes: Vec<(NodeId, Node)>,
    pub focus: NodeId,
}

pub fn id_of(part: &str) -> NodeId {
    let mut hasher = DefaultHasher::new();
    part.hash(&mut hasher);
    NodeId(hasher.finish().max(1))
}

fn node(part: &Part, is_quiet: bool) -> Node {
    let mut node = Node::new(part.role);
    if part.role == Role::Label {
        node.set_value(part.name.as_str());
    } else {
        node.set_label(part.name.as_str());
    }
    if !part.about.is_empty() {
        node.set_description(part.about.as_str());
    }
    if let Some(value) = &part.value {
        node.set_value(value.as_str());
    }
    if let Some(is_on) = part.is_on {
        node.set_toggled(Toggled::from(is_on));
    }
    if let Some(is_chosen) = part.is_chosen {
        node.set_selected(is_chosen);
    }
    if let Some(is_open) = part.is_open {
        node.set_expanded(is_open);
        if part.role == Role::Button {
            node.set_toggled(Toggled::from(is_open));
        }
    }
    if part.is_wrong {
        node.set_invalid(Invalid::True);
    }
    if let Some(at) = part.order {
        node.set_position_in_set(at);
    }
    if let Some(count) = part.count {
        node.set_size_of_set(count);
    }
    if let Some(live) = part.live.or(is_quiet.then_some(Live::Off)) {
        node.set_live(live);
    }
    if let Some(range) = &part.range {
        node.set_numeric_value(range.now);
        node.set_min_numeric_value(range.min);
        node.set_max_numeric_value(range.max);
        node.set_numeric_value_step(range.step);
    }
    if part.is_off {
        node.set_disabled();
        return node;
    }
    if part.press.is_some() {
        node.add_action(Action::Click);
    }
    if part.is_stop {
        node.add_action(Action::Focus);
        node.add_action(Action::ScrollIntoView);
    }
    if part.range.is_some() {
        node.add_action(Action::SetValue);
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    }
    node
}

fn free(part: &Part, used: &mut HashSet<NodeId>) -> NodeId {
    let mut id = id_of(&part.id);
    let mut at = 1;
    while !used.insert(id) {
        id = id_of(&format!("{} again {at}", part.id));
        at += 1;
    }
    id
}

fn add(
    parts: &[Part],
    owner: usize,
    is_quiet: bool,
    nodes: &mut Vec<(NodeId, Node)>,
    used: &mut HashSet<NodeId>,
    places: &HashMap<&Id, Rectangle>,
) {
    for part in parts {
        let id = free(part, used);
        let mut known = node(part, is_quiet);
        if let Some(place) = places.get(&Id::from(part.id.clone())) {
            known.set_bounds(Rect {
                x0: place.x.into(),
                y0: place.y.into(),
                x1: (place.x + place.width).into(),
                y1: (place.y + place.height).into(),
            });
        }
        let run = part.is_text().then(|| typed(id, &mut known));
        nodes[owner].1.push_child(id);
        nodes.push((id, known));
        let own = nodes.len() - 1;
        nodes.extend(run);
        add(
            &part.parts,
            own,
            is_quiet || part.live.is_some(),
            nodes,
            used,
            places,
        );
    }
}

pub fn tree(parts: &[Part], focus: Option<&str>, spots: &[Spot]) -> Tree {
    let mut root = Node::new(Role::Window);
    root.set_label(tr!("Settings"));
    let mut nodes = vec![(ROOT, root)];
    let places = spots.iter().map(|spot| (&spot.id, spot.bounds)).collect();
    let mut used = HashSet::from([ROOT]);
    add(parts, 0, false, &mut nodes, &mut used, &places);
    let focus = focus.map(id_of);
    let focus = focus.filter(|focus| nodes.iter().any(|(id, _)| id == focus));
    Tree {
        nodes,
        focus: focus.unwrap_or(ROOT),
    }
}

pub struct Reader {
    adapter: Adapter,
    is_on: bool,
    told: Option<Tree>,
}

impl Reader {
    pub fn new(sender: &UnboundedSender<Ask>) -> Self {
        let voice = || Voice(sender.clone());
        Self {
            adapter: Adapter::new(voice(), voice(), voice()),
            is_on: false,
            told: None,
        }
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    pub fn turn(&mut self, is_on: bool) {
        self.is_on = is_on;
        self.told = None;
    }

    pub fn use_keys(&mut self, has_keys: bool) {
        self.adapter.update_window_focus_state(has_keys);
    }

    pub fn tell(&mut self, tree: Tree) {
        if self.told.as_ref() == Some(&tree) {
            return;
        }
        self.told = Some(tree.clone());
        self.adapter.update_if_active(|| {
            let mut about = TreeInfo::new(ROOT);
            about.toolkit_name = Some("zestshell".into());
            about.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
            TreeUpdate {
                nodes: tree.nodes,
                tree: Some(about),
                tree_id: TreeId::ROOT,
                focus: tree.focus,
            }
        });
    }
}
