use super::select::Area;
use super::still::Shape;
use super::{What, focused_window, reel};
use crate::desktop::{self, Monitor};
use crate::remote;
use rustix::event::{PollFd, PollFlags, Timespec};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use serde::{Deserialize, Serialize};
use smithay_client_toolkit::reexports::client::protocol::wl_output::Transform;
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zestshell_common::{files, process};

const PROGRAM: &str = "ffmpeg";
const RUN: [&str; 2] = ["record", "run"];
const LONGEST_END: Timespec = Timespec {
    tv_sec: 30,
    tv_nsec: 0,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Running {
    pub pid: i32,
    pub since: Option<i64>,
    pub file: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Job {
    pub monitor: String,
    pub area: Option<Area>,
    pub window: Option<String>,
    pub sound: bool,
}

pub fn place() -> PathBuf {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let name = format!("zestshell-{}.recording", display.replace('/', "_"));
    files::runtime().join(name)
}

fn is_recorder(pid: i32) -> bool {
    let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let words: Vec<&[u8]> = line.split(|byte| *byte == 0).skip(1).take(2).collect();
    words == RUN.map(str::as_bytes)
}

pub fn written() -> Option<Running> {
    serde_json::from_slice(&std::fs::read(place()).ok()?).ok()
}

pub fn running() -> Option<Running> {
    written().filter(|running| is_recorder(running.pid))
}

impl Running {
    pub fn watched(&self) -> Option<OwnedFd> {
        pidfd_open(Pid::from_raw(self.pid)?, PidfdFlags::empty()).ok()
    }

    pub fn write(&self) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|error| error.to_string())?;
        files::replace_private(&place(), &text)
            .map_err(|error| format!("{}: {error}", place().display()))
    }
}

pub fn forget(pid: i32) -> bool {
    written().is_some_and(|known| known.pid == pid) && std::fs::remove_file(place()).is_ok()
}

fn asked(words: &[&str]) -> Result<(What, bool), String> {
    let (mut what, mut sound) = (None, false);
    for word in words {
        match (*word, What::named(word)) {
            ("--sound", _) => sound = true,
            (_, Some(named)) if what.is_none() => what = Some(named),
            _ => return Err(format!("{word} is not known. See zestshell --help")),
        }
    }
    Ok((what.unwrap_or_default(), sound))
}

impl Job {
    pub fn words(&self) -> Vec<String> {
        let mut words = vec!["--monitor".to_owned(), self.monitor.clone()];
        if let Some(area) = self.area {
            words.extend(["--area".to_owned(), area.to_string()]);
        }
        if let Some(window) = &self.window {
            words.extend(["--window".to_owned(), window.clone()]);
        }
        words.extend(self.sound.then(|| "--sound".to_owned()));
        words
    }

    fn read(words: &[&str]) -> Result<Self, String> {
        let mut job = Self::default();
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let mut value = || words.next().ok_or_else(|| format!("{word} needs a value"));
            match *word {
                "--monitor" => job.monitor = (*value()?).to_owned(),
                "--area" => {
                    let area = Area::read(value()?);
                    job.area = Some(area.ok_or("--area needs X,Y,WIDTH,HEIGHT")?);
                }
                "--window" => job.window = Some((*value()?).to_owned()),
                "--sound" => job.sound = true,
                _ => return Err(format!("{word} is not known")),
            }
        }
        if job.monitor.is_empty() {
            return Err("--monitor needs a name".into());
        }
        Ok(job)
    }

    fn of(what: What, sound: bool) -> Result<Self, String> {
        let monitors = desktop::monitors().map_err(|error| error.to_string())?;
        let monitor: &Monitor = monitors
            .iter()
            .find(|monitor| monitor.focused)
            .or(monitors.first())
            .ok_or("there is no monitor")?;
        let (area, window) = if what == What::Window {
            let ratio = monitor.scale.max(0.1);
            let window = focused_window(monitor, monitor.size(), ratio);
            let window = window.ok_or("no window has the focus")?;
            (Some(window.area), window.identifier)
        } else {
            (None, None)
        };
        Ok(Self {
            monitor: monitor.name.clone(),
            area,
            window,
            sound,
        })
    }
}

fn launch(job: &Job) -> Result<(), String> {
    let program = process::own_program().map_err(|error| error.to_string())?;
    let mut child = Command::new("setsid")
        .arg(program)
        .args(RUN)
        .args(job.words())
        .current_dir(files::home())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("setsid: {error}"))?;
    let mut line = String::new();
    if let Some(output) = child.stdout.take() {
        let _ = BufReader::new(output).read_line(&mut line);
    }
    match line.trim() {
        reel::STARTED => Ok(()),
        "" => Err("the recorder ended before it started to record".into()),
        problem => Err(problem.to_owned()),
    }
}

fn check() -> Result<(), String> {
    if running().is_some() {
        return Err("a recording is running. zestshell record stop ends it".into());
    }
    if !files::has_program(PROGRAM) {
        return Err("ffmpeg is not installed. Recordings need it".into());
    }
    Ok(())
}

fn start(words: &[&str]) -> Result<(), String> {
    check()?;
    if words.first().is_some_and(|word| *word == "--monitor") {
        return launch(&Job::read(words)?);
    }
    match asked(words)? {
        (What::Region, sound) => {
            let words = ["choose-recording", if sound { "sound" } else { "silent" }];
            remote::tell(&words).map(|_| ())
        }
        (what, sound) => launch(&Job::of(what, sound)?),
    }
}

fn stop() -> Result<(), String> {
    let running = running().ok_or("there is no recording")?;
    let gone = "the recorder has ended";
    let recorder = running.watched().ok_or(gone)?;
    pidfd_send_signal(&recorder, Signal::TERM).map_err(|_| gone)?;
    let mut wanted = [PollFd::new(&recorder, PollFlags::IN)];
    match rustix::event::poll(&mut wanted, Some(&LONGEST_END)) {
        Ok(0) => Err("ffmpeg does not end the file".into()),
        _ => Ok(()),
    }
}

pub fn run(words: &[&str]) -> Result<(), String> {
    let done = match words {
        ["start", rest @ ..] => start(rest),
        ["stop"] => stop(),
        ["toggle", ..] if running().is_some() => stop(),
        ["toggle", rest @ ..] => start(rest),
        ["run", rest @ ..] => {
            let done = Job::read(rest).and_then(|job| reel::run(&job));
            if let Err(error) = &done {
                let _ = writeln!(std::io::stdout(), "{error}");
            }
            return done;
        }
        _ => return Err("record needs start, stop or toggle. See zestshell --help".into()),
    };
    if let Err(error) = &done
        && !std::io::stderr().is_terminal()
    {
        let _ = remote::tell(&["problem", error]);
    }
    done
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Encoder {
    Nvenc,
    Vaapi(PathBuf),
    X264,
}

fn words<const COUNT: usize>(words: [&str; COUNT]) -> impl Iterator<Item = String> {
    words.map(str::to_owned).into_iter()
}

impl Encoder {
    pub fn all(cards: Vec<PathBuf>) -> Vec<Self> {
        let cards = cards.into_iter().map(Self::Vaapi);
        std::iter::once(Self::Nvenc)
            .chain(cards)
            .chain([Self::X264])
            .collect()
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Vaapi(_) => "h264_vaapi",
            Self::X264 => "libx264",
        }
    }

    fn device(&self) -> Vec<String> {
        match self {
            Self::Vaapi(card) => vec!["-vaapi_device".into(), card.to_string_lossy().into_owned()],
            _ => Vec::new(),
        }
    }

    fn pixels(&self) -> &'static str {
        match self {
            Self::Vaapi(_) => "format=nv12,hwupload",
            _ => "format=yuv420p",
        }
    }

    fn quality(&self) -> Vec<String> {
        let name = ["-c:v", self.name()];
        let more: &[&str] = match self {
            Self::Nvenc => &["-preset", "p4", "-rc", "vbr", "-cq", "24", "-b:v", "0"],
            Self::Vaapi(_) => &["-qp", "24"],
            Self::X264 => &["-preset", "veryfast", "-crf", "22"],
        };
        name.iter()
            .chain(more)
            .map(|word| (*word).to_owned())
            .collect()
    }

    pub fn trial(&self, size: (i32, i32), rate: u32) -> Vec<String> {
        let picture = format!("color=black:size={}x{}:rate={rate}", size.0, size.1);
        words(["-nostdin", "-v", "error"])
            .chain(self.device())
            .chain(words(["-f", "lavfi", "-i", &picture, "-frames:v", "2"]))
            .chain(words(["-vf", self.pixels()]))
            .chain(self.quality())
            .chain(words(["-f", "null", "-"]))
            .collect()
    }
}

pub fn cards() -> Vec<PathBuf> {
    let mut cards: Vec<PathBuf> = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
        .map(|entry| entry.path())
        .collect();
    cards.sort();
    cards
}

pub fn choose(
    encoders: Vec<Encoder>,
    mut works: impl FnMut(&Encoder) -> Result<(), String>,
) -> Result<Encoder, String> {
    let mut problems = Vec::new();
    for encoder in encoders {
        match works(&encoder) {
            Ok(()) => return Ok(encoder),
            Err(error) => problems.push(format!("{}: {error}", encoder.name())),
        }
    }
    Err(format!(
        "ffmpeg cannot encode H.264. {}",
        problems.last().map_or("", String::as_str)
    ))
}

pub fn works(encoder: &Encoder, size: (i32, i32), rate: u32) -> Result<(), String> {
    let output = Command::new(PROGRAM)
        .args(encoder.trial(size, rate))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{PROGRAM}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(last_line(&String::from_utf8_lossy(&output.stderr)))
    }
}

pub fn last_line(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).rev();
    let line = lines.find(|line| !line.is_empty());
    line.unwrap_or("the encoder ended by itself").to_owned()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Film<'a> {
    pub shape: Shape,
    pub turn: Transform,
    pub is_flipped: bool,
    pub crop: Area,
    pub rate: u32,
    pub sound: bool,
    pub encoder: &'a Encoder,
}

pub fn pixel_format(format: Format) -> Option<&'static str> {
    Some(match format {
        Format::Xrgb8888 | Format::Argb8888 => "bgr0",
        Format::Xbgr8888 | Format::Abgr8888 => "rgb0",
        Format::Xrgb2101010 | Format::Argb2101010 => "x2rgb10le",
        Format::Xbgr2101010 | Format::Abgr2101010 => "x2bgr10le",
        Format::Rgb888 => "bgr24",
        Format::Bgr888 => "rgb24",
        _ => return None,
    })
}

fn upright(turn: Transform) -> &'static [&'static str] {
    match turn {
        Transform::_90 => &["transpose=clock"],
        Transform::_180 => &["hflip", "vflip"],
        Transform::_270 => &["transpose=cclock"],
        Transform::Flipped => &["hflip"],
        Transform::Flipped90 => &["transpose=cclock_flip"],
        Transform::Flipped180 => &["vflip"],
        Transform::Flipped270 => &["transpose=clock_flip"],
        _ => &[],
    }
}

impl Film<'_> {
    fn filter(&self) -> String {
        let (width, height) = self.shape.upright(self.turn);
        let whole = Area::new(0, 0, width as i32, height as i32);
        let Area {
            x,
            y,
            width,
            height,
        } = self.crop;
        let mut steps: Vec<String> = Vec::new();
        steps.extend(self.is_flipped.then(|| "vflip".to_owned()));
        steps.extend(upright(self.turn).iter().map(|step| (*step).to_owned()));
        if self.crop != whole {
            steps.push(format!("crop={width}:{height}:{x}:{y}"));
        }
        steps.push("scale=out_color_matrix=bt709:out_range=tv".into());
        steps.push(self.encoder.pixels().to_owned());
        steps.join(",")
    }

    pub fn arguments(&self, file: &Path) -> Option<Vec<String>> {
        let size = format!("{}x{}", self.shape.width, self.shape.height);
        let rate = self.rate.to_string();
        let format = pixel_format(self.shape.format)?;
        let mut all: Vec<String> = words(["-nostdin", "-v", "error", "-y"])
            .chain(self.encoder.device())
            .collect();
        if self.sound {
            all.extend(words(["-f", "pulse", "-i", "@DEFAULT_MONITOR@"]));
        }
        all.extend(words(["-f", "rawvideo", "-pixel_format", format]));
        all.extend(words(["-video_size", &size, "-framerate", &rate]));
        all.extend(words(["-i", "pipe:0"]));
        if self.sound {
            all.extend(words(["-map", "1:v", "-map", "0:a", "-shortest"]));
            all.extend(words(["-c:a", "aac", "-b:a", "160k"]));
        }
        all.extend(words(["-vf", &self.filter()]));
        all.extend(self.encoder.quality());
        all.extend(words(["-g", &(self.rate * 2).to_string()]));
        all.extend(words(["-colorspace", "bt709", "-color_range", "tv"]));
        all.extend(words(["-f", "mp4", &file.to_string_lossy()]));
        Some(all)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub region: Option<Area>,
    pub crop: Area,
}

fn even(area: Area) -> Area {
    Area {
        width: (area.width & !1).max(2),
        height: (area.height & !1).max(2),
        ..area
    }
}

pub fn part_of_whole(area: Option<Area>, room: (i32, i32)) -> Part {
    let whole = Area::new(0, 0, room.0, room.1);
    let area = area.and_then(|area| area.inside(room));
    Part {
        region: None,
        crop: even(area.unwrap_or(whole)),
    }
}

pub fn part(area: Option<Area>, room: (i32, i32), logical: (i32, i32)) -> Part {
    let whole = Area::new(0, 0, room.0, room.1);
    let Some(area) = area
        .and_then(|area| area.inside(room))
        .filter(|area| *area != whole)
    else {
        return part_of_whole(None, room);
    };
    let ratio = |pixels: i32, points: i32| pixels as f32 / points.max(1) as f32;
    let (across, up) = (ratio(room.0, logical.0), ratio(room.1, logical.1));
    let before = |at: i32, ratio: f32| ((at as f32 / ratio) + 0.001).floor() as i32;
    let after = |at: i32, ratio: f32| ((at as f32 / ratio) - 0.001).ceil() as i32;
    let (left, top) = (before(area.x, across), before(area.y, up));
    let (right, bottom) = (after(area.right(), across), after(area.bottom(), up));
    let region = Area::new(left, top, right - left, bottom - top);
    let start = |at: i32, ratio: f32| (at as f32 * ratio).round() as i32;
    Part {
        region: Some(region),
        crop: even(Area {
            x: area.x - start(left, across),
            y: area.y - start(top, up),
            ..area
        }),
    }
}

pub fn fitted(crop: Area, size: (u32, u32)) -> Area {
    let (wide, high) = (size.0 as i32, size.1 as i32);
    let (width, height) = (crop.width.min(wide & !1), crop.height.min(high & !1));
    Area::new(
        crop.x.clamp(0, wide - width),
        crop.y.clamp(0, high - height),
        width,
        height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(encoder: &Encoder) -> Film<'_> {
        Film {
            shape: Shape {
                format: Format::Xrgb8888,
                width: 1920,
                height: 1080,
                stride: 7680,
            },
            turn: Transform::Normal,
            is_flipped: false,
            crop: Area::new(0, 0, 1920, 1080),
            rate: 60,
            sound: false,
            encoder,
        }
    }

    fn has(words: &[String], wanted: &[&str]) -> bool {
        words.windows(wanted.len()).any(|part| part == wanted)
    }

    #[test]
    fn the_first_encoder_that_works_is_used() {
        let all = || Encoder::all(vec!["/dev/dri/renderD128".into()]);
        let names: Vec<&str> = all().iter().map(Encoder::name).collect();
        assert_eq!(names, ["h264_nvenc", "h264_vaapi", "libx264"]);
        let only = |name: &'static str| {
            let mut tried = Vec::new();
            let found = choose(all(), |encoder| {
                tried.push(encoder.name());
                let is_it = encoder.name() == name;
                is_it.then_some(()).ok_or_else(|| "no".to_owned())
            });
            (found.map(|encoder| encoder.name()), tried.len())
        };
        assert_eq!(only("h264_nvenc"), (Ok("h264_nvenc"), 1));
        assert_eq!(only("h264_vaapi"), (Ok("h264_vaapi"), 2));
        assert_eq!(only("libx264"), (Ok("libx264"), 3));
        let (nothing, _) = only("");
        assert!(nothing.unwrap_err().ends_with("libx264: no"));
    }

    #[test]
    fn a_trial_has_the_size_of_the_recording() {
        let card = Encoder::Vaapi("/dev/dri/renderD129".into());
        let words = card.trial((800, 600), 30);
        assert!(has(&words, &["-vaapi_device", "/dev/dri/renderD129"]));
        assert!(words.contains(&"color=black:size=800x600:rate=30".to_owned()));
        assert!(has(&words, &["-c:v", "h264_vaapi"]));
        assert!(
            !Encoder::Nvenc
                .trial((8, 8), 1)
                .contains(&"-vaapi_device".to_owned())
        );
    }

    #[test]
    fn ffmpeg_gets_the_frames_as_the_compositor_gives_them() {
        let encoder = Encoder::X264;
        let words = film(&encoder).arguments(Path::new("/a b.mp4")).unwrap();
        assert!(has(&words, &["-pixel_format", "bgr0"]));
        assert!(has(
            &words,
            &["-video_size", "1920x1080", "-framerate", "60"]
        ));
        assert_eq!(words.last().unwrap(), "/a b.mp4");
        assert!(!has(&words, &["-f", "pulse"]) && !has(&words, &["-shortest"]));
        let loud = Film {
            sound: true,
            ..film(&encoder)
        };
        let words = loud.arguments(Path::new("/a.mp4")).unwrap();
        let at = |word: &str| words.iter().position(|known| known == word).unwrap();
        assert!(at("@DEFAULT_MONITOR@") < at("pipe:0"));
        assert!(has(&words, &["-map", "1:v", "-map", "0:a", "-shortest"]));
    }

    #[test]
    fn a_turned_monitor_is_turned_before_it_is_cut() {
        let encoder = Encoder::Nvenc;
        assert!(!film(&encoder).filter().contains("crop"));
        let turned = Film {
            turn: Transform::_90,
            crop: Area::new(10, 20, 300, 400),
            ..film(&encoder)
        };
        let filter = turned.filter();
        assert!(filter.starts_with("transpose=clock,crop=300:400:10:20,"));
        let upright = Film {
            crop: Area::new(0, 0, 1080, 1920),
            is_flipped: true,
            ..turned
        };
        let filter = upright.filter();
        assert!(
            filter.starts_with("vflip,transpose=clock,scale="),
            "{filter}"
        );
    }

    #[test]
    fn a_part_of_a_monitor_is_asked_for_in_its_own_units() {
        let area = |area| part(Some(area), (2560, 1440), (2048, 1152));
        assert_eq!(
            area(Area::new(100, 100, 501, 301)),
            Part {
                region: Some(Area::new(80, 80, 401, 241)),
                crop: Area::new(0, 0, 500, 300),
            }
        );
        let odd = area(Area::new(101, 103, 200, 200));
        assert_eq!(odd.region, Some(Area::new(80, 82, 161, 161)));
        assert_eq!(odd.crop, Area::new(1, 0, 200, 200));
        let whole = Part {
            region: None,
            crop: Area::new(0, 0, 2560, 1440),
        };
        assert_eq!(area(Area::new(0, 0, 9999, 9999)), whole);
        assert_eq!(part(None, (1367, 769), (1367, 769)).crop.width, 1366);
        let cut = part_of_whole(Some(Area::new(101, 103, 201, 200)), (2560, 1440));
        assert_eq!(cut.region, None);
        assert_eq!(cut.crop, Area::new(101, 103, 200, 200));
        let cut = fitted(Area::new(4, 0, 200, 200), (201, 150));
        assert_eq!(cut, Area::new(1, 0, 200, 150));
    }

    #[test]
    fn the_words_of_a_job_are_read_again() {
        for job in [
            Job {
                monitor: "DP-1".into(),
                ..Job::default()
            },
            Job {
                monitor: "HDMI-A-1".into(),
                area: Some(Area::new(1, 2, 30, 40)),
                window: Some("a1".into()),
                sound: true,
            },
        ] {
            let words = job.words();
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            assert_eq!(Job::read(&words), Ok(job));
        }
        for wrong in [&["--area", "1,2,3,4"][..], &["--monitor"], &["a"]] {
            assert!(Job::read(wrong).is_err(), "{wrong:?}");
        }
        assert_eq!(asked(&[]), Ok((What::Region, false)));
        assert_eq!(asked(&["--sound", "window"]), Ok((What::Window, true)));
        assert!(asked(&["window", "monitor"]).is_err());
    }

    #[test]
    fn only_a_recorder_is_stopped() {
        assert!(!is_recorder(std::process::id() as i32));
        let running = Running {
            pid: 7,
            since: Some(9),
            file: "/a.mp4".into(),
        };
        let text = serde_json::to_string(&running).unwrap();
        assert_eq!(serde_json::from_str::<Running>(&text).unwrap(), running);
    }

    #[test]
    fn the_last_line_tells_what_went_wrong() {
        assert_eq!(last_line("first\n  second \n\n"), "second");
        assert_eq!(last_line(""), "the encoder ended by itself");
    }
}
