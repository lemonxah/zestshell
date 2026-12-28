use crate::geometry::Size;
use crate::picture::Animation;
use image::{ImageBuffer, ImageFormat, Luma, Rgb, RgbImage, RgbaImage, imageops};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const BOX: &str = "/usr/bin/bwrap";
const DECODER: &str = "/usr/bin/ffmpeg";
const FORMATS: &str = "mov,matroska,gif,avi,mpegts,ogg";
const LARGEST_SIDE: u32 = 8192;
const LARGEST_PICTURE: &str = "67108864";
const LONGEST_LINE: u64 = 1024;
const LONGEST_ERROR: u64 = 2048;
pub const FASTEST: u32 = 240;
const USUAL_RATE: u32 = 60;
const SLOWEST: f64 = 0.1;
const LATE: Duration = Duration::from_millis(250);
const PATIENCE: Duration = Duration::from_secs(10);
const SOFT_HEIGHT: u32 = 90;
const MOST_SPARE: usize = 2;

#[derive(Debug, Clone)]
pub struct Reel {
    pub id: u64,
    pub file: Arc<File>,
    pub animation: Option<ImageFormat>,
}

impl Reel {
    pub fn new(file: File) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            file: Arc::new(file),
            animation: None,
        }
    }

    #[must_use]
    pub fn animated(self, format: ImageFormat) -> Self {
        Self {
            animation: Some(format),
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Playing {
    pub fastest: u32,
    pub threads: u8,
    pub soft: bool,
    pub needs_box: bool,
}

impl Default for Playing {
    fn default() -> Self {
        Self {
            fastest: USUAL_RATE,
            threads: 8,
            soft: true,
            needs_box: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planes {
    pub width: u32,
    pub height: u32,
    data: Vec<u8>,
}

pub struct Plane<'a> {
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

impl Planes {
    fn length(width: u32, height: u32) -> usize {
        let light = width as usize * height as usize;
        light + light / 2
    }

    pub fn parts(&self) -> [Plane<'_>; 3] {
        let light = self.width as usize * self.height as usize;
        let (luma, colour) = self.data.split_at(light);
        let (blue, red) = colour.split_at(light / 4);
        let half = |data| Plane {
            width: self.width / 2,
            height: self.height / 2,
            data,
        };
        [
            Plane {
                width: self.width,
                height: self.height,
                data: luma,
            },
            half(blue),
            half(red),
        ]
    }

    fn soft(&self) -> Self {
        let factor = self.height.div_ceil(SOFT_HEIGHT).max(1);
        let even = |side: u32| (side / factor / 2 * 2).max(2);
        let (width, height) = (even(self.width), even(self.height));
        let mut data = Vec::with_capacity(Self::length(width, height));
        for (at, plane) in self.parts().iter().enumerate() {
            let (width, height, blur) = if at == 0 {
                (width, height, height as f32 / 40.0)
            } else {
                (width / 2, height / 2, height as f32 / 80.0)
            };
            let small = plane.shrink(width, height);
            data.extend_from_slice(&imageops::fast_blur(&small, blur.max(0.5)));
        }
        Self {
            width,
            height,
            data,
        }
    }

    pub fn from_picture(picture: &RgbaImage, mut data: Vec<u8>) -> Self {
        let (width, height) = (picture.width() / 2 * 2, picture.height() / 2 * 2);
        data.clear();
        data.reserve(Self::length(width, height));
        let row = picture.width() as usize * 4;
        let pixels = picture.as_raw();
        let at = |x: u32, y: u32| {
            let start = y as usize * row + x as usize * 4;
            let part = |offset: usize| f32::from(pixels[start + offset]) / 255.0;
            [part(0), part(1), part(2)]
        };
        let luma = |[red, green, blue]: [f32; 3]| 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        for y in 0..height {
            data.extend((0..width).map(|x| (16.5 + 219.0 * luma(at(x, y))) as u8));
        }
        for (part, scale) in [(2, 1.8556), (0, 1.5748)] {
            for y in (0..height).step_by(2) {
                data.extend((0..width).step_by(2).map(|x| {
                    let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                    let sum: f32 = four.iter().map(|one| one[part] - luma(*one)).sum();
                    (128.5 + 224.0 * sum / 4.0 / scale) as u8
                }));
            }
        }
        Self {
            width,
            height,
            data,
        }
    }

    pub fn picture(&self) -> RgbImage {
        let [luma, blue, red] = self.parts();
        RgbImage::from_fn(self.width, self.height, |x, y| {
            let at = (y * luma.width + x) as usize;
            let half = (y / 2 * blue.width + x / 2) as usize;
            colour(luma.data[at], blue.data[half], red.data[half])
        })
    }
}

impl Plane<'_> {
    fn shrink(&self, width: u32, height: u32) -> ImageBuffer<Luma<u8>, Vec<u8>> {
        const STEPS: u32 = 4;
        let along = |at: u32, step: u32, small: u32, large: u32| {
            (((at * STEPS + step) * 2 + 1) * large / (small * STEPS * 2)).min(large - 1)
        };
        ImageBuffer::from_fn(width, height, |x, y| {
            let mut sum = 0;
            for down in 0..STEPS {
                let row = along(y, down, height, self.height) * self.width;
                for across in 0..STEPS {
                    let column = along(x, across, width, self.width);
                    sum += u32::from(self.data[(row + column) as usize]);
                }
            }
            Luma([(sum / (STEPS * STEPS)) as u8])
        })
    }
}

fn colour(luma: u8, blue: u8, red: u8) -> Rgb<u8> {
    let luma = (f32::from(luma) - 16.0) / 219.0;
    let blue = (f32::from(blue) - 128.0) / 224.0;
    let red = (f32::from(red) - 128.0) / 224.0;
    let whole = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb([
        whole(luma + 1.5748 * red),
        whole(luma - 0.187_324 * blue - 0.468_124 * red),
        whole(luma + 1.8556 * blue),
    ])
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Header {
    width: u32,
    height: u32,
    rate: f64,
}

fn broken(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

fn line(from: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    from.take(LONGEST_LINE).read_line(&mut line)?;
    Ok(line)
}

impl Header {
    fn read(from: &mut impl BufRead) -> io::Result<Self> {
        let line = line(from)?;
        let mut words = line.split_whitespace();
        if words.next() != Some("YUV4MPEG2") {
            return Err(broken("there is no picture"));
        }
        let (mut width, mut height, mut rate) = (0, 0, 25.0);
        for word in words {
            if let Some(number) = word.strip_prefix('W') {
                width = number.parse().unwrap_or(0);
            } else if let Some(number) = word.strip_prefix('H') {
                height = number.parse().unwrap_or(0);
            } else if let Some(part) = word.strip_prefix('F') {
                let numbers = part.split_once(':');
                let read = |text: &str| text.parse::<f64>().ok();
                rate = numbers
                    .and_then(|(top, bottom)| Some(read(top)? / read(bottom)?))
                    .filter(|rate| rate.is_finite())
                    .unwrap_or(25.0);
            }
        }
        let fits = |side: u32| (2..=LARGEST_SIDE).contains(&side) && side.is_multiple_of(2);
        if !fits(width) || !fits(height) {
            return Err(broken("the size of the pictures is wrong"));
        }
        Ok(Self {
            width,
            height,
            rate: rate.clamp(SLOWEST, f64::from(FASTEST)),
        })
    }

    fn next(self, from: &mut impl BufRead, mut data: Vec<u8>) -> io::Result<Option<Planes>> {
        let line = line(from)?;
        if line.is_empty() {
            return Ok(None);
        }
        if !line.starts_with("FRAME") {
            return Err(broken("a picture is damaged"));
        }
        data.resize(Planes::length(self.width, self.height), 0);
        from.read_exact(&mut data)?;
        Ok(Some(Planes {
            width: self.width,
            height: self.height,
            data,
        }))
    }
}

fn shrink(cover: Size) -> String {
    let (width, height) = (cover.width.max(2.0), cover.height.max(2.0));
    let scale = format!(
        "min(min(1,max({width:.0}/iw,{height:.0}/ih)),min({LARGEST_SIDE}/iw,{LARGEST_SIDE}/ih))"
    );
    format!(
        "scale=w='max(2,trunc(iw*{scale}/2)*2)':h='max(2,trunc(ih*{scale}/2)*2)':out_color_matrix=bt709:out_range=tv,format=yuv420p"
    )
}

fn boxed() -> Command {
    let mut command = Command::new(BOX);
    command
        .args(["--unshare-all", "--die-with-parent", "--new-session"])
        .args(["--ro-bind", "/usr", "/usr"])
        .args(["--ro-bind-try", "/lib", "/lib"])
        .args(["--ro-bind-try", "/lib64", "/lib64"])
        .args(["--ro-bind-try", "/etc/ld.so.cache", "/etc/ld.so.cache"])
        .args(["--ro-bind-try", "/etc/alternatives", "/etc/alternatives"])
        .args(["--proc", "/proc", "--dev", "/dev", DECODER]);
    command
}

fn decoder(file: &File, cover: Size, playing: Option<Playing>) -> Result<Command, String> {
    let has_box = Path::new(BOX).exists();
    if !has_box && playing.unwrap_or_default().needs_box {
        return Err(format!("videos need bubblewrap, and {BOX} is missing"));
    }
    if !Path::new(DECODER).exists() {
        return Err(format!("videos need ffmpeg, and {DECODER} is missing"));
    }
    let mut command = if has_box {
        boxed()
    } else {
        Command::new(DECODER)
    };
    let threads = playing.unwrap_or_default().threads.to_string();
    command
        .env_clear()
        .args(["-nostdin", "-hide_banner", "-loglevel", "error"])
        .args(["-protocol_whitelist", "file,pipe"])
        .args(["-format_whitelist", FORMATS])
        .args(["-filter_threads", "1"])
        .args(["-max_pixels", LARGEST_PICTURE, "-threads", &threads]);
    if playing.is_some() {
        command.args(["-stream_loop", "-1"]);
    }
    command
        .args(["-i", "/proc/self/fd/0"])
        .args(["-map", "0:v:0", "-an", "-sn", "-dn"])
        .args(["-vf", &shrink(cover)]);
    if let Some(playing) = playing {
        command.args(["-fpsmax", &playing.fastest.clamp(1, FASTEST).to_string()]);
    } else {
        command.args(["-frames:v", "2", "-fps_mode", "passthrough"]);
    }
    command
        .args(["-f", "yuv4mpegpipe", "-"])
        .stdin(file.try_clone().map_err(|error| error.to_string())?)
        .stdout(Stdio::piped());
    Ok(command)
}

pub fn first(file: &File, cover: Size) -> Result<(RgbImage, bool), String> {
    let mut child = decoder(file, cover, None)?
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let output = child.stdout.take().ok_or("the decoder has no output")?;
    let (tell, hear) = channel();
    thread::spawn(move || {
        let mut from = BufReader::new(output);
        let read = Header::read(&mut from).and_then(|header| {
            let first = header.next(&mut from, Vec::new())?;
            let first = first.ok_or_else(|| broken("there is no picture"))?;
            Ok((first, header.next(&mut from, Vec::new())?.is_some()))
        });
        let _ = tell.send(read);
    });
    let read = hear.recv_timeout(PATIENCE);
    let _ = child.kill();
    let mut problem = String::new();
    if let Some(errors) = child.stderr.take() {
        let _ = errors.take(LONGEST_ERROR).read_to_string(&mut problem);
    }
    let _ = child.wait();
    match read {
        Ok(Ok((planes, moves))) => Ok((planes.picture(), moves)),
        Ok(Err(error)) => Err(problem
            .lines()
            .next()
            .map_or_else(|| error.to_string(), str::to_owned)),
        Err(_) => Err("it takes too long to read".into()),
    }
}

type Spare = Arc<Mutex<Vec<Vec<u8>>>>;

fn lock<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
pub struct Frame {
    pub film: Arc<u64>,
    pub number: u64,
    pub sharp: Planes,
    pub soft: Option<Planes>,
    spare: Spare,
}

impl Drop for Frame {
    fn drop(&mut self) {
        let mut spare = lock(&self.spare);
        if spare.len() < MOST_SPARE {
            spare.push(std::mem::take(&mut self.sharp.data));
        }
    }
}

trait Strip {
    fn next(&mut self, data: Vec<u8>) -> io::Result<Option<(Planes, Duration)>>;
}

struct Pipe<R> {
    from: R,
    header: Option<Header>,
}

impl<R: BufRead> Strip for Pipe<R> {
    fn next(&mut self, data: Vec<u8>) -> io::Result<Option<(Planes, Duration)>> {
        let header = match self.header {
            Some(header) => header,
            None => *self.header.insert(Header::read(&mut self.from)?),
        };
        let pause = Duration::from_secs_f64(1.0 / header.rate);
        let next = header.next(&mut self.from, data)?;
        Ok(next.map(|planes| (planes, pause)))
    }
}

struct Turning {
    animation: Animation,
    cover: Size,
}

impl Strip for Turning {
    fn next(&mut self, data: Vec<u8>) -> io::Result<Option<(Planes, Duration)>> {
        let next = self.animation.next(self.cover)?;
        Ok(next.map(|(picture, pause)| (Planes::from_picture(&picture, data), pause)))
    }
}

#[derive(Default)]
struct Latest {
    frame: Mutex<Option<Arc<Frame>>>,
    waits: AtomicBool,
    paused: Mutex<bool>,
    goes_on: Condvar,
    problem: Mutex<Option<String>>,
}

pub struct Film {
    child: Option<Child>,
    latest: Arc<Latest>,
    pub shown: Option<Arc<Frame>>,
}

impl Film {
    pub fn play(
        reel: &Reel,
        cover: Size,
        playing: Playing,
        tell: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        if let Some(format) = reel.animation {
            let file = reel.file.clone();
            let strip = move || Turning {
                animation: Animation::new(file, format),
                cover,
            };
            return Self::spool(reel.id, strip, playing.soft, tell);
        }
        let mut child = decoder(&reel.file, cover, Some(playing))?
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        let output = child.stdout.take().ok_or("the decoder has no output")?;
        let from = BufReader::with_capacity(1 << 16, output);
        let mut film = Self::roll(reel.id, from, playing.soft, tell)?;
        film.child = Some(child);
        Ok(film)
    }

    pub fn roll(
        id: u64,
        from: impl BufRead + Send + 'static,
        soft: bool,
        tell: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        Self::spool(id, || Pipe { from, header: None }, soft, tell)
    }

    fn spool<S: Strip>(
        id: u64,
        strip: impl FnOnce() -> S + Send + 'static,
        soft: bool,
        tell: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let latest = Arc::new(Latest::default());
        let kept = Arc::downgrade(&latest);
        let spare = Spare::default();
        let run = move || {
            let mut strip = strip();
            let film = Arc::new(id);
            let mut number = 0;
            let mut due = Instant::now();
            let ended = loop {
                let data = lock(&spare).pop().unwrap_or_default();
                let (sharp, pause) = match strip.next(data) {
                    Ok(Some(next)) => next,
                    Ok(None) => break String::new(),
                    Err(error) => break format!(": {error}"),
                };
                number += 1;
                let frame = Arc::new(Frame {
                    film: film.clone(),
                    number,
                    soft: soft.then(|| sharp.soft()),
                    sharp,
                    spare: spare.clone(),
                });
                let now = Instant::now();
                if now.saturating_duration_since(due) > LATE {
                    due = now;
                }
                thread::sleep(due.saturating_duration_since(now));
                due += pause;
                let Some(latest) = kept.upgrade() else {
                    return;
                };
                *lock(&latest.frame) = Some(frame);
                if !latest.waits.swap(true, Ordering::AcqRel) {
                    tell();
                }
                let mut paused = lock(&latest.paused);
                while *paused && Arc::strong_count(&latest) > 1 {
                    paused = latest
                        .goes_on
                        .wait_timeout(paused, Duration::from_secs(5))
                        .map_or_else(|error| error.into_inner().0, |waited| waited.0);
                }
            };
            if let Some(latest) = kept.upgrade() {
                *lock(&latest.problem) =
                    Some(format!("a background stops after {number} pictures{ended}"));
                tell();
            }
        };
        thread::Builder::new()
            .name("film".into())
            .stack_size(256 << 10)
            .spawn(run)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            child: None,
            latest,
            shown: None,
        })
    }

    pub fn advance(&mut self) {
        self.latest.waits.store(false, Ordering::Release);
        self.shown = lock(&self.latest.frame).clone();
    }

    pub fn problem(&self) -> Option<String> {
        lock(&self.latest.problem).take()
    }

    pub fn pause(&self, paused: bool) {
        *lock(&self.latest.paused) = paused;
        self.latest.goes_on.notify_all();
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.pause(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn film(width: usize, height: usize, rate: &str, colours: &[[u8; 3]]) -> Vec<u8> {
        let mut bytes = format!("YUV4MPEG2 W{width} H{height} F{rate} Ip A1:1 C420jpeg\n");
        let mut all = std::mem::take(&mut bytes).into_bytes();
        for [luma, blue, red] in colours {
            all.extend_from_slice(b"FRAME\n");
            all.extend(vec![*luma; width * height]);
            all.extend(vec![*blue; width * height / 4]);
            all.extend(vec![*red; width * height / 4]);
        }
        all
    }

    #[test]
    fn pictures_are_read_with_their_colours() {
        let bytes = film(
            8,
            4,
            "30:1",
            &[[16, 128, 128], [235, 128, 128], [63, 102, 240]],
        );
        let mut from = Cursor::new(bytes);
        let header = Header::read(&mut from).unwrap();
        assert_eq!((header.width, header.height), (8, 4));
        assert_eq!(header.rate, 30.0);
        let mut next = || {
            let planes = header.next(&mut from, Vec::new()).unwrap()?;
            Some(planes.picture().get_pixel(7, 3).0)
        };
        assert_eq!(next(), Some([0, 0, 0]));
        assert_eq!(next(), Some([255, 255, 255]));
        let red = next().unwrap();
        assert!(red[0] > 250 && red[1] < 5 && red[2] < 5, "{red:?}");
        assert_eq!(next(), None);
    }

    #[test]
    fn wrong_films_are_refused() {
        for text in [
            "",
            "GIF89a",
            "YUV4MPEG2 W0 H4 F25:1\n",
            "YUV4MPEG2 W99999 H4 F25:1\n",
            "YUV4MPEG2 W5 H4 F25:1\n",
        ] {
            assert!(Header::read(&mut Cursor::new(text)).is_err(), "{text}");
        }
        let header = |rate: &str| {
            let text = format!("YUV4MPEG2 W4 H4 F{rate}\n");
            Header::read(&mut Cursor::new(text)).unwrap()
        };
        assert_eq!(header("1000:1").rate, f64::from(FASTEST));
        assert_eq!(header("0:1").rate, SLOWEST);
        assert_eq!(header("1:0").rate, 25.0);
        for rest in ["PICTURE\n", "FRAME\nabc"] {
            assert!(
                header("25:1")
                    .next(&mut Cursor::new(rest), Vec::new())
                    .is_err()
            );
        }
    }

    #[test]
    fn a_film_runs_at_its_rate_and_ends() {
        let colours: Vec<_> = (0..6).map(|step| [40 + step * 20, 128, 128]).collect();
        let bytes = film(16, 16, "50:1", &colours);
        let (tell, hear) = channel();
        let start = Instant::now();
        let mut film = Film::roll(7, Cursor::new(bytes), true, move || {
            let _ = tell.send(());
        })
        .unwrap();
        let mut seen = Vec::new();
        while hear.recv_timeout(Duration::from_secs(5)).is_ok() {
            film.advance();
            let frame = film.shown.as_ref().unwrap();
            assert_eq!(*frame.film, 7);
            seen.push(frame.number);
        }
        assert!(start.elapsed() >= Duration::from_millis(100));
        assert_eq!(seen.last(), Some(&6));
        assert!(seen.is_sorted());
        assert!(film.problem().unwrap().contains("after 6 pictures"));
    }

    #[test]
    fn a_paused_film_waits() {
        let bytes = film(16, 16, "50:1", &[[90, 128, 128]; 30]);
        let mut film = Film::roll(8, Cursor::new(bytes), false, || {}).unwrap();
        film.pause(true);
        thread::sleep(Duration::from_millis(120));
        film.advance();
        let before = film.shown.as_ref().unwrap().number;
        assert!(film.shown.as_ref().unwrap().soft.is_none());
        thread::sleep(Duration::from_millis(120));
        film.advance();
        assert_eq!(film.shown.as_ref().unwrap().number, before);
        film.pause(false);
        thread::sleep(Duration::from_millis(120));
        film.advance();
        assert!(film.shown.as_ref().unwrap().number > before);
    }

    #[test]
    fn pictures_keep_their_colours_as_planes() {
        for colour in [[200, 40, 90], [0, 0, 0], [255, 255, 255], [10, 180, 250]] {
            let [red, green, blue] = colour;
            let picture = RgbaImage::from_pixel(9, 5, image::Rgba([red, green, blue, 255]));
            let planes = Planes::from_picture(&picture, Vec::new());
            assert_eq!((planes.width, planes.height), (8, 4));
            let seen = planes.picture().get_pixel(3, 2).0;
            let close = (0..3).all(|part| seen[part].abs_diff(colour[part]) < 4);
            assert!(close, "{seen:?} {colour:?}");
        }
    }

    #[test]
    fn soft_pictures_are_small_and_keep_their_colours() {
        let bytes = film(1920, 400, "25:1", &[[90, 60, 200]]);
        let mut from = Cursor::new(bytes);
        let header = Header::read(&mut from).unwrap();
        let soft = header.next(&mut from, Vec::new()).unwrap().unwrap().soft();
        assert_eq!((soft.width, soft.height), (384, 80));
        assert_eq!(soft.data.len(), Planes::length(384, 80));
        for (plane, wanted) in soft.parts().iter().zip([90_u8, 60, 200]) {
            assert!(plane.data.iter().all(|value| value.abs_diff(wanted) <= 1));
        }
    }

    #[test]
    fn pictures_of_any_size_can_be_soft() {
        for (width, height) in [(2, 2), (2, 1000), (1000, 2), (90, 90), (182, 182)] {
            let bytes = film(width, height, "25:1", &[[1, 2, 3]]);
            let mut from = Cursor::new(bytes);
            let header = Header::read(&mut from).unwrap();
            header.next(&mut from, Vec::new()).unwrap().unwrap().soft();
        }
    }
}
