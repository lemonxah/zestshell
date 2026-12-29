use super::{Event, Tell};
use rustix::fs::{Mode, OFlags};
use std::collections::BTreeMap;
use std::ffi::c_ulong;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;
use zestshell_common::process;
use zestshell_common::tr;

const SCREENS: &str = "/sys/class/drm";
const BUSES: &str = "/sys/class/i2c-dev";
const LAMPS: &str = "/sys/class/backlight";
const DISPLAY_CLASS: &str = "0x03";
const SET_ADDRESS: c_ulong = 0x0703;
const EDID: u16 = 0x50;
const CONTROL: u16 = 0x37;
const HOST: u8 = 0x51;
const OWN: u8 = 0x6e;
const READER: u8 = 0x50;
const ASK: u8 = 0x01;
const ANSWER: u8 = 0x02;
const SET: u8 = 0x03;
const LUMINANCE: u8 = 0x10;
const HEADER: [u8; 8] = [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
const BLOCK: usize = 128;
const PAUSE: Duration = Duration::from_millis(50);
const TRIES: usize = 3;
const SETTLED: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Monitor,
    Lamp,
    Drawn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub monitor: String,
    pub part: f32,
    pub way: Way,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Set(String, f32),
    Look(bool, Vec<String>),
}

struct Wire(File);

impl Wire {
    fn open(path: &Path) -> io::Result<Self> {
        let flags = OFlags::RDWR | OFlags::CLOEXEC;
        Ok(Self(rustix::fs::open(path, flags, Mode::empty())?.into()))
    }

    #[allow(unsafe_code)]
    fn use_address(&self, address: u16) -> io::Result<()> {
        let done =
            unsafe { libc::ioctl(self.0.as_raw_fd(), SET_ADDRESS as _, c_ulong::from(address)) };
        if done < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn edid(&mut self) -> io::Result<[u8; BLOCK]> {
        self.use_address(EDID)?;
        self.0.write_all(&[0])?;
        let mut block = [0; BLOCK];
        self.0.read_exact(&mut block)?;
        if block.starts_with(&HEADER) {
            Ok(block)
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    }

    fn luminance(&mut self) -> io::Result<(u16, u16)> {
        self.use_address(CONTROL)?;
        let mut last = io::Error::from(io::ErrorKind::InvalidData);
        for _ in 0..TRIES {
            let mut answer = [0; 11];
            let asked = self
                .0
                .write_all(&message(&[ASK, LUMINANCE]))
                .map(|()| std::thread::sleep(PAUSE))
                .and_then(|()| self.0.read_exact(&mut answer));
            match asked {
                Ok(()) => {
                    if let Some(level) = answered(&answer) {
                        return Ok(level);
                    }
                }
                Err(error) => last = error,
            }
            std::thread::sleep(PAUSE);
        }
        Err(last)
    }

    fn set_luminance(&mut self, value: u16) -> io::Result<()> {
        self.use_address(CONTROL)?;
        let [high, low] = value.to_be_bytes();
        let done = self.0.write_all(&message(&[SET, LUMINANCE, high, low]));
        std::thread::sleep(PAUSE);
        done
    }
}

fn message(words: &[u8]) -> Vec<u8> {
    let mut message = vec![HOST, 0x80 | words.len() as u8];
    message.extend_from_slice(words);
    let check = message.iter().fold(OWN, |sum, byte| sum ^ byte);
    message.push(check);
    message
}

fn answered(answer: &[u8; 11]) -> Option<(u16, u16)> {
    let check = answer[..10].iter().fold(READER, |sum, byte| sum ^ byte);
    let is_right = answer[1] == 0x88
        && answer[2] == ANSWER
        && answer[3] == 0
        && answer[4] == LUMINANCE
        && answer[10] == check;
    let most = u16::from_be_bytes([answer[6], answer[7]]);
    let now = u16::from_be_bytes([answer[8], answer[9]]);
    (is_right && most > 0).then_some((now.min(most), most))
}

fn word(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

fn is_on_a_graphics_card(bus: &Path) -> bool {
    let Ok(device) = bus.join("device").canonicalize() else {
        return false;
    };
    device
        .ancestors()
        .find_map(|folder| word(&folder.join("class")))
        .is_some_and(|class| class.starts_with(DISPLAY_CLASS))
}

fn buses(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut buses: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_on_a_graphics_card(path))
        .collect();
    buses.sort();
    buses
}

fn connected(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut screens: Vec<(String, Vec<u8>)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (card, monitor) = name.split_once('-')?;
            let is_on = word(&entry.path().join("status"))? == "connected";
            let edid = std::fs::read(entry.path().join("edid")).ok()?;
            (card.starts_with("card") && is_on).then(|| (monitor.to_owned(), edid))
        })
        .collect();
    screens.sort();
    screens
}

enum Source {
    Wire(Box<Wire>, u16),
    Lamp(PathBuf, u32),
}

impl Source {
    fn set(&mut self, part: f32) -> Result<(), String> {
        let part = part.clamp(0.0, 1.0);
        match self {
            Self::Wire(wire, most) => {
                let value = (part * f32::from(*most)).round() as u16;
                wire.set_luminance(value).map_err(|error| error.to_string())
            }
            Self::Lamp(folder, most) => {
                let value = ((part * *most as f32).round() as u32).max(1).to_string();
                let written = std::fs::write(folder.join("brightness"), &value);
                if written.is_ok() {
                    return Ok(());
                }
                let name = folder.file_name().unwrap_or_default().to_string_lossy();
                process::output(
                    "busctl",
                    &[
                        "call",
                        "org.freedesktop.login1",
                        "/org/freedesktop/login1/session/auto",
                        "org.freedesktop.login1.Session",
                        "SetBrightness",
                        "ssu",
                        "backlight",
                        &name,
                        &value,
                    ],
                )
                .map(|_| ())
            }
        }
    }
}

fn is_inside(monitor: &str) -> bool {
    ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|kind| monitor.starts_with(kind))
}

fn lamp(folder: &Path) -> Option<(PathBuf, f32, u32)> {
    let rank = |path: &Path| match word(&path.join("type")).as_deref() {
        Some("firmware") => 0,
        Some("platform") => 1,
        _ => 2,
    };
    let mut lamps: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    lamps.sort_by_key(|path| (rank(path), path.clone()));
    let lamp = lamps.into_iter().next()?;
    let number = |name: &str| word(&lamp.join(name))?.parse::<u32>().ok();
    let (now, most) = (number("brightness")?, number("max_brightness")?);
    (most > 0).then(|| (lamp.clone(), now as f32 / most as f32, most))
}

fn search(asks_monitors: bool) -> Vec<(Light, Source)> {
    let screens = connected(Path::new(SCREENS));
    let mut found: Vec<(Light, Source)> = Vec::new();
    if let Some((folder, part, most)) = lamp(Path::new(LAMPS))
        && let Some((monitor, _)) = screens.iter().find(|(name, _)| is_inside(name))
    {
        let light = Light {
            monitor: monitor.clone(),
            part,
            way: Way::Lamp,
        };
        found.push((light, Source::Lamp(folder, most)));
    }
    if !asks_monitors {
        return found;
    }
    for bus in buses(Path::new(BUSES)) {
        let Some(name) = bus.file_name() else {
            continue;
        };
        let Ok(mut wire) = Wire::open(&Path::new("/dev").join(name)) else {
            continue;
        };
        let Ok(edid) = wire.edid() else { continue };
        let Some((monitor, _)) = screens.iter().find(|(name, known)| {
            known.starts_with(&edid) && !found.iter().any(|(light, _)| light.monitor == *name)
        }) else {
            continue;
        };
        if let Ok((now, most)) = wire.luminance() {
            let light = Light {
                monitor: monitor.clone(),
                part: f32::from(now) / f32::from(most),
                way: Way::Monitor,
            };
            found.push((light, Source::Wire(Box::new(wire), most)));
        }
    }
    found
}

fn work(orders: &Receiver<Order>, tell: &Tell) {
    let mut sources: BTreeMap<String, Source> = BTreeMap::new();
    let mut wanted: BTreeMap<String, f32> = BTreeMap::new();
    let mut look: Option<(Instant, bool, Vec<String>)> = None;
    loop {
        let order = match &look {
            _ if !wanted.is_empty() => match orders.try_recv() {
                Ok(order) => Ok(order),
                Err(std::sync::mpsc::TryRecvError::Empty) => Err(RecvTimeoutError::Timeout),
                Err(_) => return,
            },
            Some((at, ..)) => orders.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(Order::Set(monitor, part)) => {
                wanted.insert(monitor, part);
                continue;
            }
            Ok(Order::Look(asks, monitors)) => {
                let pause = if sources.is_empty() && look.is_none() {
                    Duration::ZERO
                } else {
                    SETTLED
                };
                look = Some((Instant::now() + pause, asks, monitors));
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Some((monitor, part)) = wanted.pop_first() {
            if let Some(source) = sources.get_mut(&monitor)
                && let Err(error) = source.set(part)
            {
                tell.tell(Event::Problem(tr!("Brightness of {}: {}", monitor, error)));
            }
            continue;
        }
        if let Some((_, asks, monitors)) = look.take() {
            let found = search(asks);
            let mut lights: Vec<Light> = found.iter().map(|(light, _)| light.clone()).collect();
            sources = found
                .into_iter()
                .map(|(light, source)| (light.monitor, source))
                .collect();
            lights.retain(|light| monitors.contains(&light.monitor));
            tell.tell(Event::Lights(lights));
        }
    }
}

pub async fn run(tell: Tell, mut orders: UnboundedReceiver<Order>) {
    let (sender, receiver): (Sender<Order>, _) = channel();
    let started = std::thread::Builder::new()
        .name("light".into())
        .stack_size(512 << 10)
        .spawn(move || work(&receiver, &tell));
    if let Err(error) = started {
        eprintln!("zestshell: brightness: {error}");
        return;
    }
    while let Some(order) = orders.recv().await {
        if sender.send(order).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_for_a_monitor_have_the_right_check() {
        assert_eq!(message(&[ASK, LUMINANCE]), [0x51, 0x82, 0x01, 0x10, 0xac]);
        let set = message(&[SET, LUMINANCE, 0, 50]);
        assert_eq!(set, [0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9a]);
    }

    #[test]
    fn an_answer_with_a_mistake_is_refused() {
        let mut answer = [0x6e, 0x88, 0x02, 0, 0x10, 0, 0, 100, 0, 40, 0];
        answer[10] = answer[..10].iter().fold(READER, |sum, byte| sum ^ byte);
        assert_eq!(answered(&answer), Some((40, 100)));
        let mut wrong = answer;
        wrong[9] = 41;
        assert_eq!(answered(&wrong), None);
        let mut unknown = answer;
        unknown[3] = 1;
        unknown[10] ^= 1;
        assert_eq!(answered(&unknown), None);
    }

    #[test]
    fn only_buses_of_graphics_cards_are_used() {
        let folder = tempfile::tempdir().unwrap();
        let make = |bus: &str, class: &str| {
            let device = folder.path().join("devices").join(bus);
            let port = device.join("i2c");
            std::fs::create_dir_all(&port).unwrap();
            std::fs::write(device.join("class"), class).unwrap();
            let entry = folder.path().join("i2c-dev").join(bus);
            std::fs::create_dir_all(&entry).unwrap();
            std::os::unix::fs::symlink(&port, entry.join("device")).unwrap();
        };
        make("i2c-1", "0x0c0500\n");
        make("i2c-4", "0x030000\n");
        let found = buses(&folder.path().join("i2c-dev"));
        assert_eq!(found, [folder.path().join("i2c-dev/i2c-4")]);
    }

    #[test]
    fn the_lamp_of_a_laptop_is_read() {
        let folder = tempfile::tempdir().unwrap();
        for (name, kind, now) in [("raw", "raw", "10"), ("acpi", "firmware", "50")] {
            let lamp = folder.path().join(name);
            std::fs::create_dir(&lamp).unwrap();
            for (file, text) in [
                ("type", kind),
                ("brightness", now),
                ("max_brightness", "200"),
            ] {
                std::fs::write(lamp.join(file), format!("{text}\n")).unwrap();
            }
        }
        let (path, part, most) = lamp(folder.path()).unwrap();
        assert_eq!((path, part, most), (folder.path().join("acpi"), 0.25, 200));
        assert!(is_inside("eDP-1") && !is_inside("DP-1"));
        let mut source = Source::Lamp(folder.path().join("acpi"), 200);
        source.set(0.5).unwrap();
        assert_eq!(lamp(folder.path()).unwrap().1, 0.5);
    }
}
