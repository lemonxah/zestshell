use std::ops::Range;

const SHEET: &[u8] = include_bytes!("drawings.webp");
pub const CELL: u32 = 128;
pub const COLUMNS: u32 = 6;
const LEVELS: usize = 5;
pub const FIRST: usize = 10;

pub const PETALS: Range<usize> = 0..4;
pub const ROSES: Range<usize> = 4..6;
pub const LEAVES: Range<usize> = 6..12;
pub const BAMBOO: Range<usize> = 12..14;
pub const BLOSSOMS: Range<usize> = 14..17;
pub const CRYSTALS: Range<usize> = 17..20;
pub const FEATHERS: Range<usize> = 20..23;
pub const SEEDS: Range<usize> = 23..25;
pub const BUBBLES: Range<usize> = 25..27;
pub const BUTTERFLIES: Range<usize> = 27..30;

pub struct Level {
    pub size: (u32, u32),
    pub pixels: Vec<u8>,
}

pub fn shape(drawing: usize) -> f32 {
    (FIRST + drawing) as f32
}

fn smaller(level: &Level) -> Level {
    let (width, height) = (level.size.0 / 2, level.size.1 / 2);
    let wide = level.size.0 as usize * 4;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height as usize {
        for column in 0..width as usize {
            let from = row * 2 * wide + column * 8;
            for part in from..from + 4 {
                let sum: u32 = [part, part + 4, part + wide, part + wide + 4]
                    .iter()
                    .map(|at| u32::from(level.pixels[*at]))
                    .sum();
                pixels.push(((sum + 2) / 4) as u8);
            }
        }
    }
    Level {
        size: (width, height),
        pixels,
    }
}

pub fn levels() -> Vec<Level> {
    let sheet = image::load_from_memory_with_format(SHEET, image::ImageFormat::WebP)
        .map(image::DynamicImage::into_rgba8)
        .unwrap_or_else(|_| image::RgbaImage::new(CELL, CELL));
    let size = sheet.dimensions();
    let mut pixels = sheet.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for part in &mut pixel[..3] {
            *part = ((u32::from(*part) * alpha + 127) / 255) as u8;
        }
    }
    let mut levels = vec![Level { size, pixels }];
    while levels.len() < LEVELS {
        levels.extend(levels.last().map(smaller));
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_is_in_its_cell_with_a_free_edge() {
        let levels = levels();
        assert_eq!(levels.len(), LEVELS);
        let sheet = &levels[0];
        let columns = sheet.size.0 / CELL;
        assert_eq!((columns, sheet.size.1 / CELL), (6, 5));
        let alpha = |x: u32, y: u32| sheet.pixels[((y * sheet.size.0 + x) * 4 + 3) as usize];
        for drawing in 0..BUTTERFLIES.end as u32 {
            let (left, top) = (drawing % columns * CELL, drawing / columns * CELL);
            let mut seen = 0;
            for y in 0..CELL {
                for x in 0..CELL {
                    let is_edge = x.min(y) < 5 || x.max(y) >= CELL - 5;
                    let cover = alpha(left + x, top + y);
                    assert!(!is_edge || cover == 0, "{drawing} {x} {y}");
                    seen += u32::from(cover > 20);
                }
            }
            assert!(seen > 700, "{drawing} {seen}");
        }
        for level in &levels {
            assert_eq!(level.pixels.len() as u32, level.size.0 * level.size.1 * 4);
            let pixels = level.pixels.as_chunks::<4>().0;
            assert!(
                pixels
                    .iter()
                    .all(|pixel| pixel[..3].iter().all(|part| *part <= pixel[3]))
            );
        }
    }
}
