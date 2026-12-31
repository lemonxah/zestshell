mod colours;
mod picture;
mod sample;

use crate::command;
use picture::Studio;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use toml_edit::{Array, Item};
use zestshell_common::{files, tables};
use zestshell_settings_protocol::service::{Answer, Provider};
use zestshell_settings_protocol::{
    Changes, Choice, Description, Draw, Drawn, Field, Group, Kind, Live, PROTOCOL, Page,
};

pub const NAME: &str = "org.zest.Term";
const PROGRAM: &str = "zestterm";
const PARTS: [(&str, &str); 11] = [
    ("mode", "Mode"),
    ("tabs", "Tabs"),
    ("session", "Name of the session"),
    ("directory", "Folder"),
    ("git", "Git branch and changes"),
    ("process", "Running program"),
    ("title", "Window title"),
    ("pending", "Pressed keys"),
    ("search", "Search"),
    ("scroll", "Place in the scrollback"),
    ("size", "Columns and rows"),
];
const NEWER_PARTS: [(&str, &str); 5] = [
    ("user", "User name"),
    ("host", "Computer name"),
    ("date", "Date"),
    ("clock", "Clock"),
    ("text", "Own text"),
];
const KEY_OF_NEWER_PARTS: &str = "status.clock_format";
const LOOK: &str = "Look";
const STATUS: &str = "status.enabled";
const PREVIEW: &str = "look.preview";
const THEME: &str = "theme";
const TIP: &str = "Sizes are as on the screen.";

pub struct Terminal {
    folder: PathBuf,
    palette: PathBuf,
    studio: Arc<Mutex<Studio>>,
}

fn field(id: &str, label: &str, kind: Kind) -> Field {
    Field::new(id, label, Json::Null, Json::Null, kind)
}

fn toggle(id: &str, label: &str) -> Field {
    field(id, label, Kind::Toggle)
}

fn number(id: &str, label: &str, range: (f64, f64, f64), unit: &str) -> Field {
    let field = Field::number(id, label, 0.0, 0.0, range);
    if unit.is_empty() {
        field
    } else {
        field.unit(unit)
    }
}

fn choice(id: &str, label: &str, options: Vec<Choice>, unset: Option<&str>) -> Field {
    let unset = unset.map(str::to_owned);
    field(id, label, Kind::Choice { options, unset })
}

fn words(id: &str, label: &str) -> Field {
    field(id, label, Kind::Text)
}

fn parts(id: &str, label: &str, has_newer: bool) -> Field {
    let mut options = Choice::list(&PARTS);
    if has_newer {
        options.extend(Choice::list(&NEWER_PARTS));
    }
    let add = Some("Add a part".into());
    field(id, label, Kind::List { options, add })
}

fn look(themes: Vec<Choice>) -> Page {
    let shapes = [
        ("line", "Line"),
        ("block", "Block"),
        ("underline", "Underline"),
    ];
    let new = "For new windows.";
    Page::new(
        LOOK,
        vec![
            Group::new("Theme", vec![choice(THEME, "Theme", themes, None).drawn()])
                .note("The files in ~/.config/zestterm/themes."),
            Group::new(
                "Text",
                vec![
                    Field::font("font.family", "Font", "", "")
                        .fixed()
                        .unset("Chosen by the system")
                        .help(
                            "The font for all programs is set in System, on the page Appearance.",
                        ),
                    number("font.size", "Size", (6.0, 32.0, 0.5), "pt"),
                    number("font.line_height", "Line height", (0.8, 2.0, 0.05), ""),
                ],
            ),
            Group::new(
                "Window",
                vec![
                    number("window.opacity", "Opacity", (0.0, 1.0, 0.02), ""),
                    toggle("window.blur", "Blur what is behind the window")
                        .help("Hyprland does this with its own setting."),
                    number(
                        "window.padding",
                        "Space around the text",
                        (0.0, 60.0, 1.0),
                        "px",
                    ),
                    toggle("window.decorations", "Title bar"),
                    number("window.width", "Width", (300.0, 4000.0, 10.0), "px").help(new),
                    number("window.height", "Height", (200.0, 3000.0, 10.0), "px").help(new),
                ],
            ),
            Group::new(
                "Cursor",
                vec![
                    choice("cursor.shape", "Shape", Choice::list(&shapes), None)
                        .help("Programs can choose another one."),
                    toggle("cursor.blink", "Blink"),
                    number(
                        "cursor.blink_interval",
                        "Time between blinks",
                        (100.0, 2000.0, 50.0),
                        "ms",
                    ),
                    number("cursor.thickness", "Thickness", (0.5, 10.0, 0.5), "px")
                        .help("Of a line and an underline."),
                ],
            ),
        ],
    )
    .first()
}

fn animations() -> Page {
    let time = |id: &str, label: &str| number(id, label, (0.0, 2000.0, 50.0), "ms");
    let fields = vec![
        toggle("animation.enabled", "Animations"),
        time("animation.cursor_trail", "Trail of the cursor"),
        number(
            "animation.cursor_trail_start",
            "Shortest move with a trail",
            (1.0, 20.0, 1.0),
            "cells",
        ),
        time("animation.cursor_fade", "Fade of the blinking cursor")
            .help("Not longer than the time between blinks."),
        time("animation.scroll", "Scrolling"),
        time("animation.pane_focus", "Change to another pane"),
        time("animation.bell", "Flash for the bell"),
    ];
    let group = Group::new("", fields).note("A time of 0 turns one animation off.");
    Page::new("Animations", vec![group])
}

fn status(has_newer_parts: bool) -> Page {
    let places = [("top", "Top"), ("bottom", "Bottom")];
    let folders = [
        ("home", "Short, such as ~/git/zestterm"),
        ("full", "Whole, such as /home/me/git/zestterm"),
        ("name", "Only the name, such as zestterm"),
    ];
    let line = vec![
        toggle(STATUS, "Show the status line"),
        choice("status.position", "Place", Choice::list(&places), None),
        parts("status.left", "Left", has_newer_parts),
        parts("status.right", "Right", has_newer_parts),
    ];
    let content = vec![
        words("status.text", "Own text"),
        words("status.clock_format", "Clock")
            .help("%H:%M is 14:05, %H:%M:%S is 14:05:09 and %I:%M %p is 02:05 PM."),
        words("status.date_format", "Date").help("%a %d %b is Mon 28 Dec and %F is 2026-12-28."),
        choice(
            "status.directory_style",
            "Folder",
            Choice::list(&folders),
            None,
        ),
        toggle("status.git_counts", "Count the changes in git")
            .help("Off shows only the branch and a stopped rebase or merge."),
        toggle("status.single_tab", "Show the tabs when there is only one")
            .help("A tab with a name is always shown."),
    ];
    let content = Group::new("Content of the parts", content)
        .note("Used by the parts that are in the lists above.");
    Page::new("Status line", vec![Group::new("", line), content])
}

fn behaviour() -> Page {
    let closing = [("end", "End it"), ("detach", "Keep it")];
    Page::new(
        "Behaviour",
        vec![
            Group::new(
                "Scrollback",
                vec![
                    number("scrollback", "Lines", (0.0, 100_000.0, 1000.0), "")
                        .help("10000 full lines need about 35 MB for each pane."),
                ],
            ),
            Group::new(
                "Sessions",
                vec![
                    toggle("sessions.enabled", "Keep shells running without a window")
                        .help("For new windows."),
                    choice(
                        "sessions.on_close",
                        "Session of a window that is closed",
                        Choice::list(&closing),
                        None,
                    ),
                    number(
                        "sessions.keep_lost",
                        "Keep a session after a crash",
                        (0.0, 1440.0, 10.0),
                        "min",
                    ),
                ],
            ),
            Group::new(
                "Shell",
                vec![
                    toggle("shell_integration", "Edit the command line in vi mode")
                        .help("zsh tells zestterm where the command line starts. For new shells."),
                ],
            ),
            Group::new(
                "Selection and clipboard",
                vec![
                    toggle("selection.copy_on_select", "Copy the selection at once"),
                    toggle(
                        "selection.leave_vi_mode_on_yank",
                        "Leave vi mode after copying",
                    ),
                    toggle(
                        "clipboard.programs_can_write",
                        "Programs can write to the clipboard",
                    ),
                    toggle(
                        "clipboard.programs_can_read",
                        "Programs can read the clipboard",
                    )
                    .help("Also programs on other computers, over ssh."),
                ],
            ),
        ],
    )
}

fn at<'a>(table: &'a toml::Table, id: &str) -> Option<&'a toml::Value> {
    match id.split_once('.') {
        Some((name, key)) => table.get(name)?.get(key),
        None => table.get(id),
    }
}

fn plain(field: &Field, value: &toml::Value) -> Json {
    let value = serde_json::to_value(value).unwrap_or_default();
    if field.can_be_empty() && value == json!("") {
        Json::Null
    } else {
        value
    }
}

fn admit(field: &mut Field, value: &Json) {
    match &mut field.kind {
        Kind::Number { min, max, .. } => {
            if let Some(number) = value.as_f64() {
                *min = min.min(number);
                *max = max.max(number);
            }
        }
        Kind::List { options, .. } => {
            for name in value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Json::as_str)
            {
                if !options.iter().any(|option| option.value == name) {
                    options.push(Choice::new(name, name));
                }
            }
        }
        _ => {}
    }
}

fn filled(mut field: Field, usual: &toml::Table, own: &toml::Table) -> Option<(Field, bool)> {
    let fits = |field: &Field, value: &Json| {
        field.accepts(value) || (value.is_null() && field.can_be_empty())
    };
    let value = plain(&field, at(usual, &field.id)?);
    admit(&mut field, &value);
    if !fits(&field, &value) {
        return None;
    }
    field.value = value.clone();
    field.usual = value;
    let Some(value) = at(own, &field.id).map(|value| plain(&field, value)) else {
        return Some((field, true));
    };
    admit(&mut field, &value);
    let is_right = fits(&field, &value);
    if is_right {
        field.value = value;
    }
    Some((field, is_right))
}

fn describe(usual: &toml::Table, own: &toml::Table, themes: Vec<Choice>) -> Description {
    let mut wrong = Vec::new();
    let has_newer_parts = at(usual, KEY_OF_NEWER_PARTS).is_some();
    let mut pages = vec![
        look(themes),
        animations(),
        status(has_newer_parts),
        behaviour(),
    ];
    for page in &mut pages {
        for group in &mut page.groups {
            let fields = std::mem::take(&mut group.fields);
            for field in fields {
                if let Some((field, is_right)) = filled(field, usual, own) {
                    if !is_right {
                        wrong.push(field.id.clone());
                    }
                    group.fields.push(field);
                }
            }
        }
        page.groups.retain(|group| !group.fields.is_empty());
    }
    pages.retain(|page| !page.groups.is_empty());
    let has_status = at(usual, STATUS).is_some();
    if let Some(look) = pages.iter_mut().find(|page| page.title == LOOK) {
        let live = Live {
            switches: has_status.then(|| STATUS.into()).into_iter().collect(),
            tip: Some(TIP.into()),
            ..Live::default()
        };
        let preview = Field::windows(PREVIEW, "Preview", live).drawn();
        look.groups.insert(0, Group::new("", vec![preview]));
    }
    let problem = format!("config.toml has a wrong value for {}", wrong.join(", "));
    Description {
        protocol: PROTOCOL,
        problem: (!wrong.is_empty()).then_some(problem),
        pages,
    }
}

fn item(usual: Option<&toml::Value>, value: &Json) -> Option<Item> {
    Some(match value {
        Json::Bool(value) => toml_edit::value(*value),
        Json::Number(number) => {
            let number = number.as_f64()?;
            if matches!(usual, Some(toml::Value::Integer(_))) {
                toml_edit::value(number.round() as i64)
            } else {
                toml_edit::value(number)
            }
        }
        Json::String(text) => toml_edit::value(text.as_str()),
        Json::Array(list) => {
            let list: Array = list.iter().filter_map(Json::as_str).collect();
            toml_edit::value(list)
        }
        Json::Null | Json::Object(_) => return None,
    })
}

fn background(file: &Path) -> Option<String> {
    let table: toml::Table = tables::read(file).ok()?.parse().ok()?;
    let own = table.get("background")?.as_str()?;
    Some(own.to_lowercase())
}

fn themes(folder: &Path, palette: &Path, own: &toml::Table) -> Vec<Choice> {
    let entries = std::fs::read_dir(folder.join("themes"));
    let mut names: Vec<String> = entries
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "toml"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    let shared = background(palette);
    let known = names.iter().map(|name| {
        let theme = Choice::new(name, name);
        let own = background(&folder.join("themes").join(format!("{name}.toml")));
        if own.is_some() && own == shared {
            theme.note("In the colours of the wallpaper.")
        } else {
            theme
        }
    });
    let mut themes: Vec<Choice> = std::iter::once(Choice::new("", "Built in"))
        .chain(known)
        .collect();
    let chosen = own.get("theme").and_then(toml::Value::as_str);
    if let Some(name) = chosen.filter(|name| !name.is_empty() && !names.iter().any(|n| n == name)) {
        themes.push(Choice::new(name, format!("{name}, the file is missing")));
    }
    themes
}

fn usual() -> Result<toml::Table, String> {
    let text = command(PROGRAM, &["--default-config"])?;
    toml::from_str(&text).map_err(|error| format!("{PROGRAM}: {}", error.message()))
}

impl Terminal {
    pub fn new() -> Self {
        Self {
            folder: files::config_home().join(PROGRAM),
            palette: files::config().join("theme.toml"),
            studio: Arc::default(),
        }
    }

    fn file(&self) -> PathBuf {
        self.folder.join("config.toml")
    }

    fn own(&self) -> Result<toml::Table, String> {
        let file = self.file();
        toml::from_str(&tables::read(&file)?)
            .map_err(|error| format!("{}: {}", file.display(), error.to_string().trim()))
    }

    fn known(&self, usual: &toml::Table) -> Description {
        let (own, problem) = match self.own() {
            Ok(own) => (own, None),
            Err(error) => (toml::Table::new(), Some(error)),
        };
        let mut known = describe(usual, &own, themes(&self.folder, &self.palette, &own));
        known.problem = problem.or(known.problem);
        known
    }

    fn drawn(&self, usual: &toml::Table, draw: &Draw) -> Result<Answer, String> {
        let is_option = draw.id == THEME && draw.option.is_some();
        if !is_option && draw.id != PREVIEW {
            return Err(format!("{} is not drawn", draw.id));
        }
        let own = self.own().unwrap_or_default();
        let known = self.known(usual);
        let option = draw.option.as_deref().filter(|_| is_option);
        let (look, problem) = sample::look(&known, &draw.changes, &own, &self.folder, option);
        let studio = Arc::clone(&self.studio);
        let (size, scale) = ((draw.width, draw.height), draw.scale);
        Ok(Box::new(move || {
            let mut studio = studio.lock().unwrap_or_else(PoisonError::into_inner);
            let picture = studio.draw(&look, size, scale);
            drop(studio);
            let picture = picture.ok_or("there is no room for the picture")?;
            let drawn = Drawn {
                picture: picture::kept(&picture)?,
                problem,
                ..Drawn::default()
            };
            serde_json::to_value(drawn).map_err(|error| error.to_string())
        }))
    }

    fn change(&self, usual: &toml::Table, changes: &Changes) -> Result<(), String> {
        self.known(usual).settled(changes.clone())?;
        let items = changes
            .iter()
            .map(|(id, value)| (id.as_str(), item(at(usual, id), value)));
        tables::change(&self.file(), items)
    }
}

impl Provider for Terminal {
    fn describe(&mut self) -> Description {
        usual().map_or_else(
            |error| Description {
                protocol: PROTOCOL,
                problem: Some(error),
                pages: vec![Page::new(LOOK, Vec::new())],
            },
            |usual| self.known(&usual),
        )
    }

    fn apply(&mut self, changes: Changes) -> Result<(), String> {
        self.change(&usual()?, &changes)
    }

    fn ask(&mut self, question: Json) -> Result<Answer, String> {
        let draw = Draw::of(&question).ok_or_else(|| format!("{question} is not known"))??;
        self.drawn(&usual()?, &draw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zestshell_ui::Colour;

    const USUAL: &str = "theme = \"\"\nscrollback = 10000\n[window]\nopacity = 1.0\nblur = false\n[font]\nfamily = \"\"\nsize = 11.0\n[cursor]\nshape = \"line\"\nblink_interval = 500\n[status]\nleft = [\"mode\", \"tabs\"]\n";

    fn usual() -> toml::Table {
        toml::from_str(USUAL).unwrap()
    }

    fn terminal(text: &str) -> (tempfile::TempDir, Terminal) {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("themes")).unwrap();
        std::fs::write(folder.path().join("themes/zesthue.toml"), "").unwrap();
        std::fs::write(folder.path().join("config.toml"), text).unwrap();
        let terminal = Terminal {
            folder: folder.path().to_owned(),
            palette: folder.path().join("palette.toml"),
            studio: Arc::default(),
        };
        (folder, terminal)
    }

    #[test]
    fn only_settings_of_the_installed_version_are_shown() {
        let (_folder, terminal) = terminal("");
        let known = terminal.known(&usual());
        assert_eq!(known.mistakes(), Vec::<String>::new());
        assert_eq!(known.problem, None);
        let titles: Vec<&str> = known.pages.iter().map(|page| page.title.as_str()).collect();
        assert_eq!(titles, ["Look", "Status line", "Behaviour"]);
        assert!(known.field("animation.scroll").is_none());
        assert_eq!(known.field("font.family").unwrap().value, Json::Null);
        assert_eq!(known.field("scrollback").unwrap().usual, json!(10000));
        let newer = format!("{USUAL}[animation]\nenabled = true\nscroll = 200\n");
        let known = terminal.known(&toml::from_str(&newer).unwrap());
        assert_eq!(known.pages[1].title, "Animations");
        assert_eq!(known.pages[1].groups[0].fields.len(), 2);
    }

    #[test]
    fn the_look_is_first_and_has_a_preview() {
        let (folder, terminal) = terminal("theme = \"zesthue\"\n");
        let known = terminal.known(&usual());
        let first: Vec<bool> = known.pages.iter().map(|page| page.first).collect();
        assert_eq!(first, [true, false, false]);
        let preview = &known.pages[0].groups[0].fields[0];
        assert!(preview.drawn && preview.id == PREVIEW);
        let themes = |known: &Description| -> Vec<(String, Option<String>)> {
            let Kind::Choice { options, unset } = &known.field(THEME).unwrap().kind else {
                panic!("the themes are not a choice");
            };
            assert_eq!(*unset, None);
            let own = options.iter().cloned();
            own.map(|option| (option.value, option.note)).collect()
        };
        assert_eq!(
            themes(&known),
            [(String::new(), None), ("zesthue".into(), None)]
        );
        let paper = "background = \"#0A0B0C\"\n";
        std::fs::write(folder.path().join("themes/zesthue.toml"), paper).unwrap();
        std::fs::write(folder.path().join("palette.toml"), paper.to_lowercase()).unwrap();
        assert!(themes(&terminal.known(&usual()))[1].1.is_some());
    }

    #[test]
    fn a_picture_is_drawn_with_the_changes() {
        let (folder, terminal) = terminal("");
        let file = folder.path().join("themes/zesthue.toml");
        std::fs::write(&file, "color1 = \"#010203\"\n").unwrap();
        let usual = usual();
        let known = terminal.known(&usual);
        let own = toml::Table::new();
        let look = |changes: Json, option: Option<&str>| {
            let changes: Changes = serde_json::from_value(changes).unwrap();
            sample::look(&known, &changes, &own, folder.path(), option)
        };
        let (plain, problem) = look(json!({}), None);
        assert_eq!((plain.size, plain.opacity, problem), (11.0, 1.0, None));
        let changes = json!({
            "font.size": 14, "window.opacity": 0.5, "cursor.shape": "block",
            "theme": "zesthue", "status.left": ["tabs"],
        });
        let (own, _) = look(changes, None);
        assert_eq!((own.size, own.opacity), (14.0, 0.5));
        assert_eq!(own.shape, picture::Shape::Block);
        assert_eq!(own.colours.of("color1"), Colour::new(1, 2, 3, 255));
        assert_eq!(own.status.unwrap().left.len(), 2);
        let (card, problem) = look(json!({"theme": ""}), Some("zesthue"));
        assert_eq!(card.colours.of("color1"), Colour::new(1, 2, 3, 255));
        assert!(card.is_card && problem.is_none());
        std::fs::write(&file, "color1 = \"red\"\n").unwrap();
        for option in ["zesthue", "gone"] {
            let (_, problem) = look(json!({}), Some(option));
            assert!(problem.unwrap().contains(&format!("{option}.toml: ")));
        }
        let ask = |id: &str| {
            let draw = Draw {
                id: id.into(),
                width: 300.0,
                height: 150.0,
                scale: 1.0,
                ..Draw::default()
            };
            terminal.drawn(&usual, &draw)
        };
        assert!(ask(PREVIEW).is_ok());
        assert!(ask(THEME).is_err() && ask("font.size").is_err());
    }

    #[test]
    fn newer_parts_are_only_offered_when_zestterm_knows_them() {
        let newer = "shell_integration = true\n".to_owned()
            + USUAL
            + "clock_format = \"%H:%M\"\ndate_format = \"%a %d %b\"\ntext = \"\"\ndirectory_style = \"home\"\ngit_counts = true\nsingle_tab = false\n";
        let newer: toml::Table = toml::from_str(&newer).unwrap();
        let (_folder, terminal) = terminal("");
        let changes = Changes::from([("status.left".into(), json!(["clock", "text"]))]);
        assert!(terminal.change(&usual(), &changes).is_err());
        assert!(terminal.known(&usual()).field("status.text").is_none());
        let known = terminal.known(&newer);
        assert_eq!(known.mistakes(), Vec::<String>::new());
        assert_eq!(known.problem, None);
        let mut changes = changes;
        changes.extend([
            ("status.text".into(), json!("work")),
            ("status.clock_format".into(), json!("%I:%M %p")),
            ("status.directory_style".into(), json!("name")),
            ("status.single_tab".into(), json!(true)),
            ("shell_integration".into(), json!(false)),
        ]);
        terminal.change(&newer, &changes).unwrap();
        let own: toml::Table = terminal.own().unwrap();
        assert_eq!(
            serde_json::to_value(own).unwrap(),
            json!({
                "shell_integration": false,
                "status": {
                    "left": ["clock", "text"], "text": "work", "clock_format": "%I:%M %p",
                    "directory_style": "name", "single_tab": true,
                },
            })
        );
        let changes = changes.into_keys().map(|id| (id, Json::Null)).collect();
        terminal.change(&newer, &changes).unwrap();
        let left = terminal.known(&newer);
        assert!(left.fields().all(|(_, field)| field.value == field.usual));
    }

    #[test]
    fn values_of_the_file_are_shown() {
        let text = "theme = \"gone\"\n[font]\nfamily = \"Fira Code\"\nsize = 90\n[cursor]\nshape = \"beam\"\n[status]\nleft = [\"tabs\", \"clock\"]\n";
        let (_folder, terminal) = terminal(text);
        let known = terminal.known(&usual());
        assert_eq!(known.mistakes(), Vec::<String>::new());
        let value = |id: &str| known.field(id).unwrap().value.clone();
        assert_eq!(value("theme"), json!("gone"));
        assert_eq!(value("font.family"), json!("Fira Code"));
        assert_eq!(value("font.size"), json!(90));
        assert_eq!(value("status.left"), json!(["tabs", "clock"]));
        assert_eq!(value("cursor.shape"), json!("line"));
        assert!(known.problem.unwrap().contains("cursor.shape"));
    }

    #[test]
    fn changes_keep_the_rest_and_the_kind_of_number() {
        let before = "shell = [\"fish\"]\ntheme = \"zesthue\"\n\n[font]\nfamily = \"A\" # mine\nsize = 11.0\n\n[keys]\n\"alt+s\" = \"search\"\n";
        let (_folder, terminal) = terminal(before);
        let changes = Changes::from([
            ("font.family".into(), json!("B")),
            ("font.size".into(), json!(12)),
            ("cursor.blink_interval".into(), json!(600)),
            ("window.opacity".into(), json!(0.9)),
            ("status.left".into(), json!(["git"])),
            ("theme".into(), Json::Null),
        ]);
        terminal.change(&usual(), &changes).unwrap();
        let after = tables::read(&terminal.file()).unwrap();
        for part in [
            "shell = [\"fish\"]\n",
            "family = \"B\" # mine\nsize = 12.0\n",
            "\"alt+s\" = \"search\"\n",
            "blink_interval = 600\n",
            "opacity = 0.9\n",
            "left = [\"git\"]\n",
        ] {
            assert!(after.contains(part), "{part}\n{after}");
        }
        assert!(!after.contains("theme"));
    }

    #[test]
    fn wrong_changes_and_broken_files_change_nothing() {
        let (_folder, terminal) = terminal("theme = \"zesthue\"\n");
        for (id, value) in [
            ("font.size", json!(500)),
            ("cursor.shape", json!("beam")),
            ("theme", json!("other")),
            ("animation.scroll", json!(100)),
            ("shell", json!(["fish"])),
        ] {
            let changes = Changes::from([
                (id.to_owned(), value),
                ("window.blur".to_owned(), json!(true)),
            ]);
            assert!(terminal.change(&usual(), &changes).is_err(), "{id}");
        }
        assert_eq!(
            tables::read(&terminal.file()).unwrap(),
            "theme = \"zesthue\"\n"
        );
        std::fs::write(terminal.file(), "theme = \n").unwrap();
        assert!(terminal.known(&usual()).problem.is_some());
        let changes = Changes::from([("window.blur".to_owned(), json!(true))]);
        assert!(terminal.change(&usual(), &changes).is_err());
        assert_eq!(tables::read(&terminal.file()).unwrap(), "theme = \n");
    }
}
