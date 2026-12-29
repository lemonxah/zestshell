use super::power::{Charge, Kind};
use super::{Event, Tell};
use rustix::fs::{Mode, OFlags};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIST: &str = "/sys/class/hidraw";
const NODES: &str = "/dev";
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

fn look() -> (Vec<Charge>, BTreeSet<String>) {
    let (mut charges, mut problems) = (Vec::new(), BTreeSet::new());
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
        let (charges, problems) = look();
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
}
