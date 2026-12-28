use image::ImageReader;
use resvg::usvg::{Options, Resolvers, Tree};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use tiny_skia::{Pixmap, PixmapRef, Transform};

const LARGEST_FILE: u64 = 32 << 20;
const LARGEST_SIDE: u32 = 8192;

#[derive(Clone)]
pub struct Picture(Arc<Pixmap>);

impl std::fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Picture({}x{})", self.width(), self.height())
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Picture {
    pub fn width(&self) -> u32 {
        self.0.width()
    }

    pub fn height(&self) -> u32 {
        self.0.height()
    }

    pub(crate) fn pixels(&self) -> PixmapRef<'_> {
        self.0.as_ref().as_ref()
    }

    pub fn from_rgba(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<Self> {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            if alpha < 255 {
                for part in &mut pixel[..3] {
                    *part = ((u16::from(*part) * alpha + 127) / 255) as u8;
                }
            }
        }
        let size = tiny_skia::IntSize::from_wh(width, height)?;
        Pixmap::from_vec(pixels, size).map(|pixmap| Self(Arc::new(pixmap)))
    }

    pub fn rgba(&self) -> Vec<u8> {
        let pixels = self.0.pixels().iter().map(|pixel| pixel.demultiply());
        pixels
            .flat_map(|pixel| [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()])
            .collect()
    }

    pub fn load(path: &Path, side: u32) -> Option<Self> {
        if path.metadata().ok()?.len() > LARGEST_FILE {
            return None;
        }
        let data = std::fs::read(path).ok()?;
        Self::read(&data, side)
    }

    pub fn read(data: &[u8], side: u32) -> Option<Self> {
        let side = side.clamp(1, LARGEST_SIDE);
        let start = data.get(..data.len().min(512))?;
        let is_drawing = start.starts_with(&[0x1f, 0x8b])
            || start.windows(4).any(|part| part == b"<svg")
            || start.starts_with(b"<?xml");
        if is_drawing {
            return Self::draw(data, side);
        }
        let mut reader = ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(LARGEST_SIDE);
        limits.max_image_height = Some(LARGEST_SIDE);
        reader.limits(limits);
        let picture = reader.decode().ok()?;
        let picture = if picture.width().max(picture.height()) > side {
            picture.thumbnail(side, side)
        } else {
            picture
        };
        let picture = picture.into_rgba8();
        Self::from_rgba(picture.width(), picture.height(), picture.into_raw())
    }

    fn draw(data: &[u8], side: u32) -> Option<Self> {
        let tree = Tree::from_data(data, &Options::default(), &Resolvers::default()).ok()?;
        let size = tree.size();
        let scale = side as f32 / size.width().max(size.height());
        let width = ((size.width() * scale).round() as u32).max(1);
        let height = ((size.height() * scale).round() as u32).max(1);
        let mut pixmap = Pixmap::new(width, height)?;
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        Some(Self(Arc::new(pixmap)))
    }

    pub fn tinted(&self, colour: crate::Colour) -> Self {
        let mut pixmap = (*self.0).clone();
        for pixel in pixmap.data_mut().as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]) * u16::from(colour.alpha) / 255;
            let part = |value: u8| (u16::from(value) * alpha / 255) as u8;
            pixel.copy_from_slice(&[
                part(colour.red),
                part(colour.green),
                part(colour.blue),
                alpha as u8,
            ]);
        }
        Self(Arc::new(pixmap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_and_pixels_are_read() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"><rect width="10" height="20" fill="red"/></svg>"#;
        let picture = Picture::read(svg, 40).unwrap();
        assert_eq!((picture.width(), picture.height()), (20, 40));
        let dot = Picture::from_rgba(1, 1, vec![200, 100, 0, 128]).unwrap();
        assert_eq!(dot.pixels().data(), [100, 50, 0, 128]);
        assert!(Picture::from_rgba(2, 1, vec![0; 4]).is_none());
        assert!(Picture::read(b"nothing", 10).is_none());
    }
}
