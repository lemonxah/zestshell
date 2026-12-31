use crate::config::{Config, Corner, WIDTHS};
use crate::dress::{BORDERS, CORNERS, Dress, GLOWS, Preset, Wear};
use crate::look::Look;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use toml_edit::{DocumentMut, Item, Table, TableLike};
use zestshell_settings_protocol::{Button, Changes, Choice, Field, Group, Kind, Live};
use zestshell_ui::Colour;

pub const BAR: &str = "bar";
pub const NOTES: &str = "notifications";
pub const PRESET: &str = "preset";
pub const PREVIEW: &str = "notifications.preview";
pub const TEST: &str = "notifications.test";
pub const ALARM: &str = "notifications.test-critical";
const OPACITY: &str = "opacity";
const LOOK: &str = "look";
const TIP: &str = "Sizes are as on the screen.";

pub fn id(of: &str, key: &str) -> String {
    format!("{of}.{LOOK}.{key}")
}

pub fn split(id: &str) -> Option<(&'static str, &str)> {
    [BAR, NOTES].into_iter().find_map(|of| {
        let key = id.strip_prefix(of)?.strip_prefix('.')?;
        Some((of, key.strip_prefix(LOOK)?.strip_prefix('.')?))
    })
}

pub fn wear<'a>(config: &'a Config, of: &str) -> &'a Wear {
    if of == BAR {
        &config.bar.look
    } else {
        &config.notifications.look
    }
}

pub fn wear_only(config: &mut Config, of: &str, preset: Preset) {
    let plain = Wear {
        preset,
        ..Wear::default()
    };
    if of == BAR {
        config.bar.look = plain;
        config.bar.opacity = None;
    } else {
        config.notifications.look = plain;
    }
}

pub fn dress(config: &Config, of: &str, look: &Look) -> Dress {
    if of == BAR {
        config.bar.dress(look)
    } else {
        config.notifications.dress(look)
    }
}

fn hex(colour: Colour) -> Value {
    let Colour {
        red, green, blue, ..
    } = colour;
    format!("#{red:02x}{green:02x}{blue:02x}").into()
}

fn rounded(number: f32) -> Value {
    json!((f64::from(number) * 100.0).round() / 100.0)
}

pub fn values(of: &str, dress: &Dress) -> Changes {
    let values = [
        ("colour", hex(dress.back)),
        ("second-colour", hex(dress.end.unwrap_or(dress.back))),
        ("text-colour", hex(dress.ink)),
        (OPACITY, rounded(dress.opacity)),
        ("corners", rounded(dress.corners)),
        ("border", rounded(dress.border)),
        ("border-colour", hex(dress.line)),
        ("glow", rounded(dress.glow)),
        ("blur", json!(dress.blur)),
    ];
    let values = values.into_iter();
    values.map(|(key, value)| (id(of, key), value)).collect()
}

pub fn usual_values(config: &Config, of: &str, look: &Look) -> Changes {
    let mut plain = config.clone();
    wear_only(&mut plain, of, wear(config, of).preset);
    values(of, &dress(&plain, of, look))
}

fn cards(of: &str, config: &Config) -> Field {
    let options = Preset::ALL
        .iter()
        .map(|(_, name, label, about)| Choice::new(*name, *label).note(about))
        .collect();
    let own = wear(config, of).preset.name();
    let usual = Preset::default().name();
    Field::choice(&id(of, PRESET), "Style", own, usual, options).drawn()
}

fn details(of: &str, config: &Config, look: &Look) -> Vec<Field> {
    let now = values(of, &dress(config, of, look));
    let usual = usual_values(config, of, look);
    let field = |key: &str, label: &str, kind| {
        let id = id(of, key);
        Field::new(&id, label, now[&id].clone(), usual[&id].clone(), kind)
    };
    let colour = |key: &str, label: &str| field(key, label, Kind::Colour);
    let number = |key: &str, label: &str, (least, most): (f32, f32), step: f64, unit: &str| {
        let id = id(of, key);
        let value = |all: &Changes| all[&id].as_f64().unwrap_or_default();
        let range = (f64::from(least), f64::from(most), step);
        let field = Field::number(&id, label, value(&now), value(&usual), range);
        if unit.is_empty() {
            field
        } else {
            field.unit(unit)
        }
    };
    let blur = id(of, "blur");
    let is_on = |all: &Changes| all[&blur] == true;
    vec![
        colour("colour", "Background"),
        colour("second-colour", "Second colour")
            .help("Another one than the first makes a gradient."),
        number(OPACITY, "Opacity", (0.0, 1.0), 0.02, ""),
        Field::toggle(&blur, "Blur", is_on(&now), is_on(&usual))
            .help("Behind a background that is not opaque."),
        number("corners", "Corners", CORNERS, 1.0, "px"),
        colour("text-colour", "Text"),
        number("border", "Border", BORDERS, 1.0, "px"),
        colour("border-colour", "Border and glow"),
        number("glow", "Glow", GLOWS, 1.0, "px"),
    ]
}

pub fn of_bar(config: &Config, look: &Look) -> [Group; 2] {
    let mut details = details(BAR, config, look);
    let corners = id(BAR, "corners");
    for field in &mut details {
        if field.id == corners {
            let own = field.clone().help("Not for one surface.");
            *field = own.when("bar.style", &["groups", "islands", "parts"]);
        }
    }
    [
        Group::new("Style", vec![cards(BAR, config)]),
        Group::new("Details of the style", details)
            .note("Another style takes back the changes here."),
    ]
}

pub fn of_notes(config: &Config, look: &Look) -> [Group; 5] {
    let (own, usual) = (&config.notifications, Config::default().notifications);
    let live = Live {
        tip: Some(TIP.into()),
        ..Live::default()
    };
    let places = Corner::ALL.iter();
    let places = places.map(|(_, name, label)| Choice::new(*name, *label));
    let place = Field::choice(
        "notifications.place",
        "Place",
        own.place.name(),
        usual.place.name(),
        places.collect(),
    );
    let (least, most) = WIDTHS;
    let width = Field::number(
        "notifications.width",
        "Width",
        own.width.into(),
        usual.width.into(),
        (least.into(), most.into(), 10.0),
    );
    let stripe = Field::toggle(
        "notifications.stripe",
        "Coloured strip",
        own.stripe,
        usual.stripe,
    );
    let tests = vec![
        Button::new(TEST, "Send a notification"),
        Button::new(ALARM, "Send a critical one"),
    ];
    let mut details = details(NOTES, config, look);
    details.push(stripe.help("At the left side of each notification."));
    [
        Group::new("", vec![Field::windows(PREVIEW, "Preview", live).drawn()]),
        Group::new(
            "Test",
            vec![
                Field::buttons("notifications.tests", "Notifications", tests)
                    .help("They have the style that is applied. Do not disturb hides them."),
            ],
        ),
        Group::new("Place and size", vec![place, width.unit("px")]),
        Group::new("Style", vec![cards(NOTES, config)]),
        Group::new("Details of the style", details)
            .note("Another style takes back the changes here."),
    ]
}

fn table<'a>(parent: &'a mut dyn TableLike, name: &str) -> Result<&'a mut dyn TableLike, String> {
    let item = parent.entry(name).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    let wrong = || format!("{name} is not a table");
    item.as_table_like_mut().ok_or_else(wrong)
}

pub fn put(document: &mut DocumentMut, own: BTreeMap<&str, Option<Item>>) -> Result<(), String> {
    for of in [BAR, NOTES] {
        let is_own = |id: &&str| split(id).is_some_and(|(known, _)| known == of);
        if !own.keys().any(is_own) {
            continue;
        }
        let whole = table(document.as_table_mut(), of)?;
        if own.contains_key(id(of, PRESET).as_str()) {
            whole.remove(LOOK);
            whole.remove(OPACITY);
        }
        if own.contains_key(id(of, OPACITY).as_str()) {
            whole.remove(OPACITY);
        }
        let look = table(whole, LOOK)?;
        for (id, item) in &own {
            let Some((_, key)) = split(id).filter(|(known, _)| *known == of) else {
                continue;
            };
            match item {
                Some(item) => {
                    look.insert(key, item.clone());
                }
                None => {
                    look.remove(key);
                }
            }
        }
        if look.is_empty() {
            whole.remove(LOOK);
        }
        if whole.is_empty() {
            document.remove(of);
        }
    }
    Ok(())
}
