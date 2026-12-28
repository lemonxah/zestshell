use crate::film::{self, Reel};
use crate::geometry::{Area, Size};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::{self, FilterType};
use image::{
    AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageFormat, ImageReader, Limits,
    RgbImage, RgbaImage,
};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const LARGEST_SIDE: u32 = 16384;
const LARGEST_PICTURE: u64 = 1 << 30;
const SHORTEST: Duration = Duration::from_millis(16);
const USUAL: Duration = Duration::from_millis(100);

pub enum Background {
    Still(DynamicImage),
    Moving(Reel, DynamicImage),
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    limits.max_alloc = Some(LARGEST_PICTURE);
    limits
}

fn wrong(error: image::ImageError) -> io::Error {
    match error {
        image::ImageError::IoError(error) => error,
        other => io::Error::new(io::ErrorKind::InvalidData, other.to_string()),
    }
}

struct Shared(Arc<File>, u64);

impl Read for Shared {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let count = std::os::unix::fs::FileExt::read_at(&*self.0, bytes, self.1)?;
        self.1 += count as u64;
        Ok(count)
    }
}

impl Seek for Shared {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        let place = match to {
            io::SeekFrom::Start(at) => Some(at),
            io::SeekFrom::Current(by) => self.1.checked_add_signed(by),
            io::SeekFrom::End(by) => self.0.metadata()?.len().checked_add_signed(by),
        };
        self.1 = place.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.1)
    }
}

fn frames(file: Arc<File>, format: ImageFormat) -> io::Result<Frames<'static>> {
    let from = BufReader::new(Shared(file, 0));
    Ok(match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(from).map_err(wrong)?;
            decoder.set_limits(limits()).map_err(wrong)?;
            decoder.into_frames()
        }
        ImageFormat::WebP => WebPDecoder::new(from).map_err(wrong)?.into_frames(),
        ImageFormat::Png => PngDecoder::with_limits(from, limits())
            .and_then(PngDecoder::apng)
            .map_err(wrong)?
            .into_frames(),
        _ => return Err(io::ErrorKind::Unsupported.into()),
    })
}

fn moves(file: &Arc<File>, format: ImageFormat) -> bool {
    let from = || BufReader::new(Shared(file.clone(), 0));
    match format {
        ImageFormat::Gif => {
            frames(file.clone(), format).is_ok_and(|mut frames| frames.nth(1).is_some())
        }
        ImageFormat::WebP => WebPDecoder::new(from()).is_ok_and(|decoder| decoder.has_animation()),
        ImageFormat::Png => PngDecoder::with_limits(from(), limits())
            .and_then(|decoder| decoder.is_apng())
            .unwrap_or(false),
        _ => false,
    }
}

pub struct Animation {
    file: Arc<File>,
    format: ImageFormat,
    frames: Option<Frames<'static>>,
}

impl Animation {
    pub fn new(file: Arc<File>, format: ImageFormat) -> Self {
        Self {
            file,
            format,
            frames: None,
        }
    }

    pub fn next(&mut self, cover: Size) -> io::Result<Option<(RgbaImage, Duration)>> {
        for _ in 0..2 {
            let frames = match &mut self.frames {
                Some(frames) => frames,
                none => none.insert(frames(self.file.clone(), self.format)?),
            };
            let Some(frame) = frames.next() else {
                self.frames = None;
                continue;
            };
            let frame = frame.map_err(wrong)?;
            let pause = Duration::from(frame.delay());
            let pause = if pause < SHORTEST { USUAL } else { pause };
            let picture = frame.into_buffer();
            return Ok(Some((shrink(picture, cover), pause)));
        }
        Ok(None)
    }
}

fn shrink(picture: RgbaImage, cover: Size) -> RgbaImage {
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let scale = (cover.width / width).max(cover.height / height);
    if scale > 0.75 {
        return picture;
    }
    let side = |side: f32| ((side * scale).round() as u32).max(2);
    imageops::thumbnail(&picture, side(width), side(height))
}

fn still(file: &Arc<File>, format: ImageFormat) -> io::Result<DynamicImage> {
    let mut reader = ImageReader::with_format(BufReader::new(Shared(file.clone(), 0)), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(wrong)?;
    let orientation = decoder.orientation().map_err(wrong)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(wrong)?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

pub fn open(path: &Path, largest: Size) -> Result<Background, String> {
    let text = |error: io::Error| error.to_string();
    let file = File::open(path).map_err(text)?;
    if !file.metadata().map_err(text)?.is_file() {
        return Err("it is not a file".into());
    }
    let mut start = Vec::new();
    (&file).take(32).read_to_end(&mut start).map_err(text)?;
    (&file).rewind().map_err(text)?;
    let file = Arc::new(file);
    if let Ok(format) = image::guess_format(&start)
        && format.reading_enabled()
    {
        if !moves(&file, format) {
            return still(&file, format).map(Background::Still).map_err(text);
        }
        let mut animation = Animation::new(file.clone(), format);
        let (first, _) = animation
            .next(largest)
            .map_err(text)?
            .ok_or("there is no picture")?;
        let file = file.try_clone().map_err(text)?;
        let reel = Reel::new(file).animated(format);
        return Ok(Background::Moving(reel, first.into()));
    }
    let (first, goes_on) = film::first(&file, largest)?;
    if goes_on {
        let file = file.try_clone().map_err(text)?;
        Ok(Background::Moving(Reel::new(file), first.into()))
    } else {
        Ok(Background::Still(first.into()))
    }
}

pub fn size(picture: &DynamicImage) -> Size {
    Size::new(picture.width() as f32, picture.height() as f32)
}

pub fn cut(picture: &DynamicImage, part: Area, width: u32, height: u32) -> RgbImage {
    let x = (part.x.max(0.0).round() as u32).min(picture.width().saturating_sub(1));
    let y = (part.y.max(0.0).round() as u32).min(picture.height().saturating_sub(1));
    let wide = (part.width.round() as u32).clamp(1, picture.width() - x);
    let high = (part.height.round() as u32).clamp(1, picture.height() - y);
    if (wide, high) == (width, height) {
        return picture.crop_imm(x, y, wide, high).into_rgb8();
    }
    let source = picture.crop_imm(x, y, wide, high).into_rgb8();
    if wide >= width * 2 && high >= height * 2 {
        return imageops::thumbnail(&source, width, height);
    }
    imageops::resize(&source, width, height, FilterType::CatmullRom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame, Rgb, Rgba};

    fn animate(path: &Path, colours: &[[u8; 4]]) {
        let mut encoder = GifEncoder::new(File::create(path).unwrap());
        for colour in colours {
            let picture = RgbaImage::from_pixel(40, 20, Rgba(*colour));
            let delay = Delay::from_numer_denom_ms(50, 1);
            encoder
                .encode_frame(Frame::from_parts(picture, 0, 0, delay))
                .unwrap();
        }
    }

    #[test]
    fn pictures_and_animations_are_told_apart() {
        let folder = tempfile::tempdir().unwrap();
        let place = |name: &str| folder.path().join(name);
        let cover = Size::new(1920.0, 1080.0);
        RgbImage::from_pixel(30, 10, Rgb([9, 8, 7]))
            .save(place("a.png"))
            .unwrap();
        std::fs::rename(place("a.png"), place("a.jpg")).unwrap();
        animate(&place("still.gif"), &[[255, 0, 0, 255]]);
        animate(&place("moving.gif"), &[[255, 0, 0, 255], [0, 0, 255, 255]]);
        for name in ["a.jpg", "still.gif"] {
            let found = open(&place(name), cover).unwrap();
            assert!(matches!(found, Background::Still(_)), "{name}");
        }
        let Background::Moving(reel, first) = open(&place("moving.gif"), cover).unwrap() else {
            panic!("it does not move");
        };
        assert_eq!(size(&first), Size::new(40.0, 20.0));
        let mut animation = Animation::new(reel.file.clone(), ImageFormat::Gif);
        let mut reds = Vec::new();
        for _ in 0..5 {
            let (picture, pause) = animation.next(cover).unwrap().unwrap();
            assert_eq!(pause, Duration::from_millis(50));
            reds.push(picture.get_pixel(5, 5).0[0]);
        }
        assert_eq!(reds, [255, 0, 255, 0, 255]);
    }

    #[test]
    fn wrong_files_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        assert!(open(folder.path(), Size::new(10.0, 10.0)).is_err());
        assert!(open(&folder.path().join("no.png"), Size::new(10.0, 10.0)).is_err());
        let broken = folder.path().join("a.gif");
        std::fs::write(&broken, "GIF89a").unwrap();
        assert!(open(&broken, Size::new(10.0, 10.0)).is_err());
    }

    #[test]
    fn a_part_is_cut_and_scaled() {
        let picture =
            RgbImage::from_fn(400, 200, |x, _| Rgb([if x < 200 { 200 } else { 10 }, 0, 0]));
        let picture = DynamicImage::from(picture);
        for (width, height) in [(200, 200), (50, 50), (300, 300)] {
            let right = cut(&picture, Area::new(200.0, 0.0, 200.0, 200.0), width, height);
            assert_eq!(right.dimensions(), (width, height));
            assert!(right.pixels().all(|pixel| pixel.0[0] < 60));
        }
    }
}
