use crate::calc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use zestshell_common::apps;
use zestshell_common::{files, hyprland, process};
use zestshell_ui::Icon;

pub const ROWS: usize = 8;
const MOST_USED: u32 = 1000;
const MOST_COPIES: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Apps,
    Windows,
    Run,
    Clipboard,
    Ask,
}

impl Mode {
    pub const TABS: [Self; 4] = [Self::Apps, Self::Windows, Self::Run, Self::Clipboard];

    pub fn title(self) -> &'static str {
        match self {
            Self::Apps => "Apps",
            Self::Windows => "Windows",
            Self::Run => "Run",
            Self::Clipboard => "Clipboard",
            Self::Ask => "Choose",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::TABS
            .into_iter()
            .find(|mode| mode.title().eq_ignore_ascii_case(name))
    }

    pub fn other(self, step: i32) -> Self {
        let count = Self::TABS.len() as i32;
        let at = Self::TABS.iter().position(|mode| *mode == self);
        at.map_or(self, |at| {
            Self::TABS[(at as i32 + step).rem_euclid(count) as usize]
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Sign {
    None,
    Named(String),
    Window(String),
    Drawn(Icon),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Start(String),
    Window(String),
    Copied(String),
    Copy(String),
    Answer(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub title: String,
    pub detail: String,
    pub sign: Sign,
    pub action: Action,
    words: String,
    key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub prompt: String,
    pub message: String,
    pub choices: Vec<String>,
    pub chosen: usize,
    pub by_number: bool,
    pub only_choices: bool,
}

pub struct Launcher {
    pub mode: Mode,
    pub query: String,
    pub prompt: String,
    pub message: String,
    pub chosen: usize,
    pub first: usize,
    pub sum: Option<String>,
    items: Vec<Item>,
    found: Vec<usize>,
    used: BTreeMap<String, u32>,
    question: Option<Question>,
}

fn used_file() -> PathBuf {
    files::state().join("used.json")
}

fn start_of_word(text: &str, part: &str) -> bool {
    text.match_indices(part).any(|(at, _)| {
        text[..at]
            .chars()
            .next_back()
            .is_none_or(|before| !before.is_alphanumeric())
    })
}

fn initials(text: &str) -> String {
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter_map(|word| word.chars().next())
        .collect()
}

fn in_order(text: &str, part: &str) -> bool {
    let mut letters = text.chars();
    part.chars()
        .all(|wanted| letters.any(|letter| letter == wanted))
}

pub fn rank(query: &[String], title: &str, words: &str) -> Option<i32> {
    let title = title.to_lowercase();
    let mut total = 0;
    for part in query {
        total += if title == *part {
            200
        } else if title.starts_with(part.as_str()) {
            120
        } else if start_of_word(&title, part) {
            90
        } else if part.chars().count() > 1 && initials(&title).starts_with(part.as_str()) {
            70
        } else if title.contains(part.as_str()) {
            60
        } else if start_of_word(words, part) {
            40
        } else if part.chars().count() > 2 && in_order(&title, part) {
            15
        } else {
            return None;
        };
    }
    Some(total - (title.chars().count() / 8) as i32)
}

fn windows() -> Vec<Item> {
    let mut windows: Vec<crate::desktop::Window> = hyprland::read("clients").unwrap_or_default();
    windows.retain(|window| window.workspace.id != 0 && !window.class.is_empty());
    windows.sort_by_key(|window| if window.age < 0 { i64::MAX } else { window.age });
    if windows.len() > 1 && windows[0].age == 0 {
        windows[..2].swap(0, 1);
    }
    windows
        .into_iter()
        .map(|window| Item {
            words: window.class.to_lowercase(),
            detail: format!("{}  ·  {}", window.class, window.workspace.name),
            title: if window.title.is_empty() {
                window.class.clone()
            } else {
                window.title
            },
            sign: Sign::Window(window.class),
            action: Action::Window(window.address),
            key: String::new(),
        })
        .collect()
}

fn programs() -> Vec<Item> {
    let mut names: Vec<String> = std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .map(|name| Item {
            action: Action::Start(process::quote(&name)),
            key: format!("run {name}"),
            title: name,
            detail: String::new(),
            sign: Sign::Drawn(Icon::Terminal),
            words: String::new(),
        })
        .collect()
}

fn copies() -> Vec<Item> {
    let Ok(list) = process::output("cliphist", &["list"]) else {
        return Vec::new();
    };
    list.lines()
        .take(MOST_COPIES)
        .filter_map(|line| {
            let (id, text) = line.split_once('\t')?;
            let image = text
                .strip_prefix("[[ binary data ")
                .and_then(|rest| rest.strip_suffix(" ]]"));
            Some(Item {
                title: image.map_or_else(
                    || text.trim().chars().take(200).collect(),
                    |image| format!("Image, {image}"),
                ),
                detail: String::new(),
                sign: Sign::Drawn(if image.is_some() {
                    Icon::Image
                } else {
                    Icon::Clipboard
                }),
                action: Action::Copied(id.to_owned()),
                words: String::new(),
                key: String::new(),
            })
        })
        .collect()
}

fn installed(terminal: &str) -> Vec<Item> {
    apps::load_all()
        .into_iter()
        .map(|app| Item {
            action: Action::Start(app.command(terminal)),
            title: app.name,
            detail: app.detail,
            sign: Sign::Named(app.icon),
            words: app.words,
            key: app.id,
        })
        .collect()
}

fn choices(question: &Question) -> Vec<Item> {
    question
        .choices
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let (title, extra) = line.split_once('\0').unwrap_or((line, ""));
            let mut parts = extra.split('\u{1f}');
            let (mut sign, mut words) = (Sign::None, String::new());
            while let (Some(key), Some(value)) = (parts.next(), parts.next()) {
                match key {
                    "icon" => sign = Sign::Named(value.to_owned()),
                    "meta" => words = value.to_lowercase(),
                    _ => {}
                }
            }
            Item {
                title: title.to_owned(),
                detail: String::new(),
                sign,
                action: Action::Answer(at),
                words,
                key: String::new(),
            }
        })
        .collect()
}

impl Launcher {
    pub fn open(mode: Mode, terminal: &str) -> Self {
        let used = std::fs::read(used_file())
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        let mut launcher = Self {
            mode,
            query: String::new(),
            prompt: "Search".into(),
            message: String::new(),
            chosen: 0,
            first: 0,
            sum: None,
            items: Vec::new(),
            found: Vec::new(),
            used,
            question: None,
        };
        launcher.fill(mode, terminal);
        launcher
    }

    pub fn ask(question: Question) -> Self {
        let mut launcher = Self {
            mode: Mode::Ask,
            query: String::new(),
            prompt: question.prompt.clone(),
            message: question.message.clone(),
            chosen: 0,
            first: 0,
            sum: None,
            items: choices(&question),
            found: Vec::new(),
            used: BTreeMap::new(),
            question: None,
        };
        launcher.search();
        launcher.choose(question.chosen);
        launcher.question = Some(question);
        launcher
    }

    pub fn fill(&mut self, mode: Mode, terminal: &str) {
        self.mode = mode;
        self.items = match mode {
            Mode::Apps => installed(terminal),
            Mode::Windows => windows(),
            Mode::Run => programs(),
            Mode::Clipboard => copies(),
            Mode::Ask => Vec::new(),
        };
        self.search();
    }

    pub fn search(&mut self) {
        let query: Vec<String> = self
            .query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let used = |item: &Item| self.used.get(&item.key).copied().unwrap_or(0) as i32;
        let mut ranked: Vec<(i32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(at, item)| {
                let rank = rank(&query, &item.title, &item.words)?;
                Some((rank + used(item).min(40), at))
            })
            .collect();
        let keeps_order = matches!(self.mode, Mode::Ask | Mode::Clipboard);
        if !(keeps_order || self.mode == Mode::Windows && query.is_empty()) {
            ranked.sort_by_key(|(rank, at)| (-rank, *at));
        }
        self.found = ranked.into_iter().map(|(_, at)| at).collect();
        self.sum = (self.mode == Mode::Apps)
            .then(|| calc::result(&self.query))
            .flatten();
        self.chosen = 0;
        self.first = 0;
    }

    pub fn len(&self) -> usize {
        self.found.len()
    }

    pub fn shown(&self) -> impl Iterator<Item = (usize, &Item)> {
        self.found
            .iter()
            .enumerate()
            .skip(self.first)
            .take(ROWS)
            .map(|(place, at)| (place, &self.items[*at]))
    }

    pub fn choose(&mut self, place: usize) {
        self.chosen = place.min(self.found.len().saturating_sub(1));
        self.first = self
            .first
            .min(self.chosen)
            .max((self.chosen + 1).saturating_sub(ROWS));
    }

    pub fn step(&mut self, by: i32) {
        let count = self.found.len() as i32;
        if count > 0 {
            let next = self.chosen as i32 + by;
            let next = if by.abs() == 1 {
                next.rem_euclid(count)
            } else {
                next.clamp(0, count - 1)
            };
            self.choose(next as usize);
        }
    }

    pub fn scroll(&mut self, by: i32) {
        let most = self.found.len().saturating_sub(ROWS) as i32;
        self.first = (self.first as i32 + by).clamp(0, most) as usize;
        let last = (self.first + ROWS).min(self.found.len()).saturating_sub(1);
        self.chosen = self.chosen.clamp(self.first, last.max(self.first));
    }

    pub fn action(&self) -> Option<Action> {
        if let Some(sum) = &self.sum {
            return Some(Action::Copy(sum.clone()));
        }
        match self.found.get(self.chosen) {
            Some(at) => Some(self.items[*at].action.clone()),
            None if self.mode == Mode::Run && !self.query.trim().is_empty() => {
                Some(Action::Start(self.query.trim().to_owned()))
            }
            None => None,
        }
    }

    pub fn answer(&self, whole_query: bool) -> Option<String> {
        let question = self.question.as_ref()?;
        let at = self.found.get(self.chosen).filter(|_| !whole_query);
        match at {
            Some(at) if question.by_number => Some(at.to_string()),
            Some(at) => Some(self.items[*at].title.clone()),
            None if question.only_choices => None,
            None if question.by_number => Some("-1".into()),
            None => Some(self.query.clone()),
        }
    }

    pub fn window(&self) -> Option<&str> {
        match &self.items[*self.found.get(self.chosen)?].action {
            Action::Window(address) => Some(address),
            _ => None,
        }
    }

    pub fn remove(&mut self) {
        if let Some(at) = self.found.get(self.chosen).copied() {
            let chosen = self.chosen;
            self.items.remove(at);
            self.search();
            self.choose(chosen);
        }
    }

    pub fn total(&self) -> usize {
        self.items.len()
    }

    pub fn count(&mut self) {
        let Some(at) = self.found.get(self.chosen) else {
            return;
        };
        let key = &self.items[*at].key;
        if key.is_empty() {
            return;
        }
        let times = self.used.entry(key.clone()).or_insert(0);
        *times += 1;
        if *times > MOST_USED {
            for times in self.used.values_mut() {
                *times /= 2;
            }
        }
        if let Ok(text) = serde_json::to_string(&self.used)
            && let Err(error) = files::replace(Path::new(&used_file()), &text)
        {
            eprintln!("zestshell: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranked(query: &str, titles: &[&str]) -> Vec<String> {
        let query: Vec<String> = query.split(' ').map(str::to_owned).collect();
        let mut found: Vec<(i32, &str)> = titles
            .iter()
            .filter_map(|title| Some((rank(&query, title, "")?, *title)))
            .collect();
        found.sort_by_key(|(rank, _)| -rank);
        found.into_iter().map(|(_, title)| title.into()).collect()
    }

    #[test]
    fn better_matches_come_first() {
        let titles = ["Barcode", "Visual Studio Code", "Code", "Codecs", "Files"];
        assert_eq!(
            ranked("code", &titles),
            ["Code", "Codecs", "Visual Studio Code", "Barcode"]
        );
        assert_eq!(ranked("vsc", &titles), ["Visual Studio Code"]);
        assert_eq!(ranked("studio vis", &titles), ["Visual Studio Code"]);
        assert!(ranked("xyz", &titles).is_empty());
    }

    fn question(count: usize) -> Question {
        Question {
            choices: (0..count).map(|at| format!("line {at}")).collect(),
            ..Question::default()
        }
    }

    #[test]
    fn the_chosen_row_stays_in_view() {
        let mut launcher = Launcher::ask(Question {
            chosen: 15,
            ..question(20)
        });
        assert_eq!((launcher.chosen, launcher.first), (15, 8));
        launcher.step(5);
        assert_eq!((launcher.chosen, launcher.first), (19, 12));
        launcher.step(1);
        assert_eq!((launcher.chosen, launcher.first), (0, 0));
        launcher.scroll(3);
        assert_eq!((launcher.chosen, launcher.first), (3, 3));
        assert_eq!(launcher.shown().count(), ROWS);
        let mut empty = Launcher::ask(question(0));
        empty.step(1);
        empty.scroll(1);
        assert_eq!(empty.action(), None);
    }

    #[test]
    fn questions_are_answered_by_text_or_number() {
        let mut launcher = Launcher::ask(Question {
            choices: vec![
                "one\0icon\u{1f}/a.png\u{1f}meta\u{1f}first".into(),
                "two".into(),
            ],
            ..Question::default()
        });
        assert_eq!(launcher.answer(false).as_deref(), Some("one"));
        launcher.query = "first".into();
        launcher.search();
        assert_eq!(launcher.len(), 1);
        launcher.query = "other".into();
        launcher.search();
        assert_eq!(launcher.answer(false).as_deref(), Some("other"));
        let numbered = Launcher::ask(Question {
            by_number: true,
            chosen: 2,
            ..question(4)
        });
        assert_eq!(numbered.answer(false).as_deref(), Some("2"));
        let strict = Launcher::ask(Question {
            only_choices: true,
            ..question(0)
        });
        assert_eq!(strict.answer(false), None);
    }
}
