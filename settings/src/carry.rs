use crate::app::Message;
use crate::dashed::fill;
use crate::fonts;
use crate::palette::Palette;
use crate::shadow;
use crate::signs::drawn;
use crate::spots::{Spot, Spots};
use crate::strip::{Act, of_part, of_side, of_spot, of_zone};
use crate::style;
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{Id, Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::{
    Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Shadow, Size, Theme,
    Vector, alignment, border, mouse, touch, window,
};
use zestshell_ui::Icon;

const FAR: f32 = 5.0;
const NEAR: f32 = 24.0;
const AROUND: f32 = 6.0;
const MARK: f32 = 3.0;
const HIGH: f32 = 42.0;
const SIGN: f32 = 18.0;
const LETTERS: f32 = 14.0;
const AWAY: Vector = Vector::new(10.0, 8.0);
const ROUND: f32 = 9.0;
const SHADOW: Shadow = Shadow {
    color: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
    offset: Vector::new(0.0, 6.0),
    blur_radius: 16.0,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub part: String,
    pub label: String,
    pub icon: Icon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    At(usize, usize),
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Bar,
    Lists,
}

#[derive(Debug, Clone)]
struct Held {
    part: String,
    from: Point,
    now: Point,
    target: Option<Target>,
    is_moving: bool,
}

#[derive(Default)]
struct State {
    held: Option<Held>,
    over: Option<Rectangle>,
    spots: Vec<Spot>,
}

pub struct Carry<'a> {
    pub content: Element<'a, Message>,
    pub zones: [Vec<Face>; 3],
    pub off: Vec<Face>,
    pub is_upright: bool,
    pub is_free: bool,
    pub palette: Palette,
}

fn bounds(spots: &[Spot], id: String) -> Option<Rectangle> {
    let id = Id::from(id);
    let spot = spots.iter().find(|spot| spot.id == id);
    spot.map(|spot| spot.bounds)
}

fn near(area: Rectangle, at: Point, by: f32) -> bool {
    area.expand(by).contains(at)
}

impl Carry<'_> {
    fn faces(&self) -> impl Iterator<Item = &Face> {
        self.zones.iter().flatten().chain(&self.off)
    }

    fn spots(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> Vec<Spot> {
        let mut spots = Spots::default();
        let content = self.content.as_widget_mut();
        let operation: &mut dyn Operation = &mut spots;
        content.operate(&mut tree.children[0], layout, renderer, operation);
        spots.found
    }

    fn at(&self, spots: &[Spot], point: Point) -> Option<(&str, Rectangle)> {
        self.faces().find_map(|face| {
            let places = [of_part(&face.part), of_spot(&face.part)];
            let mut places = places.into_iter().filter_map(|id| bounds(spots, id));
            let place = places.find(|place| place.contains(point))?;
            Some((face.part.as_str(), place))
        })
    }

    fn row(&self, spots: &[Spot], side: Side, zone: usize, held: &str) -> Vec<Rectangle> {
        let parts = self.zones[zone].iter().filter(|face| face.part != held);
        let place = |face: &Face| {
            let id = match side {
                Side::Bar => of_spot(&face.part),
                Side::Lists => of_part(&face.part),
            };
            bounds(spots, id)
        };
        parts.filter_map(place).collect()
    }

    fn slot(&self, spots: &[Spot], side: Side, zone: usize, held: &str, point: Point) -> usize {
        let down = side == Side::Lists || self.is_upright;
        let row = self.row(spots, side, zone, held);
        let is_before = |place: &&Rectangle| {
            if down {
                point.y > place.center_y()
            } else {
                point.x > place.center_x()
            }
        };
        row.iter().filter(is_before).count()
    }

    fn target(&self, spots: &[Spot], held: &str, point: Point) -> Option<Target> {
        let zones = |side: Side| {
            (0..3).filter_map(move |zone| {
                let name = zone.to_string();
                let id = match side {
                    Side::Bar => of_side(&name),
                    Side::Lists => of_zone(&name),
                };
                Some((zone, bounds(spots, id)?))
            })
        };
        let bar = bounds(spots, of_side("all"));
        if bar.is_some_and(|bar| near(bar, point, NEAR)) {
            let far = |(_, area): &(usize, Rectangle)| {
                let (at, from, to) = if self.is_upright {
                    (point.y, area.y, area.y + area.height)
                } else {
                    (point.x, area.x, area.x + area.width)
                };
                (from - at).max(at - to).max(0.0)
            };
            let nearest = zones(Side::Bar).min_by(|one, other| far(one).total_cmp(&far(other)));
            let (zone, _) = nearest?;
            let slot = self.slot(spots, Side::Bar, zone, held, point);
            return Some(Target::At(zone, slot));
        }
        let mut lists = zones(Side::Lists);
        if let Some((zone, _)) = lists.find(|(_, area)| near(*area, point, AROUND)) {
            let slot = self.slot(spots, Side::Lists, zone, held, point);
            return Some(Target::At(zone, slot));
        }
        let off = bounds(spots, of_zone("off"));
        off.filter(|off| near(*off, point, AROUND))
            .map(|_| Target::Off)
    }

    fn marks(&self, spots: &[Spot], held: &Held) -> Vec<Rectangle> {
        let Some(Target::At(zone, slot)) = held.target else {
            return Vec::new();
        };
        let sides = [Side::Bar, Side::Lists].into_iter().filter_map(|side| {
            let down = side == Side::Lists || self.is_upright;
            let row = self.row(spots, side, zone, &held.part);
            let (place, is_after) = match row.get(slot) {
                Some(next) => (*next, false),
                None => (*row.last()?, true),
            };
            let gap = 1.0;
            Some(if down {
                let y = if is_after {
                    place.y + place.height + gap
                } else {
                    place.y - MARK - gap
                };
                let start = Point::new(place.x + 2.0, y);
                Rectangle::new(start, Size::new((place.width - 4.0).max(MARK), MARK))
            } else {
                let x = if is_after {
                    place.x + place.width + gap
                } else {
                    place.x - MARK - gap
                };
                let start = Point::new(x, place.y + 2.0);
                Rectangle::new(start, Size::new(MARK, (place.height - 4.0).max(MARK)))
            })
        });
        sides.collect()
    }

    fn ghost(&self, renderer: &mut Renderer, held: &Held) {
        let Some(face) = self.faces().find(|face| face.part == held.part) else {
            return;
        };
        let palette = self.palette;
        let wide = fonts::width(&face.label, LETTERS).ceil() + SIGN + 40.0;
        let place = Rectangle::new(held.now + AWAY, Size::new(wide, HIGH));
        let quad = renderer::Quad {
            bounds: place,
            border: border::rounded(ROUND).color(palette.accent).width(1.0),
            ..renderer::Quad::default()
        };
        shadow::cast(renderer, place, ROUND, SHADOW);
        renderer.fill_quad(quad, style::mix(palette.surface, palette.accent, 0.3));
        let sign = Rectangle::new(
            Point::new(place.x + 12.0, place.center_y() - SIGN / 2.0),
            Size::new(SIGN, SIGN),
        );
        let picture = image::Image::new(drawn((face.icon, 0), SIGN, palette.accent));
        renderer.draw_image(picture, sign, sign);
        let words = text::Text {
            content: face.label.clone(),
            bounds: Size::new(wide, HIGH),
            size: Pixels(LETTERS),
            line_height: text::LineHeight::default(),
            font: Font::DEFAULT,
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        };
        let at = Point::new(sign.x + SIGN + 10.0, place.center_y());
        renderer.fill_text(words, at, palette.text, place);
    }
}

impl Widget<Message, Theme, Renderer> for Carry<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        content.layout(&mut tree.children[0], renderer, limits)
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
        let inside = &tree.children[0];
        let content = self.content.as_widget();
        content.draw(inside, renderer, theme, own, layout, cursor, viewport);
        let state = tree.state.downcast_ref::<State>();
        let palette = self.palette;
        let Some(held) = state.held.as_ref().filter(|held| held.is_moving) else {
            if let Some(over) = state.over {
                renderer.with_layer(*viewport, |renderer| {
                    let quad = renderer::Quad {
                        bounds: over,
                        border: border::rounded(8.0),
                        ..renderer::Quad::default()
                    };
                    renderer.fill_quad(quad, style::fade(palette.text, 0.07));
                });
            }
            return;
        };
        let spots = &state.spots;
        renderer.with_layer(*viewport, |renderer| {
            for id in [of_part(&held.part), of_spot(&held.part)] {
                if let Some(place) = bounds(spots, id) {
                    fill(renderer, place, style::fade(palette.background, 0.6));
                }
            }
            let zone = match held.target {
                Some(Target::At(zone, _)) => Some(zone.to_string()),
                Some(Target::Off) => Some("off".to_owned()),
                None => None,
            };
            if let Some(area) = zone.and_then(|zone| bounds(spots, of_zone(&zone))) {
                let quad = renderer::Quad {
                    bounds: area,
                    border: border::rounded(style::RADIUS + 4.0)
                        .color(palette.accent)
                        .width(1.0),
                    ..renderer::Quad::default()
                };
                renderer.fill_quad(quad, Color::TRANSPARENT);
            }
            for mark in self.marks(spots, held) {
                let quad = renderer::Quad {
                    bounds: mark,
                    border: border::rounded(MARK / 2.0),
                    ..renderer::Quad::default()
                };
                renderer.fill_quad(quad, palette.accent);
            }
        });
        renderer.with_layer(*viewport, |renderer| self.ghost(renderer, held));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let content = self.content.as_widget_mut();
        content.operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let is_moving = |tree: &Tree| {
            let state = tree.state.downcast_ref::<State>();
            state.held.as_ref().is_some_and(|held| held.is_moving)
        };
        if !is_moving(tree) {
            let content = self.content.as_widget_mut();
            content.update(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if !self.is_free || shell.is_event_captured() {
                    return;
                }
                let Some(point) = cursor.position_over(*viewport) else {
                    return;
                };
                let spots = self.spots(tree, layout, renderer);
                let held = self.at(&spots, point).map(|(part, _)| Held {
                    part: part.to_owned(),
                    from: point,
                    now: point,
                    target: None,
                    is_moving: false,
                });
                if held.is_some() {
                    let state = tree.state.downcast_mut::<State>();
                    state.held = held;
                    state.spots = spots;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                let Some(point) = cursor.position() else {
                    return;
                };
                let state = tree.state.downcast_mut::<State>();
                if let Some(held) = &mut state.held {
                    held.is_moving |= held.from.distance(point) >= FAR;
                    held.now = point;
                    if held.is_moving {
                        held.target = self.target(&state.spots, &held.part, point);
                        state.over = None;
                        shell.capture_event();
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                let state = tree.state.downcast_mut::<State>();
                let Some(held) = state.held.take() else {
                    return;
                };
                let is_off = self.off.iter().any(|face| face.part == held.part);
                let act = match held.target {
                    _ if !held.is_moving && is_off => Some(Act::Add(held.part)),
                    _ if !held.is_moving => Some(Act::Mark(held.part)),
                    Some(Target::At(zone, slot)) => Some(Act::Put(held.part, zone, slot)),
                    Some(Target::Off) => Some(Act::Out(held.part)),
                    None => None,
                };
                if let Some(act) = act {
                    shell.publish(Message::Strip(act));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) if is_moving(tree) => {
                tree.state.downcast_mut::<State>().held = None;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Touch(touch::Event::FingerLost { .. }) => {
                tree.state.downcast_mut::<State>().held = None;
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                let spots = self.spots(tree, layout, renderer);
                let point = cursor.position_over(*viewport);
                let over = point.and_then(|point| self.at(&spots, point));
                let over = over.map(|(_, place)| place).filter(|_| self.is_free);
                let state = tree.state.downcast_mut::<State>();
                if state.held.as_ref().is_none_or(|held| !held.is_moving) {
                    state.over = over;
                }
                state.spots = spots;
            }
            _ => {}
        }
        if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) && !is_moving(tree) {
            let state = tree.state.downcast_ref::<State>();
            let point = cursor.position_over(*viewport);
            let over = point.and_then(|point| self.at(&state.spots, point));
            if over.map(|(_, place)| place) != state.over {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.held.as_ref().is_some_and(|held| held.is_moving) {
            return mouse::Interaction::Grabbing;
        }
        let content = self.content.as_widget();
        let inside =
            content.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer);
        let point = cursor.position_over(*viewport).filter(|_| self.is_free);
        let is_over = point.is_some_and(|point| self.at(&state.spots, point).is_some());
        if inside == mouse::Interaction::None && is_over {
            return mouse::Interaction::Grab;
        }
        inside
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let content = self.content.as_widget_mut();
        content.overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<Carry<'a>> for Element<'a, Message> {
    fn from(carry: Carry<'a>) -> Self {
        Self::new(carry)
    }
}
