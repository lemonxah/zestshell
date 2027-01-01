use crate::canvas::Canvas;
use crate::colour::Colour;
use crate::fling::Fling;
use crate::motion::{Moves, Shift, Tone, wave};
use crate::node::{Actions, Arrangement, Node, Placed, Rect, Size, What};
use crate::text::Fonts;
use std::collections::HashMap;
use std::time::Instant;

mod focus;
mod outline;

pub use outline::{Frame, Outline, typed};

const WHEEL: f32 = 46.0;
const KNOB: f32 = 14.0;
const TRACK: f32 = 6.0;
const WAVES: usize = 4;
const SEEN: f32 = 0.5;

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
    Focus(M),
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
    panes: Vec<(Rect, f32, bool)>,
    moves: Moves,
    is_waving: bool,
    focus: focus::Focus<M>,
    clock: Option<Instant>,
    fling: Fling,
    flung: Option<&'static str>,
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
            panes: Vec::new(),
            moves: Moves::default(),
            is_waving: false,
            focus: focus::Focus::default(),
            clock: None,
            fling: Fling::default(),
            flung: None,
        }
    }
}

impl<M: Clone + PartialEq> Board<M> {
    pub fn show(&mut self, tree: Node<M>) {
        if self.tree.as_ref() != Some(&tree) {
            self.follow(&tree);
            self.tree = Some(tree);
            self.dirty = true;
            self.reveals = true;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn animate(&mut self, now: Option<Instant>) {
        self.moves.set(now);
        self.clock = now;
        if !self.fling.is_going() {
            return;
        }
        let step = now.and_then(|now| self.fling.step(now));
        let moved = step
            .zip(self.flung)
            .is_some_and(|((_, by), name)| self.scroll_in(name, by));
        if !moved {
            self.stop_fling();
        }
    }

    fn stop_fling(&mut self) {
        self.fling.stop();
        self.flung = None;
    }

    fn scroll_in(&mut self, name: &'static str, by: f32) -> bool {
        let Some(area) = self.areas.iter().find(|area| area.name == name) else {
            return false;
        };
        let most = (area.height - area.rect.height).max(0.0);
        let offset = self.offsets.entry(name).or_insert(0.0);
        let new = (*offset + by).clamp(0.0, most);
        let moved = new != *offset;
        *offset = new;
        self.dirty |= moved;
        moved
    }

    pub fn scroll(&mut self, by: f32, now: Instant) -> bool {
        if self
            .at_pointer(|spot| spot.actions.wheel.is_some())
            .is_some()
        {
            return false;
        }
        let area = self.pointer.and_then(|(x, y)| {
            let mut areas = self.areas.iter();
            areas.rfind(|area| area.rect.holds(x, y))
        });
        let Some(name) = area.map(|area| area.name) else {
            return false;
        };
        if self.flung != Some(name) {
            self.stop_fling();
        }
        self.flung = Some(name);
        self.fling.moved(0.0, by, now);
        self.scroll_in(name, by);
        true
    }

    pub fn flings_steps(&self) -> bool {
        let at = self.at_pointer(|spot| spot.actions.wheel.is_some());
        self.clock.is_some() && at.is_some_and(|at| self.spots[at].actions.flings)
    }

    pub fn let_go(&mut self, now: Instant) {
        if self.clock.is_some() && self.flung.is_some() && self.fling.let_go(now) {
            self.dirty = true;
        } else {
            self.stop_fling();
        }
    }

    pub fn is_waving(&self) -> bool {
        self.is_waving
    }

    pub fn glass(&self) -> impl Iterator<Item = (Rect, f32)> {
        let glass = self.panes.iter().filter(|(.., is_glass)| *is_glass);
        glass.map(|(rect, radius, _)| (*rect, *radius))
    }

    pub fn panes(&self) -> impl Iterator<Item = (Rect, f32)> {
        self.panes.iter().map(|(rect, radius, _)| (*rect, *radius))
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
            .find(|spot| {
                let actions = [&spot.actions.left, &spot.actions.slide];
                actions.into_iter().flatten().any(|own| own == message)
            })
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
        self.unfocus();
        self.stop_fling();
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
        self.stop_fling();
        if let Some(at) = self.at_pointer(|spot| spot.actions.wheel.is_some())
            && let Some((up, down)) = &self.spots[at].actions.wheel
        {
            let message = if steps < 0.0 { up } else { down };
            return vec![Told::Do(message.clone())];
        }
        let Some((x, y)) = self.pointer else {
            return Vec::new();
        };
        let mut areas = self.areas.iter();
        if let Some(name) = areas
            .rfind(|area| area.rect.holds(x, y))
            .map(|area| area.name)
        {
            self.scroll_in(name, steps * WHEEL);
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
        let seconds = self.moves.begin();
        self.reach(&tree, size, fonts, canvas.scale());
        for attempt in 0..2 {
            let mut arrangement = Arrangement {
                fonts: &mut *fonts,
                scale: canvas.scale(),
                offsets: &self.offsets,
                placed: Vec::new(),
                scrolled: Vec::new(),
                band: None,
                groups: Vec::new(),
                group: None,
                is_whole: false,
            };
            arrangement.arrange(&tree, whole);
            let Arrangement {
                placed,
                scrolled,
                groups,
                ..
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
            let mut shifts: Vec<Shift> = Vec::with_capacity(groups.len());
            for group in &groups {
                let around = group.parent.map(|at| (groups[at].rect, shifts[at]));
                let (from, parent) = around.unwrap_or((Rect::default(), Shift::NONE));
                let goal = Rect {
                    x: group.rect.x - from.x,
                    y: group.rect.y - from.y,
                    ..group.rect
                };
                let own = self.moves.shift(group.key, group.motion, goal, seconds);
                shifts.push(parent.then(&own));
            }
            let seen = |item: &Placed<'_, M>, rect: Rect| match item.group {
                Some(at) if item.node.motion.is_some() => shifts[at].whole(rect),
                Some(at) => shifts[at].moved(rect),
                None => rect,
            };
            let alpha = |item: &Placed<'_, M>| item.group.map_or(1.0, |at| shifts[at].alpha);
            self.panes = placed
                .iter()
                .filter(|item| alpha(item) > SEEN)
                .filter_map(|item| {
                    let is_glass = item.node.pane?;
                    Some((seen(item, item.rect), item.node.radius, is_glass))
                })
                .collect();
            let hovered = self.hovered();
            self.moves.hover(hovered, seconds);
            let tones = placed.iter().map(|item| tone(item.node)).collect();
            let tones = self.moves.tones(tones, self.slides.is_some(), seconds);
            let age = self.moves.age();
            self.is_waving = false;
            for (item, mut tone) in placed.iter().zip(tones) {
                if let Some(hover) = item.node.hover {
                    let amount = self.moves.hovered(item.rect);
                    if amount > 0.0 {
                        let from = tone.fill.unwrap_or_else(|| hover.fade(0.0));
                        tone.fill = Some(from.mix(hover, amount));
                    }
                }
                self.is_waving |= matches!(item.node.what, What::Wave(_, true)) && age.is_some();
                let (rect, inner) = (seen(item, item.rect), seen(item, item.inner));
                let alpha = alpha(item);
                match item.band {
                    Some((from, to)) => {
                        if let Some(mut band) = canvas.band(from, to) {
                            band.set_alpha(alpha);
                            paint(&mut band, item.node, rect, inner, tone, age, fonts);
                        }
                    }
                    None => {
                        canvas.set_alpha(alpha);
                        paint(canvas, item.node, rect, inner, tone, age, fonts);
                        canvas.set_alpha(1.0);
                    }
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
            if let Some(item) = self.focus.among(&tree, &placed) {
                self.focus.draw(canvas, item, seen(item, item.rect));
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
        self.moves.end();
        self.dirty = self.moves.is_busy() || self.fling.is_going();
        self.reveals = false;
        self.tree = Some(tree);
        fonts.sweep();
    }
}

fn tone<M>(node: &Node<M>) -> Tone {
    let (kind, ink, part) = match &node.what {
        What::Text(text) => (1, text.colour, 0.0),
        What::Icon(_, colour, _) => (2, *colour, 0.0),
        What::Slider { part, .. } => (3, Colour::NONE, *part),
        What::Ring { part, colour, .. } => (4, *colour, *part),
        What::Wave(colour, _) => (5, *colour, 0.0),
        What::Picture(..) => (6, Colour::NONE, 0.0),
        _ => (0, Colour::NONE, 0.0),
    };
    Tone {
        kind,
        fill: node.fill,
        ink,
        part,
    }
}

fn paint<M>(
    canvas: &mut Canvas<'_>,
    node: &Node<M>,
    rect: Rect,
    inner: Rect,
    tone: Tone,
    age: Option<f32>,
    fonts: &mut Fonts,
) {
    if let Some((colour, size)) = node.glow {
        canvas.glow(rect, node.radius, colour, size);
    }
    if let Some(fill) = tone.fill {
        canvas.fill(rect, node.radius, fill);
    }
    match &node.what {
        What::Text(text) => fonts.draw(canvas, text, tone.ink, inner),
        What::Icon(icon, _, width) => canvas.icon(inner, *icon, tone.ink, *width),
        What::Picture(picture, covers) => canvas.picture(inner, node.radius, picture, *covers),
        What::Slider { fill, back, .. } => {
            let middle = inner.y + inner.height / 2.0;
            let track = Rect::new(inner.x, middle - TRACK / 2.0, inner.width, TRACK);
            canvas.fill(track, TRACK / 2.0, (*back).into());
            let reach = (inner.width - KNOB).max(0.0) * tone.part;
            let done = Rect {
                width: reach + KNOB / 2.0,
                ..track
            };
            canvas.fill(done, TRACK / 2.0, *fill);
            let knob = Rect::new(inner.x + reach, middle - KNOB / 2.0, KNOB, KNOB);
            canvas.fill(knob, KNOB / 2.0, *fill);
        }
        What::Ring { back, width, .. } => {
            canvas.ring(inner, tone.part, tone.ink, *back, *width);
        }
        What::Wave(_, is_moving) => {
            let wide = inner.width / (WAVES as f32 * 2.0 - 1.0);
            for bar in 0..WAVES {
                let part = match age {
                    Some(age) if *is_moving => wave(age, bar),
                    _ => 0.3,
                };
                let height = (inner.height * part).max(wide);
                let bar = Rect::new(
                    inner.x + wide * 2.0 * bar as f32,
                    inner.y + (inner.height - height) / 2.0,
                    wide,
                    height,
                );
                canvas.fill(bar, wide / 2.0, tone.ink.into());
            }
        }
        _ => {}
    }
    if let Some((colour, width)) = node.border {
        canvas.border(rect, node.radius, colour, width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Length, column, row, scroll, space, stack, thirds};
    use std::time::Duration;

    const SIZE: Size = Size::new(200.0, 20.0);
    const RED: Colour = Colour::new(255, 0, 0, 255);

    fn mark(x: f32) -> Node<u8> {
        let mark = space()
            .width(Length::Px(20.0))
            .height(Length::Px(20.0))
            .fill(RED)
            .glides("mark");
        row([space().width(Length::Px(x)), mark])
    }

    fn drawn(board: &mut Board<u8>) -> Vec<u8> {
        let fonts = &mut Fonts::new("sans-serif");
        let mut data = vec![0; 200 * 20 * 4];
        let mut canvas = Canvas::new(&mut data, 200, 20, 1.0).unwrap();
        board.draw(&mut canvas, SIZE, fonts, Colour::NONE);
        data[..200 * 4].iter().step_by(4).copied().collect()
    }

    fn left(line: &[u8]) -> Option<usize> {
        line.iter().position(|red| *red > 0)
    }

    #[test]
    fn a_mark_glides_to_its_new_place_and_stops() {
        let mut board = Board::default();
        let mut now = Instant::now();
        board.animate(Some(now));
        board.show(mark(10.0));
        assert_eq!(left(&drawn(&mut board)), Some(10));
        assert!(!board.is_dirty());
        board.show(mark(150.0));
        let mut before = 10;
        let mut frames = 0;
        while board.is_dirty() {
            now += Duration::from_millis(16);
            board.animate(Some(now));
            let at = left(&drawn(&mut board)).unwrap();
            assert!(at >= before.min(148), "{at} after {before}");
            before = at;
            frames += 1;
            assert!(frames < 60);
        }
        assert_eq!(before, 150);
        assert!(frames > 6);
    }

    fn list() -> Node<u8> {
        let rows = (0..40).map(|_| space().height(Length::Px(20.0)));
        scroll("list", column(rows.collect::<Vec<_>>()))
    }

    fn flung(board: &mut Board<u8>, mut now: Instant) -> Instant {
        board.point(50.0, 10.0);
        for _ in 0..8 {
            now += Duration::from_millis(8);
            assert!(board.scroll(10.0, now));
            board.animate(Some(now));
            drawn(board);
        }
        board.let_go(now);
        now
    }

    #[test]
    fn a_list_goes_on_after_a_fast_scroll_with_fingers() {
        let mut board = Board::default();
        let mut now = Instant::now();
        board.animate(Some(now));
        board.show(list());
        drawn(&mut board);
        now = flung(&mut board, now);
        assert_eq!(board.offsets["list"], 80.0);
        let mut frames = 0;
        while board.is_dirty() {
            now += Duration::from_millis(16);
            board.animate(Some(now));
            drawn(&mut board);
            frames += 1;
            assert!(frames < 400);
        }
        assert!(frames > 10 && board.offsets["list"] > 250.0);
        let rested = board.offsets["list"];
        now = flung(&mut board, now);
        board.press(Button::Left);
        board.animate(Some(now + Duration::from_millis(16)));
        drawn(&mut board);
        assert_eq!(board.offsets["list"], rested + 80.0);
        assert!(!board.is_dirty());
    }

    #[test]
    fn a_list_stops_at_its_end_and_without_animations() {
        let mut board = Board::default();
        board.show(list());
        drawn(&mut board);
        flung(&mut board, Instant::now());
        board.animate(None);
        drawn(&mut board);
        assert!(!board.is_dirty());
        let mut now = Instant::now();
        board.animate(Some(now));
        board.offsets.insert("list", 700.0);
        now = flung(&mut board, now);
        assert_eq!(board.offsets["list"], 780.0);
        board.animate(Some(now + Duration::from_millis(16)));
        drawn(&mut board);
        assert!(!board.is_dirty());
    }

    #[test]
    fn nothing_glides_without_animations() {
        let mut board = Board::default();
        board.show(mark(10.0));
        drawn(&mut board);
        board.show(mark(150.0));
        assert_eq!(left(&drawn(&mut board)), Some(150));
        assert!(!board.is_dirty());
    }

    #[test]
    fn the_pivot_stays_in_the_middle() {
        let part = |width: f32| {
            space::<u8>()
                .width(Length::Px(width))
                .height(Length::Px(9.0))
        };
        for (before, after) in [(0.0, 0.0), (40.0, 0.0), (0.0, 30.0), (50.0, 20.0)] {
            let middle = row([part(before), part(10.0).pivot().on(1), part(after)]).gap(4.0);
            let mut board = Board::default();
            board.show(thirds(part(1.0), middle, part(5.0)));
            drawn(&mut board);
            let place = board.place_of(&1).unwrap();
            assert_eq!(place.x + place.width / 2.0, 100.0);
        }
    }

    #[test]
    fn parts_share_a_row_that_has_a_largest_width() {
        for (count, width) in [(1, 60.0), (2, 60.0), (5, 38.0)] {
            let parts = (0..count).map(|part| {
                let inside = space().width(Length::Px(f32::from(part)));
                row([inside]).height(Length::Px(9.0)).wide().on(part)
            });
            let list = row(parts).width(Length::UpTo(f32::from(count) * 60.0));
            let mut board = Board::default();
            board.show(row([row([space().width(Length::Px(10.0)), list])]));
            drawn(&mut board);
            for part in 0..count {
                let place = board.place_of(&part).unwrap();
                let at = 10.0 + f32::from(part) * width;
                assert_eq!((place.x, place.width), (at, width), "{part} of {count}");
            }
        }
    }

    #[test]
    fn a_colour_changes_over_a_few_frames() {
        let tree = |colour: Colour| {
            stack([space::<u8>()
                .width(Length::Px(200.0))
                .height(Length::Px(20.0))
                .fill(colour)])
        };
        let mut board = Board::default();
        let mut now = Instant::now();
        board.animate(Some(now));
        board.show(tree(Colour::new(0, 0, 0, 255)));
        drawn(&mut board);
        board.show(tree(RED));
        now += Duration::from_millis(16);
        board.animate(Some(now));
        let first = drawn(&mut board)[50];
        assert!(first > 0 && first < 255, "{first}");
        for _ in 0..60 {
            now += Duration::from_millis(16);
            board.animate(Some(now));
            if board.is_dirty() {
                drawn(&mut board);
            }
        }
        assert!(!board.is_dirty());
        assert_eq!(drawn(&mut board)[50], 255);
    }
}
