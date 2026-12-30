use crate::{files, zestwm};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(2);

fn folder() -> io::Result<PathBuf> {
    let name = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "Hyprland is not running"))?;
    Ok(files::runtime().join("hypr").join(name))
}

pub fn is_there() -> bool {
    zestwm::is_there() || folder().is_ok_and(|folder| folder.join(".socket.sock").exists())
}

pub fn events() -> io::Result<UnixStream> {
    if zestwm::is_there() {
        return zestwm::events();
    }
    let stream = UnixStream::connect(folder()?.join(".socket2.sock"))?;
    stream.set_nonblocking(true)?;
    Ok(stream)
}

pub fn ask(command: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(folder()?.join(".socket.sock"))?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.write_all(command.as_bytes())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer)?;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

pub fn read<T: DeserializeOwned>(what: &str) -> io::Result<T> {
    if zestwm::is_there() {
        return serde_json::from_value(zestwm::read(what)?).map_err(io::Error::from);
    }
    let answer = ask(&format!("j/{what}"))?;
    serde_json::from_str(&answer).map_err(io::Error::from)
}

fn done(answer: &str) -> io::Result<()> {
    let answer = answer.trim();
    if answer == "ok" || answer.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(answer.to_owned()))
    }
}

#[derive(Deserialize)]
struct Animation {
    name: String,
    overridden: bool,
    enabled: bool,
    speed: f32,
}

fn fade(animations: &[Animation]) -> Duration {
    let set = ["fadeLayersOut", "fadeLayers", "fade", "global"]
        .iter()
        .filter_map(|name| animations.iter().find(|one| one.name == *name))
        .find(|one| one.overridden);
    match set {
        Some(one) if one.enabled => {
            Duration::from_millis((one.speed * 100.0).clamp(0.0, 1000.0) as u64)
        }
        Some(_) => Duration::ZERO,
        None => Duration::from_millis(800),
    }
}

pub fn time_to_fade() -> Duration {
    if zestwm::is_there() {
        return zestwm::TIME_TO_FADE;
    }
    let Ok((animations, _)) = read::<(Vec<Animation>, serde_json::Value)>("animations") else {
        return Duration::ZERO;
    };
    fade(&animations)
}

pub fn dispatch(what: &str) -> io::Result<()> {
    if zestwm::is_there() {
        return zestwm::dispatch(what);
    }
    done(&ask(&format!("/dispatch {what}"))?)
}

pub fn eval(code: &str) -> io::Result<()> {
    done(&ask(&format!("/eval {code}"))?)
}

pub fn text(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for letter in value.chars() {
        match letter {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(letter);
            }
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\0' => {}
            _ => quoted.push(letter),
        }
    }
    quoted.push('"');
    quoted
}

#[derive(Default)]
pub struct Lines(Vec<u8>);

impl Lines {
    pub fn read(&mut self, from: &mut impl Read) -> io::Result<Vec<(String, String)>> {
        let mut part = [0; 4096];
        loop {
            match from.read(&mut part) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => self.0.extend_from_slice(&part[..count]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        let Some(end) = self.0.iter().rposition(|byte| *byte == b'\n') else {
            return Ok(Vec::new());
        };
        let rest = self.0.split_off(end + 1);
        let whole = std::mem::replace(&mut self.0, rest);
        Ok(String::from_utf8_lossy(&whole)
            .lines()
            .flat_map(|line| match line.split_once(">>") {
                Some((name, data)) if !line.starts_with('{') => {
                    vec![(name.to_owned(), data.to_owned())]
                }
                _ => zestwm::heard(line),
            })
            .collect())
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Screen {
    pub name: String,
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: i64,
}

impl Screen {
    pub fn size(&self) -> (f64, f64) {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        let side = |side: u32| (f64::from(side) / scale).round().max(1.0);
        let (width, height) = (side(self.width), side(self.height));
        if self.transform % 2 == 0 {
            (width, height)
        } else {
            (height, width)
        }
    }
}

pub struct Spot<'a> {
    pub name: &'a str,
    pub x: i32,
    pub y: i32,
    pub height: f64,
}

pub fn rows<'a>(spots: impl IntoIterator<Item = Spot<'a>>) -> Vec<Vec<String>> {
    let mut left: Vec<Spot<'_>> = spots.into_iter().collect();
    left.sort_by_key(|spot| (spot.y, spot.x));
    let mut rows = Vec::new();
    while let Some(first) = left.first() {
        let (name, from) = (first.name, f64::from(first.y));
        let to = from + first.height;
        let (mut row, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|spot| {
            let middle = f64::from(spot.y) + spot.height / 2.0;
            (from..to).contains(&middle) || spot.name == name
        });
        row.sort_by_key(|spot| spot.x);
        rows.push(row.iter().map(|spot| spot.name.to_owned()).collect());
        left = rest;
    }
    rows
}

pub fn screens() -> Vec<Screen> {
    read("monitors").unwrap_or_default()
}

pub fn largest(screens: &[Screen]) -> Option<&Screen> {
    screens.iter().max_by_key(|screen| {
        let area = u64::from(screen.width) * u64::from(screen.height);
        (area, std::cmp::Reverse(screen.x))
    })
}

pub fn monitor_labels() -> Vec<(String, String)> {
    screens()
        .into_iter()
        .map(|monitor| {
            let label = format!("{} {}", monitor.name, monitor.model);
            (monitor.name, label.trim().to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_to_fade_comes_from_the_nearest_setting() {
        let set = |name: &str, overridden, enabled, speed| Animation {
            name: name.into(),
            overridden,
            enabled,
            speed,
        };
        let mut animations = vec![
            set("global", true, true, 8.0),
            set("fade", true, true, 2.5),
            set("fadeLayers", false, true, 0.0),
            set("fadeLayersOut", false, true, 0.0),
        ];
        assert_eq!(fade(&animations), Duration::from_millis(250));
        animations[3] = set("fadeLayersOut", true, true, 1.0);
        assert_eq!(fade(&animations), Duration::from_millis(100));
        animations[3] = set("fadeLayersOut", true, false, 1.0);
        assert_eq!(fade(&animations), Duration::ZERO);
        animations.truncate(1);
        assert_eq!(fade(&animations), Duration::from_millis(800));
    }

    #[test]
    fn a_screen_has_its_size_on_the_desk() {
        let screen = |scale, transform| Screen {
            width: 2560,
            height: 1440,
            scale,
            transform,
            ..Screen::default()
        };
        assert_eq!(screen(0.0, 0).size(), (2560.0, 1440.0));
        assert_eq!(screen(1.25, 0).size(), (2048.0, 1152.0));
        assert_eq!(screen(1.0, 3).size(), (1440.0, 2560.0));
    }

    #[test]
    fn text_is_quoted_for_lua() {
        assert_eq!(text("a\"b\\c\nd\0"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn events_are_read_line_by_line() {
        let (mut from, mut to) = UnixStream::pair().unwrap();
        from.set_nonblocking(true).unwrap();
        let mut lines = Lines::default();
        to.write_all(b"workspace>>2\nactivewindow>>a,b>>c\nfocu")
            .unwrap();
        let seen = lines.read(&mut from).unwrap();
        assert_eq!(
            seen,
            [
                ("workspace".to_owned(), "2".to_owned()),
                ("activewindow".to_owned(), "a,b>>c".to_owned())
            ]
        );
        to.write_all(b"sedmon>>DP-1,1\n").unwrap();
        assert_eq!(lines.read(&mut from).unwrap()[0].0, "focusedmon");
        drop(to);
        assert!(lines.read(&mut from).is_err());
    }
}
