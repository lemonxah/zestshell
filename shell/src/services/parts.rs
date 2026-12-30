use crate::config::{Command, Config, MODULES, Signs};
use serde_json::{Value, json};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table};
use zestshell_common::tables;
use zestshell_settings_protocol::{Choice, Field, Group, Kind, Page};

pub const NEW: &str = "new-part";
const OWN: &str = "commands.";
const PLACE: &str = "place";
const REMOVE: &str = "remove";
const EVERY: &str = "every";
const ICONS: &str = "icons";
const USUAL_PAUSE: i64 = 30;
const LONGEST_NAME: usize = 40;
const PAUSES: [u64; 13] = [0, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600];
const LISTS: [(&str, &str); 3] = [("left", "Left"), ("centre", "Middle"), ("right", "Right")];

fn pause(seconds: u64) -> String {
    match seconds {
        0 => "Once".into(),
        1 => "Every second".into(),
        60 => "Every minute".into(),
        3600 => "Every hour".into(),
        _ if seconds.is_multiple_of(3600) => format!("Every {} hours", seconds / 3600),
        _ if seconds.is_multiple_of(60) => format!("Every {} minutes", seconds / 60),
        _ => format!("Every {seconds} seconds"),
    }
}

fn signs(signs: Option<&Signs>) -> String {
    match signs {
        Some(Signs::Steps(steps)) => steps.join(", "),
        Some(Signs::States(states)) => {
            let states = states.iter().map(|(state, sign)| format!("{state}={sign}"));
            states.collect::<Vec<_>>().join(", ")
        }
        None => String::new(),
    }
}

fn signs_from(words: &str) -> Result<Option<Item>, String> {
    let words: Vec<&str> = words
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        return Ok(None);
    }
    if !words.iter().any(|word| word.contains('=')) {
        return Ok(Some(toml_edit::value(words.into_iter().collect::<Array>())));
    }
    let mut states = InlineTable::new();
    for word in words {
        let (state, sign) = word
            .split_once('=')
            .ok_or_else(|| format!("{word} has no state, such as on={word}"))?;
        states.insert(state.trim(), sign.trim().into());
    }
    Ok(Some(toml_edit::value(states)))
}

fn list_of(config: &Config, name: &str) -> Option<&'static str> {
    let bar = &config.bar;
    let lists = LISTS.into_iter().zip([&bar.left, &bar.centre, &bar.right]);
    let mut holding = lists.filter(|(_, parts)| parts.iter().any(|part| part == name));
    holding.next().map(|((list, _), _)| list)
}

fn fields(config: &Config, name: &str, command: &Command) -> Vec<Field> {
    let id = |key: &str| format!("{OWN}{name}.{key}");
    let text = |key: &str, label: &str, value: Option<&String>, help: &str| {
        let value = value.map(String::as_str).unwrap_or_default();
        let field = Field::text(&id(key), label, value, "");
        if help.is_empty() {
            field
        } else {
            field.help(help)
        }
    };
    let choice = |key: &str, label: &str, value: Value, options: Vec<Choice>, unset: &str| {
        let unset = Some(unset.to_owned());
        let kind = Kind::Choice { options, unset };
        Field::new(&id(key), label, value, Value::Null, kind)
    };
    let mut pauses = PAUSES.to_vec();
    pauses.extend(command.every.filter(|every| !PAUSES.contains(every)));
    pauses.sort_unstable();
    let pauses = pauses
        .into_iter()
        .map(|seconds| Choice::new(seconds.to_string(), pause(seconds)));
    let every = command.every.map(|every| every.to_string());
    vec![
        choice(
            PLACE,
            "Place",
            json!(list_of(config, name)),
            Choice::list(&LISTS),
            "Not in the bar",
        )
        .help("At the end of this side. The order is changed on the page Bar."),
        text(
            "run",
            "Command",
            command.run.as_ref(),
            "What it prints is shown. Without a command, the part is a button.",
        ),
        choice(
            EVERY,
            "Run the command",
            json!(every),
            pauses.collect(),
            "It keeps running and prints a line for each change",
        )
        .help("With a time or Once, it also runs after a click on the part."),
        text(
            "text",
            "Text",
            command.text.as_ref(),
            "{} is what the command prints, as in CPU {}. Empty shows only what it prints.",
        ),
        text(
            "icon",
            "Icon",
            command.icon.as_ref(),
            "A built-in icon such as cpu, an icon of the icon theme, or text.",
        ),
        Field::text(
            &id(ICONS),
            "Icons for its states",
            &signs(command.icons.as_ref()),
            "",
        )
        .help("Separated by commas. moon, sun goes by the percentage. on=sun, off=moon goes by alt and class."),
        text(
            "longest",
            "Longest text",
            command.longest.as_ref(),
            "The part keeps the width of this text. Empty hides the part while the command prints nothing.",
        ),
        text("tip", "Text under the pointer", command.tip.as_ref(), ""),
        text("click", "Click", command.click.as_ref(), "A command."),
        text("right-click", "Right click", command.right_click.as_ref(), ""),
        text("middle-click", "Middle click", command.middle_click.as_ref(), ""),
        text("wheel-up", "Wheel up", command.wheel_up.as_ref(), ""),
        text("wheel-down", "Wheel down", command.wheel_down.as_ref(), ""),
        text(
            "battery",
            "Name in the list of batteries",
            command.battery.as_ref(),
            "For a command that prints the percentage of a battery.",
        ),
        Field::new(
            &id(REMOVE),
            "Remove this part",
            Value::Null,
            Value::Null,
            Kind::Action {
                button: "Remove".into(),
                disabled: false,
            },
        ),
    ]
}

pub fn page(config: &Config) -> Page {
    let name = Field::text(NEW, "Name", "", "").help("Such as weather. Its settings appear below.");
    let commands = config.commands.iter();
    let own = commands.map(|(name, command)| {
        let title = Group::new(name, fields(config, name, command));
        title.named()
    });
    let new = Group::new("New part", vec![name]);
    Page::new("Your own parts", std::iter::once(new).chain(own).collect())
        .note("Commands and buttons that can be put in the bar, as the custom modules of waybar.")
}

fn commands(document: &mut DocumentMut) -> Result<&mut dyn toml_edit::TableLike, String> {
    let new = || {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    };
    let commands = document.entry("commands").or_insert_with(new);
    let commands = commands.as_table_like_mut();
    commands.ok_or_else(|| "commands is not a table".into())
}

pub fn add(document: &mut DocumentMut, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(());
    }
    if name.chars().count() > LONGEST_NAME || name.chars().any(char::is_control) {
        return Err(format!("a name has at most {LONGEST_NAME} letters"));
    }
    if MODULES.contains(&name) {
        return Err(format!("{name} is a part of zestshell. Use another name"));
    }
    let commands = commands(document)?;
    if commands.contains_key(name) {
        return Err(format!("there is already a part named {name}"));
    }
    let mut table = Table::new();
    table.insert(EVERY, toml_edit::value(USUAL_PAUSE));
    commands.insert(name, Item::Table(table));
    Ok(())
}

pub fn split(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(OWN)?.rsplit_once('.')
}

pub fn put(document: &mut DocumentMut, id: &str, value: &Value) -> Result<(), String> {
    let (name, key) = split(id).ok_or_else(|| format!("{id} is not known"))?;
    let words = value.as_str().unwrap_or_default();
    if key == PLACE {
        return place(document, name, Some(words).filter(|list| !list.is_empty()));
    }
    let item = match key {
        _ if words.is_empty() => None,
        EVERY => {
            let seconds: i64 = words.parse().map_err(|_| format!("{words} is no time"))?;
            Some(toml_edit::value(seconds))
        }
        ICONS => signs_from(words)?,
        _ => Some(toml_edit::value(words)),
    };
    let command = commands(document)?
        .get_mut(name)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("there is no part of your own named {name}"))?;
    match item {
        Some(item) => {
            command.insert(key, item);
        }
        None => {
            command.remove(key);
        }
    }
    Ok(())
}

fn place(document: &mut DocumentMut, name: &str, wanted: Option<&str>) -> Result<(), String> {
    let bar = Config::read(&document.to_string())?.bar;
    for ((list, _), mut parts) in LISTS.into_iter().zip([bar.left, bar.centre, bar.right]) {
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

pub fn remove(document: &mut DocumentMut, id: &str) -> Result<(), String> {
    let name = split(id).filter(|(_, key)| *key == REMOVE);
    let (name, _) = name.ok_or_else(|| format!("{id} is not known"))?;
    if commands(document)?.remove(name).is_none() {
        return Err(format!("there is no part of your own named {name}"));
    }
    let is_other = |part: &toml_edit::Value| part.as_str() != Some(name);
    let Some(bar) = document.get_mut("bar").and_then(Item::as_table_like_mut) else {
        return Ok(());
    };
    for (list, _) in LISTS {
        if let Some(parts) = bar.get_mut(list).and_then(Item::as_array_mut) {
            parts.retain(is_other);
        }
    }
    if let Some(hidden) = bar.get_mut("hidden").and_then(Item::as_table_like_mut) {
        for (_, parts) in hidden.iter_mut() {
            if let Some(parts) = parts.as_array_mut() {
                parts.retain(is_other);
            }
        }
    }
    Ok(())
}
