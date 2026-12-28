use iced::widget::image::Handle;
use image::{ImageReader, Limits};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use zestshell_ui::Picture;

pub const ICON: u32 = 22;
const SIDE: u32 = 320;
const LARGEST_SIDE: u32 = 16384;
const LARGEST_PICTURE: u64 = 1 << 30;

fn read(path: &PathBuf) -> Option<Handle> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut reader = ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    limits.max_alloc = Some(LARGEST_PICTURE);
    reader.limits(limits);
    let small = reader.decode().ok()?.thumbnail(SIDE, SIDE).into_rgba8();
    let (width, height) = small.dimensions();
    Some(Handle::from_rgba(width, height, small.into_raw()))
}

pub async fn load(path: PathBuf) -> Option<Handle> {
    tokio::task::spawn_blocking(move || read(&path))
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
        let Some(Handle::Rgba { width, height, .. }) = read(&file) else {
            panic!("no picture");
        };
        assert_eq!((width, height), (320, 160));
        std::fs::write(&file, "text").unwrap();
        assert!(read(&file).is_none());
        assert!(read(&folder.path().to_owned()).is_none());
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
