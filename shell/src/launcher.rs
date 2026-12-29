use crate::calc;
use crate::services::find::Found;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use zestshell_common::apps;
use zestshell_common::{files, hyprland, process};
use zestshell_common::{lang, tr};
use zestshell_ui::{Icon, Picture};

pub const ROWS: usize = 8;
pub const EMOJI_COLUMNS: usize = 11;
pub const EMOJI_ROWS: usize = 7;
const EMOJI: &str = include_str!("../data/emoji.txt");
const MOST_USED: u32 = 1000;
const MOST_COPIES: usize = 400;
const MOST_PICTURES: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Apps,
    Windows,
    Files,
    Clipboard,
    Emoji,
    Run,
    Ask,
}

impl Mode {
    pub const TABS: [Self; 6] = [
        Self::Apps,
        Self::Windows,
        Self::Files,
        Self::Clipboard,
        Self::Emoji,
        Self::Run,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Apps => tr!("Apps"),
            Self::Windows => tr!("Windows"),
            Self::Files => tr!("Files"),
            Self::Emoji => tr!("Emoji"),
            Self::Run => tr!("Run"),
            Self::Clipboard => tr!("Clipboard"),
            Self::Ask => tr!("Choose"),
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        let mode = match name.to_ascii_lowercase().as_str() {
            "apps" => Self::Apps,
            "windows" => Self::Windows,
            "files" => Self::Files,
            "clipboard" => Self::Clipboard,
            "emoji" => Self::Emoji,
            "run" => Self::Run,
            _ => return None,
        };
        Some(mode)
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
    Copy(String),
    Emoji(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Start(String),
    Window(String),
    Copied(String),
    Copy(String),
    Open(PathBuf),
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
    needs_query: bool,
}

impl Item {
    fn new(title: String, sign: Sign, action: Action) -> Self {
        Self {
            title,
            detail: String::new(),
            sign,
            action,
            words: String::new(),
            key: String::new(),
            needs_query: false,
        }
    }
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
    pub pictures: BTreeMap<String, Picture>,
    pub is_looking: bool,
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
    listed(hyprland::read("clients").unwrap_or_default())
}

fn listed(mut windows: Vec<crate::desktop::Window>) -> Vec<Item> {
    let is_open = |window: &crate::desktop::Window| window.workspace.id != 0 || window.is_aside;
    windows.retain(|window| is_open(window) && !window.class.is_empty());
    windows.sort_by_key(|window| if window.age < 0 { i64::MAX } else { window.age });
    if windows.len() > 1 && windows[0].age == 0 {
        windows[..2].swap(0, 1);
    }
    windows
        .into_iter()
        .map(|window| {
            let title = if window.title.is_empty() {
                window.class.clone()
            } else {
                window.title
            };
            let sign = Sign::Window(window.class.clone());
            let place = if window.is_aside {
                tr!("Put aside")
            } else {
                &window.workspace.name
            };
            Item {
                words: window.class.to_lowercase(),
                detail: format!("{}  ·  {place}", window.class),
                ..Item::new(title, sign, Action::Window(window.address))
            }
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
        .map(|name| {
            let action = Action::Start(process::quote(&name));
            Item {
                key: format!("run {name}"),
                ..Item::new(name, Sign::Drawn(Icon::Terminal), action)
            }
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
            let title = image.map_or_else(
                || text.trim().chars().take(200).collect(),
                |image| tr!("Image, {}", image),
            );
            let sign = if image.is_some() {
                Sign::Copy(id.to_owned())
            } else {
                Sign::Drawn(Icon::Clipboard)
            };
            Some(Item::new(title, sign, Action::Copied(id.to_owned())))
        })
        .collect()
}

fn emoji() -> Vec<Item> {
    EMOJI
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let (emoji, name) = (parts.next()?, parts.next()?);
            let (sign, action) = (Sign::Emoji(emoji.into()), Action::Copy(emoji.into()));
            Some(Item {
                words: parts.next().unwrap_or_default().to_owned(),
                key: format!("emoji {emoji}"),
                ..Item::new(name.to_owned(), sign, action)
            })
        })
        .collect()
}

fn kind(file: &Found) -> Icon {
    let ending = file.path.extension().and_then(|ending| ending.to_str());
    match ending.unwrap_or_default().to_lowercase().as_str() {
        _ if file.is_folder => Icon::Folder,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "jxl" | "heic" => Icon::Image,
        "mp4" | "mkv" | "webm" | "mov" | "avi" => Icon::Video,
        "mp3" | "ogg" | "opus" | "flac" | "wav" | "m4a" => Icon::Music,
        _ => Icon::File,
    }
}

fn short(path: &Path) -> String {
    match path.strip_prefix(files::home()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn found(file: Found) -> Item {
    let name = file.path.file_name().unwrap_or(file.path.as_os_str());
    Item {
        detail: file.path.parent().map(short).unwrap_or_default(),
        ..Item::new(
            name.to_string_lossy().into_owned(),
            Sign::Drawn(kind(&file)),
            Action::Open(file.path),
        )
    }
}

fn installed(terminal: &str) -> Vec<Item> {
    let mut items = Vec::new();
    for app in apps::load_all() {
        for act in &app.actions {
            let icon = if act.icon.is_empty() {
                &app.icon
            } else {
                &act.icon
            };
            let action = Action::Start(app.act(act, terminal));
            items.push(Item {
                detail: app.name.clone(),
                words: app.name.to_lowercase(),
                key: format!("{} {}", app.id, act.id),
                needs_query: true,
                ..Item::new(act.name.clone(), Sign::Named(icon.clone()), action)
            });
        }
        let action = Action::Start(app.command(terminal));
        items.push(Item {
            detail: app.detail,
            words: app.words,
            key: app.id,
            ..Item::new(app.name, Sign::Named(app.icon), action)
        });
    }
    items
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
                words,
                ..Item::new(title.to_owned(), sign, Action::Answer(at))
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
            prompt: tr!("Search").into(),
            message: String::new(),
            chosen: 0,
            first: 0,
            sum: None,
            pictures: BTreeMap::new(),
            is_looking: false,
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
            prompt: lang::known(&question.prompt).map_or(question.prompt.clone(), str::to_owned),
            message: question.message.clone(),
            chosen: 0,
            first: 0,
            sum: None,
            pictures: BTreeMap::new(),
            is_looking: false,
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
            Mode::Emoji => emoji(),
            Mode::Files | Mode::Ask => Vec::new(),
        };
        self.pictures.clear();
        self.is_looking = mode == Mode::Files;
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
                if item.needs_query && query.is_empty() {
                    return None;
                }
                if self.mode == Mode::Files {
                    return Some((0, at));
                }
                let rank = match rank(&query, &item.title, &item.words)? {
                    _ if self.mode == Mode::Emoji && query.is_empty() => 0,
                    rank if item.needs_query => rank - 45,
                    rank => rank,
                };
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

    pub fn use_files(&mut self, files: Vec<Found>, is_all: bool) {
        self.items = files.into_iter().map(found).collect();
        self.is_looking = !is_all;
        let (chosen, first) = (self.chosen, self.first);
        self.search();
        self.first = first;
        self.choose(chosen);
    }

    pub fn images(&self) -> Vec<String> {
        let images = self.items.iter().filter_map(|item| match &item.sign {
            Sign::Copy(id) => Some(id.clone()),
            _ => None,
        });
        images.take(MOST_PICTURES).collect()
    }

    pub fn columns(&self) -> usize {
        if self.mode == Mode::Emoji {
            EMOJI_COLUMNS
        } else {
            1
        }
    }

    fn rows(&self) -> usize {
        if self.mode == Mode::Emoji {
            EMOJI_ROWS
        } else {
            ROWS
        }
    }

    pub fn chosen_title(&self) -> &str {
        let at = self.found.get(self.chosen);
        at.map_or("", |at| self.items[*at].title.as_str())
    }

    pub fn len(&self) -> usize {
        self.found.len()
    }

    pub fn shown(&self) -> impl Iterator<Item = (usize, &Item)> {
        self.found
            .iter()
            .enumerate()
            .skip(self.first)
            .take(self.rows() * self.columns())
            .map(|(place, at)| (place, &self.items[*at]))
    }

    pub fn choose(&mut self, place: usize) {
        let columns = self.columns();
        self.chosen = place.min(self.found.len().saturating_sub(1));
        let row = self.chosen / columns;
        let first = (self.first / columns)
            .min(row)
            .max((row + 1).saturating_sub(self.rows()));
        self.first = first * columns;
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

    pub fn step_down(&mut self, rows: i32) {
        self.step(rows * self.columns() as i32);
    }

    pub fn page(&mut self, pages: i32) {
        self.step_down(pages * self.rows() as i32);
    }

    pub fn scroll(&mut self, by: i32) {
        let (rows, columns) = (self.rows(), self.columns());
        let most = self.found.len().div_ceil(columns).saturating_sub(rows) as i32;
        let first = ((self.first / columns) as i32 + by).clamp(0, most) as usize;
        self.first = first * columns;
        let last = (self.first + rows * columns)
            .min(self.found.len())
            .saturating_sub(1);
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

    pub fn copy(&self) -> Option<&str> {
        match &self.items[*self.found.get(self.chosen)?].action {
            Action::Copied(id) => Some(id),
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
    use crate::desktop::{Named, Window};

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
    fn a_window_that_is_put_aside_is_listed() {
        let window = |class: &str, workspace: i64, is_aside: bool, age: i64| Window {
            class: class.into(),
            title: class.into(),
            workspace: Named {
                id: workspace,
                name: workspace.to_string(),
            },
            is_aside,
            age,
            ..Window::default()
        };
        let items = listed(vec![
            window("notes", 0, true, 2),
            window("mail", 0, false, 1),
            window("editor", 3, false, 0),
        ]);
        let details: Vec<&str> = items.iter().map(|item| item.detail.as_str()).collect();
        assert_eq!(details, ["notes  ·  Put aside", "editor  ·  3"]);
    }

    #[test]
    fn every_tab_has_a_word_for_the_command() {
        let words = ["apps", "windows", "files", "clipboard", "emoji", "run"];
        assert_eq!(words.map(Mode::named), Mode::TABS.map(Some));
        assert_eq!(Mode::named("Files"), Some(Mode::Files));
        assert_eq!(Mode::named("choose"), None);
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

    fn opened(mode: Mode, items: Vec<Item>) -> Launcher {
        let mut launcher = Launcher::ask(question(0));
        launcher.question = None;
        launcher.mode = mode;
        launcher.items = items;
        launcher.search();
        launcher
    }

    #[test]
    fn emoji_are_found_by_their_words() {
        let mut launcher = opened(Mode::Emoji, emoji());
        assert!(launcher.len() > 1800);
        assert_eq!(launcher.action(), Some(Action::Copy("😀".into())));
        for (query, emoji) in [("pizza", "🍕"), ("lol joy", "😂"), ("red heart", "❤️")] {
            launcher.query = query.into();
            launcher.search();
            assert_eq!(
                launcher.action(),
                Some(Action::Copy(emoji.into())),
                "{query}"
            );
        }
    }

    #[test]
    fn emoji_are_chosen_in_rows() {
        let mut launcher = opened(Mode::Emoji, emoji());
        let shown = EMOJI_ROWS * EMOJI_COLUMNS;
        assert_eq!(launcher.shown().count(), shown);
        launcher.step(3);
        launcher.step_down(EMOJI_ROWS as i32);
        assert_eq!(launcher.chosen, shown + 3);
        assert_eq!(launcher.first, EMOJI_COLUMNS);
        launcher.scroll(2);
        assert_eq!(launcher.first, 3 * EMOJI_COLUMNS);
        launcher.step_down(-100);
        assert_eq!((launcher.chosen, launcher.first), (0, 0));
        launcher.choose(usize::MAX);
        assert_eq!(launcher.chosen, launcher.len() - 1);
        assert_eq!(launcher.first % EMOJI_COLUMNS, 0);
    }

    #[test]
    fn actions_of_apps_need_a_query() {
        let app = |title: &str, words: &str| Item {
            words: words.into(),
            ..Item::new(title.into(), Sign::None, Action::Start(title.into()))
        };
        let act = Item {
            needs_query: true,
            ..app("New private window", "firefox")
        };
        let mut launcher = opened(Mode::Apps, vec![act, app("Firefox", "web")]);
        assert_eq!(launcher.len(), 1);
        launcher.query = "fire".into();
        launcher.search();
        assert_eq!(launcher.len(), 2);
        assert_eq!(launcher.chosen_title(), "Firefox");
        launcher.query = "private".into();
        launcher.search();
        assert_eq!(launcher.chosen_title(), "New private window");
    }

    #[test]
    fn files_keep_the_order_of_the_search() {
        let mut launcher = opened(Mode::Files, Vec::new());
        launcher.query = "anything".into();
        let file = |path: &str| Found {
            path: path.into(),
            is_folder: false,
        };
        launcher.use_files(vec![file("/b/two.png"), file("/a/one")], false);
        assert!(launcher.is_looking);
        launcher.step(1);
        launcher.use_files(vec![file("/b/two.png"), file("/a/one")], true);
        assert_eq!((launcher.chosen, launcher.is_looking), (1, false));
        assert_eq!(launcher.action(), Some(Action::Open("/a/one".into())));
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
