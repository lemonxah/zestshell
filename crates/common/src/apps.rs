use crate::lang;
use crate::{files, process};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const DEEPEST: usize = 4;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Act {
    pub id: String,
    pub name: String,
    pub icon: String,
    exec: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub words: String,
    pub icon: String,
    pub class: String,
    pub actions: Vec<Act>,
    exec: String,
    folder: Option<String>,
    in_terminal: bool,
    is_hidden: bool,
}

fn unescaped(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }
        match letters.next() {
            Some('s') => plain.push(' '),
            Some('n') => plain.push('\n'),
            Some('t') => plain.push('\t'),
            Some('r') => plain.push('\r'),
            Some(other) => plain.push(other),
            None => {}
        }
    }
    plain
}

fn act(id: &str, text: &str, languages: &[String]) -> Option<Act> {
    let mut act = Act {
        id: id.to_owned(),
        ..Act::default()
    };
    let mut best = usize::MAX;
    let head = format!("[Desktop Action {id}]");
    let lines = text
        .lines()
        .skip_while(|line| line.trim() != head)
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    for (key, value) in lines.filter_map(|line| line.split_once('=')) {
        let (key, value) = (key.trim(), value.trim());
        let rank = match key.strip_prefix("Name") {
            Some("") => usize::MAX - 1,
            Some(rest) => {
                let language = rest.trim_matches(['[', ']']);
                let place = languages.iter().position(|name| name == language);
                place.unwrap_or(usize::MAX)
            }
            None => usize::MAX,
        };
        if rank < best {
            best = rank;
            act.name = unescaped(value);
        }
        match key {
            "Exec" => value.clone_into(&mut act.exec),
            "Icon" => value.clone_into(&mut act.icon),
            _ => {}
        }
    }
    (!act.name.is_empty() && !act.exec.is_empty()).then_some(act)
}

fn read(id: &str, text: &str, languages: &[String]) -> Option<App> {
    let mut app = App {
        id: id.to_owned(),
        ..App::default()
    };
    let mut ranks = [usize::MAX; 3];
    let mut keywords = String::new();
    let mut is_app = false;
    let mut try_exec = None;
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Hyprland".into());
    let names_us = |value: &str| {
        value
            .split(';')
            .any(|name| !name.is_empty() && desktops.split(':').any(|desktop| desktop == name))
    };
    let lines = text
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    for line in lines {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let (key, rank) = match key.split_once('[') {
            Some((key, language)) => {
                let language = language.trim_end_matches(']');
                match languages.iter().position(|name| name == language) {
                    Some(rank) => (key, rank),
                    None => continue,
                }
            }
            None => (key, usize::MAX - 1),
        };
        let mut translated = |at: usize, place: &mut String| {
            if rank < ranks[at] {
                ranks[at] = rank;
                *place = unescaped(value);
            }
        };
        match key {
            "Type" => is_app = value == "Application",
            "Name" => translated(0, &mut app.name),
            "GenericName" => translated(1, &mut app.detail),
            "Comment" if app.detail.is_empty() => app.detail = unescaped(value),
            "Keywords" => translated(2, &mut keywords),
            "Exec" => value.clone_into(&mut app.exec),
            "Icon" => value.clone_into(&mut app.icon),
            "Path" => app.folder = Some(value.to_owned()).filter(|path| !path.is_empty()),
            "Terminal" => app.in_terminal = value == "true",
            "StartupWMClass" => app.class = value.to_lowercase(),
            "NoDisplay" | "Hidden" => app.is_hidden |= value == "true",
            "OnlyShowIn" => app.is_hidden |= !names_us(value),
            "NotShowIn" => app.is_hidden |= names_us(value),
            "TryExec" => try_exec = Some(value.to_owned()),
            "Actions" => {
                let ids = value.split(';').filter(|id| !id.is_empty());
                app.actions = ids.filter_map(|id| act(id, text, languages)).collect();
            }
            _ => {}
        }
    }
    if !is_app || app.name.is_empty() || app.exec.is_empty() {
        return None;
    }
    if let Some(program) = try_exec {
        app.is_hidden |= if program.starts_with('/') {
            !Path::new(&program).exists()
        } else {
            !files::has_program(&program)
        };
    }
    app.words = format!("{} {keywords} {}", app.detail, app.program()).to_lowercase();
    Some(app)
}

fn arguments(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let exec = unescaped_once(exec);
    let mut letters = exec.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => {
                if let Some(next) = letters.next() {
                    word.get_or_insert_default().push(next);
                }
            }
            ' ' | '\t' if !quoted => words.extend(word.take()),
            _ => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    words
}

fn unescaped_once(text: &str) -> String {
    text.replace("\\\\", "\\")
}

impl App {
    pub fn program(&self) -> String {
        let first = arguments(&self.exec).into_iter().next().unwrap_or_default();
        first.rsplit('/').next().unwrap_or_default().to_owned()
    }

    pub fn command(&self, terminal: &str) -> String {
        self.command_of(&self.exec, terminal)
    }

    pub fn act(&self, act: &Act, terminal: &str) -> String {
        self.command_of(&act.exec, terminal)
    }

    fn command_of(&self, exec: &str, terminal: &str) -> String {
        let mut words = Vec::new();
        for word in arguments(exec) {
            match word.as_str() {
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" | "%k" => {}
                "%i" if !self.icon.is_empty() => {
                    words.push("--icon".to_owned());
                    words.push(process::quote(&self.icon));
                }
                "%i" => {}
                _ => {
                    let mut plain = String::new();
                    let mut letters = word.chars();
                    while let Some(letter) = letters.next() {
                        if letter != '%' {
                            plain.push(letter);
                            continue;
                        }
                        match letters.next() {
                            Some('%') => plain.push('%'),
                            Some('c') => plain.push_str(&self.name),
                            _ => {}
                        }
                    }
                    words.push(process::quote(&plain));
                }
            }
        }
        let mut command = words.join(" ");
        if self.in_terminal {
            command = format!("{terminal} -e {command}");
        }
        match &self.folder {
            Some(folder) => format!("cd {} && {command}", process::quote(folder)),
            None => command,
        }
    }

    pub fn is_of(&self, class: &str) -> bool {
        let class = class.to_lowercase();
        let short = self.id.rsplit('.').next().unwrap_or_default();
        !class.is_empty()
            && (self.class == class
                || self.id.eq_ignore_ascii_case(&class)
                || short.eq_ignore_ascii_case(&class))
    }
}

fn collect(root: &Path, folder: &Path, depth: usize, found: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < DEEPEST {
                collect(root, &path, depth + 1, found);
            }
        } else if path.extension().is_some_and(|ending| ending == "desktop")
            && let Ok(short) = path.strip_prefix(root)
        {
            let name = short.with_extension("");
            found.push((name.to_string_lossy().replace('/', "-"), path));
        }
    }
}

pub fn load_all() -> Vec<App> {
    let languages = lang::wished();
    let mut known = BTreeSet::new();
    let mut apps = Vec::new();
    for folder in files::data_folders() {
        let root = folder.join("applications");
        let mut found = Vec::new();
        collect(&root, &root, 0, &mut found);
        for (id, path) in found {
            if !known.insert(id.clone()) {
                continue;
            }
            let app = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| read(&id, &text, &languages));
            apps.extend(app.filter(|app| !app.is_hidden));
        }
    }
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
}

pub fn load(id: &str) -> Option<App> {
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    files::data_folders().iter().find_map(|folder| {
        let root = folder.join("applications");
        let direct = root.join(format!("{id}.desktop"));
        let text = std::fs::read_to_string(direct).ok().or_else(|| {
            let (first, rest) = id.split_once('-')?;
            std::fs::read_to_string(root.join(first).join(format!("{rest}.desktop"))).ok()
        })?;
        read(id, &text, &lang::wished())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\nGenericName=File Manager\nExec=/usr/bin/files --new \"a b\" %U\nIcon=files\nKeywords=folder;manager;\n\n[Desktop Action x]\nName=Other\nExec=other\n";

    #[test]
    fn an_entry_is_read_in_the_language_of_the_user() {
        let app = read("files", ENTRY, &["de_AT".into(), "de".into()]).unwrap();
        assert_eq!(app.name, "Dateien");
        assert_eq!(app.detail, "File Manager");
        assert!(app.words.contains("folder") && app.words.contains("files"));
        assert_eq!(app.program(), "files");
        assert_eq!(read("files", ENTRY, &[]).unwrap().name, "Files");
    }

    #[test]
    fn commands_lose_their_placeholders_and_keep_their_quotes() {
        let app = read("files", ENTRY, &[]).unwrap();
        assert_eq!(app.command("kitty"), "'/usr/bin/files' '--new' 'a b'");
        let app = App {
            exec: "htop %% %c".into(),
            name: "H".into(),
            in_terminal: true,
            folder: Some("/tmp".into()),
            ..App::default()
        };
        assert_eq!(app.command("kitty"), "cd '/tmp' && kitty -e 'htop' '%' 'H'");
    }

    #[test]
    fn the_actions_of_an_app_are_read() {
        let text = "[Desktop Entry]\nType=Application\nName=Web\nExec=web %u\nActions=new;gone;private;\n[Desktop Action new]\nName=New window\nExec=web --new %u\n[Desktop Action private]\nExec=web --private\nName[de]=Privates Fenster\nName=Private window\nIcon=mask\n";
        let app = read("web", text, &["de".into()]).unwrap();
        let names: Vec<&str> = app.actions.iter().map(|act| act.name.as_str()).collect();
        assert_eq!(names, ["New window", "Privates Fenster"]);
        assert_eq!(app.actions[1].icon, "mask");
        assert_eq!(app.act(&app.actions[0], "kitty"), "'web' '--new'");
        let app = read("web", text, &[]).unwrap();
        assert_eq!(app.actions[1].name, "Private window");
    }

    #[test]
    fn entries_that_are_no_apps_are_left_out() {
        assert!(read("x", "[Desktop Entry]\nType=Link\nName=a\nExec=b", &[]).is_none());
        let hidden = "[Desktop Entry]\nType=Application\nName=a\nExec=b\nNoDisplay=true";
        assert!(read("x", hidden, &[]).unwrap().is_hidden);
    }

    #[test]
    fn a_window_belongs_to_its_app() {
        let app = App {
            id: "org.gnome.Nautilus".into(),
            ..App::default()
        };
        assert!(app.is_of("org.gnome.nautilus") && app.is_of("Nautilus"));
        assert!(!app.is_of("") && !app.is_of("nautil"));
    }
}
