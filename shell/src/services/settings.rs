use super::{pages, parts};
use crate::config::{self, Config, MODULES};
use crate::icons::{self, Icons};
use crate::{spaces, system};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use toml_edit::{Array, DocumentMut, Item, Table};
use zbus::Connection;
use zestshell_common::apps::{self, App};
use zestshell_common::disks::{self, Mounted};
use zestshell_common::{files, hyprland, tables};
use zestshell_hue::Scheme;
use zestshell_settings_protocol::service::{self, Provider};
use zestshell_settings_protocol::{
    Changes, Choice, Description, Field, Group, Kind, PROTOCOL, Page,
};

const NAME: &str = "org.zest.Shell";
const LOCK: &str = "org.zest.Lock";
const SHOWN: &str = "bar.shown.";
const ORDER: &str = "workspaces.order.";

type Pages = fn(&Config, Option<String>) -> Description;

struct Shell {
    file: PathBuf,
    pages: Pages,
}

fn field(id: &str, label: &str, help: &str, value: Value, usual: Value, kind: Kind) -> Field {
    Field::new(id, label, value, usual, kind).help(help)
}

fn number(min: f64, max: f64, step: f64, unit: Option<&str>) -> Kind {
    Kind::Number {
        min,
        max,
        step,
        unit: unit.map(str::to_owned),
    }
}

fn monitors(known: &[String]) -> Vec<Choice> {
    let mut choices: Vec<Choice> = hyprland::monitor_labels()
        .into_iter()
        .map(|(name, label)| Choice::new(name, label))
        .collect();
    for name in known {
        if !choices.iter().any(|choice| choice.value == *name) {
            choices.push(Choice::new(name, name));
        }
    }
    choices
}

fn rounded(number: f32) -> f64 {
    (f64::from(number) * 100.0).round() / 100.0
}

fn title(name: &str) -> String {
    match name {
        "launcher" => "Launcher button",
        "apps" => "Pinned apps",
        "system" => "Disk, memory, temperature and processor",
        "devices" => "Batteries of devices",
        "quick" => "Quick settings",
        "activity" => "Recording, timers and events",
        "title" => "Window title",
        "workspaces" => "Workspaces",
        "privacy" => "Microphone, camera and screen sharing in use",
        "media" => "Media player",
        "focus" => "Focus mode",
        "theme" => "Light and dark",
        "profile" => "Power profile",
        "sound" => "Volume and microphone",
        "connections" => "Network and Bluetooth",
        "battery" => "Battery",
        "tray" => "Tray icons",
        "clock" => "Clock",
        "notifications" => "Notifications",
        "power" => "Power menu",
        other => return format!("{other} (command)"),
    }
    .into()
}

fn installed(config: &Config) -> Vec<Choice> {
    let mut icons = Icons::default();
    icons.use_theme(&config.icon_theme.clone().unwrap_or_else(icons::chosen));
    let apps = apps::load_all();
    let mut names = BTreeMap::new();
    for app in &apps {
        *names.entry(app.name.to_lowercase()).or_insert(0) += 1;
    }
    let choice = |app: &App| {
        let label = if names[&app.name.to_lowercase()] > 1 {
            format!("{} ({})", app.name, app.id)
        } else {
            app.name.clone()
        };
        Choice::new(app.id.as_str(), label).picture(icons.path(&app.icon))
    };
    let mut choices: Vec<Choice> = apps.iter().map(choice).collect();
    choices.sort_by_key(|choice| choice.label.to_lowercase());
    choices
}

fn shown_disks(chosen: &[String], usual: &[String]) -> Field {
    let choice = |mounted: &Mounted| {
        let folder = mounted.folder.display().to_string();
        let about = if mounted.is_local {
            system::disk(&folder).map(|disk| system::amount(disk.total))
        } else {
            Some(mounted.source.clone())
        };
        let label = about.map_or_else(|| folder.clone(), |about| format!("{folder}  ({about})"));
        Choice::new(folder, label)
    };
    let mut options: Vec<Choice> = disks::mounted().iter().map(choice).collect();
    let mut known = |names: &[String]| {
        let known = names.iter().map(|name| {
            let folder = files::expand(name).display().to_string();
            if options.iter().any(|option| option.value == folder) {
                return folder;
            }
            if !options.iter().any(|option| option.value == *name) {
                options.push(Choice::new(name.as_str(), format!("{name}  (folder)")));
            }
            name.clone()
        });
        known.collect::<Vec<_>>()
    };
    let (chosen, usual) = (known(chosen), known(usual));
    Field::several("system.disks", "Shown disks", &chosen, &usual, options)
        .help("Their free space is shown in the bar and in its popup.")
}

fn heard() -> Vec<String> {
    let text = std::fs::read_to_string(files::state().join("notifications.json"));
    crate::notes::programs(&text.unwrap_or_default())
}

fn words(list: &[String]) -> String {
    list.join(", ")
}

impl Shell {
    fn load(&self) -> (Config, Option<String>) {
        match Config::load(&self.file) {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(error)),
        }
    }

    fn save(&self, changes: &Changes) -> Result<(), String> {
        let text = changed(&tables::read(&self.file)?, changes)?;
        self.write(&text)
    }

    fn write(&self, text: &str) -> Result<(), String> {
        files::replace(&self.file, text)
            .map_err(|error| format!("{}: {error}", self.file.display()))
    }
}

const LISTS: [&str; 4] = [
    "bar.monitors",
    "wallpapers.folders",
    "calendars.sources",
    "launcher.folders",
];

fn item(id: &str, value: &Value) -> Result<Option<Item>, String> {
    let wrong = || format!("the value of {id} does not fit");
    Ok(Some(match value {
        Value::Null => return Ok(None),
        Value::Bool(value) => toml_edit::value(*value),
        Value::Number(number) => match number.as_f64() {
            Some(number) if number.fract() == 0.0 && !id.ends_with("opacity") => {
                toml_edit::value(number as i64)
            }
            Some(number) => toml_edit::value(number),
            None => return Err(wrong()),
        },
        Value::String(text) if LISTS.contains(&id) => {
            let list: Array = text
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
            toml_edit::value(list)
        }
        Value::String(text) if text.is_empty() => return Ok(None),
        Value::String(text) => toml_edit::value(text.as_str()),
        Value::Array(list) => {
            let list: Option<Array> = list.iter().map(Value::as_str).collect();
            toml_edit::value(list.ok_or_else(wrong)?)
        }
        Value::Object(_) => return Err(wrong()),
    }))
}

fn ordinal(place: usize) -> String {
    let words = ["First", "Second", "Third", "Fourth", "Fifth", "Sixth"];
    words
        .get(place)
        .map_or_else(|| format!("{}th", place + 1), |word| (*word).into())
}

fn exchanged(mut names: Vec<String>, wishes: &[(usize, String)]) -> Vec<String> {
    for (place, name) in wishes {
        if let Some(from) = names.iter().position(|one| one == name)
            && *place < names.len()
        {
            names.swap(*place, from);
        }
    }
    names
}

fn put_in_order(
    document: &mut DocumentMut,
    config: &Config,
    wishes: &[(usize, String)],
) -> Result<(), String> {
    let (present, usual) = spaces::known(&config.workspaces.order);
    let names = exchanged(present, wishes);
    let table = document
        .entry("workspaces")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or("workspaces is not a table")?;
    if names == usual {
        table.remove("order");
    } else {
        let names: Array = names.iter().map(String::as_str).collect();
        table.insert("order", toml_edit::value(names));
    }
    Ok(())
}

fn order(config: &Config) -> Option<Group> {
    let (present, usual) = spaces::known(&config.workspaces.order);
    if present.len() < 2 {
        return None;
    }
    let options = monitors(&present);
    let fields = present.iter().zip(&usual).enumerate();
    let fields = fields.map(|(place, (name, usual))| {
        field(
            &format!("{ORDER}{place}"),
            &format!("{} monitor", ordinal(place)),
            "",
            json!(name),
            json!(usual),
            Kind::Choice {
                options: options.clone(),
                unset: None,
            },
        )
    });
    let note = "The first monitor gets the first numbers. A monitor that you choose changes places with the one that was there. Windows stay on their monitor.";
    Some(Group::new("Order of the numbers", fields.collect()).note(note))
}

fn hide(document: &mut DocumentMut, monitor: &str, parts: &[String]) -> Result<(), String> {
    let wrong = || "bar.hidden is not a table".to_owned();
    let new = || Item::Table(Table::new());
    let bar = document
        .entry("bar")
        .or_insert_with(new)
        .as_table_like_mut()
        .ok_or_else(wrong)?;
    let monitors = bar
        .entry("hidden")
        .or_insert_with(new)
        .as_table_like_mut()
        .ok_or_else(wrong)?;
    if parts.is_empty() {
        monitors.remove(monitor);
    } else {
        let parts: Array = parts.iter().map(String::as_str).collect();
        monitors.insert(monitor, toml_edit::value(parts));
    }
    if monitors.is_empty() {
        bar.remove("hidden");
    }
    Ok(())
}

fn changed(text: &str, changes: &Changes) -> Result<String, String> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let config = Config::read(text)?;
    let known = [describe(&config, None), idle(&config, None)];
    let mut wishes = Vec::new();
    let mut own = Vec::new();
    for (id, value) in changes {
        let field = known
            .iter()
            .find_map(|description| description.field(id))
            .ok_or_else(|| format!("{id} is not known"))?;
        if !(value.is_null() || field.accepts(value)) {
            return Err(format!("the value of {} does not fit", field.label));
        }
        if let Some(place) = id.strip_prefix(ORDER) {
            let name = value.as_str().or(field.usual.as_str());
            let place = place.parse().map_err(|_| format!("{id} is not known"))?;
            wishes.extend(name.map(|name| (place, name.to_owned())));
            continue;
        }
        if id == parts::NEW {
            parts::add(&mut document, value.as_str().unwrap_or_default())?;
            continue;
        }
        if parts::split(id).is_some() {
            own.push((id, value));
            continue;
        }
        if let Some(name) = id.strip_prefix(pages::APP) {
            pages::put_app(&mut document, name, value)?;
            continue;
        }
        if let Some(monitor) = id.strip_prefix(SHOWN) {
            let shown = value.as_array();
            let is_hidden = |part: &&String| {
                shown.is_some_and(|shown| !shown.iter().any(|name| name == part.as_str()))
            };
            let hidden: Vec<String> = config.bar.parts().filter(is_hidden).cloned().collect();
            hide(&mut document, monitor, &hidden)?;
            continue;
        }
        let item = item(id, value)?;
        tables::put(&mut document, id, item)?;
    }
    if !wishes.is_empty() {
        put_in_order(&mut document, &config, &wishes)?;
    }
    for (id, value) in own {
        parts::put(&mut document, id, value)?;
    }
    let text = document.to_string();
    Config::read(&text)?;
    Ok(text)
}

fn without(text: &str, id: &str) -> Result<String, String> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    parts::remove(&mut document, id)?;
    let text = document.to_string();
    Config::read(&text)?;
    Ok(text)
}

fn screens(config: &Config) -> Page {
    let bar = &config.bar;
    let named: Vec<String> = bar
        .monitors
        .iter()
        .chain(bar.hidden.keys())
        .cloned()
        .collect();
    let known = monitors(&named);
    let mut parts: Vec<&String> = Vec::new();
    for part in bar.parts() {
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    let options: Vec<Choice> = parts
        .iter()
        .map(|part| Choice::new(part.as_str(), title(part)))
        .collect();
    let main = config.main_monitor.as_slice();
    let mut groups = vec![Group::new(
        "",
        vec![
            field(
                "main-monitor",
                "Main monitor",
                "Its wallpaper gives the colours when they come from the main monitor.",
                json!(config.main_monitor),
                Value::Null,
                Kind::Choice {
                    options: monitors(main),
                    unset: Some("The largest monitor".into()),
                },
            ),
            field(
                "bar.monitors",
                "Monitors with a bar",
                "None means all.",
                json!(bar.monitors),
                json!([]),
                Kind::Several {
                    options: known.clone(),
                },
            ),
        ],
    )];
    groups.extend(known.iter().map(|monitor| {
        let shown: Vec<&String> = parts
            .iter()
            .copied()
            .filter(|part| bar.shows(part, &monitor.value))
            .collect();
        let field = field(
            &format!("{SHOWN}{}", monitor.value),
            "Shown here",
            "",
            json!(shown),
            json!(parts),
            Kind::Several {
                options: options.clone(),
            },
        );
        let group = Group::new(&monitor.label, vec![field]);
        if bar.is_on(&monitor.value) {
            group
        } else {
            group.note("This monitor has no bar.")
        }
    }));
    Page::new("Monitors", groups).note("Parts are added to the bar on the page Bar.")
}

fn typefaces(config: &Config, usual: &Config) -> Page {
    let fixed = config.fixed_font.as_deref().unwrap_or_default();
    let fields = vec![
        Field::font("font", "Font", &config.font, &usual.font)
            .help("For the bar, the launcher, all popups and the settings app."),
        Field::font("fixed-font", "Font with a fixed width", fixed, "")
            .fixed()
            .unset("Chosen by each program")
            .help("For terminals and code, when the fonts are used in all programs."),
        Field::toggle(
            "fonts-everywhere",
            "Use these fonts in all programs",
            config.fonts_everywhere,
            usual.fonts_everywhere,
        )
        .help("Sets them for GTK and KDE apps, zestfiles and zestterm. The sizes stay."),
    ];
    let note = "A font that is changed in one program afterwards stays until the font here is changed again. The login and lock screen have their own setting.";
    let groups = vec![
        pages::language(config),
        Group::new("Fonts", fields).note(note),
        pages::motion(config, usual),
    ];
    Page::new("General", groups)
}

fn idle(config: &Config, problem: Option<String>) -> Description {
    let usual = Config::default();
    let minutes = |id: &str, label: &str, value: u32, usual: u32| {
        let kind = number(0.0, f64::from(config::LONGEST), 1.0, Some("min"));
        field(id, label, "", json!(value), json!(usual), kind)
    };
    let (screens, lock) = (&config.screens, &config.lock);
    let times = vec![
        minutes(
            "screens.dim-minutes",
            "Dim the screens after",
            screens.dim_minutes,
            usual.screens.dim_minutes,
        ),
        minutes(
            "lock.minutes",
            "Lock after",
            lock.minutes,
            usual.lock.minutes,
        ),
        minutes(
            "screens.off-minutes",
            "Turn the screens off after",
            screens.off_minutes,
            usual.screens.off_minutes,
        ),
    ];
    let command = Field::new(
        "programs.lock",
        "Command",
        json!(config.programs.lock),
        json!(usual.programs.lock),
        Kind::Text,
    );
    let locking = vec![
        Field::toggle(
            "lock.before-sleep",
            "Lock before the computer goes to sleep",
            lock.before_sleep,
            usual.lock.before_sleep,
        ),
        command.help("The program that locks the screen."),
    ];
    let note = "Time without use of the mouse and keyboard. 0 turns it off. Using them brings the screens back. Keep awake in the quick settings and most video players hold these times back.";
    let groups = vec![
        Group::new("When nothing is used", times).note(note),
        pages::sleep(config, &usual),
        pages::awake(config, &usual),
        Group::new("Lock", locking),
    ];
    Description {
        protocol: PROTOCOL,
        problem,
        pages: vec![Page::new("Idle", groups)],
    }
}

fn describe(config: &Config, problem: Option<String>) -> Description {
    let usual = Config::default();
    let parts: Vec<Choice> = MODULES
        .iter()
        .map(|name| (*name).to_owned())
        .chain(config.commands.keys().cloned())
        .map(|name| Choice::new(name.as_str(), title(&name)))
        .collect();
    let part = |id: &str, label: &str, value: &[String], usual: &[String]| {
        Field::list(id, label, value, usual, parts.clone(), "Add a part")
    };
    let text = |id: &str, label: &str, help: &str, value: &str, usual: &str| {
        field(id, label, help, json!(value), json!(usual), Kind::Text)
    };
    let toggle = |id: &str, label: &str, help: &str, value: bool, usual: bool| {
        field(id, label, help, json!(value), json!(usual), Kind::Toggle)
    };
    let schemes = Scheme::ALL
        .into_iter()
        .map(|scheme| Choice::new(scheme.name(), scheme.name().replace('-', " ")))
        .collect();
    let optional = |text: &Option<String>| text.clone().unwrap_or_default();
    Description {
        protocol: PROTOCOL,
        problem,
        pages: vec![
            typefaces(config, &usual),
            Page {
                title: "Bar".into(),
                groups: vec![
                    pages::place(config, &usual),
                    Group::new(
                        "Size",
                        vec![
                            field(
                                "bar.height",
                                "Height",
                                "",
                                json!(config.bar.height),
                                json!(usual.bar.height),
                                number(24.0, 96.0, 1.0, Some("px")),
                            ),
                            field(
                                "bar.width",
                                "Width at the left or right edge",
                                "",
                                json!(config.bar.width),
                                json!(usual.bar.width),
                                number(36.0, 120.0, 1.0, Some("px")),
                            ),
                            field(
                                "bar.text-size",
                                "Text size",
                                "",
                                json!(rounded(config.bar.text_size)),
                                json!(rounded(usual.bar.text_size)),
                                number(8.0, 32.0, 0.5, Some("px")),
                            ),
                            field(
                                "bar.opacity",
                                "Opacity",
                                "The wallpaper is seen through the bar below 1.",
                                json!(rounded(config.bar.opacity)),
                                json!(rounded(usual.bar.opacity)),
                                number(0.0, 1.0, 0.02, None),
                            ),
                        ],
                    ),
                    Group::new(
                        "Parts",
                        vec![
                            part("bar.left", "Left", &config.bar.left, &usual.bar.left),
                            part(
                                "bar.centre",
                                "Middle",
                                &config.bar.centre,
                                &usual.bar.centre,
                            ),
                            part("bar.right", "Right", &config.bar.right, &usual.bar.right),
                        ],
                    )
                    .note("Shown in the bar in this order. More parts can be made on the page Your own parts."),
                    Group::new(
                        "System",
                        vec![
                            toggle(
                                "system.numbers",
                                "Show numbers next to the rings",
                                "",
                                config.system.numbers,
                                usual.system.numbers,
                            ),
                            shown_disks(&config.system.disks, &usual.system.disks),
                        ],
                    ),
                    Group::new(
                        "Pinned apps",
                        vec![
                            Field::list(
                                "apps.pinned",
                                "Apps",
                                &config.apps.pinned,
                                &usual.apps.pinned,
                                installed(config),
                                "Add an app",
                            )
                            .help("Shown in the bar in this order."),
                        ],
                    ),
                ],
                ..Page::default()
            },
            parts::page(config),
            screens(config),
            pages::time(config, &usual),
            Page {
                title: "Workspaces".into(),
                groups: std::iter::once(Group {
                    fields: vec![
                        field(
                            "workspaces.per-screen",
                            "Workspaces of each monitor",
                            "0 uses the workspace rules of Hyprland, without the order below.",
                            json!(config.workspaces.per_screen),
                            json!(usual.workspaces.per_screen),
                            number(0.0, 20.0, 1.0, None),
                        ),
                        field(
                            "workspaces.labels",
                            "Labels",
                            "",
                            json!(config.workspaces.labels.name()),
                            json!(usual.workspaces.labels.name()),
                            Kind::Choice {
                                options: Choice::list(&[
                                    ("name", "Name of the workspace"),
                                    ("place", "Place on the monitor"),
                                    ("dots", "Dots"),
                                    ("apps", "Icon of the last window"),
                                ]),
                                unset: None,
                            },
                        ),
                        toggle(
                            "workspaces.all-screens",
                            "Show the workspaces of all monitors on every bar",
                            "",
                            config.workspaces.all_screens,
                            usual.workspaces.all_screens,
                        ),
                    ],
                    ..Group::default()
                })
                .chain(order(config))
                .collect(),
                ..Page::default()
            },
            Page {
                title: "Notifications".into(),
                groups: vec![
                    Group {
                        fields: vec![
                            field(
                                "notifications.seconds",
                                "Time on the screen",
                                "",
                                json!(config.notifications.seconds),
                                json!(usual.notifications.seconds),
                                number(1.0, 120.0, 1.0, Some("s")),
                            ),
                            field(
                                "notifications.low-seconds",
                                "Time on the screen for unimportant ones",
                                "",
                                json!(config.notifications.low_seconds),
                                json!(usual.notifications.low_seconds),
                                number(1.0, 120.0, 1.0, Some("s")),
                            ),
                            field(
                                "notifications.most",
                                "Most at the same time",
                                "",
                                json!(config.notifications.most),
                                json!(usual.notifications.most),
                                number(1.0, 10.0, 1.0, None),
                            ),
                            field(
                                "notifications.monitor",
                                "Monitor",
                                "",
                                json!(config.notifications.monitor),
                                Value::Null,
                                Kind::Choice {
                                    options: monitors(config.notifications.monitor.as_slice()),
                                    unset: Some("The focused monitor".into()),
                                },
                            ),
                            toggle(
                                "osd.enabled",
                                "Show volume changes on the screen",
                                "",
                                config.osd.enabled,
                                usual.osd.enabled,
                            ),
                            toggle(
                                "polkit.enabled",
                                "Ask for administrator passwords",
                                "Turn this off to use another polkit agent.",
                                config.polkit.enabled,
                                usual.polkit.enabled,
                            ),
                        ],
                        ..Group::default()
                    },
                    pages::quiet(config, &usual),
                    pages::list(config, &usual),
                    pages::apps(config, &heard()),
                ],
                ..Page::default()
            },
            Page {
                title: "Wallpaper and colours".into(),
                groups: vec![Group {
                    fields: vec![
                        text(
                            "wallpapers.folders",
                            "Wallpaper folders",
                            "Separated by commas.",
                            &words(&config.wallpapers.folders),
                            &words(&usual.wallpapers.folders),
                        ),
                        toggle(
                            "colours.from-wallpaper",
                            "Take the colours from the wallpaper",
                            "",
                            config.colours.from_wallpaper,
                            usual.colours.from_wallpaper,
                        ),
                        field(
                            "colours.wallpapers",
                            "Wallpapers that give the colours",
                            "The main monitor is chosen on the page Monitors.",
                            json!(config.colours.wallpapers.name()),
                            json!(usual.colours.wallpapers.name()),
                            Kind::Choice {
                                options: vec![
                                    Choice::new("all", "All monitors, averaged"),
                                    Choice::new("main", "The main monitor"),
                                ],
                                unset: None,
                            },
                        ),
                        field(
                            "colours.scheme",
                            "Colour scheme",
                            "",
                            json!(config.colours.scheme.name()),
                            json!(usual.colours.scheme.name()),
                            Kind::Choice {
                                options: schemes,
                                unset: None,
                            },
                        ),
                        toggle(
                            "colours.icons",
                            "Colour the folders of the Papirus icons",
                            "Needs the package papirus-icon-theme.",
                            config.colours.icons,
                            usual.colours.icons,
                        ),
                    ],
                    ..Group::default()
                }],
                ..Page::default()
            },
            pages::light(config, &usual),
            pages::captures(config, &usual),
            pages::launcher(config, &usual),
            Page {
                title: "Programs".into(),
                note: Some("Commands that the shell starts.".into()),
                groups: vec![Group {
                    fields: vec![
                        text(
                            "programs.terminal",
                            "Terminal",
                            "",
                            &config.programs.terminal,
                            &usual.programs.terminal,
                        ),
                        text(
                            "programs.log-out",
                            "Log out",
                            "Without a command it is hyprshutdown or the exit of Hyprland.",
                            &optional(&config.programs.log_out),
                            "",
                        ),
                        text(
                            "programs.sound",
                            "Sound settings",
                            "",
                            &config.programs.sound,
                            &usual.programs.sound,
                        ),
                        text(
                            "programs.screenshot",
                            "Screenshot",
                            "Without a command, the shell takes it.",
                            &optional(&config.programs.screenshot),
                            "",
                        ),
                        text(
                            "programs.recorder",
                            "Record the screen",
                            "Without a command, the shell records with ffmpeg.",
                            &optional(&config.programs.recorder),
                            "",
                        ),
                        text(
                            "programs.colour-picker",
                            "Pick a colour",
                            "The button is hidden without a command.",
                            &optional(&config.programs.colour_picker),
                            &optional(&usual.programs.colour_picker),
                        ),
                    ],
                    ..Group::default()
                }],
                ..Page::default()
            },
        ],
    }
}

impl Provider for Shell {
    fn describe(&mut self) -> Description {
        let (config, problem) = self.load();
        (self.pages)(&config, problem)
    }

    fn apply(&mut self, changes: Changes) -> Result<(), String> {
        self.save(&changes)
    }

    fn run(&mut self, id: &str) -> Result<(), String> {
        let text = without(&tables::read(&self.file)?, id)?;
        self.write(&text)
    }
}

async fn serve(bus: Connection, name: &str, pages: Pages) {
    let shell = Shell {
        file: config::file(),
        pages,
    };
    match service::serve(&bus, name, shell).await {
        Ok(()) => std::future::pending().await,
        Err(error) => eprintln!("zestshell: settings: {error}"),
    }
}

pub async fn run(bus: Connection) {
    serve(bus, NAME, describe).await;
}

pub async fn run_lock(bus: Connection) {
    serve(bus, LOCK, idle).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_description_is_valid() {
        let text = "[commands.pad]\nrun = \"a\"\n[bar]\nright = [\"pad\"]\nmonitors = [\"DP-9\"]\n";
        let description = describe(&Config::read(text).unwrap(), None);
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let json = serde_json::to_vec(&description).unwrap();
        assert_eq!(Description::read(&json).unwrap(), description);
    }

    #[test]
    fn disks_and_apps_that_are_not_there_stay_chosen() {
        let text = "[system]\ndisks = [\"/\", \"/not/there\"]\n[apps]\npinned = [\"b.gone\", \"a.gone\"]\n";
        let description = describe(&Config::read(text).unwrap(), None);
        let disks = description.field("system.disks").unwrap();
        assert_eq!(disks.value, json!(["/", "/not/there"]));
        let apps = description.field("apps.pinned").unwrap();
        assert_eq!(apps.value, json!(["b.gone", "a.gone"]));
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let changes = Changes::from([
            ("system.disks".into(), json!(["/"])),
            ("apps.pinned".into(), json!(["a.gone"])),
        ]);
        let config = Config::read(&changed(text, &changes).unwrap()).unwrap();
        assert_eq!(config.system.disks, ["/"]);
        assert_eq!(config.apps.pinned, ["a.gone"]);
    }

    #[test]
    fn changes_are_written_and_the_rest_stays() {
        let before =
            "font = \"A\"\n\n[bar]\nheight = 40\n[apps]\npinned = [\"org.x.Files\", \"kitty\"]\n";
        let changes = Changes::from([
            ("bar.height".into(), json!(36)),
            ("bar.opacity".into(), json!(1.0)),
            ("apps.pinned".into(), json!(["kitty", "org.x.Files"])),
            ("programs.screenshot".into(), json!("")),
            ("font".into(), Value::Null),
        ]);
        let after = changed(before, &changes).unwrap();
        let config = Config::read(&after).unwrap();
        assert_eq!(config.bar.height, 36);
        assert_eq!(config.bar.opacity, 1.0);
        assert_eq!(config.apps.pinned, ["kitty", "org.x.Files"]);
        assert_eq!(config.programs.screenshot, None);
        assert_eq!(config.font, Config::default().font);
    }

    #[test]
    fn the_parts_of_the_bar_keep_the_order_they_are_given() {
        let before = "[bar]\nright = [\"tray\", \"quick\", \"notifications\"]\n";
        let config = Config::read(before).unwrap();
        let description = describe(&config, None);
        let field = description.field("bar.right").unwrap();
        assert!(matches!(field.kind, Kind::List { .. }));
        assert_eq!(field.value, json!(["tray", "quick", "notifications"]));
        let order = json!(["quick", "notifications", "tray"]);
        let after = changed(before, &Changes::from([("bar.right".into(), order)])).unwrap();
        let config = Config::read(&after).unwrap();
        assert_eq!(config.bar.right, ["quick", "notifications", "tray"]);
    }

    #[test]
    fn parts_are_turned_off_and_on_for_one_monitor() {
        let before = "[bar]\nleft = [\"launcher\", \"system\"]\ncentre = []\nright = [\"clock\"]\n\n[bar.hidden]\nDP-8 = [\"clock\"]\nDP-9 = [\"system\"]\n\n[osd]\nenabled = false\n";
        let shown = |text: &str, monitor: &str| {
            let description = describe(&Config::read(text).unwrap(), None);
            description
                .field(&format!("bar.shown.{monitor}"))
                .map(|field| field.value.clone())
        };
        assert_eq!(shown(before, "DP-9"), Some(json!(["launcher", "clock"])));
        let change = |text: &str, value: Value| {
            changed(text, &Changes::from([("bar.shown.DP-9".into(), value)])).unwrap()
        };
        let less = change(before, json!(["clock"]));
        let config = Config::read(&less).unwrap();
        assert_eq!(config.bar.hidden["DP-9"], ["launcher", "system"]);
        assert_eq!(config.bar.hidden["DP-8"], ["clock"]);
        assert!(!config.osd.enabled);
        assert_eq!(shown(&less, "DP-9"), Some(json!(["clock"])));
        let nothing = Config::read(&change(before, json!([]))).unwrap();
        assert_eq!(nothing.bar.hidden["DP-9"].len(), 3);
        for all in [Value::Null, json!(["launcher", "system", "clock"])] {
            let config = Config::read(&change(before, all)).unwrap();
            assert_eq!(config.bar.hidden.keys().collect::<Vec<_>>(), ["DP-8"]);
        }
        let last = "[bar.hidden]\nDP-9 = [\"system\"]\n";
        assert!(!change(last, Value::Null).contains("hidden"));
    }

    #[test]
    fn a_part_of_one_monitor_is_refused_when_it_is_not_known() {
        let text = "[bar.hidden]\nDP-9 = [\"system\"]\n";
        for (id, value) in [
            ("bar.shown.DP-9", json!(["nothing"])),
            ("bar.shown.DP-77", json!(["clock"])),
        ] {
            let changes = Changes::from([(id.to_owned(), value)]);
            assert!(changed(text, &changes).is_err(), "{id}");
        }
    }

    #[test]
    fn a_part_is_made_filled_in_placed_and_removed() {
        let before = "font = \"A\"\n\n[bar]\nright = [\"clock\"]\n\n[osd]\nenabled = false\n";
        let change = |text: &str, changes: &[(&str, Value)]| {
            let changes = changes.iter();
            let changes = changes.map(|(id, value)| ((*id).to_owned(), value.clone()));
            changed(text, &changes.collect())
        };
        let made = change(before, &[("new-part", json!(" vpn "))]).unwrap();
        assert!(made.starts_with(before), "{made}");
        assert!(made.ends_with("[commands.vpn]\nevery = 30\n"), "{made}");
        let filled = [
            ("commands.vpn.run", json!("vpn-state")),
            ("commands.vpn.every", json!("5")),
            ("commands.vpn.text", json!("VPN {}")),
            ("commands.vpn.icons", json!("on=shield-check, off = shield")),
            ("commands.vpn.wheel-up", json!("a \"b\" 'c'")),
            ("commands.vpn.place", json!("right")),
        ];
        let filled = change(&made, &filled).unwrap();
        let config = Config::read(&filled).unwrap();
        let vpn = &config.commands["vpn"];
        assert_eq!(vpn.run.as_deref(), Some("vpn-state"));
        assert_eq!((vpn.every, vpn.text.as_deref()), (Some(5), Some("VPN {}")));
        assert_eq!(vpn.wheel_up.as_deref(), Some("a \"b\" 'c'"));
        assert_eq!(config.bar.right, ["clock", "vpn"]);
        let description = describe(&config, None);
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let value = |id: &str| description.field(id).unwrap().value.clone();
        assert_eq!(value("commands.vpn.place"), json!("right"));
        assert_eq!(value("commands.vpn.every"), json!("5"));
        let icons = json!("off=shield, on=shield-check");
        assert_eq!(value("commands.vpn.icons"), icons);
        let moved = [
            ("commands.vpn.place", json!("left")),
            ("commands.vpn.every", Value::Null),
            ("commands.vpn.icons", json!("moon, sun")),
        ];
        let moved = change(&filled, &moved).unwrap();
        let config = Config::read(&moved).unwrap();
        assert_eq!(config.bar.right, ["clock"]);
        let left = Config::read(before).unwrap().bar.left;
        assert_eq!(config.bar.left[..left.len()], left);
        assert_eq!(config.bar.left.last().unwrap(), "vpn");
        assert_eq!(config.commands["vpn"].every, None);
        let hidden = moved.replace(
            "[osd]",
            "[bar.hidden]\nDP-1 = [\"vpn\", \"clock\"]\n\n[osd]",
        );
        let gone = without(&hidden, "commands.vpn.remove").unwrap();
        let config = Config::read(&gone).unwrap();
        assert!(
            config.commands.is_empty() && !gone.contains("vpn"),
            "{gone}"
        );
        assert_eq!(config.bar.hidden["DP-1"], ["clock"]);
        assert!(!config.osd.enabled);
    }

    #[test]
    fn wrong_parts_are_refused() {
        let text = "[commands.a]\nrun = \"x\"\nevery = 45\n";
        let description = describe(&Config::read(text).unwrap(), None);
        assert_eq!(description.mistakes(), Vec::<String>::new());
        assert_eq!(
            description.field("commands.a.every").unwrap().value,
            json!("45")
        );
        let long = "x".repeat(41);
        for (id, value) in [
            ("new-part", "a"),
            ("new-part", "clock"),
            ("new-part", long.as_str()),
            ("commands.a.icons", "on=sun, moon"),
            ("commands.a.place", "top"),
            ("commands.b.run", "x"),
        ] {
            let changes = Changes::from([(id.to_owned(), json!(value))]);
            assert!(changed(text, &changes).is_err(), "{id} {value}");
        }
        for id in ["commands.b.remove", "commands.a.run", "bar.left"] {
            assert!(without(text, id).is_err(), "{id}");
        }
        assert_eq!(
            changed(text, &Changes::from([("new-part".into(), json!(""))])).unwrap(),
            text
        );
    }

    #[test]
    fn a_chosen_monitor_changes_places() {
        let names = || ["A", "B", "C"].map(String::from).to_vec();
        let wish = |place: usize, name: &str| (place, name.to_owned());
        assert_eq!(exchanged(names(), &[wish(0, "C")]), ["C", "B", "A"]);
        let all = [wish(0, "C"), wish(1, "A"), wish(2, "B")];
        assert_eq!(exchanged(names(), &all), ["C", "A", "B"]);
        assert_eq!(exchanged(names(), &[wish(0, "Z")]), names());
        assert_eq!(exchanged(names(), &[wish(7, "A")]), names());
    }

    #[test]
    fn the_order_of_the_monitors_is_written() {
        let before = "[workspaces]\nper-screen = 3\norder = [\"X-7\", \"X-8\", \"X-9\"]\n";
        let order = |text: &str| Config::read(text).unwrap().workspaces.order;
        let description = describe(&Config::read(before).unwrap(), None);
        assert_eq!(description.mistakes(), Vec::<String>::new());
        assert_eq!(
            description.field("workspaces.order.1").unwrap().value,
            json!("X-8")
        );
        let change = Changes::from([("workspaces.order.0".into(), json!("X-9"))]);
        let after = changed(before, &change).unwrap();
        assert_eq!(order(&after)[..3], ["X-9", "X-8", "X-7"]);
        let wrong = Changes::from([("workspaces.order.0".into(), json!("nothing"))]);
        assert!(changed(before, &wrong).is_err());
    }

    #[test]
    fn the_main_monitor_is_chosen_and_forgotten() {
        let before = "main-monitor = \"DP-9\"\n[bar]\nheight = 40\n";
        let change = |id: &str, value: Value| {
            let text = changed(before, &Changes::from([(id.into(), value)])).unwrap();
            Config::read(&text).unwrap()
        };
        let config = change("colours.wallpapers", json!("main"));
        assert_eq!(config.colours.wallpapers.name(), "main");
        assert_eq!(config.main_monitor.as_deref(), Some("DP-9"));
        assert_eq!(change("main-monitor", Value::Null).main_monitor, None);
        let added = Changes::from([("bar.height".into(), json!(36))]);
        assert!(changed(before, &added).unwrap().starts_with("main-monitor"));
    }

    #[test]
    fn a_program_gets_its_own_rule_for_notifications() {
        let before =
            "[notifications]\nseconds = 5\n\n[notifications.apps]\n\"org.x.Mail\" = \"list\"\n";
        let description = describe(&Config::read(before).unwrap(), None);
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let id = "notifications.apps.org.x.Mail";
        assert_eq!(description.field(id).unwrap().value, json!("list"));
        let change = |value: Value| {
            let text = changed(before, &Changes::from([(id.into(), value)])).unwrap();
            Config::read(&text).unwrap().notifications
        };
        let mail = "org.x.Mail".to_owned();
        assert_eq!(change(json!("nothing")).apps[&mail].name(), "nothing");
        for value in [json!("show"), Value::Null] {
            let notes = change(value);
            assert!(notes.apps.is_empty());
            assert_eq!(notes.seconds, 5);
        }
    }

    #[test]
    fn every_setting_of_the_new_pages_is_written() {
        let changes = Changes::from([
            ("animations".into(), json!("short")),
            ("language".into(), json!("de")),
            ("bar.place".into(), json!("left")),
            ("bar.style".into(), json!("solid")),
            ("bar.width".into(), json!(60)),
            ("system.numbers".into(), json!(true)),
            (
                "calendars.sources".into(),
                json!("~/a, https://b.org/c.ics"),
            ),
            ("calendars.remind-minutes".into(), json!(5)),
            ("notifications.quiet-in-fullscreen".into(), json!(false)),
            ("notifications.kept".into(), json!(20)),
            ("night.enabled".into(), json!(true)),
            ("night.from".into(), json!("21:30")),
            ("night.temperature".into(), json!(3000)),
            ("brightness.monitors".into(), json!(false)),
            ("batteries.low".into(), json!(20)),
            ("captures.frames".into(), json!(30)),
            ("launcher.folders".into(), json!("~/work")),
            ("sleep.minutes".into(), json!(30)),
            ("sleep.only-on-battery".into(), json!(true)),
            ("screens.controllers-keep-awake".into(), json!(false)),
        ]);
        let config = Config::read(&changed("", &changes).unwrap()).unwrap();
        assert!(config.bar.place.is_upright());
        assert_eq!((config.bar.style.name(), config.bar.width), ("solid", 60));
        assert_eq!(config.animations.name(), "short");
        assert_eq!(config.language.as_deref(), Some("de"));
        assert_eq!(config.calendars.sources, ["~/a", "https://b.org/c.ics"]);
        assert_eq!(config.night.from, "21:30");
        assert_eq!(config.launcher.folders, ["~/work"]);
        assert_eq!((config.sleep.minutes, config.captures.frames), (30, 30));
        assert!(!config.screens.controllers_keep_awake);
        let wrong = Changes::from([("night.from".into(), json!("half past nine"))]);
        assert!(changed("", &wrong).is_err());
    }

    #[test]
    fn the_fonts_are_written() {
        let before = "font = \"A\"\n[bar]\nheight = 40\n";
        let description = describe(&Config::read(before).unwrap(), None);
        assert_eq!(description.pages[0].title, "General");
        assert_eq!(description.field("fixed-font").unwrap().value, Value::Null);
        let changes = Changes::from([
            ("fixed-font".into(), json!("Fira Code")),
            ("fonts-everywhere".into(), json!(true)),
        ]);
        let after = changed(before, &changes).unwrap();
        let config = Config::read(&after).unwrap();
        assert_eq!(config.font, "A");
        assert_eq!(config.fixed_font.as_deref(), Some("Fira Code"));
        assert!(config.fonts_everywhere);
        let names = ["fixed-font", "fonts-everywhere"];
        let back = Changes::from(names.map(|name| (name.to_owned(), Value::Null)));
        assert_eq!(changed(&after, &back).unwrap(), before);
    }

    #[test]
    fn the_lock_is_set() {
        let before = "[bar]\nheight = 40\n";
        let description = idle(&Config::read(before).unwrap(), None);
        assert_eq!(description.mistakes(), Vec::<String>::new());
        assert_eq!(description.field("lock.minutes").unwrap().value, json!(0));
        let changes = Changes::from([
            ("lock.minutes".into(), json!(10)),
            ("lock.before-sleep".into(), json!(false)),
            ("screens.dim-minutes".into(), json!(5)),
            ("screens.off-minutes".into(), json!(15)),
        ]);
        let after = changed(before, &changes).unwrap();
        let config = Config::read(&after).unwrap();
        assert_eq!(config.lock.minutes, 10);
        assert!(!config.lock.before_sleep);
        assert_eq!(config.screens.dim_minutes, 5);
        assert_eq!(config.screens.off_minutes, 15);
        let long = Changes::from([("lock.minutes".into(), json!(121))]);
        assert!(changed(before, &long).is_err());
        for text in ["[lock]\nminutes = 121\n", "[screens]\noff-minutes = 121\n"] {
            assert!(Config::read(text).is_err(), "{text}");
        }
    }

    #[test]
    fn wrong_changes_are_refused() {
        for (id, value) in [
            ("bar.height", json!(5000)),
            ("bar.left", json!(["nothing"])),
            ("other", json!(1)),
            ("workspaces.labels", json!("x")),
        ] {
            let changes = Changes::from([(id.to_owned(), value)]);
            assert!(changed("", &changes).is_err(), "{id}");
        }
    }
}
