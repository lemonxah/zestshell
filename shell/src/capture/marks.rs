use super::select::Area;
use super::still::{DEPTH, Sheet, Stamp};
use zestshell_ui::{Board, Colour, Fonts, Size, text};

const WIDTH: f32 = 4.0;
const HEAD: f32 = 18.0;
const LETTERS: f32 = 22.0;
const BLOCK: f32 = 20.0;
const SMALLEST: i32 = 16;
const STEPS: u32 = 15;
const ROOM: Size = Size::new(8000.0, 200.0);

pub const COLOURS: [Colour; 6] = [
    Colour::new(255, 77, 79, 255),
    Colour::new(255, 184, 32, 255),
    Colour::new(61, 214, 120, 255),
    Colour::new(61, 155, 255, 255),
    Colour::new(255, 255, 255, 255),
    Colour::new(16, 18, 22, 255),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Arrow,
    Frame,
    Text,
    Blur,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    tool: Tool,
    colour: Colour,
    points: Vec<(f32, f32)>,
    pub words: String,
}

impl Mark {
    pub fn new(tool: Tool, colour: Colour, at: (f32, f32)) -> Self {
        Self {
            tool,
            colour,
            points: vec![at],
            words: String::new(),
        }
    }

    pub fn is_text(&self) -> bool {
        self.tool == Tool::Text
    }

    pub fn follow(&mut self, to: (f32, f32)) {
        match self.tool {
            Tool::Pen => {
                if self.points.last() != Some(&to) {
                    self.points.push(to);
                }
            }
            Tool::Text => {}
            Tool::Arrow | Tool::Frame | Tool::Blur => {
                self.points.truncate(1);
                self.points.push(to);
            }
        }
    }

    pub fn is_something(&self) -> bool {
        let (start, end) = (self.points[0], self.points[self.points.len() - 1]);
        let (wide, high) = ((start.0 - end.0).abs(), (start.1 - end.1).abs());
        match self.tool {
            Tool::Pen => true,
            Tool::Text => !self.words.trim().is_empty(),
            Tool::Arrow => wide.max(high) >= 2.0,
            Tool::Frame | Tool::Blur => wide >= 2.0 && high >= 2.0,
        }
    }

    fn area(&self) -> Area {
        let whole = |(x, y): (f32, f32)| (x.round() as i32, y.round() as i32);
        Area::between(
            whole(self.points[0]),
            whole(self.points[self.points.len() - 1]),
        )
    }

    pub fn draw(&self, sheet: &mut Sheet<'_>, ratio: f32, is_typed: bool, fonts: &mut Fonts) {
        let width = WIDTH * ratio;
        let mut line = |points: &[(f32, f32)]| {
            if let Some(mut canvas) = sheet.canvas(1.0) {
                canvas.trail(points, self.colour, width);
            }
        };
        let (start, end) = (self.points[0], self.points[self.points.len() - 1]);
        match self.tool {
            Tool::Pen => line(&self.points),
            Tool::Arrow => {
                line(&[start, end]);
                let [one, other] = head(start, end, HEAD * ratio);
                line(&[one, end, other]);
            }
            Tool::Frame => line(&[start, (end.0, start.1), end, (start.0, end.1), start]),
            Tool::Blur => blur(sheet, self.area(), block(ratio)),
            Tool::Text => {
                let caret = if is_typed { "|" } else { "" };
                let words = format!("{}{caret}", self.words);
                if words.is_empty() {
                    return;
                }
                let mut board: Board<()> = Board::default();
                board.show(text(words, LETTERS, self.colour).weight(700));
                let stamp = Stamp::of(&mut board, ROOM, ratio, fonts);
                let top = start.1 - stamp.size.1 as f32 / 2.0;
                sheet.lay(&stamp, (start.0.round() as i32, top.round() as i32));
            }
        }
    }
}

fn head(start: (f32, f32), end: (f32, f32), length: f32) -> [(f32, f32); 2] {
    let (across, up) = (start.0 - end.0, start.1 - end.1);
    let whole = across.hypot(up).max(0.01);
    let length = length.min(whole * 0.6);
    let (across, up) = (across / whole * length, up / whole * length);
    [0.52_f32, -0.52].map(|angle| {
        let (sine, cosine) = angle.sin_cos();
        (
            end.0 + across * cosine - up * sine,
            end.1 + across * sine + up * cosine,
        )
    })
}

pub fn block(ratio: f32) -> i32 {
    ((BLOCK * ratio).round() as i32).max(SMALLEST)
}

pub fn blur(sheet: &mut Sheet<'_>, area: Area, block: i32) {
    let Some(area) = area.inside(sheet.size) else {
        return;
    };
    let across = (area.x / block..=(area.right() - 1) / block).map(|at| at * block);
    for x in across {
        for y in (area.y / block..=(area.bottom() - 1) / block).map(|at| at * block) {
            let (left, right) = (x.max(area.x), (x + block).min(area.right()));
            let (top, bottom) = (y.max(area.y), (y + block).min(area.bottom()));
            even(sheet, Area::new(left, top, right - left, bottom - top));
        }
    }
}

fn even(sheet: &mut Sheet<'_>, area: Area) {
    let line = sheet.size.0 as usize * DEPTH;
    let lines = |y: i32| {
        let start = y as usize * line + area.x as usize * DEPTH;
        start..start + area.width as usize * DEPTH
    };
    let mut sum = [0_u32; 3];
    for y in area.y..area.bottom() {
        for pixel in sheet.pixels[lines(y)].as_chunks::<DEPTH>().0 {
            for (total, part) in sum.iter_mut().zip(pixel) {
                *total += u32::from(*part);
            }
        }
    }
    let count = (area.width * area.height) as u32;
    let [red, green, blue] = sum.map(|total| {
        let step = 255 / STEPS;
        ((total / count + step / 2) / step * step) as u8
    });
    for y in area.y..area.bottom() {
        for pixel in sheet.pixels[lines(y)].as_chunks_mut::<DEPTH>().0 {
            *pixel = [red, green, blue, 255];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::still::Still;
    use super::*;

    const RED: Colour = COLOURS[0];

    fn paper(width: u32, height: u32) -> Still {
        let pixels = (0..width * height)
            .flat_map(|at| [(at * 37 % 251) as u8, (at * 91 % 241) as u8, 40, 255]);
        Still {
            width,
            height,
            pixels: pixels.collect(),
        }
    }

    fn pixel(still: &Still, x: i32, y: i32) -> [u8; 4] {
        let at = (y * still.width as i32 + x) as usize * 4;
        still.pixels[at..at + 4].try_into().unwrap()
    }

    fn drawn(tool: Tool, points: &[(f32, f32)]) -> Still {
        let mut still = paper(200, 200);
        let mut mark = Mark::new(tool, RED, points[0]);
        for point in &points[1..] {
            mark.follow(*point);
        }
        assert!(mark.is_something());
        let mut fonts = Fonts::new("sans-serif");
        mark.draw(&mut still.sheet(), 1.0, false, &mut fonts);
        still
    }

    const INK: [u8; 4] = [RED.red, RED.green, RED.blue, 255];

    #[test]
    fn lines_go_through_their_points() {
        let pen = drawn(Tool::Pen, &[(20.0, 20.0), (60.0, 20.0), (60.0, 90.0)]);
        for (x, y) in [(20, 20), (40, 20), (60, 50), (60, 90)] {
            assert_eq!(pixel(&pen, x, y), INK, "{x} {y}");
        }
        assert_eq!(pixel(&pen, 30, 60), pixel(&paper(200, 200), 30, 60));
        let dot = drawn(Tool::Pen, &[(20.0, 20.0)]);
        assert_eq!(pixel(&dot, 20, 20), INK);
        let frame = drawn(Tool::Frame, &[(150.0, 120.0), (90.0, 90.0), (30.0, 40.0)]);
        for (x, y) in [(150, 80), (30, 80), (90, 40), (90, 120)] {
            assert_eq!(pixel(&frame, x, y), INK, "{x} {y}");
        }
        assert_eq!(pixel(&frame, 90, 90), pixel(&paper(200, 200), 90, 90));
    }

    #[test]
    fn an_arrow_has_its_head_at_the_end() {
        let arrow = drawn(Tool::Arrow, &[(20.0, 100.0), (150.0, 100.0)]);
        assert_eq!(pixel(&arrow, 80, 100), INK);
        let [one, other] = head((20.0, 100.0), (150.0, 100.0), HEAD);
        assert!(one.0 < 140.0 && other.0 < 140.0 && (one.1 - 100.0) * (other.1 - 100.0) < 0.0);
        for (x, y) in [one, other] {
            assert_eq!(pixel(&arrow, x.round() as i32, y.round() as i32), INK);
        }
    }

    #[test]
    fn a_blurred_part_has_only_one_colour_for_each_block() {
        let before = paper(100, 80);
        let mut still = before.clone();
        blur(&mut still.sheet(), Area::new(15, 12, 50, 40), 10);
        for (x, y) in [(20, 20), (30, 20), (50, 40)] {
            let first = pixel(&still, x, y);
            assert!(first[..3].iter().all(|part| part % 17 == 0));
            for step in 0..100 {
                assert_eq!(pixel(&still, x + step % 10, y + step / 10), first);
            }
        }
        for (x, y) in [(14, 30), (65, 30), (30, 11), (30, 52), (99, 79)] {
            assert_eq!(pixel(&still, x, y), pixel(&before, x, y), "{x} {y}");
        }
        let mut other = before.clone();
        let sheet = other.sheet();
        for x in 20..30 {
            for y in 20..30 {
                let at = ((y * 100 + x) * 4) as usize;
                let from = (((49 - y) * 100 + 49 - x) * 4) as usize;
                sheet.pixels[at..at + 4].copy_from_slice(&before.pixels[from..from + 4]);
            }
        }
        assert_ne!(other, before);
        blur(&mut other.sheet(), Area::new(15, 12, 50, 40), 10);
        assert_eq!(other, still);
        assert_eq!([0.5, 1.0, 2.0].map(block), [16, 20, 40]);
    }

    #[test]
    fn a_blur_outside_the_picture_is_cut() {
        let mut still = paper(20, 20);
        blur(&mut still.sheet(), Area::new(-30, -30, 100, 100), 14);
        assert_eq!(pixel(&still, 0, 0), pixel(&still, 13, 13));
        blur(&mut still.sheet(), Area::new(40, 0, 10, 10), 14);
    }

    #[test]
    fn a_click_is_a_dot_and_not_an_arrow() {
        let new = |tool| Mark::new(tool, RED, (5.0, 5.0));
        assert!(new(Tool::Pen).is_something());
        for tool in [Tool::Arrow, Tool::Frame, Tool::Blur, Tool::Text] {
            assert!(!new(tool).is_something(), "{tool:?}");
        }
        let mut words = new(Tool::Text);
        words.words = "a".into();
        assert!(words.is_something());
        let mut still = paper(100, 40);
        words.draw(
            &mut still.sheet(),
            1.0,
            false,
            &mut Fonts::new("sans-serif"),
        );
        assert_ne!(still, paper(100, 40));
    }
}
