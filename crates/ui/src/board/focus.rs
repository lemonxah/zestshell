use super::outline::{Part, nudged, parts, pushed};
use super::{Board, Button, Told};
use crate::canvas::Canvas;
use crate::colour::Colour;
use crate::node::{Node, Placed, Rect, Size, What};
use crate::text::Fonts;

const RIM: f32 = 2.0;
const ROUND: f32 = 4.0;
const AROUND: f32 = 8.0;
const APART: f32 = 4.0;

struct On<M> {
    id: u64,
    message: Option<M>,
    at: usize,
}

pub(super) struct Focus<M> {
    on: Option<On<M>>,
    aim: Option<u64>,
    rim: (Colour, Colour),
}

impl<M> Default for Focus<M> {
    fn default() -> Self {
        Self {
            on: None,
            aim: None,
            rim: (Colour::new(255, 255, 255, 255), Colour::new(0, 0, 0, 255)),
        }
    }
}

pub(super) fn message<M>(node: &Node<M>) -> Option<&M> {
    let actions = &node.actions;
    let first = actions.slide.as_ref().or(actions.left.as_ref());
    first.or(actions.right.as_ref())
}

fn stops<M>(tree: &Node<M>) -> Vec<Part<'_, M>> {
    let mut parts = parts(tree);
    parts.retain(|part| part.node.is_stop());
    parts
}

impl<M> On<M>
where
    M: Clone + PartialEq,
{
    fn new(stops: &[Part<'_, M>], at: usize) -> Option<Self> {
        stops.get(at).map(|part| Self {
            id: part.id,
            message: message(part.node).cloned(),
            at,
        })
    }
}

impl<M: Clone + PartialEq> Focus<M> {
    pub fn is_on(&self, id: u64) -> bool {
        self.on.as_ref().is_some_and(|on| on.id == id)
    }

    pub fn among<'p, 'a>(
        &self,
        tree: &Node<M>,
        placed: &'p [Placed<'a, M>],
    ) -> Option<&'p Placed<'a, M>> {
        let on = self.on.as_ref()?;
        let parts = parts(tree);
        let node = parts.iter().find(|part| part.id == on.id)?.node;
        placed.iter().find(|item| std::ptr::eq(item.node, node))
    }

    pub fn draw(&self, canvas: &mut Canvas<'_>, item: &Placed<'_, M>, rect: Rect) {
        let mut canvas = match item.band {
            Some((from, to)) => canvas.band(from, to),
            None => canvas.band(0.0, f32::MAX),
        };
        let Some(canvas) = &mut canvas else {
            return;
        };
        let (outer, inner) = self.rim;
        let radius = item.node.radius.max(ROUND);
        let rect = if matches!(item.node.what, What::Slider { .. }) {
            Rect {
                x: rect.x - APART,
                y: rect.y - APART,
                width: rect.width + 2.0 * APART,
                height: rect.height + 2.0 * APART,
            }
        } else {
            rect
        };
        canvas.border(rect, radius, outer, RIM);
        let inside = Rect {
            x: rect.x + RIM,
            y: rect.y + RIM,
            width: rect.width - RIM * 2.0,
            height: rect.height - RIM * 2.0,
        };
        canvas.border(inside, (radius - RIM).max(0.0), inner, 1.0);
    }
}

impl<M: Clone + PartialEq> Board<M> {
    pub fn rim(&mut self, outer: Colour, inner: Colour) {
        self.focus.rim = (outer, inner);
    }

    pub fn has_focus(&self) -> bool {
        self.focus.on.is_some()
    }

    pub fn unfocus(&mut self) {
        self.dirty |= self.focus.on.take().is_some();
    }

    pub fn focused(&self) -> Option<&M> {
        self.focus.on.as_ref()?.message.as_ref()
    }

    fn put(&mut self, on: Option<On<M>>) -> bool {
        let Some(on) = on else {
            return false;
        };
        self.aim(on.id);
        self.focus.on = Some(on);
        true
    }

    pub(super) fn aim(&mut self, id: u64) {
        self.focus.aim = Some(id);
        self.dirty = true;
    }

    pub(super) fn focus_part(&mut self, id: u64) -> bool {
        self.focus_where(|part| part.id == id)
    }

    fn focus_where(&mut self, wanted: impl Fn(&Part<'_, M>) -> bool) -> bool {
        let on = self.tree.as_ref().and_then(|tree| {
            let stops = stops(tree);
            On::new(&stops, stops.iter().position(wanted)?)
        });
        self.put(on)
    }

    pub fn focus_on(&mut self, wanted: &M) -> bool {
        self.focus_where(|part| message(part.node) == Some(wanted))
    }

    pub fn focus_place(&self) -> Option<Rect> {
        self.place_of(self.focused()?)
    }

    pub fn step(&mut self, by: isize) -> bool {
        let on = self.tree.as_ref().and_then(|tree| {
            let stops = stops(tree);
            let count = isize::try_from(stops.len()).ok()?;
            let at = match &self.focus.on {
                Some(on) => isize::try_from(on.at).ok()? + by,
                None if by > 0 => by - 1,
                None => by,
            };
            let at = at.checked_rem_euclid(count)?;
            On::new(&stops, usize::try_from(at).ok()?)
        });
        self.put(on)
    }

    pub(super) fn follow(&mut self, tree: &Node<M>) {
        let Some(on) = self.focus.on.take() else {
            return;
        };
        let stops = stops(tree);
        let is_same = |part: &Part<'_, M>| message(part.node) == on.message.as_ref();
        let at = stops
            .iter()
            .position(|part| part.id == on.id && is_same(part))
            .or_else(|| stops.iter().position(is_same))
            .or_else(|| stops.iter().position(|part| part.id == on.id))
            .unwrap_or_else(|| on.at.min(stops.len().saturating_sub(1)));
        self.focus.on = On::new(&stops, at);
        if let Some(new) = &self.focus.on
            && new.id != on.id
        {
            self.focus.aim = Some(new.id);
        }
    }

    pub(super) fn reach(&mut self, tree: &Node<M>, size: Size, fonts: &mut Fonts, scale: f32) {
        let Some(aim) = self.focus.aim.take() else {
            return;
        };
        let parts = parts(tree);
        let Some(part) = parts.iter().find(|part| part.id == aim) else {
            return;
        };
        let Some(name) = part.area else {
            return;
        };
        let (placed, scrolled) = self.laid(tree, size, fonts, scale);
        let item = placed
            .iter()
            .find(|item| std::ptr::eq(item.node, part.node));
        let area = scrolled.iter().find(|area| area.name == name);
        if let (Some(item), Some(area)) = (item, area) {
            let top = item.rect.y - area.rect.y + area.offset;
            let bottom = top + item.rect.height + AROUND;
            let most = (area.height - area.rect.height).max(0.0);
            let offset = area.offset.max(bottom - area.rect.height);
            let offset = offset.min(top - AROUND).clamp(0.0, most);
            self.offsets.insert(name, offset);
        }
    }

    fn at_focus<T>(&self, pick: impl FnOnce(&Part<'_, M>) -> Option<T>) -> Option<T> {
        let on = self.focus.on.as_ref()?;
        let parts = parts(self.tree.as_ref()?);
        pick(parts.iter().find(|part| part.id == on.id)?)
    }

    pub fn push(&self, button: Button) -> Vec<Told<M>> {
        let told = self.at_focus(|part| {
            let other = (part.node.actions.left.is_none() && button == Button::Left)
                .then_some(Button::Right);
            pushed(part.node, other.unwrap_or(button))
        });
        told.into_iter().collect()
    }

    pub fn is_on_slider(&self) -> bool {
        self.at_focus(|part| part.node.actions.slide.as_ref().map(|_| ()))
            .is_some()
    }

    pub fn nudge(&self, by: f32) -> Vec<Told<M>> {
        let told = self.at_focus(|part| nudged(part.node, by));
        told.into_iter().collect()
    }

    pub fn roll(&self, is_up: bool) -> Vec<Told<M>> {
        let told = self.at_focus(|part| {
            let (up, down) = part.wheel?;
            Some(Told::Do(if is_up { up } else { down }.clone()))
        });
        told.into_iter().collect()
    }
}
