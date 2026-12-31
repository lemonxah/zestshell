use super::bars;
use crate::config::{Command, Config, MODULES};
use serde_json::{Value, json};
use toml_edit::{Array, DocumentMut, InlineTable, Item as Toml, Table, TableLike};
use zestshell_common::command::{Fault, Signs, waybar};
use zestshell_common::tables;
use zestshell_settings_protocol::{
    Button, Choice, Field, Group, Input, Item, Kind, Page, Tab, Typed,
};

pub const NEW: &str = "new-part";
pub const MODULE: &str = "new-waybar";
pub const UNDO: &str = "own.undo";
const ADDS: &str = "new";
const OWN: &str = "commands.";
const PLACE: &str = "place";
const NOWHERE: &str = "none";
const NAME: &str = "name";
const COPY: &str = "copy";
const REMOVE: &str = "remove";
const WHEN: &str = "when";
const EVERY: &str = "every";
const ICONS: &str = "icons";
const STAYS: &str = "stays";
const TIMED: &str = "timed";
const ONCE: &str = "once";
const USUAL_PAUSE: i64 = 30;
const LONGEST_NAME: usize = 40;
const PAUSES: [u64; 12] = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600];
const LISTS: [&str; 3] = ["left", "centre", "right"];

fn pause(seconds: u64) -> String {
    match seconds {
        1 => "Every second".into(),
        60 => "Every minute".into(),
        3600 => "Every hour".into(),
        _ if seconds.is_multiple_of(3600) => format!("Every {} hours", seconds / 3600),
        _ if seconds.is_multiple_of(60) => format!("Every {} minutes", seconds / 60),
        _ => format!("Every {seconds} seconds"),
    }
}

fn written(signs: Signs) -> Toml {
    match signs {
        Signs::Steps(steps) => toml_edit::value(steps.into_iter().collect::<Array>()),
        Signs::States(states) => toml_edit::value(states.into_iter().collect::<InlineTable>()),
    }
}

fn list_of(config: &Config, name: &str) -> Option<&'static str> {
    let bar = &config.bar;
    let lists = LISTS.into_iter().zip([&bar.left, &bar.centre, &bar.right]);
    let mut holding = lists.filter(|(_, parts)| parts.iter().any(|part| part == name));
    holding.next().map(|(list, _)| list)
}

fn sides(config: &Config) -> [&'static str; 3] {
    if config.bar.place.is_upright() {
        ["Top", "Middle", "Bottom"]
    } else {
        ["Left", "Middle", "Right"]
    }
}

fn state(config: &Config, name: &str) -> &'static str {
    let is_upright = config.bar.place.is_upright();
    match (list_of(config, name), is_upright) {
        (None, _) => "Not in the bar",
        (Some("left"), false) => "Left of the bar",
        (Some("left"), true) => "Top of the bar",
        (Some("centre"), _) => "Middle of the bar",
        (_, false) => "Right of the bar",
        (_, true) => "Bottom of the bar",
    }
}

fn item(config: &Config, name: &str, command: &Command) -> Item {
    let own = format!("{OWN}{name}");
    let id = |key: &str| format!("{own}.{key}");
    let text = |key: &str, label: &str, value: Option<&String>| {
        let value = value.map(String::as_str).unwrap_or_default();
        Field::text(&id(key), label, value, "")
    };
    let spread = |key: &str, label: &str, value: &str, usual: Value, options: Vec<Choice>| {
        let kind = Kind::Choice {
            options,
            unset: None,
        };
        Field::new(&id(key), label, value.into(), usual, kind).spread()
    };
    let last = "It goes last on that side. Change the order on the page Bar.";
    let places = LISTS.into_iter().zip(sides(config));
    let places = places.map(|(list, label)| Choice::new(list, label).note(last));
    let nowhere = Choice::new(NOWHERE, "Not in the bar");
    let nowhere = nowhere.note("The dashed outline is only a preview.");
    let places = std::iter::once(nowhere).chain(places).collect();
    let place = list_of(config, name).unwrap_or(NOWHERE);
    let when = match command.every {
        None => STAYS,
        Some(0) => ONCE,
        Some(_) => TIMED,
    };
    let whens = vec![
        Choice::new(STAYS, "Keeps running")
            .note("It stays open, and each new line replaces the last."),
        Choice::new(TIMED, "Timed").note("It also runs after a click on the part."),
        Choice::new(ONCE, "Once").note("When the shell starts, and after a click on the part."),
    ];
    let every = command.every.filter(|every| *every > 0);
    let usual = USUAL_PAUSE.unsigned_abs();
    let mut pauses = PAUSES.to_vec();
    pauses.extend(every.filter(|every| !PAUSES.contains(every)));
    pauses.sort_unstable();
    let pauses = pauses
        .into_iter()
        .map(|seconds| Choice::new(seconds.to_string(), pause(seconds)));
    let every = every.unwrap_or(usual).to_string();
    let every = Field::choice(
        &id(EVERY),
        "Time",
        &every,
        &usual.to_string(),
        pauses.collect(),
    );
    let icons = command.icons.as_ref().map(Signs::text);
    let act = |key: &str, label: &str, button: &str| {
        let kind = Kind::Action {
            button: button.into(),
            disabled: false,
        };
        Field::new(&id(key), label, Value::Null, Value::Null, kind)
    };
    let shown = "What the command sends";
    let groups = vec![
        Group::new(
            "",
            vec![spread(PLACE, "Place", place, json!(NOWHERE), places)],
        ),
        Group::new(
            "What it runs",
            vec![
                text("run", "Command", command.run.as_ref()).hint("None, just a button"),
                spread(WHEN, "When", when, json!(STAYS), whens),
                every.when(&id(WHEN), &[TIMED]),
            ],
        ),
        Group::new(
            "This part",
            vec![
                Field::text(&id(NAME), "Name", name, name),
                text("battery", "Show as a battery", command.battery.as_ref())
                    .help("Adds its percentage to the list of batteries."),
                act(COPY, "Duplicate this part", "Duplicate"),
                act(REMOVE, "Remove this part", "Remove"),
            ],
        ),
        Group::new(
            "How it looks",
            vec![
                text("icon", "Icon", command.icon.as_ref()).hint("No icon"),
                Field::text(
                    &id(ICONS),
                    "Icons for its states",
                    &icons.unwrap_or_default(),
                    "",
                ),
                text("text", "Text", command.text.as_ref())
                    .hint("{}")
                    .help("{} is what it prints, as in CPU {}. {percentage} and {alt} work too."),
                text("tip", "Text under the pointer", command.tip.as_ref()).hint(shown),
                text(
                    "longest",
                    "When there is nothing to show",
                    command.longest.as_ref(),
                )
                .hint("Such as 100%"),
            ],
        ),
        Group::new(
            "What the mouse does",
            vec![
                text("click", "Click", command.click.as_ref()).hint("A command"),
                text("right-click", "Right click", command.right_click.as_ref()).hint("A command"),
                text(
                    "middle-click",
                    "Middle click",
                    command.middle_click.as_ref(),
                )
                .hint("A command"),
                text("wheel-up", "Wheel up", command.wheel_up.as_ref()).hint("A command"),
                text("wheel-down", "Wheel down", command.wheel_down.as_ref()).hint("A command"),
            ],
        ),
    ];
    Item::new(&own, name, vec![Tab::new("", groups)])
        .named()
        .sign(&bars::sign(name, config))
        .state(state(config, name))
}

fn adds() -> Item {
    let name = Input::new(NAME, "Name", Typed::Text)
        .least(1)
        .hint("Such as weather");
    let run = Input::new("run", "Command", Typed::Text)
        .hint("Empty makes a plain button")
        .help("What it prints is shown in the bar.");
    let module = Input::new(
        "module",
        "A custom module from your waybar config",
        Typed::Text,
    );
    let scratch = Field::form(
        NEW,
        "Start from scratch",
        "plus",
        vec![name, run],
        vec![Button::new(NEW, "Add part").sends()],
    );
    let paste = Field::form(
        MODULE,
        "Paste a waybar module",
        "clipboard",
        vec![module.least(1).tall()],
        vec![Button::new(MODULE, "Add").sends()],
    );
    let groups = vec![Group::new("", vec![scratch, paste])];
    let item = Item::new(ADDS, "New part", vec![Tab::new("", groups)]).sign("plus");
    Item { adds: true, ..item }
}

pub fn page(config: &Config) -> Page {
    let own = config.commands.iter();
    let own = own.map(|(name, command)| item(config, name, command));
    Page {
        items: own.chain([adds()]).collect(),
        own: Some(Default::default()),
        ..Page::new("Parts", Vec::new()).under("Bar")
    }
    .note("Commands and buttons of yours that can sit in the bar.")
}

fn commands(document: &mut DocumentMut) -> Result<&mut dyn TableLike, String> {
    let new = || {
        let mut table = Table::new();
        table.set_implicit(true);
        Toml::Table(table)
    };
    let commands = document.entry("commands").or_insert_with(new);
    let commands = commands.as_table_like_mut();
    commands.ok_or_else(|| "commands is not a table".into())
}

fn free<'a>(commands: &dyn TableLike, name: &'a str) -> Result<&'a str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a part needs a name".into());
    }
    if name.chars().count() > LONGEST_NAME || name.chars().any(char::is_control) {
        return Err(format!("a name has at most {LONGEST_NAME} letters"));
    }
    if MODULES.contains(&name) {
        return Err(format!("{name} is a part of zestshell. Use another name"));
    }
    if commands.contains_key(name) {
        return Err(format!("there is already a part named {name}"));
    }
    Ok(name)
}

fn unused(commands: &dyn TableLike, name: &str) -> String {
    let is_used = |name: &str| commands.contains_key(name) || MODULES.contains(&name);
    if !is_used(name) {
        return name.to_owned();
    }
    let mut names = (2..).map(|count| format!("{name} {count}"));
    names.find(|name| !is_used(name)).unwrap_or_default()
}

fn word<'a>(value: &'a Value, key: &str) -> &'a str {
    let word = value.get(key).and_then(Value::as_str);
    word.unwrap_or_default().trim()
}

pub fn add(document: &mut DocumentMut, id: &str, value: &Value) -> Result<String, String> {
    let commands = commands(document)?;
    let (name, keys) = if id == MODULE {
        let module = waybar(word(value, "module")).map_err(|fault| match fault {
            Fault::Unfinished => "the module is not complete",
            Fault::Empty => "this is not a custom module of waybar",
        })?;
        let name = Some(module.name.trim()).filter(|name| !name.is_empty());
        (unused(commands, name.unwrap_or("part")), module.keys)
    } else {
        let name = free(commands, word(value, NAME))?.to_owned();
        let run = word(value, "run").to_owned();
        let keys = if run.is_empty() {
            [("icon", "power".to_owned())].into()
        } else {
            [("run", run), (EVERY, USUAL_PAUSE.to_string())].into()
        };
        (name, keys)
    };
    let mut table = Table::new();
    for (key, words) in keys {
        if let Some(item) = toml(key, &words)? {
            table.insert(key, item);
        }
    }
    commands.insert(&name, Toml::Table(table));
    Ok(name)
}

pub fn split(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(OWN)?.rsplit_once('.')
}

fn toml(key: &str, words: &str) -> Result<Option<Toml>, String> {
    Ok(match key {
        _ if words.is_empty() => None,
        EVERY => {
            let seconds: i64 = words.parse().map_err(|_| format!("{words} is no time"))?;
            Some(toml_edit::value(seconds))
        }
        ICONS => Signs::read(words)?.map(written),
        _ => Some(toml_edit::value(words)),
    })
}

fn of<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut dyn TableLike, String> {
    commands(document)?
        .get_mut(name)
        .and_then(Toml::as_table_like_mut)
        .ok_or_else(|| format!("there is no part of your own named {name}"))
}

pub fn is_name(id: &str) -> bool {
    split(id).is_some_and(|(_, key)| key == NAME)
}

pub fn put(document: &mut DocumentMut, id: &str, value: &Value) -> Result<(), String> {
    let (name, key) = split(id).ok_or_else(|| format!("{id} is not known"))?;
    let words = value.as_str().unwrap_or_default();
    match key {
        PLACE => {
            let wanted = Some(words).filter(|list| LISTS.contains(list));
            place(document, name, wanted)
        }
        NAME if words.trim() == name || value.is_null() => Ok(()),
        NAME => rename(document, name, words),
        WHEN => {
            let command = of(document, name)?;
            let every = command.get(EVERY).and_then(Toml::as_integer);
            match words {
                TIMED if every.is_some_and(|every| every > 0) => {}
                TIMED => {
                    command.insert(EVERY, toml_edit::value(USUAL_PAUSE));
                }
                ONCE => {
                    command.insert(EVERY, toml_edit::value(0));
                }
                _ => {
                    command.remove(EVERY);
                }
            }
            Ok(())
        }
        _ => {
            let words = match key {
                EVERY if value.is_null() => USUAL_PAUSE.to_string(),
                _ => words.to_owned(),
            };
            let item = toml(key, &words)?;
            let command = of(document, name)?;
            match item {
                Some(item) => command.insert(key, item),
                None => command.remove(key),
            };
            Ok(())
        }
    }
}

fn place(document: &mut DocumentMut, name: &str, wanted: Option<&str>) -> Result<(), String> {
    let bar = Config::read(&document.to_string())?.bar;
    for (list, mut parts) in LISTS.into_iter().zip([bar.left, bar.centre, bar.right]) {
        let is_wanted = wanted == Some(list);
        if is_wanted == parts.iter().any(|part| part == name) {
            continue;
        }
        if is_wanted {
            parts.push(name.to_owned());
        } else {
            parts.retain(|part| part != name);
        }
        let parts: Array = parts.iter().map(String::as_str).collect();
        tables::put(
            document,
            &format!("bar.{list}"),
            Some(toml_edit::value(parts)),
        )?;
    }
    Ok(())
}

fn in_lists(document: &mut DocumentMut, mut change: impl FnMut(&mut Array)) {
    let Some(bar) = document.get_mut("bar").and_then(Toml::as_table_like_mut) else {
        return;
    };
    for list in LISTS {
        if let Some(parts) = bar.get_mut(list).and_then(Toml::as_array_mut) {
            change(parts);
        }
    }
    if let Some(hidden) = bar.get_mut("hidden").and_then(Toml::as_table_like_mut) {
        for (_, parts) in hidden.iter_mut() {
            if let Some(parts) = parts.as_array_mut() {
                change(parts);
            }
        }
    }
}

fn rename(document: &mut DocumentMut, old: &str, new: &str) -> Result<(), String> {
    let commands = commands(document)?;
    let new = free(commands, new)?;
    let command = commands.remove(old);
    let command = command.ok_or_else(|| format!("there is no part of your own named {old}"))?;
    commands.insert(new, command);
    in_lists(document, |parts| {
        for part in parts.iter_mut().filter(|part| part.as_str() == Some(old)) {
            *part = new.into();
        }
    });
    Ok(())
}

pub fn act(document: &mut DocumentMut, id: &str) -> Result<&'static str, String> {
    let (name, key) = split(id).ok_or_else(|| format!("{id} is not known"))?;
    let commands = commands(document)?;
    let missing = || format!("there is no part of your own named {name}");
    match key {
        COPY => {
            let command = commands.get(name).cloned().ok_or_else(missing)?;
            let copy = unused(commands, &format!("{name} copy"));
            commands.insert(&copy, command);
            Ok("The copy is added.")
        }
        REMOVE => {
            commands.remove(name).ok_or_else(missing)?;
            in_lists(document, |parts| {
                parts.retain(|part| part.as_str() != Some(name));
            });
            Ok("The part is removed.")
        }
        _ => Err(format!("{id} is not known")),
    }
}
