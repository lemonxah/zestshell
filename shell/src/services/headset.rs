use super::power::{Charge, Kind};
use super::{Event, Tell};
use rustix::fs::{Mode, OFlags};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use zestshell_common::files;

const LIST: &str = "/sys/class/hidraw";
const NODES: &str = "/dev";
const DEVICES: &str = "/sys/bus/hid/devices";
const HELPER: &str = "headsetcontrol";
const LIMIT: &str = "15";
const ID: &str = "headset:";
const MAKER: u32 = 0x3329;
const MODELS: [(u32, &str); 6] = [
    (0x4b18, "Audeze Maxwell"),
    (0x4b19, "Audeze Maxwell"),
    (0x4b1e, "Audeze Maxwell"),
    (0x4b28, "Audeze Maxwell 2"),
    (0x4b29, "Audeze Maxwell 2"),
    (0x4ba9, "Audeze Maxwell 2"),
];
const CONTROL_PAGE: [u8; 3] = [0x06, 0x13, 0xff];
const REPORT: usize = 62;
const REQUEST_REPORT: u8 = 0x06;
const ANSWER_REPORT: u8 = 0x07;
const TO_HEADSET: u8 = 0x80;
const BEFORE: usize = 3;
const START: u8 = 0x05;
const REQUEST: u8 = 0x5a;
const RESPONSE: u8 = 0x5b;
const RESULT: u8 = 0x5d;
const HEAD: usize = 4;
const LONGEST: usize = 1024;
const BATTERY: [u8; 3] = [0xd6, 0x0c, 0x00];
const TRIES: usize = 3;
const LOOKS: usize = 25;
const PAUSE: Duration = Duration::from_millis(50);
const WHILE_ON: Duration = Duration::from_secs(60);
const WHILE_OFF: Duration = Duration::from_secs(20);

type Report = [u8; REPORT];

#[derive(Default, Deserialize)]
#[serde(default)]
struct Told {
    devices: Vec<Headset>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Headset {
    device: String,
    id_vendor: String,
    id_product: String,
    battery: Level,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Level {
    status: String,
    level: i32,
}

trait Line {
    fn send(&mut self, report: &Report) -> io::Result<()>;
    fn receive(&mut self) -> io::Result<Report>;
}

struct Dongle(File);

impl Dongle {
    fn open(node: &Path) -> io::Result<Self> {
        let flags = OFlags::RDWR | OFlags::NONBLOCK | OFlags::CLOEXEC;
        Ok(Self(rustix::fs::open(node, flags, Mode::empty())?.into()))
    }
}

impl Line for Dongle {
    fn send(&mut self, report: &Report) -> io::Result<()> {
        self.0.write_all(report)
    }

    #[allow(unsafe_code)]
    fn receive(&mut self) -> io::Result<Report> {
        std::thread::sleep(PAUSE);
        let mut report = [0; REPORT];
        report[0] = ANSWER_REPORT;
        let read_report = libc::_IOWR::<Report>(u32::from(b'H'), 0x0a);
        let done = unsafe { libc::ioctl(self.0.as_raw_fd(), read_report, report.as_mut_ptr()) };
        if done < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(report)
    }
}

fn request() -> Report {
    let mut message = vec![START, REQUEST, BATTERY.len() as u8, 0];
    message.extend(BATTERY);
    let mut report = [0; REPORT];
    report[..BEFORE].copy_from_slice(&[REQUEST_REPORT, message.len() as u8, TO_HEADSET]);
    report[BEFORE..BEFORE + message.len()].copy_from_slice(&message);
    report
}

fn news(report: &Report) -> &[u8] {
    let length = usize::from(report[1]);
    report.get(BEFORE..BEFORE + length).unwrap_or_default()
}

fn next(stream: &mut Vec<u8>) -> Option<Vec<u8>> {
    loop {
        let start = stream.iter().position(|byte| *byte == START);
        stream.drain(..start.unwrap_or(stream.len()));
        let [_, _, low, high, ..] = stream[..] else {
            return None;
        };
        let size = HEAD + usize::from(u16::from_le_bytes([low, high]));
        if size > LONGEST {
            stream.remove(0);
        } else if stream.len() < size {
            return None;
        } else {
            return Some(stream.drain(..size).collect());
        }
    }
}

fn ask(line: &mut impl Line) -> io::Result<Option<u8>> {
    let mut stream = Vec::new();
    for _ in 0..TRIES {
        line.send(&request())?;
        for _ in 0..LOOKS {
            stream.extend_from_slice(news(&line.receive()?));
            while let Some(message) = next(&mut stream) {
                match message[..] {
                    [_, RESULT, _, _, 0xd6, 0x0c, _, _, percent, ..] => {
                        return Ok(Some(percent.min(100)));
                    }
                    [_, RESPONSE, _, _, 0xd6, 0x0c, status, ..] if status != 0 => return Ok(None),
                    _ => {}
                }
            }
        }
    }
    Ok(None)
}

fn model(uevent: &str) -> Option<&'static str> {
    let id = uevent
        .lines()
        .find_map(|line| line.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':').skip(1);
    let mut number = || u32::from_str_radix(parts.next()?, 16).ok();
    let (maker, product) = (number()?, number()?);
    let known = MODELS.iter().find(|(model, _)| *model == product);
    known.filter(|_| maker == MAKER).map(|(_, name)| *name)
}

fn dongles(list: &Path, nodes: &Path) -> Vec<(PathBuf, &'static str)> {
    let entries = std::fs::read_dir(list).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter_map(|entry| {
            let device = entry.path().join("device");
            let name = model(&std::fs::read_to_string(device.join("uevent")).ok()?)?;
            let layout = std::fs::read(device.join("report_descriptor")).ok()?;
            let mut pages = layout.windows(CONTROL_PAGE.len());
            let is_control = pages.any(|page| page == CONTROL_PAGE);
            let is_known = device.join("power_supply").exists();
            (is_control && !is_known).then(|| (nodes.join(entry.file_name()), name))
        })
        .collect();
    found.sort();
    found
}

fn number(id: &str) -> Option<u32> {
    u32::from_str_radix(id.trim_start_matches("0x"), 16).ok()
}

fn known(devices: &Path) -> Vec<(u32, u32)> {
    let entries = std::fs::read_dir(devices).into_iter().flatten().flatten();
    let told_by_kernel = entries.filter_map(|entry| {
        let name = entry.file_name();
        let mut ids = name.to_str()?.split(['.', ':']).skip(1);
        let ids = (number(ids.next()?)?, number(ids.next()?)?);
        entry.path().join("power_supply").exists().then_some(ids)
    });
    let own = MODELS.iter().map(|(product, _)| (MAKER, *product));
    told_by_kernel.chain(own).collect()
}

fn read(text: &str, known: &[(u32, u32)]) -> Vec<Charge> {
    let told: Told = serde_json::from_str(text).unwrap_or_default();
    let charge = |headset: Headset| {
        let ids = (number(&headset.id_vendor)?, number(&headset.id_product)?);
        let is_charging = match headset.battery.status.as_str() {
            "BATTERY_CHARGING" => true,
            "BATTERY_AVAILABLE" => false,
            _ => return None,
        };
        let level = Some(headset.battery.level).filter(|level| (0..=100).contains(level));
        let is_listed = (level.is_some() || is_charging) && !known.contains(&ids);
        is_listed.then(|| Charge {
            id: format!("{ID}{:04x}:{:04x}", ids.0, ids.1),
            name: headset.device,
            kind: Kind::Headset,
            part: level.map(|level| level as f32 / 100.0),
            is_charging,
            open: None,
        })
    };
    told.devices.into_iter().filter_map(charge).collect()
}

fn others() -> Vec<Charge> {
    if !files::has_program(HELPER) {
        return Vec::new();
    }
    let output = Command::new("timeout")
        .args([LIMIT, HELPER, "--battery", "--output", "json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let text = output.map(|output| output.stdout).unwrap_or_default();
    read(&String::from_utf8_lossy(&text), &known(Path::new(DEVICES)))
}

fn is_missing(last: &[Charge], now: &[Charge]) -> bool {
    let is_there = |known: &Charge| now.iter().any(|charge| charge.id == known.id);
    let mut told = last.iter().filter(|charge| !charge.id.contains('/'));
    told.any(|charge| !is_there(charge))
}

fn look(last: &[Charge]) -> (Vec<Charge>, BTreeSet<String>) {
    let (mut charges, mut problems) = (others(), BTreeSet::new());
    if is_missing(last, &charges) {
        charges = others();
    }
    for (node, name) in dongles(Path::new(LIST), Path::new(NODES)) {
        match Dongle::open(&node).and_then(|mut dongle| ask(&mut dongle)) {
            Ok(Some(percent)) => charges.push(Charge {
                id: format!("{ID}{}", node.display()),
                name: name.into(),
                kind: Kind::Headset,
                part: Some(f32::from(percent) / 100.0),
                ..Charge::default()
            }),
            Ok(None) => {}
            Err(error) => {
                problems.insert(format!("battery of {name}: {}: {error}", node.display()));
            }
        }
    }
    (charges, problems)
}

fn follow(tell: &Tell) {
    let (mut last, mut told) = (Vec::new(), BTreeSet::new());
    loop {
        let (charges, problems) = look(&last);
        for problem in problems.difference(&told) {
            eprintln!("zestshell: {problem}");
        }
        told = problems;
        if charges != last {
            tell.tell(Event::Headsets(charges.clone()));
            last = charges;
        }
        std::thread::sleep(if last.is_empty() { WHILE_OFF } else { WHILE_ON });
    }
}

pub fn start(tell: Tell) {
    let started = std::thread::Builder::new()
        .name("headset".into())
        .stack_size(super::STACK)
        .spawn(move || follow(&tell));
    if let Err(error) = started {
        eprintln!("zestshell: batteries of headsets: {error}");
    }
}

pub fn is_headset(id: &str) -> bool {
    id.starts_with(ID)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        sent: Vec<Report>,
        answers: VecDeque<Report>,
    }

    impl Line for Fake {
        fn send(&mut self, report: &Report) -> io::Result<()> {
            self.sent.push(*report);
            Ok(())
        }

        fn receive(&mut self) -> io::Result<Report> {
            Ok(self.answers.pop_front().unwrap_or([0; REPORT]))
        }
    }

    fn report(news: &[u8]) -> Report {
        let mut report = [0xee; REPORT];
        report[..BEFORE].copy_from_slice(&[ANSWER_REPORT, news.len() as u8, TO_HEADSET]);
        report[BEFORE..BEFORE + news.len()].copy_from_slice(news);
        report
    }

    fn asked(answers: &[&[u8]]) -> (Option<u8>, usize) {
        let mut fake = Fake {
            answers: answers.iter().map(|news| report(news)).collect(),
            ..Fake::default()
        };
        let answer = ask(&mut fake).unwrap();
        (answer, fake.sent.len())
    }

    const TAKEN: [u8; 7] = [0x05, 0x5b, 3, 0, 0xd6, 0x0c, 0];
    const LEVEL: [u8; 9] = [0x05, 0x5d, 5, 0, 0xd6, 0x0c, 0, 0, 73];

    #[test]
    fn the_battery_is_asked_for() {
        let wanted = [0x06, 7, 0x80, 0x05, 0x5a, 3, 0, 0xd6, 0x0c, 0];
        let request = request();
        assert_eq!(request[..wanted.len()], wanted);
        assert!(request[wanted.len()..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn the_level_is_found_between_other_messages() {
        let other = [0x05, 0x5c, 4, 0, 0x01, 0x09, 0x05, 0x5d];
        assert_eq!(asked(&[&[], &TAKEN, &[], &LEVEL]), (Some(73), 1));
        assert_eq!(
            asked(&[&[TAKEN.as_slice(), &LEVEL].concat()]),
            (Some(73), 1)
        );
        assert_eq!(asked(&[&[&other[..], &LEVEL].concat()]), (Some(73), 1));
        assert_eq!(asked(&[&LEVEL[..3], &LEVEL[3..]]), (Some(73), 1));
        assert_eq!(
            asked(&[&[0x99, 0x05, 0x5b, 0xff, 0xff], &LEVEL]),
            (Some(73), 1)
        );
        let mut full = LEVEL;
        full[8] = 200;
        assert_eq!(asked(&[&full]), (Some(100), 1));
    }

    #[test]
    fn a_headset_that_is_off_has_no_level() {
        assert_eq!(asked(&[]), (None, TRIES));
        let mut refused = TAKEN;
        refused[6] = 1;
        assert_eq!(asked(&[&refused, &LEVEL]), (None, 1));
    }

    #[test]
    fn only_the_control_part_of_a_known_dongle_is_used() {
        let folder = tempfile::tempdir().unwrap();
        let add = |name: &str, id: &str, layout: &[u8]| {
            let device = folder.path().join(name).join("device");
            std::fs::create_dir_all(&device).unwrap();
            let uevent = format!("DRIVER=hid-generic\nHID_ID=0003:{id}\nHID_NAME=A\n");
            std::fs::write(device.join("uevent"), uevent).unwrap();
            std::fs::write(device.join("report_descriptor"), layout).unwrap();
            device
        };
        let control = [0x05, 0x0c, 0xc0, 0x06, 0x13, 0xff, 0x09];
        add("hidraw4", "00003329:00004B18", &control);
        add("hidraw5", "00003329:00004B18", &control[..4]);
        add("hidraw6", "0000046D:00004B18", &control);
        add("hidraw7", "00003329:00001111", &control);
        let known = add("hidraw8", "00003329:00004B29", &control);
        let two = PathBuf::from("/dev/hidraw8");
        let one = (PathBuf::from("/dev/hidraw4"), "Audeze Maxwell");
        let found = || dongles(folder.path(), Path::new("/dev"));
        assert_eq!(found(), [one.clone(), (two, "Audeze Maxwell 2")]);
        std::fs::create_dir(known.join("power_supply")).unwrap();
        assert_eq!(found(), [one]);
        assert_eq!(dongles(Path::new("/nothing"), Path::new("/dev")), []);
    }
    #[test]
    fn headsets_of_headsetcontrol_are_listed_once() {
        let headset = |product: &str, status: &str, level: i32| {
            format!(
                r#"{{"status":"success","device":"Arctis {product}","id_vendor":"0x1038","id_product":"0x{product}","battery":{{"status":"{status}","level":{level}}}}}"#
            )
        };
        let own = headset("4b18", "BATTERY_AVAILABLE", 58).replace("0x1038", "0x3329");
        let devices = [
            headset("12ad", "BATTERY_AVAILABLE", 42),
            headset("2202", "BATTERY_CHARGING", 75),
            headset("220e", "BATTERY_CHARGING", -1),
            headset("2232", "BATTERY_UNAVAILABLE", -1),
            headset("12c2", "BATTERY_AVAILABLE", 80),
            r#"{"device":"Arctis Nova 3","id_vendor":"0x1038","id_product":"0x12ec"}"#.into(),
            own,
        ];
        let text = format!(
            r#"{{"name":"HeadsetControl","devices":[{}]}}"#,
            devices.join(",")
        );
        let folder = tempfile::tempdir().unwrap();
        let add = |path: &str| std::fs::create_dir_all(folder.path().join(path)).unwrap();
        add("0003:1038:12C2.0004/power_supply");
        add("0003:1038:12AD.0005");
        let charges = read(&text, &known(folder.path()));
        let told: Vec<_> = charges
            .iter()
            .map(|charge| (charge.id.as_str(), charge.part, charge.is_charging))
            .collect();
        let wanted = [
            ("headset:1038:12ad", Some(0.42), false),
            ("headset:1038:2202", Some(0.75), true),
            ("headset:1038:220e", None, true),
        ];
        assert_eq!(told, wanted);
        assert_eq!(charges[0].name, "Arctis 12ad");
        assert!(is_missing(&charges, &charges[1..]) && !is_missing(&charges[1..], &charges));
        assert_eq!(read("no headset", &[]), []);
    }
}
