use crate::{Canvas, Colour, Fill, Picture, Rect};
use image::{ImageFormat, RgbaImage, imageops};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

const BLUR: f32 = 14.0;
const MOST_PICTURES: usize = 48;

#[derive(Default)]
pub struct Wallpaper {
    known: Option<(PathBuf, u32, Option<Picture>)>,
}

impl Wallpaper {
    fn read(&mut self, path: Option<&Path>, side: u32) -> Option<Picture> {
        let path = path?;
        let known = self.known.as_ref();
        let is_known = known.is_some_and(|(own, large, _)| own == path && *large >= side);
        if !is_known {
            let picture = Picture::load(path, side);
            self.known = Some((path.to_owned(), side, picture));
        }
        self.known.as_ref()?.2.clone()
    }

    pub fn behind(
        &mut self,
        path: Option<&Path>,
        [from, to]: [Colour; 2],
        (wide, high): (u32, u32),
    ) -> Option<RgbaImage> {
        let mut pixels = vec![0; wide as usize * high as usize * 4];
        let picture = self.read(path, wide.max(high));
        let mut canvas = Canvas::new(&mut pixels, wide, high, 1.0)?;
        let whole = Rect::new(0.0, 0.0, wide as f32, high as f32);
        let opaque = |colour: Colour| Colour {
            alpha: 255,
            ..colour
        };
        canvas.fill(whole, 0.0, Fill::Across(opaque(from), opaque(to)));
        if let Some(picture) = picture {
            canvas.picture(whole, 0.0, &picture, true);
        }
        RgbaImage::from_raw(wide, high, pixels)
    }
}

pub fn blurred(picture: &RgbaImage, scale: f32) -> RgbaImage {
    let (wide, high) = picture.dimensions();
    let by = (BLUR * scale).round().max(1.0) as u32;
    let filter = imageops::FilterType::Triangle;
    let small = imageops::resize(picture, (wide / by).max(2), (high / by).max(2), filter);
    imageops::resize(&small, wide, high, filter)
}

pub fn kept(folder: &Path, picture: &RgbaImage) -> Result<PathBuf, String> {
    let words = |error: std::io::Error| error.to_string();
    std::fs::create_dir_all(folder).map_err(words)?;
    let mut mark = DefaultHasher::new();
    (picture.dimensions(), picture.as_raw()).hash(&mut mark);
    let file = folder.join(format!("{:016x}.png", mark.finish()));
    let draft = file.with_extension(format!("{:?}", std::thread::current().id()));
    picture
        .save_with_format(&draft, ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    std::fs::rename(&draft, &file).map_err(words)?;
    forget_old(folder);
    Ok(file)
}

fn forget_old(folder: &Path) {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = all
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .collect();
    all.sort_unstable();
    let old = all.len().saturating_sub(MOST_PICTURES);
    for (_, file) in &all[..old] {
        let _ = std::fs::remove_file(file);
    }
}
