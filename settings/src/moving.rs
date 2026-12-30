use crate::app::Message;
use crate::desk::{self, Rows};
use crate::palette::Palette;
use crate::stage::{Show, Stage};
use crate::style;
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, renderer};
use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse, touch,
    window,
};
use std::time::Instant;
use zestshell_settings_protocol::Monitor;

const GAP: f32 = 3.0;
const FAR: f32 = 4.0;
const DASH: f32 = 4.0;
const HINT: f32 = 10.0;
const LEAST: f32 = 24.0;

pub struct Face<'a> {
    pub name: String,
    pub words: Element<'a, Message>,
    pub is_marked: bool,
    pub is_off: bool,
}

struct Look {
    is_marked: bool,
    is_off: bool,
}

pub struct Desk<'a> {
    pub field: &'a str,
    pub rows: Rows,
    pub monitors: &'a [Monitor],
    pub height: f32,
    pub is_free: bool,
    pub is_fixed: bool,
    pub show: Show,
    pub palette: Palette,
    names: Vec<String>,
    looks: Vec<Look>,
    parts: Vec<Element<'a, Message>>,
}

#[derive(Debug, Clone)]
struct Held {
    name: String,
    from: Point,
    now: Point,
    target: Rows,
    is_moving: bool,
}

impl Held {
    fn way(&self) -> Vector {
        if self.is_moving {
            self.now - self.from
        } else {
            Vector::ZERO
        }
    }
}

#[derive(Default)]
struct State {
    held: Option<Held>,
    over: Option<usize>,
    stage: Stage,
}

impl<'a> Desk<'a> {
    pub fn new(
        field: &'a str,
        rows: Rows,
        monitors: &'a [Monitor],
        faces: Vec<Face<'a>>,
        hints: [Element<'a, Message>; 2],
        palette: Palette,
    ) -> Self {
        let names = faces.iter().map(|face| face.name.clone()).collect();
        let looks = faces
            .iter()
            .map(|face| Look {
                is_marked: face.is_marked,
                is_off: face.is_off,
            })
            .collect();
        let words = faces.into_iter().map(|face| face.words);
        Self {
            field,
            rows,
            monitors,
            height: 190.0,
            is_free: true,
            is_fixed: false,
            show: Show::default(),
            palette,
            names,
            looks,
            parts: words.chain(hints).collect(),
        }
    }

    pub fn height(self, height: f32) -> Self {
        Self { height, ..self }
    }

    pub fn free(self, is_free: bool) -> Self {
        Self { is_free, ..self }
    }

    pub fn show(self, show: Show) -> Self {
        Self { show, ..self }
    }

    pub fn fixed(self, is_fixed: bool) -> Self {
        Self { is_fixed, ..self }
    }

    fn places(&self, layout: Layout<'_>) -> Vec<(String, Rectangle)> {
        let origin = layout.bounds().position() - Point::ORIGIN;
        let names = self.names.iter().cloned().zip(layout.children());
        names
            .map(|(name, part)| (name, part.bounds() - origin))
            .collect()
    }

    fn room(&self, width: f32) -> Size {
        Size::new(width, self.height)
    }

    fn target(&self, held: &Held, room: Size) -> Rows {
        let areas = desk::areas(&self.rows, self.monitors, room);
        let own = areas.iter().find(|(name, _)| *name == held.name);
        let Some((_, area)) = own else {
            return self.rows.clone();
        };
        let at = area.center() + held.way();
        desk::nearest(&self.rows, &held.name, self.monitors, room, at)
    }

    fn areas(&self, held: Option<&Held>, room: Size) -> Vec<(String, Rectangle)> {
        match held.filter(|held| held.is_moving) {
            Some(held) => desk::areas(&self.target(held, room), self.monitors, room),
            None => desk::areas(&self.rows, self.monitors, room),
        }
    }

    fn can_move(&self) -> bool {
        self.is_free && !self.is_fixed
    }

    fn over(&self, layout: Layout<'_>, at: Point) -> Option<usize> {
        let mut parts = layout.children().take(self.names.len());
        parts.position(|part| part.bounds().contains(at))
    }
}

fn shown(area: Rectangle) -> Rectangle {
    let size = Size::new(
        (area.width - 2.0 * GAP).max(LEAST),
        (area.height - 2.0 * GAP).max(LEAST),
    );
    Rectangle::new(area.position() + Vector::new(GAP, GAP), size)
}

fn dashes(area: Rectangle) -> Vec<Rectangle> {
    let mut dashes = Vec::new();
    let steps = |long: f32| (0..(long / (2.0 * DASH)) as usize).map(|at| at as f32 * 2.0 * DASH);
    for far in steps(area.width) {
        for y in [area.y, area.y + area.height - 1.0] {
            dashes.push(Rectangle::new(
                Point::new(area.x + far, y),
                Size::new(DASH, 1.0),
            ));
        }
    }
    for far in steps(area.height) {
        for x in [area.x, area.x + area.width - 1.0] {
            dashes.push(Rectangle::new(
                Point::new(x, area.y + far),
                Size::new(1.0, DASH),
            ));
        }
    }
    dashes
}

fn fill(renderer: &mut Renderer, bounds: Rectangle, colour: Color) {
    let quad = renderer::Quad {
        bounds,
        ..renderer::Quad::default()
    };
    renderer.fill_quad(quad, colour);
}

impl Widget<Message, Theme, Renderer> for Desk<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let room = self.room(width);
        let held = tree.state.downcast_ref::<State>().held.clone();
        let start = desk::areas(&self.rows, self.monitors, room);
        let areas = self.areas(held.as_ref(), room);
        let place = |name: &String| {
            let find = |areas: &[(String, Rectangle)]| {
                let own = areas.iter().find(|(known, _)| known == name);
                own.map(|(_, area)| *area)
            };
            match &held {
                Some(held) if held.is_moving && held.name == *name => find(&start),
                _ => find(&areas),
            }
        };
        let places: Vec<Option<Rectangle>> = self.names.iter().map(place).collect();
        let mut nodes = Vec::new();
        let mut lowest = self.height;
        for (at, (part, tree)) in self.parts.iter_mut().zip(&mut tree.children).enumerate() {
            let area = match places.get(at) {
                Some(area) => shown(area.unwrap_or_default()),
                None => Rectangle::new(
                    Point::new(0.0, self.height + HINT),
                    Size::new(width, f32::INFINITY),
                ),
            };
            let limits = layout::Limits::new(Size::ZERO, area.size());
            let node = part.as_widget_mut().layout(tree, renderer, &limits);
            let node = if at < places.len() {
                layout::Node::with_children(area.size(), vec![node])
            } else {
                lowest = lowest.max(area.y + node.size().height);
                node
            };
            nodes.push(node.move_to(area.position()));
        }
        layout::Node::with_children(Size::new(width, lowest), nodes)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        own: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let (held, tree_stage) = (state.held.as_ref(), &state.stage);
        let moving = held.filter(|held| held.is_moving);
        let bounds = layout.bounds();
        let origin = bounds.position() - Point::ORIGIN;
        let areas = self.areas(held, self.room(bounds.width));
        let resting: Vec<(String, Rectangle)> = areas
            .iter()
            .filter(|(name, _)| moving.is_none_or(|held| held.name != *name))
            .cloned()
            .collect();
        let target = moving.and_then(|held| areas.iter().find(|(name, _)| *name == held.name));
        renderer.with_layer(*viewport, |renderer| {
            if !self.is_fixed {
                for edge in desk::edges(&resting) {
                    fill(renderer, edge + origin, self.palette.text);
                }
            }
            if let Some((_, target)) = target {
                for dash in dashes(shown(*target) + origin) {
                    fill(renderer, dash, self.palette.text);
                }
            }
        });
        let parts: Vec<_> = self
            .parts
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .collect();
        let hint = self.names.len() + usize::from(moving.is_some());
        if let Some(((part, tree), layout)) = parts.get(hint) {
            let part = part.as_widget();
            part.draw(tree, renderer, theme, own, *layout, cursor, viewport);
        }
        let is_held = |at: usize| moving.is_some_and(|held| held.name == self.names[at]);
        let order = (0..self.names.len()).filter(|at| !is_held(*at));
        let over = cursor.position().filter(|_| held.is_none());
        for at in order.chain((0..self.names.len()).filter(|at| is_held(*at))) {
            let ((part, tree), layout) = &parts[at];
            let bounds = layout.bounds();
            let Look { is_marked, is_off } = self.looks[at];
            let picture = tree_stage.picture(&self.names[at]);
            let is_over = over.is_some_and(|over| bounds.contains(over));
            let look = style::screen(&self.palette, is_marked, is_off, is_over);
            let shade = |renderer: &mut Renderer| {
                let Some(picture) = picture else {
                    return;
                };
                let picture = image::Image {
                    opacity: if is_off { 0.3 } else { 1.0 },
                    ..image::Image::new(picture.clone())
                };
                renderer.draw_image(picture, bounds, bounds);
            };
            let draw = |renderer: &mut Renderer| {
                let quad = renderer::Quad {
                    bounds,
                    border: look.1,
                    ..renderer::Quad::default()
                };
                let back = if picture.is_some() {
                    Color::TRANSPARENT
                } else {
                    look.0
                };
                renderer.fill_quad(quad, back);
                let own = renderer::Style { text_color: look.2 };
                if let Some(inside) = layout.children().next() {
                    let part = part.as_widget();
                    part.draw(tree, renderer, theme, &own, inside, cursor, &bounds);
                }
            };
            if let Some(held) = moving.filter(|_| is_held(at)) {
                let way = held.way();
                renderer.with_layer(*viewport, |own| own.with_translation(way, shade));
                renderer.with_layer(*viewport, |own| own.with_translation(way, draw));
            } else if let Some(seen) = bounds.intersection(viewport) {
                renderer.with_layer(seen, shade);
                renderer.with_layer(seen, draw);
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let count = self.names.len();
        operation.traverse(&mut |operation| {
            let parts = self.parts.iter_mut().zip(&mut tree.children);
            for (at, ((part, tree), layout)) in parts.zip(layout.children()).enumerate() {
                let inside = if at < count {
                    layout.children().next()
                } else {
                    Some(layout)
                };
                if let Some(inside) = inside {
                    let part = part.as_widget_mut();
                    part.operate(tree, inside, renderer, operation);
                }
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let inside = |at: Point| at - (bounds.position() - Point::ORIGIN);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.over = cursor.position().and_then(|at| self.over(layout, at));
                let is_moving = state.held.as_ref().is_some_and(|held| held.is_moving);
                if bounds.intersects(viewport) && !is_moving {
                    let (places, room) = (self.places(layout), self.room(bounds.width));
                    let next = state.stage.refresh(&self.show, &places, room, *now);
                    if let Some(next) = next {
                        shell.request_redraw_at(next);
                    }
                }
            }
            Event::Window(window::Event::Unfocused) => state.stage.sleep(true),
            Event::Window(window::Event::Focused) => {
                state.stage.sleep(false);
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.over = None;
                state.stage.point(None, Instant::now());
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let at = cursor.position().filter(|at| viewport.contains(*at));
                let Some((over, at)) = at.and_then(|at| Some((self.over(layout, at)?, at))) else {
                    return;
                };
                let name = &self.names[over];
                state.stage.press(inside(at));
                state.held = Some(Held {
                    name: name.clone(),
                    from: at,
                    now: at,
                    target: self.rows.clone(),
                    is_moving: false,
                });
                shell.publish(Message::Mark(self.field.to_owned(), name.clone()));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                let at = cursor.land().position();
                let over = at.and_then(|at| self.over(layout, at));
                let pointed = at.filter(|_| over.is_some()).map(inside);
                state.stage.point(pointed, Instant::now());
                if state.over != over || state.stage.has_effects() {
                    state.over = over;
                    shell.request_redraw();
                }
                if let (Some(held), Some(at)) = (&mut state.held, at) {
                    let was_moving = held.is_moving;
                    held.now = at;
                    held.is_moving |= self.can_move() && at.distance(held.from) > FAR;
                    if held.is_moving {
                        let target = self.target(held, self.room(bounds.width));
                        if !was_moving || target != held.target {
                            held.target = target;
                            shell.invalidate_layout();
                        }
                        shell.request_redraw();
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                let held = state.held.take().filter(|held| held.is_moving);
                if let Some(held) = held {
                    let rows = self.target(&held, self.room(layout.bounds().width));
                    shell.publish(Message::Place(self.field.to_owned(), rows));
                    shell.invalidate_layout();
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => {
                state.held = None;
                shell.invalidate_layout();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        let held = tree.state.downcast_ref::<State>().held.as_ref();
        if held.is_some_and(|held| held.is_moving) {
            return mouse::Interaction::Grabbing;
        }
        let over = cursor.position().and_then(|at| self.over(layout, at));
        match over {
            Some(_) if self.can_move() => mouse::Interaction::Grab,
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::None,
        }
    }
}

impl<'a> From<Desk<'a>> for Element<'a, Message> {
    fn from(desk: Desk<'a>) -> Self {
        Self::new(desk)
    }
}
