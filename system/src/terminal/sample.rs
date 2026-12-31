use super::colours::Colours;
use super::picture::{Look, Shape, Span, Status};
use super::{PROGRAM, STATUS, THEME};
use crate::{effects, monitors};
use serde_json::Value as Json;
use std::path::Path;
use zestshell_common::{files, tables, time::Time};
use zestshell_settings_protocol::{Changes, Description};

const TABS: [&str; 2] = ["zsh", "nvim"];
const SESSION: &str = "work";
const FOLDER: &str = "git/zestterm";

struct Values<'a> {
    known: &'a Description,
    changes: &'a Changes,
}

impl Values<'_> {
    fn at(&self, id: &str) -> Json {
        let Some(field) = self.known.field(id) else {
            return Json::Null;
        };
        match self.changes.get(id) {
            Some(Json::Null) => field.usual.clone(),
            Some(value) => value.clone(),
            None => field.value.clone(),
        }
    }

    fn is_on(&self, id: &str, usual: bool) -> bool {
        self.at(id).as_bool().unwrap_or(usual)
    }

    fn number(&self, id: &str, usual: f32) -> f32 {
        self.at(id).as_f64().map_or(usual, |own| own as f32)
    }

    fn text(&self, id: &str) -> String {
        self.at(id).as_str().unwrap_or_default().to_owned()
    }

    fn list(&self, id: &str) -> Vec<String> {
        let own = self.at(id);
        let own = own.as_array().into_iter().flatten();
        own.filter_map(|one| Some(one.as_str()?.to_owned()))
            .collect()
    }
}

fn span(text: impl Into<String>, ink: &'static str) -> Span {
    Span {
        text: text.into(),
        ink,
        back: None,
        is_bold: false,
    }
}

fn marked(text: impl Into<String>, ink: &'static str, back: &'static str) -> Span {
    Span {
        back: Some(back),
        is_bold: true,
        ..span(text, ink)
    }
}

fn folder(style: &str) -> String {
    match style {
        "full" => files::home().join(FOLDER).display().to_string(),
        "name" => PROGRAM.into(),
        _ => format!("~/{FOLDER}"),
    }
}

fn host() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default()
}

fn part(values: &Values, name: &str, strong: &str) -> Vec<Span> {
    let text = match name {
        "mode" => return vec![marked(" INSERT ", "mode_text", "mode_insert")],
        "tabs" => {
            let [first, second] = TABS;
            return vec![
                marked(
                    format!(" 1 {first} "),
                    "selection_foreground",
                    "selection_background",
                ),
                span(format!(" 2 {second} "), "status_muted"),
            ];
        }
        "git" => {
            let counts = values.is_on("status.git_counts", true);
            let counts = counts.then(|| [span("+2 ", "color2"), span("~1 ", "color3")]);
            let head = std::iter::once(span(" main ", "color5"));
            return head.chain(counts.into_iter().flatten()).collect();
        }
        "session" => SESSION.into(),
        "directory" => folder(&values.text("status.directory_style")),
        "process" | "title" => TABS[0].into(),
        "size" => "118×42".into(),
        "user" => std::env::var("USER").unwrap_or_default(),
        "host" => host().trim().into(),
        "date" => Time::now().format(&values.text("status.date_format")),
        "clock" => Time::now().format(&values.text("status.clock_format")),
        "text" => values.text("status.text"),
        _ => String::new(),
    };
    let ink = if name == strong {
        "status_foreground"
    } else {
        "status_muted"
    };
    let is_there = !text.is_empty();
    is_there
        .then(|| span(format!(" {text} "), ink))
        .into_iter()
        .collect()
}

fn status(values: &Values) -> Option<Status> {
    let parts = |id: &str, strong: &str| -> Vec<Span> {
        let names = values.list(id);
        let parts = names.iter().flat_map(|name| part(values, name, strong));
        parts.collect()
    };
    values.is_on(STATUS, true).then(|| Status {
        is_at_top: values.text("status.position") == "top",
        left: parts("status.left", "directory"),
        right: parts("status.right", "search"),
    })
}

pub fn colours(folder: &Path, own: &toml::Table, theme: &str) -> (Colours, Option<String>) {
    let mut colours = Colours::default();
    let mut read = || -> Result<(), String> {
        if !theme.is_empty() {
            let file = folder.join("themes").join(format!("{theme}.toml"));
            let name = |error: String| format!("{}: {error}", file.display());
            if !file.is_file() {
                return Err(name("the file is missing".into()));
            }
            let table = tables::read(&file)?.parse::<toml::Table>();
            let table = table.map_err(|error| name(error.message().into()))?;
            colours.apply(&table).map_err(name)?;
        }
        let more = own.get("colors").and_then(toml::Value::as_table);
        more.map_or(Ok(()), |more| colours.apply(more))
    };
    let problem = read().err();
    (colours, problem)
}

pub fn look(
    known: &Description,
    changes: &Changes,
    own: &toml::Table,
    folder: &Path,
    option: Option<&str>,
) -> (Look, Option<String>) {
    let values = Values { known, changes };
    let theme = option.map_or_else(|| values.text(THEME), str::to_owned);
    let (colours, problem) = colours(folder, own, &theme);
    let shape = match values.text("cursor.shape").as_str() {
        "block" => Shape::Block,
        "underline" => Shape::Underline,
        _ => Shape::Line,
    };
    let wallpaper = effects::picture(&monitors::wallpapers());
    let wallpaper = wallpaper.and_then(|path| Some(path.as_str()?.into()));
    let look = Look {
        family: values.text("font.family"),
        size: values.number("font.size", 11.0),
        line: values.number("font.line_height", 1.0),
        colours,
        opacity: values.number("window.opacity", 1.0),
        has_blur: values.is_on("window.blur", false),
        padding: values.number("window.padding", 6.0),
        has_title: values.is_on("window.decorations", true),
        shape,
        thickness: values.number("cursor.thickness", 2.0),
        status: status(&values),
        wallpaper,
        is_card: option.is_some(),
    };
    (look, problem)
}
