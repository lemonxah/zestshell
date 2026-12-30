use crate::config::{COLDEST, Config, LATEST, Showing, WARMEST};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use toml_edit::{DocumentMut, Item, Table};
use zestshell_common::lang;
use zestshell_settings_protocol::{Choice, Field, Group, Kind, Page};

pub const APP: &str = "notifications.apps.";
const MOST_APPS: usize = 60;

fn choice(id: &str, label: &str, value: &str, usual: &str, options: &[(&str, &str)]) -> Field {
    let options = Choice::list(options);
    let kind = Kind::Choice {
        options,
        unset: None,
    };
    Field::new(id, label, json!(value), json!(usual), kind)
}

fn text(id: &str, label: &str, value: &str, usual: &str) -> Field {
    Field::new(id, label, json!(value), json!(usual), Kind::Text)
}

fn number(
    id: &str,
    label: &str,
    (value, usual): (u32, u32),
    (min, max, step): (u32, u32, u32),
    unit: Option<&str>,
) -> Field {
    let kind = Kind::Number {
        min: min.into(),
        max: max.into(),
        step: step.into(),
        unit: unit.map(str::to_owned),
    };
    Field::new(id, label, json!(value), json!(usual), kind)
}

pub fn language(config: &Config) -> Group {
    let mut options = vec![Choice::new("en", "English")];
    let known = lang::all().into_iter();
    options.extend(known.map(|(value, label)| Choice::new(value, label)));
    if let Some(chosen) = &config.language
        && !options.iter().any(|option| option.value == *chosen)
    {
        options.push(Choice::new(chosen, chosen));
    }
    let kind = Kind::Choice {
        options,
        unset: Some("The language of the system".into()),
    };
    let value = json!(config.language);
    let language = Field::new("language", "Language", value, Value::Null, kind)
        .help("For the shell and the settings app. Texts without a translation stay in English.");
    Group::new("Language", vec![language])
}

pub fn motion(config: &Config, usual: &Config) -> Group {
    let animations = choice(
        "animations",
        "Animations",
        config.animations.name(),
        usual.animations.name(),
        &[
            ("all", "All"),
            ("short", "Short ones only"),
            ("off", "None"),
        ],
    );
    let help =
        "Short ones end after a moment. The bars that move while music plays are not one of them.";
    Group::new("Motion", vec![animations.help(help)])
}

pub const STYLES: [(&str, &str); 4] = [
    ("solid", "One surface"),
    ("groups", "Three groups"),
    ("islands", "Islands"),
    ("parts", "Each part"),
];

pub fn place(config: &Config, usual: &Config) -> Group {
    let (bar, usual) = (&config.bar, &usual.bar);
    Group::new(
        "Place",
        vec![
            choice(
                "bar.place",
                "Edge",
                bar.place.name(),
                usual.place.name(),
                &[
                    ("top", "Top"),
                    ("bottom", "Bottom"),
                    ("left", "Left"),
                    ("right", "Right"),
                ],
            )
            .spread(),
            choice(
                "bar.style",
                "Style",
                bar.style.name(),
                usual.style.name(),
                &STYLES,
            )
            .spread(),
        ],
    )
}

pub fn time(config: &Config, usual: &Config) -> Page {
    let (clock, usual_clock) = (&config.clock, &usual.clock);
    let sources = config.calendars.sources.join(", ");
    let clock = vec![
        text("clock.format", "Format", &clock.format, &usual_clock.format).help("As in strftime."),
        text(
            "clock.other-format",
            "Format after a right click",
            &clock.other_format,
            &usual_clock.other_format,
        ),
        Field::toggle(
            "clock.week-starts-on-sunday",
            "Weeks start on Sunday",
            clock.week_starts_on_sunday,
            usual_clock.week_starts_on_sunday,
        ),
    ];
    let help = "Files that end with .ics, folders with such files, and addresses that start with https:// or webcal://. Separated by commas.";
    let calendars = vec![
        text("calendars.sources", "Calendars", &sources, "").help(help),
        number(
            "calendars.remind-minutes",
            "Remind before an event",
            (
                config.calendars.remind_minutes,
                usual.calendars.remind_minutes,
            ),
            (0, 120, 1),
            Some("min"),
        )
        .help("0 turns it off."),
    ];
    Page::new(
        "Clock and calendar",
        vec![Group::new("Clock", clock), Group::new("Events", calendars)],
    )
}

pub fn quiet(config: &Config, usual: &Config) -> Group {
    let (notes, usual) = (&config.notifications, &usual.notifications);
    let fields = vec![
        Field::toggle(
            "notifications.quiet-in-fullscreen",
            "While an app fills the screen",
            notes.quiet_in_fullscreen,
            usual.quiet_in_fullscreen,
        ),
        Field::toggle(
            "notifications.quiet-while-sharing",
            "While the screen is shared",
            notes.quiet_while_sharing,
            usual.quiet_while_sharing,
        ),
    ];
    let note = "Notifications are only put in the list. Critical ones are always shown.";
    Group::new("Do not disturb by itself", fields).note(note)
}

pub fn list(config: &Config, usual: &Config) -> Group {
    let (notes, usual) = (&config.notifications, &usual.notifications);
    let kept = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    let fields = vec![
        Field::toggle(
            "notifications.remember",
            "Keep the list after a restart",
            notes.remember,
            usual.remember,
        ),
        number(
            "notifications.kept",
            "Most in the list",
            (kept(notes.kept), kept(usual.kept)),
            (0, 1000, 10),
            None,
        ),
    ];
    Group::new("List", fields)
}

pub fn apps(config: &Config, heard: &[String]) -> Group {
    let rules = &config.notifications.apps;
    let mut names: BTreeSet<&String> = rules.keys().collect();
    names.extend(heard.iter().filter(|name| !name.is_empty()));
    let fields = names.into_iter().take(MOST_APPS).map(|name| {
        let value = rules.get(name).copied().unwrap_or_default();
        let options = [
            (Showing::Show, "Show"),
            (Showing::Always, "Show, also with do not disturb"),
            (Showing::List, "Only in the list"),
            (Showing::Nothing, "Ignore"),
        ];
        choice(
            &format!("{APP}{name}"),
            name,
            value.name(),
            Showing::Show.name(),
            &options.map(|(showing, label)| (showing.name(), label)),
        )
    });
    let note = "Programs are shown here after their first notification.";
    Group::new("Programs", fields.collect()).note(note)
}

pub fn put_app(document: &mut DocumentMut, name: &str, value: &Value) -> Result<(), String> {
    let new = || Item::Table(Table::new());
    let wrong = || "notifications.apps is not a table".to_owned();
    let notes = document
        .entry("notifications")
        .or_insert_with(new)
        .as_table_like_mut()
        .ok_or_else(wrong)?;
    let apps = notes
        .entry("apps")
        .or_insert_with(new)
        .as_table_like_mut()
        .ok_or_else(wrong)?;
    match value.as_str() {
        Some(value) if value != Showing::Show.name() => {
            apps.insert(name, toml_edit::value(value));
        }
        _ => {
            apps.remove(name);
        }
    }
    if apps.is_empty() {
        notes.remove("apps");
    }
    if notes.is_empty() {
        document.remove("notifications");
    }
    Ok(())
}

pub fn light(config: &Config, usual: &Config) -> Page {
    let (night, usual_night) = (&config.night, &usual.night);
    let (batteries, usual_batteries) = (&config.batteries, &usual.batteries);
    let times = vec![
        Field::toggle(
            "night.enabled",
            "Turn on by the time",
            night.enabled,
            usual_night.enabled,
        ),
        text("night.from", "From", &night.from, &usual_night.from),
        text("night.to", "To", &night.to, &usual_night.to),
        number(
            "night.temperature",
            "Colour temperature",
            (night.temperature, usual_night.temperature),
            (WARMEST, COLDEST, 100),
            Some("K"),
        )
        .help("Lower is warmer."),
    ];
    let monitors = Field::toggle(
        "brightness.monitors",
        "Change the lamp of external monitors",
        config.brightness.monitors,
        usual.brightness.monitors,
    )
    .help("Needs access to the i2c devices and a monitor with DDC/CI. Without it, the picture is made darker.");
    let levels = vec![
        number(
            "batteries.low",
            "Low",
            (batteries.low, usual_batteries.low),
            (0, 50, 1),
            Some("%"),
        )
        .help("0 turns it off."),
        number(
            "batteries.critical",
            "Critical",
            (batteries.critical, usual_batteries.critical),
            (0, 50, 1),
            Some("%"),
        ),
    ];
    let note = "The quick settings turn it on and off until the next of these times.";
    Page::new(
        "Light and power",
        vec![
            Group::new("Night light", times).note(note),
            Group::new("Brightness", vec![monitors]),
            Group::new("Battery warnings", levels)
                .note("For the battery of a laptop and for wireless devices."),
        ],
    )
}

pub fn captures(config: &Config, usual: &Config) -> Page {
    let (own, usual) = (&config.captures, &usual.captures);
    let places = vec![
        text(
            "captures.pictures",
            "Folder of screenshots",
            &own.pictures,
            &usual.pictures,
        ),
        text(
            "captures.videos",
            "Folder of recordings",
            &own.videos,
            &usual.videos,
        ),
    ];
    let ways = vec![
        number(
            "captures.frames",
            "Pictures of a recording",
            (own.frames, usual.frames),
            (1, 120, 1),
            Some("/s"),
        ),
        Field::toggle(
            "captures.sound",
            "Play a sound after a screenshot",
            own.sound,
            usual.sound,
        ),
    ];
    Page::new(
        "Screenshots",
        vec![Group::new("Folders", places), Group::new("", ways)],
    )
}

pub fn launcher(config: &Config, usual: &Config) -> Page {
    let words = |list: &[String]| list.join(", ");
    let folders = text(
        "launcher.folders",
        "Folders that are searched",
        &words(&config.launcher.folders),
        &words(&usual.launcher.folders),
    )
    .help("For the tab Files. Separated by commas. Hidden files are left out.");
    Page::new("Launcher", vec![Group::new("Files", vec![folders])])
}

pub fn sleep(config: &Config, usual: &Config) -> Group {
    let fields = vec![
        number(
            "sleep.minutes",
            "Sleep after",
            (config.sleep.minutes, usual.sleep.minutes),
            (0, LATEST, 1),
            Some("min"),
        ),
        Field::toggle(
            "sleep.only-on-battery",
            "Only without a charger",
            config.sleep.only_on_battery,
            usual.sleep.only_on_battery,
        ),
    ];
    Group::new("Sleep", fields).note("0 turns it off.")
}

pub fn awake(config: &Config, usual: &Config) -> Group {
    let (screens, usual) = (&config.screens, &usual.screens);
    let fields = vec![
        Field::toggle(
            "screens.controllers-keep-awake",
            "Game controllers count as use",
            screens.controllers_keep_awake,
            usual.controllers_keep_awake,
        ),
        Field::toggle(
            "screens.programs-keep-awake",
            "Programs can keep the computer awake",
            screens.programs_keep_awake,
            usual.programs_keep_awake,
        )
        .help("Through the ScreenSaver service, as browsers and games do."),
    ];
    Group::new("What counts as use", fields)
}
