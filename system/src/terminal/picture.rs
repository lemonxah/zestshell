use super::colours::Colours;
use image::{RgbaImage, imageops};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zestshell_common::files;
use zestshell_ui::scene::{self, Wallpaper, blurred};
use zestshell_ui::{Canvas, Colour, Fill, Fonts, Icon, Picture, Rect};

const POINT: f32 = 96.0 / 72.0;
const PLAIN: u16 = 400;
const BOLD: u16 = 700;
const FIXED: &str = "monospace";
const TITLES: &str = "sans-serif";
const TITLE: &str = "zestterm";
const BAR: f32 = 30.0;
const TITLE_SIZE: f32 = 13.0;
const SIGN: f32 = 14.0;
const SIGNS: [Icon; 2] = [Icon::Square, Icon::X];
const EDGE: (f32, f32) = (28.0, 18.0);
const ROUND: f32 = 10.0;
const SHADE: f32 = 14.0;
const SHADES: u16 = 7;
const DIVIDER: f32 = 0.35;
const OUTLINE: f32 = 0.18;
const SHADOW: Colour = Colour::new(0, 0, 0, 16);
const SPLIT: f32 = 0.55;
const LEAST_COLUMNS: usize = 90;
const CARD_EDGE: (f32, f32) = (12.0, 10.0);
const CARD_ROUND: f32 = 6.0;
const CARD_PADDING: f32 = 6.0;
const CARD_TEXT: f32 = 9.0;
const MOST_FONTS: usize = 6;
const LARGEST_SIDE: f64 = 4096.0;
const FOLDER: &str = "zestshell-system/drawn";

type Part = (&'static str, &'static str);
type Row = &'static [Part];

const SHELL: [Row; 9] = [
    &[
        ("*color4", "~/git/zestterm"),
        ("color5", " main"),
        ("color3", " ~1"),
    ],
    &[("*color2", "❯ "), ("", "ls")],
    &[
        ("*color4", "crates  src  "),
        ("", "Cargo.toml  "),
        ("*color2", "justfile  "),
        ("color5", "zestterm.svg"),
    ],
    &[("*color2", "❯ "), ("", "cargo test")],
    &[("*color2", "   Compiling"), ("", " zestterm")],
    &[
        ("*color3", "warning"),
        ("", ": unused variable: "),
        ("color6", "`size`"),
    ],
    &[
        ("", "test result: "),
        ("color2", "ok"),
        ("", ". 214 passed; "),
        ("color1", "0 failed"),
    ],
    &[
        ("*color4", "~/git/zestterm"),
        ("color5", " main"),
        ("color3", " ~1"),
    ],
    &[
        ("*color2", "❯ "),
        ("", "git commit -m "),
        ("color3", "\"Add themes\" "),
    ],
];
const CODE: [Row; 9] = [
    &[
        ("color8", " 1 "),
        ("color5", "use "),
        ("", "crate::theme::"),
        ("color3", "Theme"),
        ("", ";"),
    ],
    &[("color8", " 2 ")],
    &[
        ("color8", " 3 "),
        ("color5", "fn "),
        ("color4", "main"),
        ("", "() {"),
    ],
    &[
        ("color8", " 4 "),
        ("color5", "    let "),
        ("match", "theme"),
        ("", " = "),
        ("color3", "Theme"),
        ("", "::"),
        ("color4", "load"),
        ("", "("),
        ("color2", "\"ocean\""),
        ("", ");"),
    ],
    &[
        ("color8", " 5 "),
        ("", "    "),
        ("color4", "paint"),
        ("", "(&"),
        ("current_match", "theme"),
        ("", ", "),
        ("selection", "Side::Left"),
        ("", ");"),
    ],
    &[("color8", " 6 "), ("", "}")],
    &[],
    &[
        ("", " "),
        ("=color0", "    "),
        ("=color1", "    "),
        ("=color2", "    "),
        ("=color3", "    "),
        ("=color4", "    "),
        ("=color5", "    "),
        ("=color6", "    "),
        ("=color7", "    "),
    ],
    &[
        ("", " "),
        ("=color8", "    "),
        ("=color9", "    "),
        ("=color10", "    "),
        ("=color11", "    "),
        ("=color12", "    "),
        ("=color13", "    "),
        ("=color14", "    "),
        ("=color15", "    "),
    ],
];
const CARD: [Row; 6] = [
    &[
        ("*color4", "~/git/zestterm"),
        ("color5", " main"),
        ("color3", " ~1"),
    ],
    &[
        ("*color3", "warning"),
        ("", ": 1 "),
        ("*color1", "error"),
        ("", ": 0 "),
        ("color6", "`size`"),
    ],
    &[
        ("=color1", "    "),
        ("=color2", "    "),
        ("=color3", "    "),
        ("=color4", "    "),
        ("=color5", "    "),
        ("=color6", "    "),
    ],
    &[
        ("=color9", "    "),
        ("=color10", "    "),
        ("=color11", "    "),
        ("=color12", "    "),
        ("=color13", "    "),
        ("=color14", "    "),
    ],
    &[("selection", "selected"), ("", " "), ("match", "found")],
    &[("*color2", "❯ "), ("", "cargo test ")],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Line,
    Block,
    Underline,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub ink: &'static str,
    pub back: Option<&'static str>,
    pub is_bold: bool,
}

pub struct Status {
    pub is_at_top: bool,
    pub left: Vec<Span>,
    pub right: Vec<Span>,
}

pub struct Look {
    pub family: String,
    pub size: f32,
    pub line: f32,
    pub colours: Colours,
    pub opacity: f32,
    pub has_blur: bool,
    pub padding: f32,
    pub has_title: bool,
    pub shape: Shape,
    pub thickness: f32,
    pub status: Option<Status>,
    pub wallpaper: Option<PathBuf>,
    pub is_card: bool,
}

#[derive(Default)]
pub struct Studio {
    fonts: BTreeMap<String, Fonts>,
    wallpaper: Wallpaper,
}

struct Pen<'a, 'b> {
    canvas: &'a mut Canvas<'b>,
    fonts: &'a mut Fonts,
    colours: &'a Colours,
    size: f32,
    cell: (f32, f32),
}

fn wide(text: &str) -> usize {
    text.chars().count()
}

impl Pen<'_, '_> {
    fn write(&mut self, text: &str, (x, y): (f32, f32), high: f32, ink: Colour, is_bold: bool) {
        let style = (self.size, if is_bold { BOLD } else { PLAIN });
        let mut letters = [0; 4];
        for (at, letter) in text.chars().enumerate() {
            if letter != ' ' {
                let place = (x + at as f32 * self.cell.0, y);
                let letter = letter.encode_utf8(&mut letters);
                self.fonts
                    .write(self.canvas, letter, style, ink, place, high);
            }
        }
    }

    fn block(&mut self, (x, y): (f32, f32), size: (f32, f32), colour: Colour) {
        let area = Rect::new(x, y, size.0, size.1);
        self.canvas.fill(area, 0.0, Fill::Plain(colour));
    }

    fn row(&mut self, row: Row, (x, y): (f32, f32), columns: usize) -> usize {
        let mut column = 0;
        for (style, text) in row {
            let text: String = text.chars().take(columns - column).collect();
            let place = (x + column as f32 * self.cell.0, y);
            let size = (wide(&text) as f32 * self.cell.0, self.cell.1);
            let is_marked = matches!(*style, "match" | "current_match" | "selection");
            if let Some(name) = style.strip_prefix('=') {
                self.block(place, size, self.colours.of(name));
            } else if is_marked {
                self.block(place, size, self.colours.of(&format!("{style}_background")));
                let ink = self.colours.of(&format!("{style}_foreground"));
                self.write(&text, place, size.1, ink, false);
            } else {
                let name = style.trim_start_matches('*');
                let ink = self.colours.of(name);
                self.write(&text, place, size.1, ink, style.starts_with('*'));
            }
            column += wide(&text);
        }
        column
    }

    fn rows(&mut self, rows: &[Row], area: Rect) -> Option<(f32, f32)> {
        let columns = (area.width / self.cell.0) as usize;
        let count = ((area.height / self.cell.1) as usize).min(rows.len());
        let mut end = None;
        for (at, row) in rows[rows.len() - count..].iter().enumerate() {
            let y = area.y + at as f32 * self.cell.1;
            let used = self.row(row, (area.x, y), columns);
            end = (used < columns).then_some((area.x + used as f32 * self.cell.0, y));
        }
        end
    }

    fn cursor(&mut self, (x, y): (f32, f32), shape: Shape, thickness: f32) {
        let (wide, high) = self.cell;
        let thick = thickness.round().max(1.0);
        let (place, size) = match shape {
            Shape::Line => ((x, y), (thick, high)),
            Shape::Block => ((x, y), (wide, high)),
            Shape::Underline => ((x, y + high - thick), (wide, thick)),
        };
        self.block(place, size, self.colours.of("cursor"));
    }

    fn spans(&mut self, spans: &[Span], (mut x, y): (f32, f32), high: f32, end: f32) {
        for span in spans {
            let room = ((end - x) / self.cell.0).max(0.0) as usize;
            let text: String = span.text.chars().take(room).collect();
            let across = wide(&text) as f32 * self.cell.0;
            if let Some(back) = span.back {
                self.block((x, y), (across, high), self.colours.of(back));
            }
            let ink = self.colours.of(span.ink);
            self.write(&text, (x, y), high, ink, span.is_bold);
            x += across;
        }
    }

    fn status(&mut self, status: &Status, area: Rect) {
        self.block(
            (area.x, area.y),
            (area.width, area.height),
            self.colours.of("status_background"),
        );
        let columns = |spans: &[Span]| spans.iter().map(|span| wide(&span.text)).sum::<usize>();
        let most = (area.width / self.cell.0) as usize;
        let left = columns(&status.left);
        let mut right = status.right.as_slice();
        while !right.is_empty() && left + columns(right) > most {
            right = &right[1..];
        }
        let end = area.x + area.width;
        let start = end - columns(right) as f32 * self.cell.0;
        self.spans(&status.left, (area.x, area.y), area.height, start);
        self.spans(right, (start, area.y), area.height, end);
    }
}

impl Studio {
    fn fonts(&mut self, family: &str, usual: &str) -> &mut Fonts {
        let family = if family.is_empty() { usual } else { family };
        if self.fonts.len() >= MOST_FONTS && !self.fonts.contains_key(family) {
            self.fonts.clear();
        }
        self.fonts
            .entry(family.to_owned())
            .or_insert_with(|| Fonts::new(family))
    }

    fn ground(&mut self, look: &Look, size: (u32, u32)) -> Option<RgbaImage> {
        let colours = ["color4", "color5"].map(|name| look.colours.of(name));
        let path = look.wallpaper.as_deref();
        self.wallpaper.behind(path, colours, size)
    }

    fn title(&mut self, canvas: &mut Canvas<'_>, look: &Look, area: Rect, scale: f32) {
        let ink = look.colours.of("status_foreground");
        let back = look.colours.of("status_background");
        canvas.fill(area, 0.0, Fill::Plain(back));
        let fonts = self.fonts(TITLES, TITLES);
        let size = TITLE_SIZE * scale;
        let across = fonts.width(TITLE, (size, PLAIN));
        let place = (area.x + (area.width - across) / 2.0, area.y);
        fonts.write(canvas, TITLE, (size, PLAIN), ink, place, area.height);
        let side = SIGN * scale;
        let top = area.y + (area.height - side) / 2.0;
        for (at, sign) in SIGNS.iter().rev().enumerate() {
            let x = area.x + area.width - (at as f32 + 1.0) * (side + 10.0 * scale);
            canvas.icon(Rect::new(x, top, side, side), *sign, ink, 2.0);
        }
    }

    fn window(&mut self, look: &Look, ground: RgbaImage, scale: f32) -> Option<RgbaImage> {
        let (wide, high) = ground.dimensions();
        let mut pixels = ground.into_raw();
        let mut canvas = Canvas::new(&mut pixels, wide, high, 1.0)?;
        let mut inside = Rect::new(0.0, 0.0, wide as f32, high as f32);
        let back = look.colours.of("background").fade(look.opacity);
        canvas.fill(inside, 0.0, Fill::Plain(back));
        if look.has_title && !look.is_card {
            let bar = (BAR * scale).round();
            self.title(
                &mut canvas,
                look,
                Rect {
                    height: bar,
                    ..inside
                },
                scale,
            );
            inside.y += bar;
            inside.height -= bar;
        }
        let (padding, text) = if look.is_card {
            (CARD_PADDING, CARD_TEXT)
        } else {
            (look.padding, look.size * POINT)
        };
        let fonts = self.fonts(&look.family, FIXED);
        let text = text * scale;
        let cell = fonts.cell(text);
        let mut pen = Pen {
            canvas: &mut canvas,
            fonts,
            colours: &look.colours,
            size: text,
            cell: (cell.width, (cell.height * look.line).ceil().max(1.0)),
        };
        if let Some(status) = &look.status {
            let tall = pen.cell.1 + 2.0 * (2.0 * scale).round();
            let tall = tall.min(inside.height);
            let below = inside.height - tall;
            let y = inside.y + if status.is_at_top { 0.0 } else { below };
            let area = Rect {
                y,
                height: tall,
                ..inside
            };
            pen.status(status, area);
            inside.height = below;
            inside.y += if status.is_at_top { tall } else { 0.0 };
        }
        let padding = (padding * scale).round();
        let area = |x: f32, wide: f32| Rect {
            x: x + padding,
            y: inside.y + padding,
            width: (wide - 2.0 * padding).max(0.0),
            height: (inside.height - 2.0 * padding).max(0.0),
        };
        let columns = (inside.width / pen.cell.0) as usize;
        let is_split = !look.is_card && columns >= LEAST_COLUMNS;
        let first = if is_split { SPLIT } else { 1.0 };
        let first = (inside.width * first).round();
        let shown: &[Row] = if look.is_card { &CARD } else { &SHELL };
        if let Some(end) = pen.rows(shown, area(0.0, first)) {
            pen.cursor(end, look.shape, look.thickness * scale);
        }
        if is_split {
            let line = scale.round().max(1.0);
            let ink = look.colours.of("status_muted").fade(DIVIDER);
            pen.block((first, inside.y), (line, inside.height), ink);
            let start = first + line;
            pen.rows(&CODE, area(start, inside.width - start));
        }
        pen.fonts.sweep();
        RgbaImage::from_raw(wide, high, pixels)
    }

    pub fn draw(&mut self, look: &Look, size: (f64, f64), scale: f64) -> Option<RgbaImage> {
        let side = |side: f64| (side * scale).round().clamp(1.0, LARGEST_SIDE) as u32;
        let (wide, high) = (side(size.0), side(size.1));
        let scale = scale as f32;
        let ground = self.ground(look, (wide, high))?;
        let (edge, round) = if look.is_card {
            (CARD_EDGE, CARD_ROUND)
        } else {
            (EDGE, ROUND)
        };
        let [left, top] = [edge.0, edge.1].map(|side| (side * scale).round() as u32);
        let room = (wide.checked_sub(2 * left)?, high.checked_sub(2 * top)?);
        if room.0 == 0 || room.1 == 0 {
            return Some(ground);
        }
        let behind = if look.has_blur {
            blurred(&ground, scale)
        } else {
            ground.clone()
        };
        let behind = imageops::crop_imm(&behind, left, top, room.0, room.1).to_image();
        let window = self.window(look, behind, scale)?;
        let window = Picture::from_rgba(room.0, room.1, window.into_raw())?;
        let mut pixels = ground.into_raw();
        let mut canvas = Canvas::new(&mut pixels, wide, high, 1.0)?;
        let [x, y, width, height] = [left, top, room.0, room.1].map(|side| side as f32);
        let round = round * scale;
        for step in (1..=SHADES).rev() {
            let far = SHADE * scale * f32::from(step) / f32::from(SHADES);
            let area = Rect {
                x: x - far,
                y: y - far * 0.6,
                width: width + 2.0 * far,
                height: height + 1.6 * far,
            };
            canvas.fill(area, round + far, Fill::Plain(SHADOW));
        }
        let area = Rect {
            x,
            y,
            width,
            height,
        };
        canvas.picture(area, round, &window, true);
        let line = look.colours.of("foreground").fade(OUTLINE);
        canvas.border(area, round, line, scale.round().max(1.0));
        RgbaImage::from_raw(wide, high, pixels)
    }
}

pub fn kept(picture: &RgbaImage) -> Result<PathBuf, String> {
    scene::kept(&files::runtime().join(FOLDER), picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f64, f64) = (900.0, 250.0);

    fn look() -> Look {
        let mut colours = Colours::default();
        let own = "background = \"#000000\"\nstatus_background = \"#00ff00\"\ncursor = \"#ff0000\"";
        colours.apply(&own.parse().unwrap()).unwrap();
        Look {
            family: String::new(),
            size: 11.0,
            line: 1.0,
            colours,
            opacity: 1.0,
            has_blur: false,
            padding: 6.0,
            has_title: false,
            shape: Shape::Block,
            thickness: 2.0,
            status: Some(Status {
                is_at_top: false,
                left: Vec::new(),
                right: Vec::new(),
            }),
            wallpaper: None,
            is_card: false,
        }
    }

    fn drawn(look: &Look) -> RgbaImage {
        Studio::default().draw(look, SIZE, 1.0).unwrap()
    }

    fn count(picture: &RgbaImage, colour: [u8; 3]) -> usize {
        picture.pixels().filter(|dot| dot.0[..3] == colour).count()
    }

    #[test]
    fn the_status_line_is_at_its_place() {
        let mut look = look();
        let rows = |look: &Look| -> Vec<u32> {
            let picture = drawn(look);
            let is_there = |y: &u32| picture.get_pixel(450, *y).0[..3] == [0, 255, 0];
            (0..picture.height()).filter(is_there).collect()
        };
        let below = rows(&look);
        assert_eq!(below.last(), Some(&(250 - EDGE.1 as u32 - 2)));
        look.status.as_mut().unwrap().is_at_top = true;
        let above = rows(&look);
        assert_eq!((above.len(), above[0]), (below.len(), EDGE.1 as u32 + 1));
        look.status = None;
        assert_eq!(rows(&look), Vec::<u32>::new());
    }

    #[test]
    fn the_cursor_has_its_shape() {
        let mut look = look();
        let mut amount = |shape: Shape, thickness: f32| {
            (look.shape, look.thickness) = (shape, thickness);
            count(&drawn(&look), [255, 0, 0])
        };
        let block = amount(Shape::Block, 2.0);
        let thin = amount(Shape::Line, 1.0);
        assert!(thin >= 10 && block > 5 * thin, "{block} {thin}");
        assert_eq!(amount(Shape::Line, 3.0), 3 * thin);
        assert_eq!(block % amount(Shape::Underline, 1.0), 0);
    }

    #[test]
    fn the_wallpaper_is_seen_through_the_window() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("wall.png");
        let wall = RgbaImage::from_pixel(90, 25, image::Rgba([0, 0, 200, 255]));
        wall.save(&file).unwrap();
        let mut look = look();
        look.wallpaper = Some(file);
        let inside = |look: &Look| drawn(look).get_pixel(32, 22).0;
        assert_eq!(inside(&look), [0, 0, 0, 255]);
        look.opacity = 0.5;
        assert!((99..=101).contains(&inside(&look)[2]));
        look.has_blur = true;
        assert!((98..=102).contains(&inside(&look)[2]));
        assert_eq!(drawn(&look).get_pixel(0, 0).0, [0, 0, 200, 255]);
    }

    #[test]
    fn every_size_can_be_drawn() {
        let mut look = look();
        let mut studio = Studio::default();
        for (size, scale) in [
            ((1.0, 1.0), 1.0),
            ((60.0, 40.0), 1.5),
            ((3000.0, 250.0), 2.0),
        ] {
            for (is_card, text) in [(false, 6.0), (false, 32.0), (true, 11.0)] {
                (look.is_card, look.size, look.has_title) = (is_card, text, true);
                let picture = studio.draw(&look, size, scale);
                let side = |side: f64| (side * scale).round().min(LARGEST_SIDE) as u32;
                let wanted = (side(size.0), side(size.1));
                assert!(
                    picture.is_none_or(|own| own.dimensions() == wanted),
                    "{size:?}"
                );
            }
        }
    }
}
