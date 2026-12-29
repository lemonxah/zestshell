use super::{Event, Tell};
use crate::events;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, timeout_at};
use zestshell_common::files;
use zestshell_common::tr;

const LOOK: Duration = Duration::from_secs(60);
const FETCH: Duration = Duration::from_secs(30 * 60);
const FETCH_AGAIN: Duration = Duration::from_secs(5 * 60);
const LARGEST: u64 = 16 << 20;
const DEEPEST: usize = 3;
const MOST_FILES: usize = 20_000;

type Mark = Vec<(PathBuf, u64, Option<SystemTime>)>;

#[derive(Default)]
struct Source {
    events: Vec<events::Event>,
    mark: Mark,
    due: Option<Instant>,
}

fn address(source: &str) -> Option<String> {
    let rest = source
        .strip_prefix("https://")
        .or_else(|| source.strip_prefix("webcal://"))
        .or_else(|| source.strip_prefix("webcals://"))?;
    let is_plain = |letter: char| !letter.is_control() && !matches!(letter, '"' | '\\' | ' ');
    rest.chars()
        .all(is_plain)
        .then(|| format!("https://{rest}"))
}

fn is_calendar(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case("ics"))
}

fn collect(path: &Path, depth: usize, found: &mut Mark) {
    let Ok(facts) = path.metadata() else { return };
    if facts.is_file() {
        if (depth == 0 || is_calendar(path)) && facts.len() <= LARGEST && found.len() < MOST_FILES {
            found.push((path.to_owned(), facts.len(), facts.modified().ok()));
        }
        return;
    }
    if depth > DEEPEST {
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        collect(&path, depth + 1, found);
    }
}

fn read(mark: &Mark) -> Vec<events::Event> {
    let texts = mark
        .iter()
        .filter_map(|(path, ..)| std::fs::read(path).ok());
    texts
        .flat_map(|text| events::read(&String::from_utf8_lossy(&text)))
        .collect()
}

async fn fetch(address: &str) -> Result<String, String> {
    let mut child = tokio::process::Command::new("curl")
        .args(["-sSfL", "--proto", "=https", "--max-time", "30"])
        .args(["--max-filesize", &LARGEST.to_string(), "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("curl: {error}"))?;
    if let Some(mut input) = child.stdin.take() {
        let line = format!("url = \"{address}\"\n");
        let sent = input.write_all(line.as_bytes()).await;
        sent.map_err(|error| error.to_string())?;
    }
    let output = child.wait_with_output().await;
    let output = output.map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let error = String::from_utf8_lossy(&output.stderr);
        Err(error.trim().to_owned())
    }
}

impl Source {
    async fn load(&mut self, name: &str, tell: &Tell) -> bool {
        match address(name) {
            Some(address) => self.fetch(&address, tell).await,
            None => self.look(files::expand(name)).await,
        }
    }

    async fn look(&mut self, path: PathBuf) -> bool {
        let old = std::mem::take(&mut self.mark);
        let looked = tokio::task::spawn_blocking(move || {
            let mut mark = Mark::new();
            collect(&path, 0, &mut mark);
            let events = (mark != old).then(|| read(&mark));
            (mark, events)
        });
        let Ok((mark, events)) = looked.await else {
            return false;
        };
        self.mark = mark;
        let has_changed = events.is_some();
        self.events = events.unwrap_or_else(|| std::mem::take(&mut self.events));
        has_changed
    }

    async fn fetch(&mut self, address: &str, tell: &Tell) -> bool {
        let now = Instant::now();
        if self.due.is_some_and(|due| due > now) {
            return false;
        }
        let is_first = self.due.is_none();
        let text = match fetch(address).await {
            Ok(text) => text,
            Err(error) => {
                self.due = Some(now + FETCH_AGAIN);
                if is_first {
                    let error = error.replace(address, tr!("the address"));
                    tell.tell(Event::Problem(tr!("A calendar is not loaded: {}", error)));
                }
                return false;
            }
        };
        self.due = Some(now + FETCH);
        let read = tokio::task::spawn_blocking(move || events::read(&text));
        let Ok(events) = read.await else { return false };
        let has_changed = events != self.events;
        self.events = events;
        has_changed
    }
}

pub async fn run(tell: Tell, mut orders: UnboundedReceiver<Vec<String>>) {
    let mut sources: BTreeMap<String, Source> = BTreeMap::new();
    let mut has_changed = false;
    loop {
        for (name, source) in &mut sources {
            has_changed |= source.load(name, &tell).await;
        }
        if has_changed {
            let events = sources.values().flat_map(|source| source.events.clone());
            tell.tell(Event::Events(events.collect()));
            has_changed = false;
        }
        let order = if sources.is_empty() {
            orders.recv().await
        } else {
            match timeout_at(Instant::now() + LOOK, orders.recv()).await {
                Ok(order) => order,
                Err(_) => continue,
            }
        };
        let Some(wanted) = order else { return };
        let count = sources.len();
        sources.retain(|name, _| wanted.contains(name));
        has_changed = count != sources.len();
        for name in wanted {
            sources.entry(name).or_default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_addresses_are_fetched() {
        assert_eq!(
            address("webcal://a.org/b.ics?k=1").as_deref(),
            Some("https://a.org/b.ics?k=1")
        );
        assert_eq!(address("https://a/").as_deref(), Some("https://a/"));
        for wrong in [
            "http://a",
            "~/calendars",
            "https://a\"\noutput = \"b",
            "file:///a",
        ] {
            assert_eq!(address(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn folders_of_calendars_are_read_again_when_they_change() {
        let folder = tempfile::tempdir().unwrap();
        let event = "BEGIN:VEVENT\nUID:1\nDTSTART:20260101T100000\nEND:VEVENT\n";
        std::fs::create_dir(folder.path().join("work")).unwrap();
        std::fs::write(folder.path().join("work/a.ics"), event).unwrap();
        std::fs::write(folder.path().join("notes.txt"), event).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut source = Source::default();
        let path = folder.path().to_owned();
        assert!(runtime.block_on(source.look(path.clone())));
        assert_eq!(source.events.len(), 1);
        assert!(!runtime.block_on(source.look(path.clone())));
        assert_eq!(source.events.len(), 1);
        std::fs::write(folder.path().join("b.ICS"), event).unwrap();
        assert!(runtime.block_on(source.look(path)));
        assert_eq!(source.events.len(), 2);
        let file = folder.path().join("notes.txt");
        assert!(runtime.block_on(Source::default().look(file)));
    }
}
