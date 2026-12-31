use super::settings::title;
use crate::config::{Config, Source};
use crate::view::bar::{ALONE, FIRST};
use crate::walls::Walls;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use toml_edit::{Array, DocumentMut, Item, Table};
use zestshell_common::hyprland::{self, Screen, Spot};
use zestshell_common::time::Time;
use zestshell_settings_protocol::{
    BarScreen, Bars, Button, Changes, Choice, Field, Group, Kind, Live, Monitor, Page, Sample,
    Strip, StripLook,
};

pub const SHOWN: &str = "bar.shown.";
pub const SAME: &str = "bar.same.";
pub const ON: &str = "bar.monitors";
const MAIN: &str = "main-monitor";
const EDGE: &str = "bar.place";
const LISTS: [&str; 3] = ["bar.left", "bar.centre", "bar.right"];
const HIDDEN: &str = "hidden";
const COPIES: &str = "same";
const SPREAD: &str = "spread";

pub fn sign(part: &str, config: &Config) -> String {
    let known = match part {
        "launcher" => "layout-grid",
        "apps" => "pin",
        "system" => "activity",
        "devices" => "battery-medium",
        "quick" => "sliders-horizontal",
        "activity" => "circle-dot",
        "title" => "app-window",
        "workspaces" => "columns-3",
        "tiling" => "tiles-split",
        "privacy" => "mic",
        "media" => "music",
        "focus" => "focus",
        "theme" => "moon",
        "profile" => "gauge",
        "sound" => "volume-2",
        "connections" => "wifi",
        "battery" => "battery",
        "tray" => "inbox",
        "clock" => "clock",
        "notifications" => "bell",
        "power" => "power",
        own => {
            let command = config.commands.get(own);
            let icon = command.and_then(|command| {
                let first = || command.icons.as_ref().and_then(|signs| signs.first());
                command.icon.as_ref().or_else(first).cloned()
            });
            return icon.unwrap_or_else(|| "terminal".into());
        }
    };
    known.into()
}

fn samples(config: &Config) -> BTreeMap<String, Sample> {
    let now = Time::now();
    let known: [(&str, &[&str], &str, &str); 14] = [
        ("title", &["app-window"], "Window title", ""),
        ("media", &["music"], "Song title", ""),
        ("activity", &["circle-dot"], "0:42", ""),
        ("clock", &[], "", ""),
        ("privacy", &["mic"], "", ""),
        ("quick", &["wifi", "volume-2", "sliders-horizontal"], "", ""),
        (
            "system",
            &["hard-drive", "memory-stick", "thermometer", "cpu"],
            "",
            "",
        ),
        ("devices", &["headphones"], "80%", ""),
        ("battery", &["battery-full"], "90%", ""),
        ("sound", &["volume-2"], "40%", ""),
        ("workspaces", &[], "", ""),
        ("tray", &["cloud", "shield-check"], "", ""),
        ("connections", &["wifi", "bluetooth"], "", ""),
        ("apps", &["pin"], "", ""),
    ];
    let words = |words: &str| (!words.is_empty()).then(|| words.to_owned());
    let samples = known.map(|(part, signs, text, short)| {
        let sample = Sample {
            signs: signs.iter().map(|sign| (*sign).to_owned()).collect(),
            text: words(text),
            short: words(short),
            pictures: (part == "apps").then(|| "apps.pinned".to_owned()),
            dots: if part == "workspaces" { 3 } else { 0 },
            alone: ALONE.contains(&part),
            first: FIRST.contains(&part),
        };
        (part.to_owned(), sample)
    });
    let mut samples = BTreeMap::from(samples);
    if let Some(clock) = samples.get_mut("clock") {
        clock.text = Some(now.format(&config.clock.format));
        clock.short = Some(now.format("%H:%M"));
    }
    samples
}

pub fn strip(config: &Config) -> Strip {
    let makes = Button::new("bar.make", "Make your own part").opens("new-part");
    Strip {
        edge: EDGE.into(),
        style: "bar.style".into(),
        high: "bar.height".into(),
        wide: "bar.width".into(),
        text: "bar.text-size".into(),
        opacity: "bar.look.opacity".into(),
        look: Some(StripLook {
            colour: "bar.look.colour".into(),
            second: "bar.look.second-colour".into(),
            text: "bar.look.text-colour".into(),
            border: "bar.look.border".into(),
            line: "bar.look.border-colour".into(),
            corners: "bar.look.corners".into(),
            glow: "bar.look.glow".into(),
        }),
        lists: LISTS.map(Into::into).to_vec(),
        samples: samples(config),
        makes: Some(makes),
    }
}

fn side(at: usize, count: usize, words: [&'static str; 3]) -> &'static str {
    match at {
        _ if count < 2 => "",
        0 => words[0],
        _ if at + 1 == count => words[2],
        _ => words[1],
    }
}

fn in_order(screens: &[Screen]) -> Vec<(&Screen, String)> {
    let spots = screens.iter().map(|screen| Spot {
        name: &screen.name,
        x: screen.x,
        y: screen.y,
        height: screen.size().1,
    });
    let rows = hyprland::rows(spots);
    let count = rows.len();
    let named = |name: &String| screens.iter().find(|screen| screen.name == *name);
    let mut shown = Vec::new();
    for (row, names) in rows.iter().enumerate() {
        let above = side(row, count, ["top", "middle", "bottom"]);
        for (at, name) in names.iter().enumerate() {
            let beside = side(at, names.len(), ["left", "middle", "right"]);
            let place = [above, beside].join(" ").trim().to_owned();
            shown.extend(named(name).map(|screen| (screen, place)));
        }
    }
    shown
}

pub fn page(config: &Config, screens: &[Screen], walls: &Walls) -> Page {
    let bar = &config.bar;
    let shown = in_order(screens);
    let mut names: Vec<&str> = shown.iter().map(|(screen, _)| &*screen.name).collect();
    let saved = bar.monitors.iter().chain(bar.hidden.keys());
    let saved = saved.chain(bar.same.iter().flat_map(|(name, source)| [name, source]));
    for name in saved.chain(&config.main_monitor) {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    let model = |name: &str| {
        let known = shown.iter().find(|(screen, _)| screen.name == name);
        known.map(|(screen, _)| screen.model.trim())
    };
    let label = |name: &str| {
        let model = model(name).unwrap_or_default();
        format!("{name} {model}").trim().to_owned()
    };
    let choices: Vec<Choice> = names
        .iter()
        .map(|name| Choice::new(*name, label(name)))
        .collect();
    let mut parts: Vec<&String> = Vec::new();
    for part in bar.parts() {
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    let options = parts.iter().map(|part| {
        let sign = sign(part, config);
        Choice::new(part.as_str(), title(part)).sign(&sign)
    });
    let options: Vec<Choice> = options.collect();
    let colours = &config.colours;
    let about_main = match colours.wallpapers {
        _ if !colours.from_wallpaper => "The colours do not come from a wallpaper now.",
        Source::All => "The colours come from all wallpapers now.",
        Source::Main => "Its wallpaper colours the shell.",
    };
    let on = Kind::Several {
        options: choices.clone(),
    };
    let main = Kind::Choice {
        options: choices.clone(),
        unset: Some("The largest monitor".into()),
    };
    let common = vec![
        Field::new(ON, "Bar", json!(bar.monitors), json!([]), on)
            .help("At least one screen keeps it."),
        Field::new(
            MAIN,
            "Main screen",
            json!(config.main_monitor),
            Value::Null,
            main,
        )
        .help(about_main),
    ];
    let mut groups = vec![Group::new("", common)];
    groups.extend(names.iter().map(|name| {
        let hidden = bar.hidden.get(*name);
        let is_shown = |part: &&&String| hidden.is_none_or(|hidden| !hidden.contains(part));
        let own: Vec<&&String> = parts.iter().filter(is_shown).collect();
        let kind = Kind::Several {
            options: options.clone(),
        };
        let others = names.iter().filter(|other| *other != name);
        let copies = Kind::Choice {
            options: others
                .map(|other| Choice::new(*other, format!("Same as {other}")))
                .collect(),
            unset: Some("Its own".into()),
        };
        let fields = vec![
            Field::new(
                &format!("{SHOWN}{name}"),
                &format!("Parts on {name}"),
                json!(own),
                json!(parts),
                kind,
            ),
            Field::new(
                &format!("{SAME}{name}"),
                &format!("Parts of {name}"),
                json!(bar.same.get(*name)),
                Value::Null,
                copies,
            )
            .help("Its own, or a copy of another."),
        ];
        Group::new(&label(name), fields)
    }));
    let largest = hyprland::largest(screens).map(|screen| screen.name.as_str());
    let screens = names.iter().map(|name| {
        let known = shown.iter().find(|(screen, _)| screen.name == *name);
        let size = known.map_or((1.0, 1.0), |(screen, _)| screen.size());
        BarScreen {
            monitor: Monitor {
                name: (*name).into(),
                label: model(name)
                    .filter(|model| !model.is_empty())
                    .map(Into::into),
                width: size.0,
                height: size.1,
                picture: walls.own(name).filter(|_| walls.fit() != Some(SPREAD)),
                main: largest == Some(name),
                ..Monitor::default()
            },
            x: known.map_or(0.0, |(screen, _)| screen.x.into()),
            y: known.map_or(0.0, |(screen, _)| screen.y.into()),
            away: known.is_none(),
            place: known
                .map(|(_, place)| place.clone())
                .filter(|place| !place.is_empty()),
            parts: format!("{SHOWN}{name}"),
            same: format!("{SAME}{name}"),
        }
    });
    let mut values = Changes::new();
    if let Some(picture) = walls.background() {
        values.insert("picture".into(), picture.to_string_lossy().into());
    }
    if let Some(fit) = walls.fit() {
        values.insert("way".into(), fit.into());
    }
    let bars = Bars {
        on: ON.into(),
        main: MAIN.into(),
        edge: Some(EDGE.into()),
        lists: LISTS.map(Into::into).to_vec(),
        live: Live {
            values,
            ..Live::default()
        },
        screens: screens.collect(),
    };
    let order = Button::new("bar.order", "Add or reorder parts").opens(LISTS[0]);
    let page = Page::new("Each screen", groups).under("Bar");
    let page = page.note("What the bar shows on each screen.");
    Page {
        buttons: vec![order],
        bars: Some(bars),
        ..page
    }
}

fn put(
    document: &mut DocumentMut,
    table: &str,
    monitor: &str,
    item: Option<Item>,
) -> Result<(), String> {
    let wrong = || format!("bar.{table} is not a table");
    let new = || Item::Table(Table::new());
    let bar = document.entry("bar").or_insert_with(new);
    let bar = bar.as_table_like_mut().ok_or_else(wrong)?;
    let own = bar.entry(table).or_insert_with(new);
    let own = own.as_table_like_mut().ok_or_else(wrong)?;
    match item {
        Some(item) => own.insert(monitor, item),
        None => own.remove(monitor),
    };
    if own.is_empty() {
        bar.remove(table);
    }
    Ok(())
}

pub fn show(
    document: &mut DocumentMut,
    config: &Config,
    monitor: &str,
    shown: &Value,
) -> Result<(), String> {
    let shown = shown.as_array();
    let is_hidden =
        |part: &&String| shown.is_some_and(|shown| !shown.iter().any(|name| name == part.as_str()));
    let mut hidden: Vec<&str> = Vec::new();
    for part in config.bar.parts().filter(is_hidden) {
        if !hidden.contains(&part.as_str()) {
            hidden.push(part);
        }
    }
    let hidden = (!hidden.is_empty()).then(|| hidden.into_iter().collect::<Array>());
    put(document, HIDDEN, monitor, hidden.map(toml_edit::value))
}

pub fn copy(document: &mut DocumentMut, monitor: &str, source: &Value) -> Result<(), String> {
    let source = source.as_str().map(toml_edit::value);
    put(document, COPIES, monitor, source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zestshell_settings_protocol::{Description, PROTOCOL};

    fn screen(name: &str, x: i32, y: i32, width: u32) -> Screen {
        Screen {
            name: name.into(),
            model: format!("Model {name}"),
            width,
            height: 1080,
            x,
            y,
            scale: 1.0,
            transform: 0,
        }
    }

    fn places(screens: &[Screen]) -> Vec<String> {
        let shown = in_order(screens).into_iter();
        shown
            .map(|(screen, place)| format!("{} {place}", screen.name))
            .collect()
    }

    #[test]
    fn the_screens_are_named_by_their_place() {
        let row = [
            screen("C", 3840, 0, 1920),
            screen("A", 0, 0, 1920),
            screen("B", 1920, 0, 1920),
        ];
        assert_eq!(places(&row), ["A left", "B middle", "C right"]);
        assert_eq!(places(&row[..1]), ["C "]);
        let above = [screen("A", 0, 1080, 1920), screen("B", 0, 0, 1920)];
        assert_eq!(places(&above), ["B top", "A bottom"]);
        let mixed = [
            screen("A", 0, 0, 960),
            screen("B", 960, 0, 960),
            screen("C", 0, 1080, 1920),
        ];
        assert_eq!(places(&mixed), ["A top left", "B top right", "C bottom"]);
    }

    #[test]
    fn the_page_knows_every_screen_and_part() {
        let text = "main-monitor = \"B\"\n[bar]\nleft = [\"launcher\", \"pad\"]\ncentre = []\nright = [\"clock\"]\n[bar.hidden]\nA = [\"clock\"]\n[bar.same]\nB = \"A\"\nGone = \"A\"\n[commands.pad]\nrun = \"a\"\nicon = \"gamepad-2\"\n";
        let config = Config::read(text).unwrap();
        let screens = [screen("A", 0, 0, 1920), screen("B", 1920, 0, 2560)];
        let mut page = page(&config, &screens, &Walls::default());
        page.buttons.clear();
        let known = Description {
            protocol: PROTOCOL,
            pages: vec![page],
            ..Description::default()
        };
        assert_eq!(known.mistakes(), Vec::<String>::new());
        let bars = known.pages[0].bars.as_ref().unwrap();
        let shown = bars
            .screens
            .iter()
            .map(|one| (&*one.monitor.name, one.away, one.monitor.main));
        let wanted = [
            ("A", false, false),
            ("B", false, true),
            ("Gone", true, false),
        ];
        assert_eq!(shown.collect::<Vec<_>>(), wanted);
        let value = |id: &str| known.field(id).unwrap().value.clone();
        assert_eq!(value("bar.shown.A"), json!(["launcher", "pad"]));
        assert_eq!(value("bar.shown.B"), json!(["launcher", "pad", "clock"]));
        assert_eq!(
            (value("bar.same.A"), value("bar.same.B")),
            (Value::Null, json!("A"))
        );
        let Kind::Several { options } = &known.field("bar.shown.A").unwrap().kind else {
            panic!("no parts");
        };
        let signs = options.iter().map(|part| part.sign.as_deref().unwrap());
        assert_eq!(
            signs.collect::<Vec<_>>(),
            ["layout-grid", "gamepad-2", "clock"]
        );
    }

    #[test]
    fn a_copy_is_written_and_forgotten() {
        let mut document: DocumentMut = "[bar]\nheight = 40\n".parse().unwrap();
        copy(&mut document, "B", &json!("A")).unwrap();
        let text = document.to_string();
        assert_eq!(Config::read(&text).unwrap().bar.same["B"], "A");
        copy(&mut document, "B", &Value::Null).unwrap();
        assert_eq!(document.to_string(), "[bar]\nheight = 40\n");
    }
}
