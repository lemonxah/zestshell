use super::{Event, Tell, followed};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use rustix::fs::{Mode, OFlags};
use std::collections::BTreeMap;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::unix::AsyncFd;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;

const FOLDER: &str = "/dev/input";
const PREFIX: &str = "js";
const EVENT: usize = 8;
const START: u8 = 0x80;
const BUTTON: u8 = 1;
const AXIS: u8 = 2;
const FAR: i32 = 6000;
const QUIET: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Sticks(BTreeMap<u8, i16>);

impl Sticks {
    fn is_used(&mut self, event: [u8; EVENT]) -> bool {
        let value = i16::from_ne_bytes([event[4], event[5]]);
        let (kind, number) = (event[6], event[7]);
        if kind & AXIS == 0 {
            return kind == BUTTON;
        }
        let last = self.0.entry(number).or_insert(value);
        let is_far = (i32::from(value) - i32::from(*last)).abs() >= FAR;
        if is_far || kind & START != 0 {
            *last = value;
        }
        is_far && kind & START == 0
    }
}

fn open(path: &Path) -> io::Result<AsyncFd<OwnedFd>> {
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = rustix::fs::open(path, flags, Mode::empty())?;
    followed(file)
}

async fn follow(path: PathBuf, used: UnboundedSender<()>) -> io::Result<()> {
    let file = open(&path)?;
    let mut sticks = Sticks::default();
    let mut buffer = [0; EVENT * 32];
    loop {
        let mut ready = file.readable().await?;
        let read = ready
            .try_io(|file| rustix::io::read(file.get_ref(), &mut buffer).map_err(io::Error::from));
        let Ok(read) = read else { continue };
        let count = read?;
        if count == 0 {
            return Ok(());
        }
        let events = buffer[..count].as_chunks::<EVENT>().0;
        let mut is_used = false;
        for event in events {
            is_used |= sticks.is_used(*event);
        }
        if is_used && used.send(()).is_err() {
            return Ok(());
        }
    }
}

fn controllers(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX))
        .map(|entry| entry.path())
        .collect()
}

async fn watch(folder: &Path, used: UnboundedSender<()>) -> io::Result<()> {
    let changes = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
    let kinds = WatchFlags::CREATE | WatchFlags::ATTRIB | WatchFlags::DELETE;
    inotify::add_watch(&changes, folder, kinds)?;
    let changes = followed(changes)?;
    let mut tasks = BTreeMap::<PathBuf, tokio::task::JoinHandle<()>>::new();
    loop {
        tasks.retain(|_, task| !task.is_finished());
        for path in controllers(folder) {
            tasks.entry(path).or_insert_with_key(|path| {
                let (from, used) = (path.clone(), used.clone());
                tokio::task::spawn_local(async move {
                    let _ = follow(from, used).await;
                })
            });
        }
        let mut ready = changes.readable().await?;
        let mut buffer = [0; 4096];
        while let Ok(Ok(1..)) =
            ready.try_io(|file| rustix::io::read(file.get_ref(), &mut buffer).map_err(Into::into))
        {
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

async fn tell_use(tell: Tell, mut used: UnboundedReceiver<()>) {
    let mut last: Option<Instant> = None;
    while used.recv().await.is_some() {
        if last.is_none_or(|last| last.elapsed() >= QUIET) {
            tell.tell(Event::Controller);
            last = Some(Instant::now());
        }
        while used.try_recv().is_ok() {}
    }
}

pub async fn run(tell: Tell) {
    let (sender, used) = unbounded_channel();
    tokio::task::spawn_local(tell_use(tell, used));
    if let Err(error) = watch(Path::new(FOLDER), sender).await {
        eprintln!("zestshell: game controllers: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::timeout;

    fn event(kind: u8, number: u8, value: i16) -> [u8; EVENT] {
        let value = value.to_ne_bytes();
        [0, 0, 0, 0, value[0], value[1], kind, number]
    }

    #[test]
    fn a_stick_that_trembles_is_not_used() {
        let mut sticks = Sticks::default();
        assert!(!sticks.is_used(event(AXIS | START, 0, 900)));
        assert!(!sticks.is_used(event(BUTTON | START, 0, 0)));
        for value in [1200, -300, 4000, 900] {
            assert!(!sticks.is_used(event(AXIS, 0, value)));
        }
        assert!(sticks.is_used(event(AXIS, 0, 9000)));
        assert!(!sticks.is_used(event(AXIS, 0, 9100)));
        assert!(sticks.is_used(event(BUTTON, 3, 1)));
        assert!(!sticks.is_used(event(AXIS, 1, 32767)));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_controller_that_is_plugged_in_later_is_followed() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().to_owned();
        let (sender, mut used) = unbounded_channel();
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async move {
                let watched = place.clone();
                tokio::task::spawn_local(async move { watch(&watched, sender).await });
                tokio::time::sleep(Duration::from_millis(50)).await;
                let path = place.join("js0");
                rustix::fs::mknodat(
                    rustix::fs::CWD,
                    &path,
                    rustix::fs::FileType::Fifo,
                    Mode::from_raw_mode(0o600),
                    0,
                )
                .unwrap();
                tokio::time::sleep(Duration::from_millis(600)).await;
                std::fs::write(&path, event(BUTTON, 0, 1)).unwrap();
                let heard = timeout(Duration::from_secs(2), used.recv()).await;
                assert_eq!(heard, Ok(Some(())));
            })
            .await;
    }
}
