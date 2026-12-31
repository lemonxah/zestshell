use crate::launcher::rank;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use zestshell_common::apps::{self, App};
use zestshell_common::{hyprland, tr};

pub const ROWS: usize = 15;
const HELD: [(u32, &str); 4] = [(64, "Super"), (4, "Ctrl"), (8, "Alt"), (1, "Shift")];
const ARROWS: [(&str, &str); 4] = [("left", "←"), ("right", "→"), ("up", "↑"), ("down", "↓")];
const SERIES: [&str; 5] = [
    "workspace-",
    "move-to-workspace-",
    "focus-",
    "move-",
    "join-",
];
const GOOD: i32 = 30;
const EXACT: i32 = 500;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Programs,
    Windows,
    Workspaces,
    Tabs,
    Screen,
    Sound,
    Shell,
    Session,
    Other,
    App(String),
    Launcher,
    Capture,
}

impl Kind {
    fn title(&self) -> &str {
        match self {
            Self::Programs => tr!("Programs"),
            Self::Windows => tr!("Windows"),
            Self::Workspaces => tr!("Workspaces"),
            Self::Tabs => tr!("Tabs"),
            Self::Screen => tr!("Screen"),
            Self::Sound => tr!("Sound and media"),
            Self::Shell => tr!("Shell"),
            Self::Session => tr!("Session"),
            Self::Other => tr!("Other"),
            Self::App(name) => name,
            Self::Launcher => tr!("In the launcher"),
            Self::Capture => tr!("While choosing a part of the screen"),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Bind {
    modmask: u32,
    key: String,
    keycode: u32,
    submap: String,
    dispatcher: String,
    arg: String,
    description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shortcut {
    pub title: String,
    pub keys: Vec<String>,
    others: Vec<String>,
    typed: String,
    words: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Group {
    kind: Kind,
    shortcuts: Vec<Shortcut>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Title(usize),
    Shortcut(usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown<'a> {
    Title(&'a str),
    Shortcut(&'a Shortcut),
}

#[derive(Default)]
pub struct Shortcuts {
    pub query: String,
    pub first: usize,
    groups: Vec<Group>,
    columns: [Vec<Line>; 2],
}

fn lower(text: &str) -> String {
    text.to_lowercase()
}

fn cap(key: &str) -> String {
    let name = lower(key);
    if let Some((_, arrow)) = ARROWS.iter().find(|(word, _)| *word == name) {
        return (*arrow).to_owned();
    }
    let known = match name.as_str() {
        "return" | "kp_enter" | "enter" => tr!("Enter"),
        "escape" => "Esc",
        "space" => tr!("Space bar"),
        "delete" => tr!("Delete"),
        "print" => tr!("Print"),
        "backspace" => "Backspace",
        "prior" | "page_up" => "Page Up",
        "next" | "page_down" => "Page Down",
        "grave" => "`",
        "minus" => "-",
        "equal" => "=",
        "plus" => "+",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "apostrophe" => "'",
        "bracketleft" => "[",
        "bracketright" => "]",
        "mouse:272" => tr!("Left button"),
        "mouse:273" => tr!("Right button"),
        "mouse:274" => tr!("Middle button"),
        "mouse_up" | "mouse_down" | "mouse_wheel" => tr!("Wheel"),
        "xf86audioraisevolume" => tr!("Volume up"),
        "xf86audiolowervolume" => tr!("Volume down"),
        "xf86audiomute" => tr!("Mute"),
        "xf86audiomicmute" => tr!("Microphone mute"),
        "xf86audioplay" => tr!("Play"),
        "xf86audiopause" => tr!("Pause"),
        "xf86audionext" => tr!("Next"),
        "xf86audioprev" => tr!("Previous"),
        "xf86audiostop" => tr!("Stop"),
        "xf86monbrightnessup" => tr!("Brightness up"),
        "xf86monbrightnessdown" => tr!("Brightness down"),
        _ => {
            let plain = key.strip_prefix("XF86").unwrap_or(key);
            let mut letters = plain.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            return first.chain(letters).collect();
        }
    };
    known.to_owned()
}

fn sentence(name: &str) -> String {
    let words = name.replace(['-', '_'], " ");
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn step(words: &[&str]) -> Option<String> {
    let all = lower(&words.join(" "));
    let last = all.split(' ').next_back()?;
    let what = if all.contains("source") {
        "microphone"
    } else {
        "volume"
    };
    let is_amount = last
        .chars()
        .all(|letter| letter.is_ascii_digit() || "+-%.".contains(letter));
    let way = match last {
        _ if all.contains("mute") => "mute",
        _ if is_amount && last.contains('+') => "up",
        _ if is_amount && last.contains('-') => "down",
        _ => return None,
    };
    Some(format!("zestshell {what} {way}"))
}

fn plain(command: &str) -> String {
    let command = match command.rsplit_once("&&") {
        Some((before, rest)) if before.contains(" confirm ") => rest,
        _ => command,
    };
    let mut words: Vec<&str> = command.split_whitespace().collect();
    if let Some(first) = words.first_mut() {
        *first = first.rsplit('/').next().unwrap_or_default();
    }
    match words.as_slice() {
        ["zestshell" | "zsctl", rest @ ..] => format!("zestshell {}", rest.join(" ")),
        ["zwmctl", "dispatch", action @ ..] => action.join(" "),
        ["playerctl", rest @ ..] => format!("zestshell media {}", rest.join(" ")),
        ["zestlogin", "lock", ..] | ["loginctl", "lock-session"] | ["hyprlock", ..] => {
            "zestshell lock".into()
        }
        ["wpctl" | "pactl" | "zbctl", rest @ ..] => step(rest).unwrap_or_else(|| words.join(" ")),
        [
            "bash" | "sh" | "zsh" | "python" | "python3",
            script,
            rest @ ..,
        ] if !script.starts_with('-') => {
            let script = script.rsplit('/').next().unwrap_or(script);
            [&[script], rest].concat().join(" ")
        }
        _ => words.join(" "),
    }
}

struct Entry {
    bind: Bind,
    action: String,
    caps: String,
    others: Vec<String>,
}

impl Entry {
    fn new(bind: Bind) -> Self {
        let caps = if bind.key.is_empty() {
            bind.keycode.to_string()
        } else {
            cap(&bind.key)
        };
        Self {
            action: bind.action(),
            caps,
            others: Vec::new(),
            bind,
        }
    }

    fn family(&self) -> Option<((&'static str, u32), &str)> {
        let bind = &self.bind;
        let (prefix, end) = SERIES
            .into_iter()
            .find_map(|prefix| Some((prefix, self.action.strip_prefix(prefix)?)))?;
        let is_natural = bind.description.is_empty() && bind.key.eq_ignore_ascii_case(end);
        is_natural.then_some(((prefix, bind.modmask), end))
    }
}

impl Bind {
    fn towards(&self, what: &str) -> String {
        let way = match self.arg.as_str() {
            "l" => "left",
            "r" => "right",
            "u" | "t" => "up",
            "d" | "b" => "down",
            other => other,
        };
        format!("{what}-{way}")
    }

    fn numbered(&self, what: &str, command: &str) -> String {
        let arg = self.arg.as_str();
        if arg.parse::<u32>().is_ok() {
            return format!("{what}-{arg}");
        }
        match arg.trim_start_matches(['e', 'm', 'r']) {
            "+1" => format!("zestshell {command} next"),
            "-1" => format!("zestshell {command} previous"),
            _ => format!("{what} {arg}"),
        }
    }

    fn action(&self) -> String {
        match (self.dispatcher.as_str(), self.arg.as_str()) {
            ("exec", command) => plain(command),
            ("killactive", _) => "close".into(),
            ("togglefloating", _) => "float".into(),
            ("fullscreen", _) => "fullscreen".into(),
            ("movewindow", _) if self.key.starts_with("mouse") => "drag".into(),
            ("resizewindow", _) => "resize".into(),
            ("movefocus", _) => self.towards("focus"),
            ("movewindow" | "swapwindow", _) => self.towards("move"),
            ("workspace", _) => self.numbered("workspace", "workspace"),
            ("movetoworkspace" | "movetoworkspacesilent", _) => {
                self.numbered("move-to-workspace", "move-to-workspace")
            }
            (name, "") => name.to_owned(),
            (name, arg) => format!("{name} {arg}"),
        }
    }

    fn held(&self) -> impl Iterator<Item = &'static str> {
        let mask = self.modmask;
        let held = HELD.into_iter().filter(move |(bit, _)| mask & bit != 0);
        held.map(|(_, name)| name)
    }
}

fn of_windows(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "close" => (tr!("Close the window"), tr!("quit end program")),
        "fullscreen" => (tr!("Fullscreen on or off"), tr!("whole screen large")),
        "float" => (tr!("Floating on or off"), tr!("free tiled on top")),
        "maximise" => (
            tr!("Maximise the window in stacked mode, or make it smaller"),
            tr!("maximize restore large"),
        ),
        "next-window" => (tr!("Go to the next window"), tr!("switch change focus")),
        "last-window" => (
            tr!("Go to the next tab, or without tabs to the window before"),
            tr!("switch change focus"),
        ),
        "focus" => (
            tr!("Go to the window in that direction"),
            tr!("switch change focus"),
        ),
        "focus-left" => (tr!("Go to the left window"), tr!("switch change focus")),
        "focus-right" => (tr!("Go to the right window"), tr!("switch change focus")),
        "focus-up" => (tr!("Go to the window above"), tr!("switch change focus")),
        "focus-down" => (tr!("Go to the window below"), tr!("switch change focus")),
        "move" => (tr!("Move the window in that direction"), ""),
        "move-left" => (tr!("Move the window left"), ""),
        "move-right" => (tr!("Move the window right"), ""),
        "move-up" => (tr!("Move the window up"), ""),
        "move-down" => (tr!("Move the window down"), ""),
        "drag" => (tr!("Move a window with the mouse"), tr!("drag")),
        "resize" => (
            tr!("Resize a window with the mouse"),
            tr!("size larger smaller"),
        ),
        "turn-split" => (
            tr!("Put two windows beside or below each other"),
            tr!("split rotate direction"),
        ),
        "put-aside" => (tr!("Put the window aside"), tr!("minimise minimize hide")),
        "turn-aside" => (
            tr!("Show or hide the window that was put aside"),
            tr!("minimise minimize restore hidden"),
        ),
        _ => return None,
    };
    Some(known)
}

fn of_workspaces(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "turn-tabbed" => (
            tr!("Tabbed mode of the workspace on or off"),
            tr!("layout tiling style"),
        ),
        "turn-stacked" => (
            tr!("Stacked mode of the workspace on or off"),
            tr!("layout tiling style free windows"),
        ),
        "make-tiled" => (
            tr!("Tiled mode of the workspace, with the layout it had"),
            tr!("layout tiling style"),
        ),
        "next-layout" => (
            tr!("Go to the next layout for tiles"),
            tr!("layout tiling style"),
        ),
        "previous-layout" => (
            tr!("Go to the layout for tiles before"),
            tr!("layout tiling style"),
        ),
        "zestshell workspace next" => (tr!("Go to the next workspace"), tr!("desktop switch")),
        "zestshell workspace previous" => {
            (tr!("Go to the workspace before"), tr!("desktop switch"))
        }
        "zestshell move-to-workspace next" => (
            tr!("Move the window to the next workspace"),
            tr!("desktop send"),
        ),
        "zestshell move-to-workspace previous" => (
            tr!("Move the window to the workspace before"),
            tr!("desktop send"),
        ),
        _ => return None,
    };
    Some(known)
}

fn of_tabs(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "turn-tab" => (
            tr!("Put the window into a tab with the one before, or take it out"),
            tr!("group join"),
        ),
        "next-tab" => (tr!("Go to the next tab"), tr!("switch change focus")),
        "previous-tab" => (tr!("Go to the tab before"), tr!("switch change focus")),
        "join" => (
            tr!("Put the window into a tab with the one in that direction"),
            tr!("group join"),
        ),
        "join-left" => (
            tr!("Put the window into a tab with the left one"),
            tr!("group join"),
        ),
        "join-right" => (
            tr!("Put the window into a tab with the right one"),
            tr!("group join"),
        ),
        "join-up" => (
            tr!("Put the window into a tab with the one above"),
            tr!("group join"),
        ),
        "join-down" => (
            tr!("Put the window into a tab with the one below"),
            tr!("group join"),
        ),
        _ => return None,
    };
    Some(known)
}

fn of_the_screen(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "zestshell screenshot" | "zestshell screenshot region" => (
            tr!("Take a screenshot of a part of the screen"),
            tr!("picture capture copy snip"),
        ),
        "zestshell screenshot monitor" => (
            tr!("Take a screenshot of the monitor"),
            tr!("picture capture copy whole screen"),
        ),
        "zestshell screenshot window" => (
            tr!("Take a screenshot of the window"),
            tr!("picture capture copy"),
        ),
        "zestshell record stop" => (tr!("Stop the recording"), tr!("video film capture")),
        record if record.starts_with("zestshell record ") => {
            (tr!("Record the screen"), tr!("video film capture"))
        }
        "zoom" => (
            tr!("Make the screen larger or smaller"),
            tr!("zoom magnifier"),
        ),
        "zoom-in" => (tr!("Make the screen larger"), tr!("zoom magnifier")),
        "zoom-out" => (tr!("Make the screen smaller"), tr!("zoom magnifier")),
        "zoom-off" => (tr!("Show the whole screen"), tr!("zoom magnifier")),
        "pick-colour" => (tr!("Pick a colour"), tr!("color picker pipette")),
        "zestshell brightness up" => (tr!("Make the monitor brighter"), tr!("brightness light")),
        "zestshell brightness down" => (tr!("Make the monitor darker"), tr!("brightness dim")),
        "zestshell night" => (tr!("Night light on or off"), tr!("warm blue light")),
        "zestshell names" => (tr!("Show the names of the monitors"), ""),
        _ => return None,
    };
    Some(known)
}

fn of_sound(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "zestshell mixer" => (tr!("Open the mixer"), tr!("sound volume mixer")),
        "zestshell volume up" => (tr!("Turn the volume up"), tr!("sound louder")),
        "zestshell volume down" => (tr!("Turn the volume down"), tr!("sound quieter")),
        "zestshell volume mute" => (tr!("Mute the sound"), tr!("volume silent quiet")),
        "zestshell microphone up" => (tr!("Turn the microphone up"), tr!("sound louder")),
        "zestshell microphone down" => (tr!("Turn the microphone down"), tr!("sound quieter")),
        "zestshell microphone mute" => (tr!("Mute the microphone"), tr!("silent talk")),
        "zestshell media play-pause" => (tr!("Play or pause"), tr!("music song video")),
        "zestshell media play" => (tr!("Play"), tr!("music song video")),
        "zestshell media pause" => (tr!("Pause"), tr!("music song video")),
        "zestshell media stop" => (tr!("Stop the player"), tr!("music song video")),
        "zestshell media next" => (tr!("Next song"), tr!("music skip track")),
        "zestshell media previous" => (tr!("Previous song"), tr!("music back track")),
        _ => return None,
    };
    Some(known)
}

fn of_the_shell(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "zestshell launcher" | "zestshell launcher apps" => (
            tr!("Open the launcher"),
            tr!("start program app menu search"),
        ),
        "zestshell launcher windows" => (tr!("Choose an open window"), tr!("switch search list")),
        "zestshell launcher files" => (tr!("Find a file"), tr!("search document folder")),
        "zestshell launcher clipboard" => (
            tr!("Show the clipboard history"),
            tr!("copy paste insert old"),
        ),
        "zestshell launcher emoji" => (tr!("Choose an emoji"), tr!("smiley symbol insert")),
        "zestshell launcher run" => (tr!("Run a command"), tr!("start program")),
        "zestshell wallpapers" => (tr!("Choose a wallpaper"), tr!("background picture")),
        "zestshell wallpaper random" => (tr!("Set another wallpaper"), tr!("background random")),
        "zestshell theme toggle" => (tr!("Dark or light colours"), tr!("theme mode")),
        "zestshell control" => (
            tr!("Open the quick settings"),
            tr!("wifi bluetooth network"),
        ),
        "zestshell calendar" => (tr!("Open the calendar"), tr!("date month events timer")),
        "zestshell notifications" => (tr!("Show the notifications"), tr!("messages")),
        "zestshell quiet" => (tr!("Do not disturb on or off"), tr!("notifications silent")),
        "zestshell bar" => (tr!("Give the keyboard to the bar"), ""),
        "zestshell close" => (tr!("Close the open popup"), ""),
        "zestshell focus-mode" => (tr!("Focus by click or by pointer"), tr!("mouse")),
        "zestshell shortcuts" => (tr!("Show the shortcuts"), tr!("help keys cheatsheet")),
        "zbctl toggle" => (tr!("Show or hide ZestBay"), tr!("sound volume mixer")),
        _ => return None,
    };
    Some(known)
}

fn of_the_session(action: &str) -> Option<(&'static str, &'static str)> {
    let known = match action {
        "zestshell lock" => (tr!("Lock the screen"), tr!("password away")),
        "zestshell power" => (tr!("Open the power menu"), tr!("shut down restart suspend")),
        "zestshell keep-awake" => (tr!("Keep the screen on or not"), tr!("awake sleep")),
        "zwmctl shutdown" => (tr!("Log out"), tr!("end leave exit quit")),
        "zwmctl restart" => (tr!("Restart the window manager"), "zest zestwm"),
        "exit" => (tr!("End the session"), tr!("log out leave exit quit")),
        "shortcuts" => (
            tr!("Take the shortcuts back from a program, or give them to it"),
            tr!("virtual machine remote desktop"),
        ),
        "systemctl suspend" => (tr!("Suspend"), tr!("sleep")),
        "systemctl reboot" => (tr!("Restart"), tr!("computer reboot")),
        "systemctl poweroff" => (tr!("Shut down"), tr!("computer off")),
        _ => return None,
    };
    Some(known)
}

fn known(action: &str) -> Option<(Kind, String, &'static str)> {
    if action == "terminal" {
        let title = tr!("Open a terminal").to_owned();
        return Some((Kind::Programs, title, tr!("console shell command line")));
    }
    for (prefix, is_move) in [("move-to-workspace-", true), ("workspace-", false)] {
        if let Some(number) = action.strip_prefix(prefix) {
            let title = if is_move {
                tr!("Move the window to workspace {}", number)
            } else {
                tr!("Go to workspace {}", number)
            };
            return Some((Kind::Workspaces, title, tr!("desktop switch")));
        }
    }
    [
        (Kind::Windows, of_windows(action)),
        (Kind::Workspaces, of_workspaces(action)),
        (Kind::Tabs, of_tabs(action)),
        (Kind::Screen, of_the_screen(action)),
        (Kind::Sound, of_sound(action)),
        (Kind::Shell, of_the_shell(action)),
        (Kind::Session, of_the_session(action)),
    ]
    .into_iter()
    .find_map(|(kind, found)| found.map(|(title, words)| (kind, title.to_owned(), words)))
}

fn app_title(id: &str, apps: &[App]) -> String {
    apps.iter()
        .find(|app| app.is_of(id))
        .map_or_else(|| sentence(id), |app| app.name.clone())
}

fn started(command: &str, apps: &[App]) -> Option<String> {
    let mut found: Vec<&App> = apps
        .iter()
        .filter(|app| app.program() == command || app.id == command)
        .collect();
    found.sort_by_key(|app| app.id != command);
    found.first().map(|app| tr!("Open {}", app.name))
}

fn described(entry: &Entry, apps: &[App]) -> (Kind, String, &'static str) {
    let (bind, action) = (&entry.bind, entry.action.as_str());
    if bind.dispatcher == "global" {
        let (app, id) = bind.arg.split_once(':').unwrap_or(("", &bind.arg));
        return (Kind::App(app_title(app, apps)), sentence(id), "");
    }
    if let Some(known) = known(action) {
        return known;
    }
    if bind.dispatcher == "exec" {
        let title = started(action, apps).unwrap_or_else(|| action.to_owned());
        return (Kind::Programs, title, "");
    }
    if action.starts_with("__") {
        return (Kind::Other, tr!("Without a description").to_owned(), "");
    }
    (Kind::Other, sentence(action), "")
}

fn caps_of(ends: &[String]) -> Option<String> {
    if ends.len() == ARROWS.len()
        && ARROWS
            .iter()
            .all(|(way, _)| ends.iter().any(|end| end == way))
    {
        return Some(ARROWS.map(|(_, sign)| sign).join(" "));
    }
    let numbers = ends.iter().map(|end| end.parse::<usize>().ok());
    let is_row = numbers.eq((1..=ends.len()).map(Some));
    (is_row && ends.len() > 2).then(|| format!("1–{}", ends.len()))
}

fn merged(entries: Vec<Entry>) -> Vec<Entry> {
    let mut families: BTreeMap<(&str, u32), Vec<String>> = BTreeMap::new();
    for entry in &entries {
        if let Some((family, end)) = entry.family() {
            families.entry(family).or_default().push(end.to_owned());
        }
    }
    let mut done = BTreeSet::new();
    let mut kept = Vec::new();
    for mut entry in entries {
        let family = entry.family().map(|(family, _)| family);
        let ends = family.and_then(|family| families.get(&family));
        let caps = ends.and_then(|ends| caps_of(ends));
        let (Some(family), Some(ends), Some(caps)) = (family, ends, caps) else {
            kept.push(entry);
            continue;
        };
        if done.insert(family) {
            let title = |end: &String| Some(known(&format!("{}{end}", family.0))?.1);
            entry.others = ends.iter().filter_map(title).collect();
            entry.action = if caps.starts_with('1') {
                format!("{}{caps}", family.0)
            } else {
                family.0.trim_end_matches('-').to_owned()
            };
            entry.caps = caps;
            kept.push(entry);
        }
    }
    kept
}

fn own_keys() -> [(Kind, &'static str, &'static str); 8] {
    [
        (Kind::Launcher, "Tab", tr!("Go to the next list")),
        (
            Kind::Launcher,
            "Ctrl+Return",
            tr!("Open the folder of the file"),
        ),
        (
            Kind::Launcher,
            "Delete",
            tr!("Close the window, or remove the copy"),
        ),
        (
            Kind::Capture,
            "Return",
            tr!("Copy the picture, or start the recording"),
        ),
        (Kind::Capture, "Ctrl+S", tr!("Save the picture to a file")),
        (Kind::Capture, "Ctrl+Z", tr!("Take back the last drawing")),
        (
            Kind::Capture,
            "← → ↑ ↓",
            tr!("Move the area by one pixel, with Ctrl by ten"),
        ),
        (
            Kind::Capture,
            "Shift+← → ↑ ↓",
            tr!("Change the size of the area by one pixel, with Ctrl by ten"),
        ),
    ]
}

impl Shortcut {
    fn new(kind: &Kind, title: String, words: &[&str], held: &[&str], caps: String) -> Self {
        let mut keys: Vec<String> = held.iter().map(|name| (*name).to_owned()).collect();
        keys.push(caps);
        let keys_together = keys.join("+");
        let all = [words.join(" "), kind.title().to_owned(), keys_together];
        Self {
            title,
            others: Vec::new(),
            words: lower(&all.join(" ")),
            typed: lower(&keys.join(" ")),
            keys,
        }
    }

    fn of(entry: Entry, apps: &[App]) -> (Kind, Self) {
        let (kind, title, words) = described(&entry, apps);
        let held: Vec<&str> = entry.bind.held().collect();
        let about = entry.bind.description.trim();
        let title = if about.is_empty() {
            title
        } else {
            about.to_owned()
        };
        let words = [words, &entry.bind.arg, &entry.bind.key];
        let own = Self {
            others: entry.others,
            ..Self::new(&kind, title, &words, &held, entry.caps)
        };
        (kind, own)
    }

    fn rank(&self, query: &[String]) -> Option<i32> {
        if query.is_empty() {
            return Some(0);
        }
        let is_exact = query.join(" ").replace('+', " ") == self.typed;
        let titles = std::iter::once(&self.title).chain(&self.others);
        let best = titles.filter_map(|title| rank(query, title, &self.words));
        if is_exact { Some(EXACT) } else { best.max() }
    }
}

impl Shortcuts {
    pub fn load() -> Self {
        let binds = hyprland::read("binds").unwrap_or_else(|error| {
            eprintln!("zestshell: the shortcuts: {error}");
            Vec::new()
        });
        Self::new(binds, &apps::load_all())
    }

    fn new(binds: Vec<Bind>, apps: &[App]) -> Self {
        let binds = binds.into_iter().filter(|bind| bind.submap.is_empty());
        let entries = merged(binds.map(Entry::new).collect());
        let mut all: BTreeMap<Kind, Vec<Shortcut>> = BTreeMap::new();
        for entry in entries {
            let (kind, own) = Shortcut::of(entry, apps);
            all.entry(kind).or_default().push(own);
        }
        for (kind, keys, title) in own_keys() {
            let (held, key) = keys.rsplit_once('+').unwrap_or(("", keys));
            let held: Vec<&str> = held.split('+').filter(|name| !name.is_empty()).collect();
            let own = Shortcut::new(&kind, title.to_owned(), &[key], &held, cap(key));
            all.entry(kind).or_default().push(own);
        }
        let groups = all.into_iter();
        let mut shortcuts = Self {
            groups: groups
                .map(|(kind, shortcuts)| Group { kind, shortcuts })
                .collect(),
            ..Self::default()
        };
        shortcuts.search();
        shortcuts
    }

    pub fn search(&mut self) {
        let query: Vec<String> = lower(&self.query)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut found: Vec<(i32, usize, usize)> = Vec::new();
        for (group, own) in self.groups.iter().enumerate() {
            for (place, shortcut) in own.shortcuts.iter().enumerate() {
                found.extend(shortcut.rank(&query).map(|rank| (rank, group, place)));
            }
        }
        let enough = GOOD * query.len() as i32;
        if found.iter().any(|(rank, ..)| *rank >= enough) {
            found.retain(|(rank, ..)| *rank >= enough);
        }
        found.sort_by_key(|(rank, group, place)| (-rank, *group, *place));
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for (_, group, place) in found {
            match groups.iter_mut().find(|(known, _)| *known == group) {
                Some((_, places)) => places.push(place),
                None => groups.push((group, vec![place])),
            }
        }
        self.columns = Default::default();
        for (group, places) in groups {
            let shorter = usize::from(self.columns[1].len() < self.columns[0].len());
            let lines = &mut self.columns[shorter];
            lines.push(Line::Title(group));
            lines.extend(places.into_iter().map(|place| Line::Shortcut(group, place)));
        }
        self.first = 0;
    }

    pub fn len(&self) -> usize {
        self.columns.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub fn scroll(&mut self, by: i32) {
        let most = self.len().saturating_sub(ROWS) as i32;
        self.first = (self.first as i32).saturating_add(by).clamp(0, most) as usize;
    }

    pub fn shown(&self) -> [Vec<Shown<'_>>; 2] {
        self.columns.each_ref().map(|lines| {
            let lines = lines.iter().skip(self.first).take(ROWS);
            let shown = lines.map(|line| match *line {
                Line::Title(group) => Shown::Title(self.groups[group].kind.title()),
                Line::Shortcut(group, place) => {
                    Shown::Shortcut(&self.groups[group].shortcuts[place])
                }
            });
            shown.collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bind(modmask: u32, key: &str, dispatcher: &str, arg: &str) -> Bind {
        Bind {
            modmask,
            key: key.into(),
            dispatcher: dispatcher.into(),
            arg: arg.into(),
            ..Bind::default()
        }
    }

    fn usual() -> Vec<Bind> {
        let mut binds = vec![
            bind(64, "Return", "terminal", ""),
            bind(64, "Q", "close", ""),
            bind(64, "F", "fullscreen", ""),
            bind(65, "Minus", "put-aside", ""),
            bind(8, "Tab", "next-window", ""),
            bind(64, "mouse:272", "movewindow", ""),
            bind(64, "mouse_wheel", "zoom", ""),
            bind(0, "F1", "exec", "zestshell shortcuts"),
            bind(64, "B", "exec", "firefox"),
            bind(64, "F11", "exec", "zbctl master -5%"),
            bind(1, "Print", "exec", "bash ~/bin/shot.sh all"),
            bind(0, "XF86AudioMute", "global", "zestbay:master-volume-mute"),
        ];
        for way in ["Left", "Right", "Up", "Down"] {
            let name = format!("focus-{}", way.to_lowercase());
            binds.push(bind(64, way, &name, ""));
        }
        for number in 1..=9 {
            let number = number.to_string();
            binds.push(bind(64, &number, &format!("workspace-{number}"), ""));
        }
        binds
    }

    impl Shortcuts {
        pub fn usual() -> Self {
            Self::new(usual(), &[])
        }
    }

    fn found(shortcuts: &mut Shortcuts, query: &str) -> Vec<String> {
        shortcuts.query = query.into();
        shortcuts.search();
        let lines = shortcuts.columns.iter().flatten();
        let titles = lines.filter_map(|line| match line {
            Line::Shortcut(group, place) => {
                Some(shortcuts.groups[*group].shortcuts[*place].title.clone())
            }
            Line::Title(_) => None,
        });
        titles.collect()
    }

    fn keys(shortcuts: &Shortcuts, title: &str) -> String {
        let mut all = shortcuts.groups.iter().flat_map(|group| &group.shortcuts);
        let own = all.find(|own| own.title == title);
        own.unwrap_or_else(|| panic!("{title}")).keys.join("+")
    }

    #[test]
    fn shortcuts_are_found_by_what_they_do() {
        let mut shortcuts = Shortcuts::usual();
        for (query, title) in [
            ("close", "Close the window"),
            ("hide", "Put the window aside"),
            ("minimise", "Put the window aside"),
            ("volume down", "Turn the volume down"),
            ("quieter", "Turn the volume down"),
            ("workspace 3", "Go to workspace 1–9"),
            ("left window", "Go to the window in that direction"),
            ("super+q", "Close the window"),
            ("super f", "Fullscreen on or off"),
            ("F1", "Show the shortcuts"),
            ("firefox", "firefox"),
            ("zoom", "Make the screen larger or smaller"),
        ] {
            let found = found(&mut shortcuts, query);
            assert_eq!(found.first().map(String::as_str), Some(title), "{query}");
        }
        assert!(found(&mut shortcuts, "qqq").is_empty());
        assert_eq!(shortcuts.len(), 0);
    }

    #[test]
    fn only_close_matches_are_shown_when_there_are_some() {
        let mut shortcuts = Shortcuts::usual();
        assert_eq!(found(&mut shortcuts, "close")[0], "Close the window");
        let titles = found(&mut shortcuts, "terminal");
        assert_eq!(titles, ["Open a terminal"]);
        assert_eq!(found(&mut shortcuts, "trmnl"), ["Open a terminal"]);
    }

    #[test]
    fn keys_in_a_row_are_one_shortcut() {
        let shortcuts = Shortcuts::usual();
        assert_eq!(keys(&shortcuts, "Go to workspace 1–9"), "Super+1–9");
        let direction = "Go to the window in that direction";
        assert_eq!(keys(&shortcuts, direction), "Super+← → ↑ ↓");
        let mut binds = usual();
        binds.retain(|bind| bind.dispatcher != "workspace-2");
        binds.push(bind(68, "2", "workspace-2", ""));
        binds.retain(|bind| bind.dispatcher != "focus-up");
        let shortcuts = Shortcuts::new(binds, &[]);
        assert_eq!(keys(&shortcuts, "Go to workspace 1"), "Super+1");
        assert_eq!(keys(&shortcuts, "Go to workspace 2"), "Super+Ctrl+2");
        assert_eq!(keys(&shortcuts, "Go to the left window"), "Super+←");
    }

    #[test]
    fn commands_have_a_title() {
        for (command, action) in [
            ("/usr/bin/zsctl launcher", "zestshell launcher"),
            ("playerctl play-pause", "zestshell media play-pause"),
            ("zbctl master --mute", "zestshell volume mute"),
            ("zbctl master +5%", "zestshell volume up"),
            ("zbctl toggle", "zbctl toggle"),
            (
                "wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%-",
                "zestshell volume down",
            ),
            (
                "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle",
                "zestshell microphone mute",
            ),
            (
                "zestshell confirm --yes \"Log out\" \"Log out?\" && zwmctl shutdown",
                "zwmctl shutdown",
            ),
            ("bash ~/bin/shot.sh all save", "shot.sh all save"),
            ("sh -c 'a b'", "sh -c 'a b'"),
            ("zwmctl dispatch next-layout", "next-layout"),
        ] {
            assert_eq!(plain(command), action);
        }
        let shortcuts = Shortcuts::usual();
        assert_eq!(keys(&shortcuts, "shot.sh all"), "Shift+Print");
        assert_eq!(keys(&shortcuts, "Master volume mute"), "Mute");
        assert_eq!(keys(&shortcuts, "Open a terminal"), "Super+Enter");
    }

    #[test]
    fn shortcuts_of_hyprland_are_known() {
        let own = Bind {
            description: "Open my notes".into(),
            ..bind(64, "N", "__lua", "7")
        };
        let in_a_mode = Bind {
            submap: "resize".into(),
            ..bind(0, "R", "killactive", "")
        };
        let shortcuts = Shortcuts::new(
            vec![
                own,
                in_a_mode,
                bind(64, "C", "killactive", ""),
                bind(64, "H", "movefocus", "l"),
                bind(64, "0", "workspace", "10"),
                bind(64, "mouse_down", "workspace", "e+1"),
                bind(64, "mouse:273", "resizewindow", ""),
                bind(64, "G", "togglegroup", ""),
                bind(64, "X", "__lua", "8"),
            ],
            &[],
        );
        for (title, wanted) in [
            ("Open my notes", "Super+N"),
            ("Close the window", "Super+C"),
            ("Go to the left window", "Super+H"),
            ("Go to workspace 10", "Super+0"),
            ("Go to the next workspace", "Super+Wheel"),
            ("Resize a window with the mouse", "Super+Right button"),
            ("Togglegroup", "Super+G"),
            ("Without a description", "Super+X"),
        ] {
            assert_eq!(keys(&shortcuts, title), wanted);
        }
    }

    #[test]
    fn the_list_scrolls_to_its_end_and_starts_again_with_a_search() {
        let mut shortcuts = Shortcuts::usual();
        let count = shortcuts.len();
        assert!(count > ROWS, "{count}");
        shortcuts.scroll(i32::MAX);
        assert_eq!(shortcuts.first, count - ROWS);
        assert!(shortcuts.shown().iter().any(|lines| lines.len() == ROWS));
        shortcuts.scroll(-1);
        assert_eq!(shortcuts.first, count - ROWS - 1);
        shortcuts.scroll(i32::MIN);
        assert_eq!(shortcuts.first, 0);
        shortcuts.scroll(1);
        found(&mut shortcuts, "window");
        assert_eq!(shortcuts.first, 0);
    }
}
