use iced::widget::image::Handle;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};
use zestshell_ui::Picture;
use zestwall_engine::Size;
use zestwall_engine::picture::{self, Background};

pub const ICON: u32 = 22;
const SIDE: u32 = 640;
const BROAD: u32 = 1600;
const FACE: u32 = 112;
const SLOT: [u32; 2] = [374, 220];
const WIDE: [u32; 2] = [704, 396];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Small,
    Slot,
    Wide,
    Round,
    Broad,
}

fn circle(picture: &DynamicImage) -> RgbaImage {
    let side = picture.width().min(picture.height()).max(1);
    let left = (picture.width() - side.min(picture.width())) / 2;
    let top = (picture.height() - side.min(picture.height())) / 2;
    let square = picture.crop_imm(left, top, side, side);
    let square = square.resize_exact(FACE, FACE, FilterType::Triangle);
    let mut face = square.into_rgba8();
    let middle = FACE as f32 / 2.0;
    for (column, row, pixel) in face.enumerate_pixels_mut() {
        let away = |at: u32| at as f32 + 0.5 - middle;
        let cover = (middle - away(column).hypot(away(row)) + 0.5).clamp(0.0, 1.0);
        pixel.0[3] = (f32::from(pixel.0[3]) * cover) as u8;
    }
    face
}

fn read(path: &Path, shape: Shape) -> Option<Handle> {
    let side = if shape == Shape::Broad { BROAD } else { SIDE };
    let largest = Size::new(side as f32, side as f32);
    let (Background::Still(picture) | Background::Moving(_, picture)) =
        picture::open(path, largest).ok()?;
    let small = match shape {
        Shape::Round => circle(&picture),
        Shape::Slot | Shape::Wide => {
            let [width, height] = if shape == Shape::Slot { SLOT } else { WIDE };
            let slot = picture.resize_to_fill(width, height, FilterType::Triangle);
            slot.into_rgba8()
        }
        Shape::Small | Shape::Broad => picture.thumbnail(side, side).into_rgba8(),
    };
    let (width, height) = small.dimensions();
    Some(Handle::from_rgba(width, height, small.into_raw()))
}

pub async fn load(path: PathBuf, shape: Shape) -> Option<Handle> {
    tokio::task::spawn_blocking(move || read(&path, shape))
        .await
        .ok()
        .flatten()
}

fn icon(path: PathBuf) -> (PathBuf, Option<Handle>) {
    let picture = Picture::load(&path, ICON * 2);
    let handle = picture.map(|one| Handle::from_rgba(one.width(), one.height(), one.rgba()));
    (path, handle)
}

pub async fn icons(paths: Vec<PathBuf>) -> Vec<(PathBuf, Option<Handle>)> {
    let read = tokio::task::spawn_blocking(|| paths.into_iter().map(icon).collect());
    read.await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_made_small() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.png");
        image::RgbImage::new(1000, 500).save(&file).unwrap();
        let Some(Handle::Rgba { width, height, .. }) = read(&file, Shape::Small) else {
            panic!("no picture");
        };
        assert_eq!((width, height), (640, 320));
        let Some(Handle::Rgba { width, pixels, .. }) = read(&file, Shape::Round) else {
            panic!("no picture");
        };
        assert_eq!(width, FACE);
        let Some(Handle::Rgba { width, height, .. }) = read(&file, Shape::Slot) else {
            panic!("no picture");
        };
        assert_eq!([width, height], SLOT);
        assert_eq!(
            (pixels[3], pixels[(FACE * FACE * 2 + FACE * 2 + 3) as usize]),
            (0, 255)
        );
        std::fs::write(&file, "text").unwrap();
        assert!(read(&file, Shape::Small).is_none());
        assert!(read(folder.path(), Shape::Small).is_none());
    }

    #[test]
    fn an_icon_is_drawn() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.svg");
        let drawing = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#ff0000" opacity="0.5"/></svg>"##;
        std::fs::write(&file, drawing).unwrap();
        let (_, handle) = icon(file);
        let Some(Handle::Rgba { width, pixels, .. }) = handle else {
            panic!("no icon");
        };
        assert_eq!(width, 44);
        assert_eq!(pixels[..3], [255, 0, 0]);
        assert!((126..=129).contains(&pixels[3]));
        assert!(icon(folder.path().join("b.svg")).1.is_none());
    }
}
