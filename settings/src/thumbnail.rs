use iced::widget::image::Handle;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};
use zestshell_ui::Picture;
use zestwall_engine::Size;
use zestwall_engine::picture::{self, Background};

pub const ICON: u32 = 22;
const SIDE: u32 = 640;
const FACE: u32 = 112;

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

fn read(path: &Path, is_round: bool) -> Option<Handle> {
    let largest = Size::new(SIDE as f32, SIDE as f32);
    let (Background::Still(picture) | Background::Moving(_, picture)) =
        picture::open(path, largest).ok()?;
    let small = if is_round {
        circle(&picture)
    } else {
        picture.thumbnail(SIDE, SIDE).into_rgba8()
    };
    let (width, height) = small.dimensions();
    Some(Handle::from_rgba(width, height, small.into_raw()))
}

pub async fn load(path: PathBuf, is_round: bool) -> Option<Handle> {
    tokio::task::spawn_blocking(move || read(&path, is_round))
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
        let Some(Handle::Rgba { width, height, .. }) = read(&file, false) else {
            panic!("no picture");
        };
        assert_eq!((width, height), (640, 320));
        let Some(Handle::Rgba { width, pixels, .. }) = read(&file, true) else {
            panic!("no picture");
        };
        assert_eq!(width, FACE);
        assert_eq!(
            (pixels[3], pixels[(FACE * FACE * 2 + FACE * 2 + 3) as usize]),
            (0, 255)
        );
        std::fs::write(&file, "text").unwrap();
        assert!(read(&file, false).is_none());
        assert!(read(folder.path(), false).is_none());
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
