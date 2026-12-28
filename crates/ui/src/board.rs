use crate::canvas::Canvas;
use crate::colour::Colour;
use crate::node::{Actions, Arrangement, Node, Rect, Size, What};
use crate::text::Fonts;
use std::collections::HashMap;

const WHEEL: f32 = 46.0;
const KNOB: f32 = 14.0;
const TRACK: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Told<M> {
    Do(M),
    Slide(M, f32),
}

struct Spot<M> {
    rect: Rect,
    band: Option<(f32, f32)>,
    actions: Actions<M>,
    hovers: bool,
}

impl<M> Spot<M> {
    fn holds(&self, x: f32, y: f32) -> bool {
        self.rect.holds(x, y) && self.band.is_none_or(|(from, to)| y >= from && y < to)
    }
}

struct Area {
    name: &'static str,
    rect: Rect,
    height: f32,
}

pub struct Board<M> {
    tree: Option<Node<M>>,
    spots: Vec<Spot<M>>,
    areas: Vec<Area>,
    offsets: HashMap<&'static str, f32>,
    pointer: Option<(f32, f32)>,
    pressed: Option<(Button, M)>,
    slides: Option<(M, Rect)>,
    reveals: bool,
    dirty: bool,
    glass: Vec<(Rect, f32)>,
}

impl<M> Default for Board<M> {
    fn default() -> Self {
        Self {
            tree: None,
            spots: Vec::new(),
            areas: Vec::new(),
            offsets: HashMap::new(),
            pointer: None,
            pressed: None,
            slides: None,
            reveals: false,
            dirty: false,
            glass: Vec::new(),
        }
    }
}

impl<M: Clone + PartialEq> Board<M> {
    pub fn show(&mut self, tree: Node<M>) {
        if self.tree.as_ref() != Some(&tree) {
            self.tree = Some(tree);
            self.dirty = true;
            self.reveals = true;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn glass(&self) -> &[(Rect, f32)] {
        &self.glass
    }

    pub fn soil(&mut self) {
        self.dirty = true;
    }

    pub fn rewind(&mut self, name: &'static str) {
        self.offsets.remove(name);
        self.dirty = true;
    }

    pub fn size(&self, room: Size, fonts: &mut Fonts, scale: f32) -> Size {
        self.tree.as_ref().map_or_else(Size::default, |tree| {
            let size = tree.measure(room, fonts, scale);
            Size::new(size.width.ceil(), size.height.ceil().min(room.height))
        })
    }

    fn at_pointer(&self, wanted: impl Fn(&Spot<M>) -> bool) -> Option<usize> {
        let (x, y) = self.pointer?;
        self.spots
            .iter()
            .rposition(|spot| spot.holds(x, y) && wanted(spot))
    }

    fn hovered(&self) -> Option<Rect> {
        self.at_pointer(|spot| spot.hovers)
            .map(|at| self.spots[at].rect)
    }

    pub fn tip(&self) -> Option<(&str, Rect)> {
        let spot = &self.spots[self.at_pointer(|spot| spot.actions.tip.is_some())?];
        Some((spot.actions.tip.as_deref()?, spot.rect))
    }

    pub fn pointer(&self) -> Option<(f32, f32)> {
        self.pointer
    }

    pub fn is_on_button(&self) -> bool {
        self.at_pointer(|spot| spot.actions.left.is_some() || spot.actions.slide.is_some())
            .is_some()
    }

    pub fn place_of(&self, message: &M) -> Option<Rect> {
        self.spots
            .iter()
            .find(|spot| spot.actions.left.as_ref() == Some(message))
            .map(|spot| spot.rect)
    }

    pub fn point(&mut self, x: f32, y: f32) -> Vec<Told<M>> {
        let before = self.hovered();
        self.pointer = Some((x, y));
        self.dirty |= self.hovered() != before;
        self.slide()
    }

    fn slide(&self) -> Vec<Told<M>> {
        let (Some((message, rect)), Some((x, _))) = (&self.slides, self.pointer) else {
            return Vec::new();
        };
        let width = (rect.width - KNOB).max(1.0);
        let part = ((x - rect.x - KNOB / 2.0) / width).clamp(0.0, 1.0);
        vec![Told::Slide(message.clone(), part)]
    }

    pub fn leave(&mut self) {
        self.dirty |= self.hovered().is_some();
        self.pointer = None;
        self.pressed = None;
        self.slides = None;
    }

    pub fn is_sliding(&self) -> bool {
        self.slides.is_some()
    }

    fn action(&self, button: Button) -> Option<M> {
        let pick = |spot: &Spot<M>| match button {
            Button::Left => spot.actions.left.clone(),
            Button::Right => spot.actions.right.clone(),
            Button::Middle => spot.actions.middle.clone(),
        };
        let at = self.at_pointer(|spot| pick(spot).is_some())?;
        pick(&self.spots[at])
    }

    pub fn press(&mut self, button: Button) -> Vec<Told<M>> {
        if button == Button::Left
            && let Some(at) =
                self.at_pointer(|spot| spot.actions.slide.is_some() || spot.actions.left.is_some())
            && let Some(message) = self.spots[at].actions.slide.clone()
        {
            self.slides = Some((message, self.spots[at].rect));
            return self.slide();
        }
        self.pressed = self.action(button).map(|message| (button, message));
        Vec::new()
    }

    pub fn release(&mut self, button: Button) -> Vec<Told<M>> {
        if button == Button::Left && self.slides.take().is_some() {
            return Vec::new();
        }
        let Some((pressed, message)) = self.pressed.take() else {
            return Vec::new();
        };
        if pressed == button && self.action(button).as_ref() == Some(&message) {
            vec![Told::Do(message)]
        } else {
            Vec::new()
        }
    }

    pub fn wheel(&mut self, steps: f32) -> Vec<Told<M>> {
        if steps == 0.0 {
            return Vec::new();
        }
        if let Some(at) = self.at_pointer(|spot| spot.actions.wheel.is_some())
            && let Some((up, down)) = &self.spots[at].actions.wheel
        {
            let message = if steps < 0.0 { up } else { down };
            return vec![Told::Do(message.clone())];
        }
        let Some((x, y)) = self.pointer else {
            return Vec::new();
        };
        if let Some(area) = self.areas.iter().rfind(|area| area.rect.holds(x, y)) {
            let most = (area.height - area.rect.height).max(0.0);
            let offset = self.offsets.entry(area.name).or_insert(0.0);
            let new = (*offset + steps * WHEEL).clamp(0.0, most);
            if new != *offset {
                *offset = new;
                self.dirty = true;
            }
        }
        Vec::new()
    }

    pub fn draw(&mut self, canvas: &mut Canvas<'_>, size: Size, fonts: &mut Fonts, bar: Colour) {
        self.dirty = false;
        canvas.clear();
        let Some(tree) = self.tree.take() else {
            return;
        };
        let whole = Rect::new(0.0, 0.0, size.width, size.height);
        for attempt in 0..2 {
            let mut arrangement = Arrangement {
                fonts: &mut *fonts,
                scale: canvas.scale(),
                offsets: &self.offsets,
                placed: Vec::new(),
                scrolled: Vec::new(),
                band: None,
            };
            arrangement.arrange(&tree, whole);
            let Arrangement {
                placed, scrolled, ..
            } = arrangement;
            let mut moved = false;
            for area in &scrolled {
                let mut offset = area.offset;
                if attempt == 0
                    && self.reveals
                    && let Some((top, bottom)) = area.wanted
                {
                    offset = offset.min(top).max(bottom - area.rect.height).max(0.0);
                }
                moved |= offset != area.offset;
                self.offsets.insert(area.name, offset);
            }
            if moved {
                continue;
            }
            self.spots = placed
                .iter()
                .filter(|placed| !placed.node.actions.is_none() || placed.node.hover.is_some())
                .map(|placed| Spot {
                    rect: placed.rect,
                    band: placed.band,
                    actions: placed.node.actions.clone(),
                    hovers: placed.node.hover.is_some(),
                })
                .collect();
            self.glass = placed
                .iter()
                .filter(|placed| placed.node.glass)
                .map(|placed| (placed.rect, placed.node.radius))
                .collect();
            let hovered = self.hovered();
            for item in &placed {
                let is_hovered = item.node.hover.is_some() && hovered == Some(item.rect);
                match item.band {
                    Some((from, to)) => {
                        if let Some(mut band) = canvas.band(from, to) {
                            paint(
                                &mut band, item.node, item.rect, item.inner, is_hovered, fonts,
                            );
                        }
                    }
                    None => paint(canvas, item.node, item.rect, item.inner, is_hovered, fonts),
                }
            }
            for area in &scrolled {
                if area.height > area.rect.height + 1.0 {
                    let length = (area.rect.height * area.rect.height / area.height).max(24.0);
                    let most = area.height - area.rect.height;
                    let top = area.rect.y + (area.rect.height - length) * area.offset / most;
                    let rect = Rect::new(area.rect.x + area.rect.width - 3.0, top, 3.0, length);
                    canvas.fill(rect, 1.5, bar.into());
                }
            }
            self.areas = scrolled
                .into_iter()
                .map(|area| Area {
                    name: area.name,
                    rect: area.rect,
                    height: area.height,
                })
                .collect();
            break;
        }
        self.reveals = false;
        self.tree = Some(tree);
        fonts.sweep();
    }
}

fn paint<M>(
    canvas: &mut Canvas<'_>,
    node: &Node<M>,
    rect: Rect,
    inner: Rect,
    is_hovered: bool,
    fonts: &mut Fonts,
) {
    let fill = node.hover.filter(|_| is_hovered).or(node.fill);
    if let Some(fill) = fill {
        canvas.fill(rect, node.radius, fill);
    }
    match &node.what {
        What::Text(text) => {
            let size = fonts.measure(text, inner.width, canvas.scale());
            let room = (inner.width - size.width).max(0.0);
            let x = match text.align {
                crate::Align::Start => inner.x,
                crate::Align::Middle => inner.x + (room / 2.0).round(),
                crate::Align::End => inner.x + room,
            };
            let y = inner.y + ((inner.height - size.height) / 2.0).max(0.0);
            let is_cut = size.width >= inner.width;
            fonts.draw(
                canvas,
                text,
                if is_cut { inner.x } else { x },
                y,
                inner.width,
            );
        }
        What::Icon(icon, colour, width) => canvas.icon(inner, *icon, *colour, *width),
        What::Picture(picture, covers) => canvas.picture(inner, node.radius, picture, *covers),
        What::Slider { part, fill, back } => {
            let middle = inner.y + inner.height / 2.0;
            let track = Rect::new(inner.x, middle - TRACK / 2.0, inner.width, TRACK);
            canvas.fill(track, TRACK / 2.0, (*back).into());
            let reach = (inner.width - KNOB).max(0.0) * part;
            let done = Rect {
                width: reach + KNOB / 2.0,
                ..track
            };
            canvas.fill(done, TRACK / 2.0, *fill);
            let knob = Rect::new(inner.x + reach, middle - KNOB / 2.0, KNOB, KNOB);
            canvas.fill(knob, KNOB / 2.0, *fill);
        }
        What::Ring {
            part,
            colour,
            back,
            width,
        } => canvas.ring(inner, *part, *colour, *back, *width),
        _ => {}
    }
    if let Some((colour, width)) = node.border {
        canvas.border(rect, node.radius, colour, width);
    }
}
