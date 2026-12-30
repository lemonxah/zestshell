use iced::widget::image::Handle;
use iced::{Color, Point, Rectangle, Size, Vector};
use image::{RgbaImage, imageops};

const CONTRAST: f32 = 0.9;
const CORNER: f32 = 8.0;
const PANEL: f32 = 0.62;
const GLASS: f32 = 0.72;
const LINE: f32 = 6.0;
const APART: f32 = 15.0;
const TOP: f32 = 44.0;
const LINES: [f32; 8] = [0.72, 0.9, 0.54, 0.82, 0.4, 0.66, 0.88, 0.5];

type Ink = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cast {
    pub range: f32,
    pub power: f32,
    pub strength: f32,
    pub colour: Color,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Haze {
    pub size: f32,
    pub passes: usize,
    pub vibrancy: f32,
    pub noise: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sight {
    pub picture: Option<Handle>,
    pub rounding: f32,
    pub border: f32,
    pub ring: [Color; 3],
    pub angle: f32,
    pub inactive: Color,
    pub opacity: [f32; 2],
    pub shadow: Option<Cast>,
    pub glow: Option<Cast>,
    pub haze: Haze,
    pub is_behind_windows: bool,
    pub is_behind_panels: bool,
    pub background: Color,
    pub surface: Color,
    pub text: Color,
}

pub struct Places {
    pub bar: Rectangle,
    pub focused: Rectangle,
    pub other: Rectangle,
    pub panel: Rectangle,
}

pub fn places(room: Size) -> Places {
    let Size { width, height } = room;
    let place = |x: f32, y: f32, wide: f32, high: f32| {
        let at = Point::new((width * x).round(), y);
        Rectangle::new(at, Size::new((width * wide).round(), high.max(1.0)))
    };
    Places {
        bar: Rectangle::new(
            Point::new(10.0, 10.0),
            Size::new((width - 20.0).max(1.0), 28.0),
        ),
        focused: place(0.06, 64.0, 0.36, height - 92.0),
        other: place(0.36, 80.0, 0.42, height - 122.0),
        panel: place(0.69, 56.0, 0.26, height - 140.0),
    }
}

struct Reach {
    first: usize,
    second: usize,
    part: f32,
}

#[derive(Debug, Default)]
pub struct Drawing {
    base: Option<(Option<Handle>, Color, Canvas)>,
}

#[derive(Debug, Clone)]
struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<Ink>,
}

fn ink(colour: Color) -> Ink {
    [colour.r, colour.g, colour.b, 1.0]
}

fn mix(from: Ink, to: Ink, part: f32) -> Ink {
    std::array::from_fn(|at| from[at] + (to[at] - from[at]) * part)
}

fn outside(at: Point, area: Rectangle, radius: f32) -> f32 {
    let middle = Size::new(area.width / 2.0, area.height / 2.0);
    let radius = radius.min(middle.width).min(middle.height);
    let past = Vector::new(
        (at.x - area.x - middle.width).abs() - middle.width + radius,
        (at.y - area.y - middle.height).abs() - middle.height + radius,
    );
    past.x.max(0.0).hypot(past.y.max(0.0)) + past.x.max(past.y).min(0.0) - radius
}

fn shrunk(area: Rectangle, by: f32) -> Rectangle {
    let size = Size::new(
        (area.width - 2.0 * by).max(0.0),
        (area.height - 2.0 * by).max(0.0),
    );
    Rectangle::new(area.position() + Vector::new(by, by), size)
}

fn noise(at: Point) -> f32 {
    let part = |number: f32| (number * 0.1031).fract();
    let mixed = [part(at.x), part(at.y), part(at.x)];
    let sum = mixed[0] * (mixed[1] + 33.33)
        + mixed[1] * (mixed[2] + 33.33)
        + mixed[2] * (mixed[0] + 33.33);
    ((mixed[0] + mixed[1] + 2.0 * sum) * (mixed[2] + sum)).fract()
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.0; 4]; width * height],
        }
    }

    fn base(sight: &Sight, room: (u32, u32)) -> Self {
        let (width, height) = (room.0 as usize, room.1 as usize);
        let plain = || Self {
            width,
            height,
            pixels: vec![ink(sight.background); width * height],
        };
        let Some(Handle::Rgba {
            width: wide,
            height: high,
            pixels,
            ..
        }) = &sight.picture
        else {
            return plain();
        };
        let Some(picture) = RgbaImage::from_raw(*wide, *high, pixels.to_vec()) else {
            return plain();
        };
        let scale = (*wide as f32 / room.0 as f32).min(*high as f32 / room.1 as f32);
        let side = |side: u32, most: u32| ((side as f32 * scale).round() as u32).clamp(1, most);
        let (cut_wide, cut_high) = (side(room.0, *wide), side(room.1, *high));
        let (x, y) = ((wide - cut_wide) / 2, (high - cut_high) / 2);
        let cut = imageops::crop_imm(&picture, x, y, cut_wide, cut_high).to_image();
        let shown = imageops::resize(&cut, room.0, room.1, imageops::FilterType::CatmullRom);
        let part = |part: u8| f32::from(part) / 255.0;
        let pixels = shown.pixels().map(|pixel| {
            let [red, green, blue, _] = pixel.0;
            [part(red), part(green), part(blue), 1.0]
        });
        Self {
            width,
            height,
            pixels: pixels.collect(),
        }
    }

    fn paint(&mut self, area: Rectangle, shade: impl Fn(Point) -> (Ink, f32)) {
        self.paint_around(area, Rectangle::default(), shade);
    }

    fn paint_around(
        &mut self,
        area: Rectangle,
        empty: Rectangle,
        shade: impl Fn(Point) -> (Ink, f32),
    ) {
        let within = |at: f32, most: usize| at.clamp(0.0, most as f32) as usize;
        let columns =
            within(area.x.floor(), self.width)..within((area.x + area.width).ceil(), self.width);
        let rows =
            within(area.y.floor(), self.height)..within((area.y + area.height).ceil(), self.height);
        let whole = |from: f32, to: f32| (from.ceil().max(0.0) as usize, to.max(0.0) as usize);
        let (left, right) = whole(empty.x, empty.x + empty.width);
        let (top, bottom) = whole(empty.y, empty.y + empty.height);
        for row in rows {
            let line = &mut self.pixels[row * self.width..][..self.width];
            let skipped = if (top..bottom).contains(&row) && left < right {
                left..right
            } else {
                0..0
            };
            let before = columns.start..columns.end.min(skipped.start.max(columns.start));
            let after = columns.start.max(skipped.end)..columns.end;
            for column in before.chain(after) {
                let (own, cover) = shade(Point::new(column as f32 + 0.5, row as f32 + 0.5));
                if cover > 0.0 {
                    line[column] = mix(line[column], own, cover);
                }
            }
        }
    }

    fn plate(&mut self, area: Rectangle, radius: f32, colour: Color, part: f32) {
        self.paint(area, |at| {
            let cover = (0.5 - outside(at, area, radius)).clamp(0.0, 1.0);
            (ink(colour), cover * part)
        });
    }

    fn cast(&mut self, area: Rectangle, radius: f32, cast: Cast) {
        let around = shrunk(area, -cast.range);
        self.paint_around(around, shrunk(area, radius.max(1.0)), |at| {
            let away = outside(at, area, radius);
            if away <= -0.5 || away >= cast.range {
                return ([0.0; 4], 0.0);
            }
            let shade = (1.0 - away / cast.range).clamp(0.0, 1.0).powf(cast.power);
            let cover = shade * (away + 0.5).clamp(0.0, 1.0) * cast.strength;
            (ink(cast.colour), cover)
        });
    }

    fn cut(&self, area: Rectangle) -> Self {
        let mut cut = Self::new(area.width as usize, area.height as usize);
        for row in 0..cut.height {
            for column in 0..cut.width {
                let x = (area.x as usize + column).min(self.width - 1);
                let y = (area.y as usize + row).min(self.height - 1);
                cut.pixels[row * cut.width + column] = self.pixels[y * self.width + x];
            }
        }
        cut
    }

    fn resized(&self, size: (usize, usize), places: &[(f32, f32, f32)]) -> Self {
        let mut to = Self::new(size.0, size.1);
        let whole: f32 = places.iter().map(|(.., weight)| weight).sum();
        let reaches = |from: usize, to: usize, by: f32| -> Vec<Reach> {
            let scale = from as f32 / to as f32;
            let reach = |at: usize| {
                let at = (at as f32 + 0.5) * scale + by - 0.5;
                let at = at.clamp(0.0, (from - 1) as f32);
                Reach {
                    first: at as usize,
                    second: (at as usize + 1).min(from - 1),
                    part: at.fract(),
                }
            };
            (0..to).map(reach).collect()
        };
        for (right, below, weight) in places {
            let across = reaches(self.width, size.0, *right);
            let down = reaches(self.height, size.1, *below);
            let weight = weight / whole;
            for (line, down) in to.pixels.chunks_exact_mut(size.0).zip(&down) {
                let row = |row: usize| &self.pixels[row * self.width..][..self.width];
                let (above, under) = (row(down.first), row(down.second));
                for (pixel, across) in line.iter_mut().zip(&across) {
                    let upper = mix(above[across.first], above[across.second], across.part);
                    let lower = mix(under[across.first], under[across.second], across.part);
                    let own = mix(upper, lower, down.part);
                    *pixel = std::array::from_fn(|at| pixel[at] + own[at] * weight);
                }
            }
        }
        to
    }

    fn blurred(self, haze: Haze) -> Self {
        let far = haze.size;
        let down = [
            (0.0, 0.0, 4.0),
            (-far, -far, 1.0),
            (far, far, 1.0),
            (far, -far, 1.0),
            (-far, far, 1.0),
        ];
        let near = far * 0.25;
        let up = [
            (-near * 2.0, 0.0, 1.0),
            (near * 2.0, 0.0, 1.0),
            (0.0, -near * 2.0, 1.0),
            (0.0, near * 2.0, 1.0),
            (-near, near, 2.0),
            (near, near, 2.0),
            (near, -near, 2.0),
            (-near, -near, 2.0),
        ];
        let whole = (self.width, self.height);
        let size = |times: usize| ((whole.0 >> times).max(1), (whole.1 >> times).max(1));
        let mut shown = self;
        for pass in 1..=haze.passes {
            shown = shown.resized(size(pass), &down);
        }
        for pass in (0..haze.passes).rev() {
            shown = shown.resized(size(pass), &up);
        }
        let wide = shown.width;
        for (at, pixel) in shown.pixels.iter_mut().enumerate() {
            let place = Point::new((at % wide) as f32 + 0.5, (at / wide) as f32 + 0.5);
            let grey = pixel[0] * 0.2126 + pixel[1] * 0.7152 + pixel[2] * 0.0722;
            let grain = (noise(place) - 0.5) * haze.noise;
            let strong = mix([grey; 4], *pixel, 1.0 + haze.vibrancy);
            *pixel = strong.map(|part| ((part - 0.5) * CONTRAST + 0.5 + grain).clamp(0.0, 1.0));
        }
        shown
    }

    fn haze(&mut self, area: Rectangle, radius: f32, haze: Haze) {
        if area.width < 1.0 || area.height < 1.0 {
            return;
        }
        let below = self.cut(area).blurred(haze);
        self.paint(area, |at| {
            let cover = (0.5 - outside(at, area, radius)).clamp(0.0, 1.0);
            let column = ((at.x - area.x) as usize).min(below.width - 1);
            let row = ((at.y - area.y) as usize).min(below.height - 1);
            (below.pixels[row * below.width + column], cover)
        });
    }

    fn ring(&mut self, area: Rectangle, radius: f32, border: f32, inks: [Color; 3], angle: f32) {
        let (hole, inner) = (shrunk(area, border), (radius - border).max(0.0));
        let across = Vector::new(angle.cos(), angle.sin());
        let reach = across.x.abs() * area.width + across.y.abs() * area.height;
        let middle = area.center();
        let [first, second, last] = inks.map(ink);
        self.paint(area, |at| {
            let whole = (0.5 - outside(at, area, radius)).clamp(0.0, 1.0);
            let empty = (0.5 - outside(at, hole, inner)).clamp(0.0, 1.0);
            let far = (at.x - middle.x) * across.x + (at.y - middle.y) * across.y;
            let along = (far / reach.max(1.0) + 0.5).clamp(0.0, 1.0);
            let early = mix(first, second, (along * 2.0).min(1.0));
            let shown = mix(early, last, (along * 2.0 - 1.0).max(0.0));
            (shown, whole * (1.0 - empty))
        });
    }

    fn lines(&mut self, area: Rectangle, colour: Color, part: f32) {
        let area = shrunk(area, 14.0);
        let count = ((area.height - TOP + 14.0) / APART).max(0.0) as usize;
        for (at, wide) in LINES.iter().cycle().take(count).enumerate() {
            let place = Point::new(area.x, area.y + TOP - 14.0 + at as f32 * APART);
            let line = Rectangle::new(place, Size::new(area.width * wide, LINE));
            self.plate(line, LINE / 2.0, colour, part);
        }
    }
}

impl Sight {
    fn window(&self, canvas: &mut Canvas, area: Rectangle, has_focus: bool) {
        let radius = if self.rounding > 0.0 {
            self.rounding + self.border
        } else {
            0.0
        };
        let outer = shrunk(area, -self.border);
        if let Some(shadow) = self.shadow {
            canvas.cast(outer, radius, shadow);
        }
        if let Some(glow) = self.glow.filter(|_| has_focus) {
            canvas.cast(outer, radius, glow);
        }
        let own = if has_focus { GLASS } else { 1.0 };
        let opacity = own * self.opacity[usize::from(!has_focus)];
        if self.is_behind_windows && opacity < 1.0 {
            canvas.haze(area, self.rounding, self.haze);
        }
        canvas.plate(area, self.rounding, self.background, opacity);
        canvas.lines(area, self.text, if has_focus { 0.3 } else { 0.55 });
        if self.border > 0.0 {
            let inks = if has_focus {
                self.ring
            } else {
                [self.inactive; 3]
            };
            canvas.ring(outer, radius, self.border, inks, self.angle);
        }
    }

    fn panel(&self, canvas: &mut Canvas, area: Rectangle) {
        if self.is_behind_panels {
            canvas.haze(area, CORNER, self.haze);
        }
        canvas.plate(area, CORNER, self.surface, PANEL);
    }

    pub fn draw(&self, room: Size, drawing: &mut Drawing) -> RgbaImage {
        let side = |side: f32| side.round().max(1.0) as u32;
        let (width, height) = (side(room.width), side(room.height));
        let mut canvas = drawing.base(self, (width, height));
        let places = places(Size::new(width as f32, height as f32));
        self.window(&mut canvas, places.other, false);
        self.window(&mut canvas, places.focused, true);
        self.panel(&mut canvas, places.bar);
        self.panel(&mut canvas, places.panel);
        let whole = Rectangle::with_size(Size::new(width as f32, height as f32));
        let parts = canvas.pixels.iter();
        let parts = parts.flat_map(|pixel| pixel.map(|part| (part * 255.0 + 0.5) as u8));
        let mut picture = RgbaImage::from_raw(width, height, parts.collect()).unwrap_or_default();
        let corner = CORNER as u32;
        let is_far = |at: u32, side: u32| at >= corner && at + corner < side;
        for row in (0..height).filter(|row| !is_far(*row, height)) {
            for column in (0..width).filter(|column| !is_far(*column, width)) {
                let at = Point::new(column as f32 + 0.5, row as f32 + 0.5);
                let cover = (0.5 - outside(at, whole, CORNER)).clamp(0.0, 1.0);
                picture.get_pixel_mut(column, row).0[3] = (cover * 255.0) as u8;
            }
        }
        picture
    }
}

impl Drawing {
    fn base(&mut self, sight: &Sight, room: (u32, u32)) -> Canvas {
        let is_known = |(picture, background, canvas): &&(Option<Handle>, Color, Canvas)| {
            let size = (room.0 as usize, room.1 as usize);
            *picture == sight.picture
                && *background == sight.background
                && (canvas.width, canvas.height) == size
        };
        if let Some((.., canvas)) = self.base.as_ref().filter(is_known) {
            return canvas.clone();
        }
        let canvas = Canvas::base(sight, room);
        self.base = Some((sight.picture.clone(), sight.background, canvas.clone()));
        canvas
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Size = Size::new(1000.0, 250.0);

    fn sight() -> Sight {
        let colour = |x: u32, _| image::Rgba(if x % 8 < 4 { [255; 4] } else { [0, 0, 0, 255] });
        let picture = RgbaImage::from_fn(1000, 250, colour);
        Sight {
            picture: Some(Handle::from_rgba(1000, 250, picture.into_raw())),
            rounding: 10.0,
            border: 2.0,
            ring: [Color::from_rgb8(0, 217, 251); 3],
            angle: 0.0,
            inactive: Color::from_rgb8(61, 73, 76),
            opacity: [1.0; 2],
            shadow: None,
            glow: None,
            haze: Haze {
                size: 5.0,
                passes: 2,
                vibrancy: 0.0,
                noise: 0.0,
            },
            is_behind_windows: true,
            is_behind_panels: true,
            background: Color::BLACK,
            surface: Color::BLACK,
            text: Color::WHITE,
        }
    }

    fn cast(range: f32, colour: Color) -> Cast {
        Cast {
            range,
            power: 1.0,
            strength: 1.0,
            colour,
        }
    }

    fn lights(sight: &Sight, area: Rectangle) -> Vec<u8> {
        let picture = sight.draw(ROOM, &mut Drawing::default());
        let row = area.center_y() as u32;
        let columns = area.x as u32 + 40..area.x as u32 + 72;
        columns.map(|x| picture.get_pixel(x, row).0[1]).collect()
    }

    fn spread(lights: &[u8]) -> u8 {
        lights.iter().max().unwrap() - lights.iter().min().unwrap()
    }

    #[test]
    fn panels_blur_what_is_behind_them() {
        let bar = places(ROOM).bar;
        let blurred = spread(&lights(&sight(), bar));
        let sharp = Sight {
            is_behind_panels: false,
            ..sight()
        };
        let sharp = spread(&lights(&sharp, bar));
        assert!(blurred < 12, "{blurred}");
        assert!(sharp > 80, "{sharp}");
    }

    #[test]
    fn shadows_are_below_every_window_and_the_glow_below_one() {
        let green = |sight: &Sight, area: Rectangle| {
            let at = area.position() + Vector::new(area.width / 2.0, area.height + 6.0);
            let picture = sight.draw(ROOM, &mut Drawing::default());
            let columns = at.x as u32..at.x as u32 + 8;
            let row = |x| u32::from(picture.get_pixel(x, at.y as u32).0[1]);
            columns.map(row).sum::<u32>()
        };
        let places = places(ROOM);
        let plain = sight();
        let shadow = Sight {
            shadow: Some(cast(30.0, Color::BLACK)),
            ..sight()
        };
        let glow = Sight {
            glow: Some(cast(30.0, Color::from_rgb8(0, 255, 0))),
            ..sight()
        };
        for area in [places.focused, places.other] {
            assert!(green(&shadow, area) < green(&plain, area) / 2);
        }
        assert!(green(&glow, places.focused) > green(&plain, places.focused) * 3 / 2);
        assert_eq!(green(&glow, places.other), green(&plain, places.other));
    }

    #[test]
    fn a_picture_is_drawn_for_every_size_and_limit() {
        for room in [
            Size::new(1.0, 1.0),
            Size::new(180.0, 250.0),
            Size::new(1068.0, 250.0),
        ] {
            let largest = Sight {
                rounding: 60.0,
                border: 50.0,
                shadow: Some(cast(100.0, Color::BLACK)),
                glow: Some(cast(100.0, Color::WHITE)),
                haze: Haze {
                    size: 20.0,
                    passes: 6,
                    vibrancy: 1.0,
                    noise: 0.2,
                },
                picture: None,
                ..sight()
            };
            let picture = largest.draw(room, &mut Drawing::default());
            assert_eq!(picture.width(), room.width as u32);
            assert_eq!(picture.height(), room.height as u32);
        }
    }
}
