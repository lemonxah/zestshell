use crate::app::Message;
use crate::fonts;
use crate::palette::Palette;
use crate::signs::drawn;
use crate::stage::round;
use crate::style::{RADIUS, fade, mix};
use crate::wall::Wall;
use ::image::{RgbaImage, imageops};
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::widget::image::Handle;
use iced::{
    Color, Element, Fill, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment,
    border, mouse,
};
use std::f32::consts::FRAC_PI_2;
use zestshell_settings_protocol::{Align, Card, Piece, Shape, View};
use zestshell_ui::Icon;

const LETTER: f32 = 0.54;
const DIGIT: f32 = 0.56;
const WIDEST: f32 = 1000.0;
const LINE: f32 = 1.3;
const SPLIT: f32 = 1.56;
const LEGIBLE: f32 = 7.5;
const LEAST: f32 = 8.0;
const ROOMY: f32 = 180.0;
const DOTS: usize = 6;
const MOST: f32 = 5.0;
const BLUR: u32 = 14;
const ACROSS: u32 = 16;
const DOWN: u32 = 8;
const TURN: f32 = 2.4;

#[derive(Clone)]
pub struct Sketch<'a> {
    pub pieces: &'a [Piece],
    pub card: &'a Card,
    pub view: Option<&'a View>,
    pub face: Option<Handle>,
    pub palette: Palette,
    pub is_solid: bool,
    pub is_card: bool,
    pub wall: Wall,
}

type Key = (Wall, Size, Vec<Piece>, [Color; 2], bool);

#[derive(Default)]
struct State {
    key: Option<Key>,
    shown: Option<Handle>,
    lights: Vec<Option<f32>>,
}

fn place(piece: &Piece, room: Rectangle) -> Rectangle {
    let [left, top] = [piece.x, piece.y].map(|side| side.clamp(0.0, 1.0));
    let wide = piece.width.clamp(0.0, 1.0 - left);
    let high = piece.height.clamp(0.0, 1.0 - top);
    Rectangle {
        x: room.x + left * room.width,
        y: room.y + top * room.height,
        width: wide * room.width,
        height: high * room.height,
    }
}

fn aligned(inside: Rectangle, wide: f32, align: Align) -> f32 {
    let rest = inside.width - wide;
    inside.x
        + match align {
            Align::Left => 0.0,
            Align::Centre => rest / 2.0,
            Align::Right => rest,
        }
}

fn cover(at: (f32, f32), area: Rectangle, radius: f32) -> f32 {
    let radius = radius.min(area.width / 2.0).min(area.height / 2.0);
    let far = |at: f32, from: f32, long: f32| (at - from - long / 2.0).abs() - long / 2.0 + radius;
    let across = far(at.0, area.x, area.width);
    let down = far(at.1, area.y, area.height);
    let outside = across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

fn glass(picture: &mut RgbaImage, panes: &[(Rectangle, f32, f32)], colour: Color) {
    if panes.is_empty() {
        return;
    }
    let (wide, high) = picture.dimensions();
    let small = |side: u32| (side / BLUR).max(2);
    let filter = imageops::FilterType::Triangle;
    let blurred = imageops::resize(picture, small(wide), small(high), filter);
    let blurred = imageops::resize(&blurred, wide, high, filter);
    let ink = [colour.r, colour.g, colour.b].map(|part| part * 255.0);
    for (area, radius, opacity) in panes {
        let from = |side: f32| (side.floor().max(0.0)) as u32;
        let end = |side: f32, most: u32| (side.ceil().max(0.0) as u32).min(most);
        for row in from(area.y)..end(area.y + area.height, high) {
            for column in from(area.x)..end(area.x + area.width, wide) {
                let at = (column as f32 + 0.5, row as f32 + 0.5);
                let cover = cover(at, *area, *radius);
                let behind = blurred.get_pixel(column, row).0;
                let pixel = &mut picture.get_pixel_mut(column, row).0;
                for part in 0..3 {
                    let glass = f32::from(behind[part]);
                    let glass = glass + (ink[part] - glass) * opacity;
                    let old = f32::from(pixel[part]);
                    pixel[part] = (old + (glass - old) * cover).round() as u8;
                }
            }
        }
    }
}

fn level(colour: Color) -> f32 {
    0.299 * colour.r + 0.587 * colour.g + 0.114 * colour.b
}

fn light(picture: &RgbaImage, piece: &Piece) -> f32 {
    let (wide, high) = picture.dimensions();
    let at = |from: f32, long: f32, step: u32, steps: u32, side: u32| {
        let part = from + long * (step as f32 + 0.5) / steps as f32;
        ((part.clamp(0.0, 1.0) * side as f32) as u32).min(side.saturating_sub(1))
    };
    let places = (0..DOWN).flat_map(|row| (0..ACROSS).map(move |column| (column, row)));
    let sum: f32 = places
        .map(|(column, row)| {
            let x = at(piece.x, piece.width, column, ACROSS, wide);
            let y = at(piece.y, piece.height, row, DOWN, high);
            let [red, green, blue, _] = picture.get_pixel(x, y).0;
            level(Color::from_rgb8(red, green, blue))
        })
        .sum();
    sum / (ACROSS * DOWN) as f32
}

fn is_bare(piece: &Piece, pieces: &[Piece]) -> bool {
    let x = piece.x + piece.width / 2.0;
    let y = piece.y + piece.height / 2.0;
    let holds = |pane: &Piece| {
        let is_across = (pane.x..=pane.x + pane.width).contains(&x);
        is_across && (pane.y..=pane.y + pane.height).contains(&y)
    };
    let mut panes = pieces.iter().filter(|one| one.kind == Shape::Pane);
    !panes.any(holds)
}

fn ground(size: Size, palette: &Palette) -> RgbaImage {
    let [wide, high] = [size.width, size.height].map(|side| side.round().max(1.0));
    let (across, down) = ((TURN - FRAC_PI_2).cos(), (TURN - FRAC_PI_2).sin());
    let far = (across.abs() * wide / 2.0).max(down.abs() * high / 2.0);
    let [from, to] = [0.04, 0.26].map(|part| mix(palette.background, palette.accent, part));
    RgbaImage::from_fn(wide as u32, high as u32, |x, y| {
        let x = x as f32 + 0.5 - wide / 2.0;
        let y = y as f32 + 0.5 - high / 2.0;
        let part = ((x * across + y * down) / far + 1.0) / 2.0;
        ::image::Rgba(mix(from, to, part.clamp(0.0, 1.0)).into_rgba8())
    })
}

impl Sketch<'_> {
    fn panes(&self, room: Rectangle) -> Vec<(Rectangle, f32, f32)> {
        let panes = self.pieces.iter().filter(|one| one.kind == Shape::Pane);
        let panes = panes.map(|pane| {
            let opacity = if self.is_solid { 1.0 } else { pane.opacity };
            let radius = pane.radius.clamp(0.0, 1.0) * room.height;
            (place(pane, room), radius, opacity.clamp(0.0, 1.0))
        });
        panes.collect()
    }

    fn key(&self, size: Size) -> Key {
        let colours = [self.palette.background, self.palette.accent];
        let pieces = self.pieces.to_vec();
        (self.wall.clone(), size, pieces, colours, self.is_solid)
    }

    fn refresh(&self, state: &mut State, size: Size) {
        let key = self.key(size);
        if state.key.as_ref() == Some(&key) {
            return;
        }
        let is_plain = self.wall.picture.is_none();
        let mut shown = if is_plain {
            ground(size, &self.palette)
        } else if self.is_card {
            self.wall.paint(size)
        } else {
            self.wall
                .paint(Size::new(size.width / 4.0, size.height / 4.0))
        };
        let lights = self.pieces.iter().map(|piece| {
            let is_light = !is_plain && is_bare(piece, self.pieces);
            is_light.then(|| light(&shown, piece))
        });
        state.lights = lights.collect();
        state.shown = (is_plain || self.is_card).then(|| {
            if self.is_card {
                let panes = self.panes(Rectangle::with_size(size));
                glass(&mut shown, &panes, self.palette.background);
            }
            round(&mut shown, RADIUS);
            Handle::from_rgba(shown.width(), shown.height(), shown.into_raw())
        });
        state.key = Some(key);
    }

    fn ink(&self, light: Option<f32>) -> Color {
        let Palette {
            text, background, ..
        } = self.palette;
        let far = |colour: Color, light: f32| (level(colour) - light).abs();
        match light {
            Some(light) if far(background, light) > far(text, light) => background,
            _ => text,
        }
    }

    fn write(
        &self,
        renderer: &mut Renderer,
        words: &str,
        inside: Rectangle,
        look: (f32, Font, Color, Align),
    ) {
        let (size, font, colour, align) = look;
        let (x, align_x) = match align {
            Align::Left => (inside.x, text::Alignment::Left),
            Align::Centre => (inside.center_x(), text::Alignment::Center),
            Align::Right => (inside.x + inside.width, text::Alignment::Right),
        };
        let words = text::Text {
            content: words.to_owned(),
            bounds: Size::new(WIDEST, inside.height.max(size * LINE)),
            size: Pixels(size),
            line_height: text::LineHeight::Relative(1.0),
            font,
            align_x,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        };
        let seen = inside.expand(size);
        renderer.fill_text(words, Point::new(x, inside.center_y()), colour, seen);
    }

    fn is_roomy(&self, room: Rectangle) -> bool {
        !self.is_card && room.height >= ROOMY
    }

    fn line(
        &self,
        renderer: &mut Renderer,
        words: &str,
        inside: Rectangle,
        look: (Color, Align, bool),
    ) {
        let (colour, align, is_roomy) = look;
        let natural = inside.height / LINE;
        let wide = words.chars().count() as f32 * LETTER;
        let can_grow = is_roomy && wide * LEAST <= inside.width * 1.1;
        let size = if can_grow {
            natural.max(LEAST)
        } else {
            natural
        };
        if size >= LEGIBLE && !words.is_empty() {
            let look = (size, Font::DEFAULT, colour, align);
            return self.write(renderer, words, inside, look);
        }
        let wide = if words.is_empty() {
            inside.height * 4.0
        } else {
            wide * natural
        };
        let wide = wide.min(inside.width);
        let high = (natural * 0.62).max(2.0);
        let bar = Rectangle {
            x: aligned(inside, wide, align),
            y: inside.center_y() - high / 2.0,
            width: wide,
            height: high,
        };
        fill(renderer, bar, high / 2.0, colour);
    }

    fn clock(&self, renderer: &mut Renderer, piece: &Piece, inside: Rectangle, ink: Color) {
        let look = |words: &str, size: f32| {
            let letters = words.chars().count().max(1) as f32;
            let size = size.min(inside.width / (letters * DIGIT));
            (size, fonts::heading(), ink, piece.align)
        };
        let clock = &self.card.clock;
        let split = clock.split_once(':').filter(|_| piece.lines > 1);
        let Some((hours, rest)) = split else {
            return self.write(renderer, clock, inside, look(clock, inside.height));
        };
        let minutes: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let half = inside.height / 2.0;
        for (at, words) in [hours, &minutes].into_iter().enumerate() {
            let line = Rectangle {
                y: inside.y + half * at as f32,
                height: half,
                ..inside
            };
            self.write(renderer, words, line, look(words, inside.height / SPLIT));
        }
    }

    fn signs(&self, renderer: &mut Renderer, piece: &Piece, inside: Rectangle) {
        let icons = self.view.map(|view| view.signs.as_slice());
        let icons = icons.filter(|_| piece.kind == Shape::Tools);
        let icons: Vec<Icon> = icons
            .unwrap_or_default()
            .iter()
            .filter_map(|name| Icon::named(name))
            .collect();
        let slot = inside.height * 1.25;
        let count = if icons.is_empty() {
            (inside.width / slot).round().clamp(1.0, MOST) as usize
        } else {
            icons.len()
        };
        let slot = slot.min(inside.width / count as f32);
        let start = aligned(inside, slot * count as f32, piece.align);
        let side = (inside.height * 0.55).max(4.0).min(slot);
        for at in 0..count {
            let middle = start + slot * (at as f32 + 0.5);
            let area = Rectangle {
                x: middle - side / 2.0,
                y: inside.center_y() - side / 2.0,
                width: side,
                height: side,
            };
            let ink = self.palette.muted;
            match icons.get(at).filter(|_| !self.is_card) {
                Some(icon) => {
                    let sign = image::Image::new(drawn((*icon, 0), side, self.palette.text));
                    renderer.draw_image(sign, area, area);
                }
                None => fill(renderer, area, side * 0.3, ink),
            }
        }
    }

    fn field(&self, renderer: &mut Renderer, piece: &Piece, inside: Rectangle, room: Rectangle) {
        let palette = &self.palette;
        let radius = (piece.radius.clamp(0.0, 1.0) * room.height).min(inside.height / 2.0);
        let quad = renderer::Quad {
            bounds: inside,
            border: border::rounded(radius).color(palette.accent).width(1.0),
            ..renderer::Quad::default()
        };
        renderer.fill_quad(quad, palette.raised);
        let gap = inside.height * 0.12;
        let side = inside.height - 2.0 * gap;
        let send = Rectangle {
            x: inside.x + inside.width - side - gap,
            y: inside.y + gap,
            width: side,
            height: side,
        };
        fill(renderer, send, (radius - gap).max(1.0), palette.accent);
        let left = inside.x + inside.height * 0.45;
        if self.is_roomy(room) {
            let words = Rectangle {
                x: left,
                width: (send.x - left).max(0.0),
                ..inside
            };
            let size = (inside.height * 0.42).max(LEAST);
            let look = (size, Font::DEFAULT, palette.muted, Align::Left);
            return self.write(renderer, &self.card.ask, words, look);
        }
        let dot = (inside.height * 0.24).max(1.5);
        for at in 0..DOTS {
            let area = Rectangle {
                x: left + at as f32 * dot * 1.65,
                y: inside.center_y() - dot / 2.0,
                width: dot,
                height: dot,
            };
            if area.x + dot < send.x {
                fill(renderer, area, dot / 2.0, palette.text);
            }
        }
    }

    fn face(&self, renderer: &mut Renderer, inside: Rectangle) {
        let side = inside.width.min(inside.height);
        let area = Rectangle {
            x: inside.center_x() - side / 2.0,
            y: inside.center_y() - side / 2.0,
            width: side,
            height: side,
        };
        if let Some(face) = &self.face {
            let face = image::Image::new(face.clone());
            return renderer.draw_image(face, area, area);
        }
        let quad = renderer::Quad {
            bounds: area,
            border: border::rounded(side / 2.0)
                .color(self.palette.border)
                .width(1.0),
            ..renderer::Quad::default()
        };
        renderer.fill_quad(quad, self.palette.raised);
        let initial = self.card.name.chars().next();
        let initial: String = initial.into_iter().flat_map(char::to_uppercase).collect();
        let look = (side * 0.42, Font::DEFAULT, self.palette.text, Align::Centre);
        self.write(renderer, &initial, area, look);
    }

    fn users(&self, renderer: &mut Renderer, piece: &Piece, inside: Rectangle) {
        let side = inside.height * 0.7;
        let slot = side * 1.2;
        let count = (inside.width / slot.max(1.0)).floor().clamp(1.0, 4.0);
        let start = aligned(inside, slot * count, piece.align);
        for at in 0..count as usize {
            let area = Rectangle {
                x: start + slot * at as f32,
                y: inside.center_y() - side / 2.0,
                width: side,
                height: side,
            };
            let ink = mix(self.palette.raised, self.palette.text, 0.25);
            fill(renderer, area, side / 2.0, ink);
        }
    }

    fn pieces(&self, renderer: &mut Renderer, lights: &[Option<f32>], room: Rectangle) {
        let palette = &self.palette;
        let is_roomy = self.is_roomy(room);
        for (area, radius, opacity) in self.panes(room) {
            let quad = renderer::Quad {
                bounds: area,
                border: border::rounded(radius)
                    .color(fade(palette.text, 0.12))
                    .width(1.0),
                ..renderer::Quad::default()
            };
            let back = if self.is_card { 0.0 } else { opacity };
            let back = fade(palette.background, back);
            renderer.fill_quad(quad, back);
        }
        for (at, piece) in self.pieces.iter().enumerate() {
            let inside = place(piece, room);
            let ink = self.ink(lights.get(at).copied().flatten());
            match piece.kind {
                Shape::Pane | Shape::Note | Shape::Unknown => {}
                Shape::Clock => self.clock(renderer, piece, inside, ink),
                Shape::Date | Shape::Name | Shape::Text => {
                    let words = match piece.kind {
                        Shape::Date => &self.card.date,
                        Shape::Name => &self.card.name,
                        _ => piece.text.as_deref().unwrap_or_default(),
                    };
                    let look = (ink, piece.align, is_roomy);
                    self.line(renderer, words, inside, look);
                }
                Shape::Session => {
                    let words = self.view.and_then(|view| view.words.as_deref());
                    let back = fade(palette.text, 0.08);
                    fill(renderer, inside, inside.height * 0.25, back);
                    let edge = inside.height * 0.35;
                    let line = Rectangle {
                        x: inside.x + edge,
                        y: inside.center_y() - edge,
                        width: (inside.width - 2.0 * edge).max(0.0),
                        height: 2.0 * edge,
                    };
                    let look = (palette.muted, piece.align, is_roomy);
                    self.line(renderer, words.unwrap_or_default(), line, look);
                }
                Shape::Face => self.face(renderer, inside),
                Shape::Field => self.field(renderer, piece, inside, room),
                Shape::Users => self.users(renderer, piece, inside),
                Shape::Status | Shape::Tools => self.signs(renderer, piece, inside),
            }
        }
    }
}

fn fill(renderer: &mut Renderer, area: Rectangle, radius: f32, colour: Color) {
    let quad = renderer::Quad {
        bounds: area,
        border: border::rounded(radius),
        ..renderer::Quad::default()
    };
    renderer.fill_quad(quad, colour);
}

impl Widget<Message, Theme, Renderer> for Sketch<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        let high = if self.is_card {
            Length::Fixed(self.wall.high)
        } else {
            Fill
        };
        Size::new(Fill, high)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let most = limits.max();
        let size = if self.is_card {
            Size::new(most.width, self.wall.high)
        } else {
            most
        };
        self.refresh(tree.state.downcast_mut::<State>(), size);
        layout::Node::new(size)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(seen) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        if let Some(handle) = &state.shown {
            let picture = image::Image::new(handle.clone());
            renderer.draw_image(picture, bounds, bounds);
        }
        renderer.with_layer(seen, |renderer| {
            self.pieces(renderer, &state.lights, bounds);
        });
    }
}

impl<'a> From<Sketch<'a>> for Element<'a, Message> {
    fn from(sketch: Sketch<'a>) -> Self {
        Self::new(sketch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_stays_on_the_screen() {
        let room = Rectangle::new(Point::new(10.0, 20.0), Size::new(200.0, 100.0));
        for (piece, wanted) in [
            ((0.5, 0.5, 0.25, 0.2), (110.0, 70.0, 50.0, 20.0)),
            ((-1.0, 0.0, 2.0, 0.5), (10.0, 20.0, 200.0, 50.0)),
            ((0.9, 0.9, 0.5, 0.5), (190.0, 110.0, 20.0, 10.0)),
            ((3.0, 0.0, 1.0, 1.0), (210.0, 20.0, 0.0, 100.0)),
        ] {
            let (x, y, width, height) = piece;
            let piece = Piece {
                x,
                y,
                width,
                height,
                ..Piece::default()
            };
            let area = place(&piece, room);
            let wanted = [wanted.0, wanted.1, wanted.2, wanted.3];
            let area = [area.x, area.y, area.width, area.height];
            for (one, other) in area.iter().zip(wanted) {
                assert!((one - other).abs() < 0.01, "{area:?} {wanted:?}");
            }
        }
    }

    #[test]
    fn a_pane_has_round_corners() {
        let area = Rectangle::with_size(Size::new(40.0, 20.0));
        for (at, wanted) in [
            ((20.0, 10.0), 1.0),
            ((0.5, 0.5), 0.0),
            ((0.5, 10.0), 1.0),
            ((45.0, 10.0), 0.0),
        ] {
            assert_eq!(cover(at, area, 8.0), wanted, "{at:?}");
        }
    }

    #[test]
    fn text_without_a_pane_is_seen_on_the_picture() {
        let piece = |kind: Shape, x: f32| Piece {
            kind,
            x,
            y: 0.2,
            width: 0.3,
            height: 0.3,
            ..Piece::default()
        };
        let pieces = [
            piece(Shape::Pane, 0.0),
            piece(Shape::Clock, 0.1),
            piece(Shape::Date, 0.6),
        ];
        assert!(!is_bare(&pieces[1], &pieces) && is_bare(&pieces[2], &pieces));
        let half = |x: u32, _| ::image::Rgba([if x < 50 { 0 } else { 255 }; 4]);
        let picture = RgbaImage::from_fn(100, 60, half);
        assert!(light(&picture, &pieces[1]) < 0.01);
        assert!(light(&picture, &pieces[2]) > 0.99);
        let far = piece(Shape::Text, 5.0);
        assert!(light(&picture, &far) > 0.99);
    }

    #[test]
    fn solid_panes_hide_the_picture() {
        let mut picture = RgbaImage::from_fn(60, 40, |x, _| {
            ::image::Rgba([if x % 2 == 0 { 255 } else { 0 }, 0, 0, 255])
        });
        let area = Rectangle::new(Point::new(10.0, 10.0), Size::new(30.0, 20.0));
        let panes = [(area, 0.0, 1.0)];
        glass(&mut picture, &panes, Color::from_rgb8(0, 80, 0));
        assert_eq!(picture.get_pixel(20, 20).0, [0, 80, 0, 255]);
        assert_eq!(picture.get_pixel(2, 2).0, [255, 0, 0, 255]);
        let panes = [(area, 0.0, 0.5)];
        let mut picture = RgbaImage::from_fn(60, 40, |x, _| {
            ::image::Rgba([if x % 2 == 0 { 255 } else { 0 }, 0, 0, 255])
        });
        glass(&mut picture, &panes, Color::BLACK);
        let [one, other] = [20, 21].map(|x| i32::from(picture.get_pixel(x, 20).0[0]));
        assert!(
            (one - other).abs() < 12 && (40..90).contains(&one),
            "{one} {other}"
        );
    }
}
