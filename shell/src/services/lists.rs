use crate::config::Config;
use serde_json::{Value, json};
use zestshell_settings_protocol::{Button, Group, Page, Word, Words};

const FOLDERS: Words = Words {
    id: "wallpapers.folders",
    title: "Wallpaper folders",
    note: "The wallpaper chooser shows the pictures and videos in them.",
    sign: "folder",
    add: "Add a folder",
    about: "Such as ~/Pictures/Wallpapers.",
    label: "Folder",
    hint: "~/Pictures/Wallpapers",
    second: None,
    keys: false,
};
const FILES: Words = Words {
    id: "launcher.folders",
    title: "Files in the launcher",
    note: "The tab Files searches these folders. Hidden files are left out.",
    ..FOLDERS
};
const CALENDARS: Words = Words {
    id: "calendars.sources",
    title: "Calendars",
    note: "Their events are in the calendar of the clock.",
    sign: "calendar",
    add: "Add a calendar",
    about: "A file that ends with .ics, a folder with such files, or an address that starts with https:// or webcal://.",
    label: "File, folder or address",
    hint: "~/calendars",
    second: None,
    keys: false,
};
const ALL: [(Words, &str, &str); 3] = [
    (FOLDERS, "Wallpaper", "undo.wallpapers"),
    (FILES, "Apps & startup", "undo.launcher"),
    (CALENDARS, "Time and language", "undo.calendars"),
];

fn list_of<'a>(config: &'a Config, id: &str) -> &'a [String] {
    match id {
        "wallpapers.folders" => &config.wallpapers.folders,
        "launcher.folders" => &config.launcher.folders,
        _ => &config.calendars.sources,
    }
}

fn words_of(config: &Config, words: &Words) -> Vec<Word> {
    let list = list_of(config, words.id).iter();
    list.map(|word| (word.clone(), String::new())).collect()
}

fn written(words: &[Word], id: &str) -> Value {
    let list: Vec<&str> = words.iter().map(|(word, _)| word.as_str()).collect();
    let is_usual = list_of(&Config::default(), id) == list;
    if is_usual { Value::Null } else { json!(list) }
}

pub fn folders(config: &Config) -> Group {
    FOLDERS.group(&words_of(config, &FOLDERS))
}

pub fn files(config: &Config) -> Group {
    FILES.group(&words_of(config, &FILES))
}

pub fn calendars(config: &Config) -> Group {
    CALENDARS.group(&words_of(config, &CALENDARS))
}

pub fn undo_of(id: &str) -> Option<&'static str> {
    let mut all = ALL.iter();
    let own = all.find(|(words, ..)| words.owns(id));
    own.map(|(.., undo)| *undo)
}

pub fn is_undo(action: &str) -> bool {
    ALL.iter().any(|(.., undo)| *undo == action)
}

pub fn with_undo(pages: &mut [Page], can: Option<&str>) {
    for page in pages {
        let own = ALL.iter().filter(|(_, title, _)| *title == page.title);
        let buttons = own.map(|(.., undo)| {
            let button = Button::new(*undo, "Undo").undoes();
            button.only_if(can == Some(*undo))
        });
        page.buttons.extend(buttons);
    }
}

pub fn sent(
    config: &Config,
    id: &str,
    form: &Value,
) -> Option<Result<(&'static str, Value), String>> {
    let (words, ..) = ALL.iter().find(|(words, ..)| words.owns(id))?;
    let sent = words.sent(&words_of(config, words), id, form);
    Some(sent.map(|sent| (words.id, written(&sent, words.id))))
}

pub fn removed(config: &Config, action: &str) -> Option<(&'static str, Value)> {
    ALL.iter().find_map(|(words, ..)| {
        let left = words.removed(&words_of(config, words), action)?;
        Some((words.id, written(&left, words.id)))
    })
}
