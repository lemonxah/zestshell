use super::{Event, Tell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use tokio::sync::mpsc::UnboundedReceiver;
use zestshell_common::files;
use zestshell_ui::Picture;

const MOST_FILES: usize = 300_000;
const MOST_FOUND: usize = 200;
const MOST_RECENT: usize = 100;
const DEEPEST: usize = 16;
const FOLDERS_AT_ONCE: usize = 64;
const NOT_WANTED: [&str; 4] = ["node_modules", "target", "__pycache__", "venv"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub is_folder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Open(Vec<PathBuf>),
    Search(String),
    Pictures(Vec<String>, u32),
    Stop,
}

#[derive(Default)]
struct Finder {
    known: Vec<Found>,
    open: VecDeque<(PathBuf, usize)>,
    recent: Vec<Found>,
    query: Option<String>,
    pictures: VecDeque<String>,
    side: u32,
}

fn decoded(text: &str) -> Option<PathBuf> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next()?, rest.next()?];
        bytes.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

fn recent(text: &str) -> Vec<PathBuf> {
    let value = |part: &str, name: &str| {
        let rest = part.split_once(&format!(" {name}=\""))?.1;
        let value = rest.split_once('"')?.0;
        Some(
            value
                .replace("&apos;", "'")
                .replace("&quot;", "\"")
                .replace("&amp;", "&"),
        )
    };
    let mut files: Vec<(String, PathBuf)> = text
        .split("<bookmark ")
        .skip(1)
        .filter_map(|part| {
            let part = format!(" {}", part.split_once('>')?.0);
            let address = value(&part, "href")?;
            let path = decoded(address.strip_prefix("file://")?)?;
            Some((value(&part, "modified").unwrap_or_default(), path))
        })
        .collect();
    files.sort_by(|one, other| other.0.cmp(&one.0));
    files.into_iter().map(|(_, path)| path).collect()
}

fn recent_files() -> Vec<Found> {
    let file = files::data_home().join("recently-used.xbel");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    recent(&text)
        .into_iter()
        .filter_map(|path| {
            let is_folder = path.metadata().ok()?.is_dir();
            Some(Found { path, is_folder })
        })
        .take(MOST_RECENT)
        .collect()
}

fn picture(id: &str, side: u32) -> Option<Picture> {
    let data = Command::new("cliphist")
        .args(["decode", id])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?
        .stdout;
    Picture::read(&data, side)
}

impl Finder {
    fn hear(&mut self, order: Order, tell: &Tell) {
        match order {
            Order::Open(folders) => {
                *self = Self {
                    open: folders.into_iter().map(|folder| (folder, 0)).collect(),
                    recent: recent_files(),
                    ..Self::default()
                };
            }
            Order::Search(query) => {
                self.query = Some(query);
                self.answer(tell);
            }
            Order::Pictures(ids, side) => {
                self.pictures = ids.into();
                self.side = side;
            }
            Order::Stop => *self = Self::default(),
        }
    }

    fn is_busy(&self) -> bool {
        !self.open.is_empty() || !self.pictures.is_empty()
    }

    fn answer(&self, tell: &Tell) {
        if let Some(query) = &self.query {
            let found = self.search(query);
            tell.tell(Event::Found(query.clone(), found, self.open.is_empty()));
        }
    }

    fn search(&self, query: &str) -> Vec<Found> {
        let parts: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if parts.is_empty() {
            return self.recent.clone();
        }
        let mut found: Vec<(i32, usize, &Found)> = self
            .known
            .iter()
            .enumerate()
            .filter_map(|(at, file)| {
                let whole = file.path.to_str()?.to_lowercase();
                if !parts.iter().all(|part| whole.contains(part.as_str())) {
                    return None;
                }
                let name = file.path.file_name()?.to_str()?;
                let folder = &whole[..whole.len().saturating_sub(name.len())];
                let rank = crate::launcher::rank(&parts, name, folder)?;
                let depth = file.path.components().count() as i32;
                Some((depth - rank, at, file))
            })
            .collect();
        found.sort_unstable_by_key(|(rank, at, _)| (*rank, *at));
        let found = found.into_iter().take(MOST_FOUND);
        found.map(|(_, _, file)| file.clone()).collect()
    }

    fn walk(&mut self) {
        for _ in 0..FOLDERS_AT_ONCE {
            let Some((folder, depth)) = self.open.pop_front() else {
                return;
            };
            self.look_into(&folder, depth);
            if self.known.len() >= MOST_FILES {
                self.open.clear();
            }
        }
    }

    fn look_into(&mut self, folder: &Path, depth: usize) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
                continue;
            };
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_folder && NOT_WANTED.contains(&name) {
                continue;
            }
            let path = entry.path();
            if is_folder && depth < DEEPEST {
                self.open.push_back((path.clone(), depth + 1));
            }
            self.known.push(Found { path, is_folder });
        }
    }

    fn work(&mut self, tell: &Tell) {
        if let Some(id) = self.pictures.pop_front() {
            if let Some(picture) = picture(&id, self.side) {
                tell.tell(Event::Copy(id, picture));
            }
        } else if !self.open.is_empty() {
            self.walk();
            if self.open.is_empty() {
                self.answer(tell);
            }
        }
    }
}

fn work(orders: &Receiver<Order>, tell: &Tell) {
    let mut finder = Finder::default();
    loop {
        let order = if finder.is_busy() {
            orders.try_recv()
        } else {
            orders.recv().map_err(|_| TryRecvError::Disconnected)
        };
        match order {
            Ok(order) => finder.hear(order, tell),
            Err(TryRecvError::Empty) => finder.work(tell),
            Err(TryRecvError::Disconnected) => return,
        }
    }
}

pub async fn run(tell: Tell, mut orders: UnboundedReceiver<Order>) {
    let (sender, receiver): (Sender<Order>, _) = channel();
    let started = std::thread::Builder::new()
        .name("find".into())
        .stack_size(1 << 20)
        .spawn(move || work(&receiver, &tell));
    if let Err(error) = started {
        eprintln!("zestshell: the file search: {error}");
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
    fn files_are_found_by_name_and_folder() {
        let home = tempfile::tempdir().unwrap();
        for path in [
            "notes/shopping list.txt",
            "music/list.ogg",
            "code/target/list.o",
            ".hidden/list.txt",
            "deep/er/list.txt",
        ] {
            let path = home.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let mut finder = Finder::default();
        finder.open.push_back((home.path().to_owned(), 0));
        while !finder.open.is_empty() {
            finder.walk();
        }
        let names = |query: &str| -> Vec<String> {
            let found = finder.search(query).into_iter();
            let short = found.map(|file| file.path.strip_prefix(home.path()).unwrap().to_owned());
            short.map(|path| path.display().to_string()).collect()
        };
        assert_eq!(
            names("LIST"),
            [
                "music/list.ogg",
                "deep/er/list.txt",
                "notes/shopping list.txt"
            ]
        );
        assert_eq!(names("notes list"), ["notes/shopping list.txt"]);
        assert_eq!(
            names("music"),
            ["music"]
                .into_iter()
                .chain(["music/list.ogg"])
                .collect::<Vec<_>>()
        );
        assert!(names("hidden").is_empty());
    }

    #[test]
    fn the_newest_of_the_recent_files_comes_first() {
        let text = "<xbel>\n<bookmark href=\"file:///home/a/b%20c&amp;d.txt\" added=\"x\" modified=\"2026-01-02T00:00:00Z\" visited=\"y\">\n</bookmark><bookmark href=\"https://a\" modified=\"2027-01-01T00:00:00Z\"></bookmark><bookmark href=\"file:///new\" modified=\"2026-05-02T00:00:00Z\"></bookmark></xbel>";
        assert_eq!(
            recent(text),
            [PathBuf::from("/new"), PathBuf::from("/home/a/b c&d.txt")]
        );
        assert!(recent("").is_empty());
    }
}
