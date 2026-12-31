use super::focus::message;
use super::{Board, Button, Told};
use crate::meaning::holds_others;
use crate::node::{Arrangement, Node, Placed, Rect, Scrolled, Size, What};
use crate::text::Fonts;
use accesskit::{
    Action, ActionData, ActionRequest, Affine, Live, NodeId, Role, TextPosition, TextSelection,
    Toggled,
};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) const STEP: f32 = 0.05;

pub struct Frame<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub role: Role,
    pub at: (f64, f64),
    pub size: Size,
    pub scale: f32,
}

impl Frame<'_> {
    pub fn id(&self) -> NodeId {
        window(self.name)
    }
}

pub struct Outline {
    pub id: NodeId,
    pub nodes: Vec<(NodeId, accesskit::Node)>,
    pub focus: Option<NodeId>,
}

pub(super) struct Part<'a, M> {
    pub id: u64,
    pub node: &'a Node<M>,
    pub role: Option<Role>,
    pub owner: Option<usize>,
    pub area: Option<&'static str>,
    pub wheel: Option<&'a (M, M)>,
    pub is_quiet: bool,
}

struct Around<'a, M> {
    owner: Option<usize>,
    area: Option<&'static str>,
    wheel: Option<&'a (M, M)>,
    is_inside: bool,
    is_quiet: bool,
}

struct Walk<'a, M> {
    parts: Vec<Part<'a, M>>,
    known: HashSet<u64>,
}

fn mixed(from: u64, with: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    (from, with).hash(&mut hasher);
    hasher.finish()
}

fn window(name: &str) -> NodeId {
    NodeId(mixed(0, name))
}

fn in_window(window: NodeId, id: u64) -> NodeId {
    NodeId(mixed(window.0, id))
}

impl<'a, M> Walk<'a, M> {
    fn visit(&mut self, node: &'a Node<M>, id: u64, around: &Around<'a, M>) {
        let mut id = id;
        while !self.known.insert(id) {
            id = id.wrapping_add(1);
        }
        let is_own = node.does()
            || node.meant(|meaning| meaning.role).is_some()
            || node.meant(|meaning| meaning.is_open).is_some();
        let role = node.sense().filter(|_| is_own || !around.is_inside);
        let has_live = node.meant(|meaning| meaning.live).is_some();
        let area = match node.what {
            What::Scroll(name, _) => Some(name),
            _ => around.area,
        };
        let wheel = node.actions.wheel.as_ref().or(around.wheel);
        self.parts.push(Part {
            id,
            node,
            role,
            owner: around.owner,
            area: around.area,
            wheel,
            is_quiet: around.is_quiet && !has_live,
        });
        let own = role.map(|_| self.parts.len() - 1);
        let inner = Around {
            owner: own.or(around.owner),
            area,
            wheel,
            is_inside: role.map_or(around.is_inside, |role| !holds_others(role)),
            is_quiet: around.is_quiet || has_live,
        };
        for (at, child) in node.children().iter().enumerate() {
            let key = child.meant(|meaning| meaning.key.as_deref());
            let id = key.map_or_else(|| mixed(id, at), |key| mixed(id, key));
            self.visit(child, id, &inner);
        }
    }
}

pub(super) fn parts<M>(tree: &Node<M>) -> Vec<Part<'_, M>> {
    let mut walk = Walk {
        parts: Vec::new(),
        known: HashSet::new(),
    };
    let around = Around {
        owner: None,
        area: None,
        wheel: None,
        is_inside: false,
        is_quiet: false,
    };
    walk.visit(tree, 0, &around);
    walk.parts
}

fn corners(rect: Rect) -> accesskit::Rect {
    let (x, y) = (f64::from(rect.x), f64::from(rect.y));
    accesskit::Rect {
        x0: x,
        y0: y,
        x1: x + f64::from(rect.width),
        y1: y + f64::from(rect.height),
    }
}

fn percent(part: f32) -> f64 {
    f64::from((part * 100.0).round())
}

fn described<M>(part: &Part<'_, M>, role: Role, rect: Option<Rect>) -> accesskit::Node {
    let node = part.node;
    let mut known = accesskit::Node::new(role);
    let name = node.called();
    let value = node.meant(|meaning| meaning.value.clone());
    if role == Role::Label {
        if let Some(name) = name {
            known.set_value(name);
        }
    } else {
        if let Some(name) = name {
            known.set_label(name);
        }
        if let Some(value) = value {
            known.set_value(value);
        }
    }
    if let Some(words) = node.described() {
        known.set_description(words);
    }
    if let Some(rect) = rect {
        known.set_bounds(corners(rect));
    }
    if let Some(is_on) = node.meant(|meaning| meaning.is_on) {
        known.set_toggled(Toggled::from(is_on));
    }
    if let Some(is_chosen) = node.meant(|meaning| meaning.is_chosen) {
        known.set_selected(is_chosen);
    }
    if let Some(is_open) = node.meant(|meaning| meaning.is_open) {
        known.set_expanded(is_open);
        if role == Role::Button && known.toggled().is_none() {
            known.set_toggled(Toggled::from(is_open));
        }
        known.add_action(if is_open {
            Action::Collapse
        } else {
            Action::Expand
        });
    }
    match node.meant(|meaning| meaning.live) {
        Some(live) => known.set_live(live),
        None if part.is_quiet => known.set_live(Live::Off),
        None => {}
    }
    if let Some(amount) = node.part() {
        let most = node.most_part();
        known.set_numeric_value(percent(amount * most));
        known.set_min_numeric_value(0.0);
        known.set_max_numeric_value(percent(most));
        known.set_numeric_value_step(percent(STEP));
    }
    let actions = &node.actions;
    let does = [
        (actions.left.is_some(), Action::Click),
        (actions.right.is_some(), Action::ShowContextMenu),
        (node.does(), Action::Focus),
        (part.area.is_some(), Action::ScrollIntoView),
        (actions.slide.is_some(), Action::SetValue),
        (actions.slide.is_some(), Action::Increment),
        (actions.slide.is_some(), Action::Decrement),
    ];
    let can = |can: &bool| *can && role != Role::Label;
    for (_, action) in does.into_iter().filter(|(it, _)| can(it)) {
        known.add_action(action);
    }
    if !node.does() && is_control(role) {
        known.set_disabled();
    }
    known
}

fn is_control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::MenuItem
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Slider
            | Role::Switch
    )
}

pub fn typed(id: NodeId, field: &mut accesskit::Node) -> (NodeId, accesskit::Node) {
    let id = in_window(id, 0);
    let text = field.value().unwrap_or_default().to_owned();
    let lengths: Vec<u8> = text.chars().map(|letter| letter.len_utf8() as u8).collect();
    let end = TextPosition {
        node: id,
        character_index: lengths.len(),
    };
    let mut run = accesskit::Node::new(Role::TextRun);
    run.set_value(text);
    run.set_character_lengths(lengths);
    field.set_text_selection(TextSelection {
        anchor: end,
        focus: end,
    });
    field.push_child(id);
    (id, run)
}

impl<M: Clone + PartialEq> Board<M> {
    pub(super) fn laid<'a>(
        &self,
        tree: &'a Node<M>,
        size: Size,
        fonts: &mut Fonts,
        scale: f32,
    ) -> (Vec<Placed<'a, M>>, Vec<Scrolled>) {
        let mut arrangement = Arrangement {
            fonts,
            scale,
            offsets: &self.offsets,
            placed: Vec::new(),
            scrolled: Vec::new(),
            band: None,
            groups: Vec::new(),
            group: None,
            is_whole: true,
        };
        arrangement.arrange(tree, Rect::new(0.0, 0.0, size.width, size.height));
        (arrangement.placed, arrangement.scrolled)
    }

    pub fn outline(&self, frame: &Frame<'_>, fonts: &mut Fonts) -> Outline {
        let id = frame.id();
        let size = frame.size;
        let mut whole = accesskit::Node::new(frame.role);
        whole.set_label(frame.title);
        whole.set_transform(Affine::translate(frame.at));
        whole.set_bounds(corners(Rect::new(0.0, 0.0, size.width, size.height)));
        let mut nodes = vec![(id, whole)];
        let (mut focus, mut marked) = (None, None);
        if let Some(tree) = &self.tree {
            let (placed, _) = self.laid(tree, size, fonts, frame.scale);
            let rects: HashMap<*const Node<M>, Rect> = placed
                .iter()
                .map(|item| (std::ptr::from_ref(item.node), item.rect))
                .collect();
            let parts = parts(tree);
            let mut places = vec![None; parts.len()];
            for (at, part) in parts.iter().enumerate() {
                let Some(role) = part.role else {
                    continue;
                };
                let own = in_window(id, part.id);
                let rect = rects.get(&std::ptr::from_ref(part.node)).copied();
                let owner = part.owner.and_then(|owner| places[owner]).unwrap_or(0);
                nodes[owner].1.push_child(own);
                places[at] = Some(nodes.len());
                let mut known = described(part, role, rect);
                let run = matches!(
                    role,
                    Role::PasswordInput | Role::SearchInput | Role::TextInput
                )
                .then(|| typed(own, &mut known));
                nodes.push((own, known));
                nodes.extend(run);
                let is_marked = part
                    .node
                    .meaning
                    .as_ref()
                    .is_some_and(|meaning| meaning.has_focus);
                if self.focus.is_on(part.id) {
                    focus = Some(own);
                }
                if is_marked {
                    marked = Some(own);
                }
            }
        }
        let focus = focus.or(marked);
        Outline { id, nodes, focus }
    }

    pub fn ask(&mut self, name: &str, request: &ActionRequest) -> Option<Vec<Told<M>>> {
        let id = window(name);
        if request.target_node == id {
            return Some(Vec::new());
        }
        let parts = parts(self.tree.as_ref()?);
        let part = parts
            .iter()
            .find(|part| in_window(id, part.id) == request.target_node)?;
        let is_open = part.node.meant(|meaning| meaning.is_open);
        let told = match (request.action, &request.data) {
            (Action::Click, _) => pushed(part.node, Button::Left),
            (Action::Expand, _) if is_open == Some(false) => pushed(part.node, Button::Left),
            (Action::Collapse, _) if is_open == Some(true) => pushed(part.node, Button::Left),
            (Action::ShowContextMenu, _) => pushed(part.node, Button::Right),
            (Action::Increment, _) => nudged(part.node, STEP),
            (Action::Decrement, _) => nudged(part.node, -STEP),
            (Action::SetValue, Some(ActionData::NumericValue(value))) => {
                slid(part.node, (*value / 100.0) as f32 / part.node.most_part())
            }
            (Action::Focus, _) => {
                let id = part.id;
                let told = message(part.node).cloned().map(Told::Focus);
                self.focus_part(id);
                told
            }
            (Action::ScrollIntoView, _) => {
                let id = part.id;
                self.aim(id);
                None
            }
            _ => None,
        };
        Some(told.into_iter().collect())
    }
}

pub(super) fn pushed<M: Clone>(node: &Node<M>, button: Button) -> Option<Told<M>> {
    let actions = &node.actions;
    let message = match button {
        Button::Left => actions.left.as_ref(),
        Button::Right => actions.right.as_ref(),
        Button::Middle => actions.middle.as_ref(),
    };
    message.cloned().map(Told::Do)
}

fn slid<M: Clone>(node: &Node<M>, part: f32) -> Option<Told<M>> {
    let message = node.actions.slide.clone()?;
    part.is_finite()
        .then(|| Told::Slide(message, part.clamp(0.0, 1.0)))
}

pub(super) fn nudged<M: Clone>(node: &Node<M>, by: f32) -> Option<Told<M>> {
    let most = node.most_part();
    slid(
        node,
        ((node.part()? * most + by) * 100.0).round() / 100.0 / most,
    )
}
