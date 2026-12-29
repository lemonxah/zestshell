use super::select::Area;
use smithay_client_toolkit::reexports::client::protocol::wl_output::Transform;
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use zestshell_ui::{Board, Canvas, Colour, Fonts, Size};

pub const DEPTH: usize = 4;
const DARK: u32 = 115;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

type Read = fn(&[u8]) -> [u8; DEPTH];

fn read(format: Format) -> Option<(usize, Read)> {
    Some(match format {
        Format::Xrgb8888 | Format::Argb8888 => (4, |part| [part[2], part[1], part[0], 255]),
        Format::Xbgr8888 | Format::Abgr8888 => (4, |part| [part[0], part[1], part[2], 255]),
        Format::Xrgb2101010 | Format::Argb2101010 => (4, |part| {
            let [low, middle, high] = tens(part);
            [high, middle, low, 255]
        }),
        Format::Xbgr2101010 | Format::Abgr2101010 => (4, |part| {
            let [low, middle, high] = tens(part);
            [low, middle, high, 255]
        }),
        Format::Rgb888 => (3, |part| [part[2], part[1], part[0], 255]),
        Format::Bgr888 => (3, |part| [part[0], part[1], part[2], 255]),
        _ => return None,
    })
}

fn tens(part: &[u8]) -> [u8; 3] {
    let value = u32::from_le_bytes([part[0], part[1], part[2], part[3]]);
    [2, 12, 22].map(|shift| (value >> shift) as u8)
}

impl Shape {
    pub fn packed(format: Format, width: u32, height: u32) -> Option<Self> {
        let (depth, _) = read(format)?;
        let shape = Self {
            format,
            width,
            height,
            stride: width
                .checked_mul(depth as u32)?
                .checked_next_multiple_of(4)?,
        };
        shape.is_known().then_some(shape)
    }

    pub fn is_known(&self) -> bool {
        read(self.format).is_some_and(|(depth, _)| {
            self.width > 0 && self.height > 0 && self.stride as usize >= self.width as usize * depth
        })
    }

    pub fn depth(&self) -> usize {
        read(self.format).map_or(DEPTH, |(depth, _)| depth)
    }

    pub fn bytes(&self) -> usize {
        self.stride as usize * self.height as usize
    }

    pub fn upright(&self, turn: Transform) -> (u32, u32) {
        if is_sideways(turn) {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}

pub fn is_sideways(turn: Transform) -> bool {
    matches!(
        turn,
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
    )
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Still {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Still({}x{})", self.width, self.height)
    }
}

impl Still {
    pub fn read(bytes: &[u8], shape: &Shape, turn: Transform, is_flipped: bool) -> Option<Self> {
        let (depth, read) = read(shape.format)?;
        if !shape.is_known() || bytes.len() < shape.bytes() {
            return None;
        }
        let (width, height) = shape.upright(turn);
        let (last_x, last_y) = (width as isize - 1, height as isize - 1);
        let (across, stride) = (depth as isize, shape.stride as isize);
        let bottom = shape.height as isize - 1;
        let up = |line: isize| stride * if is_flipped { bottom - line } else { line };
        let place = |x: isize, y: isize| match turn {
            Transform::_90 => y * across + up(last_x - x),
            Transform::_180 => (last_x - x) * across + up(last_y - y),
            Transform::_270 => (last_y - y) * across + up(x),
            Transform::Flipped => (last_x - x) * across + up(y),
            Transform::Flipped90 => y * across + up(x),
            Transform::Flipped180 => x * across + up(last_y - y),
            Transform::Flipped270 => (last_y - y) * across + up(last_x - x),
            _ => x * across + up(y),
        };
        let start = place(0, 0);
        let (right, down) = (place(1, 0) - start, place(0, 1) - start);
        let mut pixels = vec![0; width as usize * height as usize * DEPTH];
        for (y, line) in pixels.chunks_exact_mut(width as usize * DEPTH).enumerate() {
            let mut at = start + y as isize * down;
            for pixel in line.as_chunks_mut::<DEPTH>().0 {
                *pixel = read(&bytes[at as usize..at as usize + depth]);
                at += right;
            }
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn room(&self) -> (i32, i32) {
        (self.width as i32, self.height as i32)
    }

    pub fn dark(&self) -> Vec<u8> {
        let mut dark = self.pixels.clone();
        for pixel in dark.as_chunks_mut::<DEPTH>().0 {
            for part in &mut pixel[..3] {
                *part = ((u32::from(*part) * DARK) >> 8) as u8;
            }
        }
        dark
    }

    pub fn cut(&self, area: Area) -> Option<Self> {
        let area = area.inside(self.room())?;
        let line = self.width as usize * DEPTH;
        let (from, length) = (area.x as usize * DEPTH, area.width as usize * DEPTH);
        let mut pixels = Vec::with_capacity(length * area.height as usize);
        for y in area.y..area.bottom() {
            let start = y as usize * line + from;
            pixels.extend_from_slice(&self.pixels[start..start + length]);
        }
        Some(Self {
            width: area.width as u32,
            height: area.height as u32,
            pixels,
        })
    }

    pub fn sheet(&mut self) -> Sheet<'_> {
        Sheet {
            size: self.room(),
            pixels: &mut self.pixels,
        }
    }
}

pub struct Sheet<'a> {
    pub size: (i32, i32),
    pub pixels: &'a mut [u8],
}

impl Sheet<'_> {
    pub fn canvas(&mut self, scale: f32) -> Option<Canvas<'_>> {
        Canvas::new(self.pixels, self.size.0 as u32, self.size.1 as u32, scale)
    }

    pub fn copy(&mut self, from: &[u8], area: Area) {
        let Some(area) = area.inside(self.size) else {
            return;
        };
        let line = self.size.0 as usize * DEPTH;
        let (left, length) = (area.x as usize * DEPTH, area.width as usize * DEPTH);
        if length == line {
            let part = area.y as usize * line..area.bottom() as usize * line;
            self.pixels[part.clone()].copy_from_slice(&from[part]);
            return;
        }
        for y in area.y..area.bottom() {
            let start = y as usize * line + left;
            self.pixels[start..start + length].copy_from_slice(&from[start..start + length]);
        }
    }

    pub fn lay(&mut self, stamp: &Stamp, at: (i32, i32)) {
        let place = Area::new(at.0, at.1, stamp.size.0, stamp.size.1);
        let Some(seen) = place.inside(self.size) else {
            return;
        };
        for y in seen.y..seen.bottom() {
            let to = (y * self.size.0 + seen.x) as usize * DEPTH;
            let from = ((y - at.1) * stamp.size.0 + seen.x - at.0) as usize * DEPTH;
            let length = seen.width as usize * DEPTH;
            let source = stamp.pixels[from..from + length].as_chunks::<DEPTH>().0;
            let target = self.pixels[to..to + length].as_chunks_mut::<DEPTH>().0;
            for (under, over) in target.iter_mut().zip(source) {
                let rest = 255 - u32::from(over[3]);
                for (part, new) in under.iter_mut().zip(over) {
                    *part =
                        (u32::from(*new) + (u32::from(*part) * rest + 127) / 255).min(255) as u8;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stamp {
    pub size: (i32, i32),
    pub pixels: Vec<u8>,
}

impl Stamp {
    pub fn of<M: Clone + PartialEq>(
        board: &mut Board<M>,
        room: Size,
        scale: f32,
        fonts: &mut Fonts,
    ) -> Self {
        let size = board.size(room, fonts, scale);
        let pixels = |side: f32| (side * scale).round().max(1.0) as u32;
        let (width, height) = (pixels(size.width), pixels(size.height));
        let mut data = vec![0; width as usize * height as usize * DEPTH];
        if let Some(mut canvas) = Canvas::new(&mut data, width, height, scale) {
            board.draw(&mut canvas, size, fonts, Colour::NONE);
        }
        Self {
            size: (width as i32, height as i32),
            pixels: data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNS: [Transform; 8] = [
        Transform::Normal,
        Transform::_90,
        Transform::_180,
        Transform::_270,
        Transform::Flipped,
        Transform::Flipped90,
        Transform::Flipped180,
        Transform::Flipped270,
    ];

    fn raw() -> (Shape, Vec<u8>) {
        let shape = Shape {
            format: Format::Xrgb8888,
            width: 3,
            height: 2,
            stride: 16,
        };
        let mut bytes = Vec::new();
        for line in [[1, 2, 3], [4, 5, 6]] {
            bytes.extend(line.into_iter().flat_map(|value| [value, 0, 100, 0]));
            bytes.extend([9; 4]);
        }
        (shape, bytes)
    }

    fn numbers(still: &Still) -> Vec<u8> {
        let pixels = still.pixels.as_chunks::<4>().0;
        pixels.iter().map(|pixel| pixel[2]).collect()
    }

    #[test]
    fn a_turned_monitor_gives_an_upright_picture() {
        let (shape, bytes) = raw();
        let wanted: [&[u8]; 8] = [
            &[1, 2, 3, 4, 5, 6],
            &[4, 1, 5, 2, 6, 3],
            &[6, 5, 4, 3, 2, 1],
            &[3, 6, 2, 5, 1, 4],
            &[3, 2, 1, 6, 5, 4],
            &[1, 4, 2, 5, 3, 6],
            &[4, 5, 6, 1, 2, 3],
            &[6, 3, 5, 2, 4, 1],
        ];
        for (turn, wanted) in TURNS.into_iter().zip(wanted) {
            let still = Still::read(&bytes, &shape, turn, false).unwrap();
            let size = if is_sideways(turn) { (2, 3) } else { (3, 2) };
            assert_eq!(still.room(), size, "{turn:?}");
            assert_eq!(numbers(&still), wanted, "{turn:?}");
            assert_eq!(still.pixels[..4], [100, 0, wanted[0], 255]);
        }
        let flipped = Still::read(&bytes, &shape, Transform::Normal, true).unwrap();
        assert_eq!(numbers(&flipped), [4, 5, 6, 1, 2, 3]);
        let flipped = Still::read(&bytes, &shape, Transform::_90, true).unwrap();
        assert_eq!(numbers(&flipped), [1, 4, 2, 5, 3, 6]);
    }

    #[test]
    fn the_usual_formats_give_the_same_colour() {
        let ten = |high: u32, low: u32| (high << 22 | 100 << 12 | low << 2).to_le_bytes();
        let pixels: [(Format, &[u8]); 6] = [
            (Format::Argb8888, &[50, 100, 200, 0]),
            (Format::Xbgr8888, &[200, 100, 50, 0]),
            (Format::Rgb888, &[50, 100, 200]),
            (Format::Bgr888, &[200, 100, 50]),
            (Format::Xrgb2101010, &ten(200, 50)),
            (Format::Xbgr2101010, &ten(50, 200)),
        ];
        for (format, bytes) in pixels {
            let shape = Shape {
                format,
                width: 1,
                height: 1,
                stride: bytes.len() as u32,
            };
            let still = Still::read(bytes, &shape, Transform::Normal, false).unwrap();
            assert_eq!(still.pixels, [200, 100, 50, 255], "{format:?}");
        }
    }

    #[test]
    fn frames_that_do_not_fit_are_refused() {
        let (shape, bytes) = raw();
        let refused = |shape: Shape, bytes: &[u8]| {
            Still::read(bytes, &shape, Transform::Normal, false).is_none()
        };
        assert!(refused(shape, &bytes[1..]));
        assert!(refused(Shape { stride: 8, ..shape }, &bytes));
        assert!(refused(Shape { width: 0, ..shape }, &bytes));
        let format = Format::C8;
        assert!(refused(Shape { format, ..shape }, &bytes));
    }

    #[test]
    fn a_part_is_cut_out() {
        let (shape, bytes) = raw();
        let still = Still::read(&bytes, &shape, Transform::Normal, false).unwrap();
        let part = still.cut(Area::new(1, 0, 9, 9)).unwrap();
        assert_eq!((part.room(), numbers(&part)), ((2, 2), vec![2, 3, 5, 6]));
        assert!(still.cut(Area::new(3, 0, 2, 2)).is_none());
    }

    #[test]
    fn a_stamp_is_laid_over_the_edge() {
        let mut still = Still {
            width: 2,
            height: 1,
            pixels: vec![100, 100, 100, 255, 100, 100, 100, 255],
        };
        let stamp = Stamp {
            size: (2, 1),
            pixels: vec![128, 0, 0, 128, 9, 9, 9, 255],
        };
        still.sheet().lay(&stamp, (1, 0));
        assert_eq!(still.pixels, [100, 100, 100, 255, 178, 50, 50, 255]);
        still.sheet().lay(&stamp, (-1, 0));
        assert_eq!(still.pixels[..4], [9, 9, 9, 255]);
    }
}
