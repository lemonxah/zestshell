use super::drawn::{self, Studio, Subject};
use super::trial::{self, Board};
use super::{bars, lists, pages, parts, styles};
use crate::config::{self, Config, MODULES};
use crate::icons::{self, Icons};
use crate::look::Look;
use crate::walls::Walls;
use crate::{spaces, system};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use toml_edit::{Array, DocumentMut, Item, Table};
use zbus::Connection;
use zestshell_common::apps::{self, App};
use zestshell_common::disks::{self, Mounted};
use zestshell_common::time::{self, Time};
use zestshell_common::{files, hyprland, tables, tr, zestwm};
use zestshell_hue::Scheme;
use zestshell_settings_protocol::service::{self, Answer, Provider};
use zestshell_settings_protocol::{
    Button, Changes, Choice, Description, Draw, Drawn, Field, Group, Kind, PROTOCOL, Page,
};

const NAME: &str = "org.zest.Shell";
const LOCK: &str = "org.zest.Lock";
const FROM_WALLPAPER: &str = "colours.from-wallpaper";
const ORDER: &str = "workspaces.order.";
const PER_SCREEN: &str = "workspaces.per-screen";

type Pages = fn(&Config, Option<String>, &Look) -> Description;

struct Shell {
    file: PathBuf,
    pages: Pages,
    board: Board,
    undo: Option<Undo>,
    studio: Arc<Mutex<Studio>>,
    tests: Option<Connection>,
}

struct Undo {
    id: &'static str,
    before: String,
    after: String,
    told: &'static str,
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

pub fn title(name: &str) -> String {
    match name {
        "launcher" => "Launcher button",
        "apps" => "Pinned apps",
        "system" => "Disk, memory, heat and load",
        "devices" => "Batteries of devices",
        "quick" => "Quick settings",
        "activity" => "Recording, timers, events",
        "title" => "Window title",
        "workspaces" => "Workspaces",
        "tiling" => "Tiling style",
        "privacy" => "Mic, camera, screen in use",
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
        other => return other.into(),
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

impl Shell {
    fn load(&self) -> (Config, Option<String>) {
        match Config::load(&self.file) {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(error)),
        }
    }

    fn drawing(&self, draw: &Draw, look: Look) -> Result<(Config, Subject, Drawn), String> {
        let subject = Subject::named(&draw.id, draw.option.as_deref());
        let subject = subject.ok_or_else(|| format!("{} is not drawn", draw.id))?;
        let of = subject.of();
        let before = tables::read(&self.file)?;
        let read = |changes: &Changes| Config::read(&changed(&before, changes)?);
        let (mut config, problem) = match read(&draw.changes) {
            Ok(config) => (config, None),
            Err(error) => (Config::read(&before)?, Some(error)),
        };
        let chosen = styles::wear(&config, of).preset;
        let is_chosen = subject.preset().is_none_or(|preset| preset == chosen);
        let mut drawn = Drawn {
            problem,
            ..Drawn::default()
        };
        if is_chosen {
            let preset = styles::id(of, styles::PRESET);
            let mut others = draw.changes.clone();
            others.retain(|id, _| *id == preset || styles::split(id).is_none());
            if let Ok(plain) = read(&others) {
                drawn.values = styles::values(of, &styles::dress(&plain, of, &look));
                drawn.usual = styles::usual_values(&plain, of, &look);
            }
        } else if let Some(preset) = subject.preset() {
            styles::wear_only(&mut config, of, preset);
        }
        Ok((config, subject, drawn))
    }

    fn drawn(&self, draw: &Draw) -> Result<Answer, String> {
        let look = Look::now();
        let (config, subject, mut drawn) = self.drawing(draw, look)?;
        let studio = Arc::clone(&self.studio);
        let (size, scale) = ((draw.width, draw.height), draw.scale);
        Ok(Box::new(move || {
            let mut studio = studio.lock().unwrap_or_else(PoisonError::into_inner);
            let picture = studio.draw(&config, look, subject, size, scale);
            drop(studio);
            drawn.picture = drawn::kept(&picture.ok_or("there is no room for the picture")?)?;
            serde_json::to_value(drawn).map_err(|error| error.to_string())
        }))
    }

    fn write(&self, text: &str) -> Result<(), String> {
        files::replace(&self.file, text)
            .map_err(|error| format!("{}: {error}", self.file.display()))
    }
}

async fn sent(bus: Connection, is_critical: bool) {
    let (icon, title, urgency) = if is_critical {
        ("triangle-alert", tr!("Critical notification"), 2_u8)
    } else {
        ("bell", tr!("Notification"), 1)
    };
    let actions: [&str; 0] = [];
    let hints = HashMap::from([("urgency", zbus::Variant::from(urgency))]);
    let time = Time::at(time::seconds()).format("%H:%M:%S");
    let body = tr!("Sent from the settings at {}.", time);
    let words = (
        files::NAME,
        0_u32,
        icon,
        title,
        body.as_str(),
        &actions[..],
        hints,
        -1_i32,
    );
    let place = "/org/freedesktop/Notifications";
    let name = "org.freedesktop.Notifications";
    let answer = bus.call_method(Some(name), place, Some(name), "Notify", &words);
    if let Err(error) = answer.await {
        eprintln!("zestshell: the test notification: {error}");
    }
}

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

fn changed(text: &str, changes: &Changes) -> Result<String, String> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let config = Config::read(text)?;
    let look = Look::default();
    let known = [describe(&config, None, &look), idle(&config, None, &look)];
    let mut wishes = Vec::new();
    let mut own = Vec::new();
    let mut worn = BTreeMap::new();
    for (id, value) in changes {
        let field = known
            .iter()
            .find_map(|description| description.field(id))
            .ok_or_else(|| format!("{id} is not known"))?;
        if !(value.is_null() || field.accepts(value)) {
            return Err(format!("the value of {} does not fit", field.label));
        }
        if let Some(sent) = lists::sent(&config, id, value).filter(|_| !value.is_null()) {
            let (id, list) = sent?;
            tables::put(&mut document, id, item(id, &list)?)?;
            continue;
        }
        if let Some(place) = id.strip_prefix(ORDER) {
            let name = value.as_str().or(field.usual.as_str());
            let place = place.parse().map_err(|_| format!("{id} is not known"))?;
            wishes.extend(name.map(|name| (place, name.to_owned())));
            continue;
        }
        if [parts::NEW, parts::MODULE].contains(&id.as_str()) {
            if !value.is_null() {
                parts::add(&mut document, id, value)?;
            }
            continue;
        }
        if parts::split(id).is_some() {
            own.push((id, value));
            continue;
        }
        if styles::split(id).is_some() {
            worn.insert(id.as_str(), item(id, value)?);
            continue;
        }
        if let Some(name) = id.strip_prefix(pages::APP) {
            pages::put_app(&mut document, name, value)?;
            continue;
        }
        if let Some(monitor) = id.strip_prefix(bars::SHOWN) {
            bars::show(&mut document, &config, monitor, value)?;
            continue;
        }
        if let Some(monitor) = id.strip_prefix(bars::SAME) {
            bars::copy(&mut document, monitor, value)?;
            continue;
        }
        let item = item(id, value)?;
        tables::put(&mut document, id, item)?;
    }
    if !wishes.is_empty() {
        put_in_order(&mut document, &config, &wishes)?;
    }
    own.sort_by_key(|(id, _)| parts::is_name(id));
    for (id, value) in own {
        parts::put(&mut document, id, value)?;
    }
    styles::put(&mut document, worn)?;
    let text = document.to_string();
    Config::read(&text)?;
    Ok(text)
}

fn acted(text: &str, id: &str) -> Result<(String, &'static str), String> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let told = match lists::removed(&Config::read(text)?, id) {
        Some((id, list)) => {
            tables::put(&mut document, id, item(id, &list)?)?;
            "Removed."
        }
        None => parts::act(&mut document, id)?,
    };
    let text = document.to_string();
    Config::read(&text)?;
    Ok((text, told))
}

fn typefaces(config: &Config, usual: &Config) -> Group {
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
    Group::new("Fonts of zestshell", fields).note(note)
}

fn idle(config: &Config, problem: Option<String>, _: &Look) -> Description {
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

fn describe(config: &Config, problem: Option<String>, look: &Look) -> Description {
    let [bar_style, bar_details] = styles::of_bar(config, look);
    let usual = Config::default();
    let parts: Vec<Choice> = MODULES
        .iter()
        .map(|name| (*name).to_owned())
        .chain(config.commands.keys().cloned())
        .map(|name| Choice::new(name.as_str(), title(&name)).sign(&bars::sign(&name, config)))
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
            Page {
                title: "Look".into(),
                under: Some("Bar".into()),
                groups: vec![
                    pages::place(config, &usual),
                    bar_style,
                    bar_details,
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
                                "Width",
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
                    .note("Shown in the bar in this order. More parts can be made in the tab Parts."),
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
                note: Some("Shown at its real size.".into()),
                buttons: vec![Button::new("bar.screens", "Choose per screen").opens(bars::ON)],
                strip: Some(bars::strip(config)),
                ..Page::default()
            },
            bars::page(config, &hyprland::screens(), &Walls::load()),
            parts::page(config),
            pages::time(config, &usual),
            Page {
                title: "Workspaces".into(),
                groups: std::iter::once(Group {
                    title: Some("Numbers and labels".into()),
                    fields: vec![
                        field(
                            PER_SCREEN,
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
                groups: styles::of_notes(config, look).into_iter().chain([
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
                                "Also changes of the brightness, the microphone and the tiling style.",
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
                ]).collect(),
                ..Page::default()
            },
            Page::new(
                "Theme",
                vec![
                    Group::new(
                        "Colours of zestshell",
                        vec![
                        toggle(
                            FROM_WALLPAPER,
                            "Take the colours from the wallpaper",
                            "",
                            config.colours.from_wallpaper,
                            usual.colours.from_wallpaper,
                        ),
                        field(
                            "colours.wallpapers",
                            "Wallpapers that give the colours",
                            "The main monitor is chosen on the page Bar, in the tab Each screen.",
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
                    ),
                ],
            )
            .under("Appearance"),
            Page::new("Effects", vec![pages::motion(config, &usual)]).under("Appearance"),
            Page::new("Fonts", vec![typefaces(config, &usual)]).under("Appearance"),
            Page::new("Wallpaper", vec![lists::folders(config)])
            .last(),
            pages::light(config, &usual),
            pages::captures(config, &usual),
            Page::new(
                "Apps & startup",
                vec![
                    lists::files(config),
                    Group::new(
                        "Commands of zestshell",
                        vec![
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
                            "Mixer",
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
                    ),
                ],
            ),
        ],
    }
}

fn without(description: &mut Description, starts: &[&str]) {
    let is_other = |field: &Field| starts.iter().any(|start| field.id.starts_with(start));
    for page in &mut description.pages {
        page.groups.retain_mut(|group| {
            let count = group.fields.len();
            group.fields.retain(|field| !is_other(field));
            count == 0 || !group.fields.is_empty()
        });
    }
}

impl Provider for Shell {
    fn describe(&mut self) -> Description {
        let (config, problem) = self.load();
        let mut description = (self.pages)(&config, problem, &Look::now());
        let now = tables::read(&self.file).unwrap_or_default();
        let undo = self.undo.as_ref().filter(|undo| undo.after == now);
        for page in &mut description.pages {
            if let Some(own) = &mut page.own {
                let undo = undo.filter(|undo| undo.id == parts::UNDO);
                own.undo = undo.map(|undo| Button::new(parts::UNDO, undo.told));
            }
        }
        lists::with_undo(&mut description.pages, undo.map(|undo| undo.id));
        let mut others = Vec::new();
        if zestwm::theme().is_some() {
            others.push(FROM_WALLPAPER);
        }
        if zestwm::is_there() {
            others.extend([PER_SCREEN, ORDER]);
        }
        without(&mut description, &others);
        description
    }

    fn apply(&mut self, changes: Changes) -> Result<(), String> {
        let before = tables::read(&self.file)?;
        let after = changed(&before, &changes)?;
        self.write(&after)?;
        let adds = [parts::NEW, parts::MODULE];
        let adds = adds.iter().any(|id| changes.contains_key(*id));
        let list = changes.keys().find_map(|id| lists::undo_of(id));
        if let Some(id) = list.or(adds.then_some(parts::UNDO)) {
            self.undo = Some(Undo {
                id,
                told: "The part is added.",
                before,
                after,
            });
        }
        Ok(())
    }

    fn run(&mut self, id: &str) -> Result<(), String> {
        if [styles::TEST, styles::ALARM].contains(&id) {
            let bus = self.tests.clone().ok_or("there is no session bus")?;
            tokio::spawn(sent(bus, id == styles::ALARM));
            return Ok(());
        }
        let before = tables::read(&self.file)?;
        if id == parts::UNDO || lists::is_undo(id) {
            let undo = self.undo.take();
            let undo = undo.filter(|undo| undo.id == id && undo.after == before);
            let undo = undo.ok_or("the settings have changed since then")?;
            return self.write(&undo.before);
        }
        let (after, told) = acted(&before, id)?;
        self.write(&after)?;
        self.undo = Some(Undo {
            id: lists::undo_of(id).unwrap_or(parts::UNDO),
            before,
            after,
            told,
        });
        Ok(())
    }

    fn ask(&mut self, question: Value) -> Result<Answer, String> {
        if let Some(name) = question.get("say").and_then(Value::as_str) {
            let printed = json!(self.board.read(name));
            return Ok(Box::new(move || Ok(printed)));
        }
        if let Some(draw) = Draw::of(&question) {
            return self.drawn(&draw?);
        }
        let attempt = question.get("try");
        let command = attempt.and_then(|attempt| attempt.get("run")?.as_str());
        let command = command.map(str::trim).filter(|command| !command.is_empty());
        let command = command.ok_or("this question is not known")?.to_owned();
        let stays = attempt.and_then(|attempt| attempt.get("stays")?.as_bool());
        Ok(Box::new(move || {
            Ok(json!(trial::run(&command, stays == Some(true))?))
        }))
    }
}

async fn serve(bus: Connection, name: &str, pages: Pages, board: Board) {
    let shell = Shell {
        file: config::file(),
        pages,
        board,
        undo: None,
        studio: Arc::default(),
        tests: Some(bus.clone()),
    };
    match service::serve(&bus, name, shell).await {
        Ok(()) => std::future::pending().await,
        Err(error) => eprintln!("zestshell: settings: {error}"),
    }
}

pub async fn run(bus: Connection, board: Board) {
    serve(bus, NAME, describe, board).await;
}

pub async fn run_lock(bus: Connection) {
    serve(bus, LOCK, idle, Board::default()).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dress::Preset;

    #[test]
    fn the_description_is_valid() {
        let text = "[commands.pad]\nrun = \"a\"\n[bar]\nright = [\"pad\"]\nmonitors = [\"DP-9\"]\n";
        let description = describe(&Config::read(text).unwrap(), None, &Look::default());
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let json = serde_json::to_vec(&description).unwrap();
        assert_eq!(Description::read(&json).unwrap(), description);
    }

    #[test]
    fn disks_and_apps_that_are_not_there_stay_chosen() {
        let text = "[system]\ndisks = [\"/\", \"/not/there\"]\n[apps]\npinned = [\"b.gone\", \"a.gone\"]\n";
        let description = describe(&Config::read(text).unwrap(), None, &Look::default());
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
            ("bar.look.opacity".into(), json!(1.0)),
            ("apps.pinned".into(), json!(["kitty", "org.x.Files"])),
            ("programs.screenshot".into(), json!("")),
            ("font".into(), Value::Null),
        ]);
        let after = changed(before, &changes).unwrap();
        let config = Config::read(&after).unwrap();
        assert_eq!(config.bar.height, 36);
        assert_eq!(config.bar.look.opacity, Some(1.0));
        assert_eq!(config.apps.pinned, ["kitty", "org.x.Files"]);
        assert_eq!(config.programs.screenshot, None);
        assert_eq!(config.font, Config::default().font);
    }

    #[test]
    fn the_parts_of_the_bar_keep_the_order_they_are_given() {
        let before = "[bar]\nright = [\"tray\", \"quick\", \"notifications\"]\n";
        let config = Config::read(before).unwrap();
        let description = describe(&config, None, &Look::default());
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
            let description = describe(&Config::read(text).unwrap(), None, &Look::default());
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
        let new = json!({"name": " vpn ", "run": "vpn-state"});
        let made = change(before, &[("new-part", new)]).unwrap();
        assert!(made.starts_with(before), "{made}");
        let wanted = "[commands.vpn]\nevery = 30\nrun = \"vpn-state\"\n";
        assert!(made.ends_with(wanted), "{made}");
        let filled = [
            ("commands.vpn.run", json!("vpn-state -a")),
            ("commands.vpn.every", json!("5")),
            ("commands.vpn.text", json!("VPN {}")),
            ("commands.vpn.icons", json!("on=shield-check, off = shield")),
            ("commands.vpn.wheel-up", json!("a \"b\" 'c'")),
            ("commands.vpn.place", json!("right")),
        ];
        let filled = change(&made, &filled).unwrap();
        let config = Config::read(&filled).unwrap();
        let vpn = &config.commands["vpn"];
        assert_eq!(vpn.run.as_deref(), Some("vpn-state -a"));
        assert_eq!((vpn.every, vpn.text.as_deref()), (Some(5), Some("VPN {}")));
        assert_eq!(vpn.wheel_up.as_deref(), Some("a \"b\" 'c'"));
        assert_eq!(config.bar.right, ["clock", "vpn"]);
        let description = describe(&config, None, &Look::default());
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let value = |id: &str| description.field(id).unwrap().value.clone();
        assert_eq!(value("commands.vpn.place"), json!("right"));
        assert_eq!(value("commands.vpn.every"), json!("5"));
        let icons = json!("off=shield, on=shield-check");
        assert_eq!(value("commands.vpn.icons"), icons);
        let moved = [
            ("commands.vpn.place", json!("left")),
            ("commands.vpn.when", json!("stays")),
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
        let renamed = [
            ("commands.vpn.name", json!("net work")),
            ("commands.vpn.text", json!("N {}")),
            ("commands.vpn.place", json!("centre")),
        ];
        let renamed = change(&hidden, &renamed).unwrap();
        let config = Config::read(&renamed).unwrap();
        assert_eq!(config.commands["net work"].text.as_deref(), Some("N {}"));
        assert_eq!(config.bar.hidden["DP-1"], ["net work", "clock"]);
        assert_eq!(config.bar.centre.last().unwrap(), "net work");
        assert!(!renamed.contains("vpn]"), "{renamed}");
        let (copied, told) = acted(&hidden, "commands.vpn.copy").unwrap();
        assert_eq!(told, "The copy is added.");
        let config = Config::read(&copied).unwrap();
        assert_eq!(config.commands["vpn copy"], config.commands["vpn"]);
        let (again, _) = acted(&copied, "commands.vpn.copy").unwrap();
        let config = Config::read(&again).unwrap();
        assert!(config.commands.contains_key("vpn copy 2"));
        assert!(!config.bar.parts().any(|part| part.contains("copy")));
        let (gone, _) = acted(&hidden, "commands.vpn.remove").unwrap();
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
        let description = describe(&Config::read(text).unwrap(), None, &Look::default());
        assert_eq!(description.mistakes(), Vec::<String>::new());
        assert_eq!(
            description.field("commands.a.every").unwrap().value,
            json!("45")
        );
        let long = "x".repeat(41);
        let new = |name: &str| json!({"name": name, "run": ""});
        for (id, value) in [
            ("new-part", new("a")),
            ("new-part", new("clock")),
            ("new-part", new(&long)),
            ("new-part", new(" ")),
            ("new-waybar", json!({"module": "\"custom/x\": {"})),
            ("new-waybar", json!({"module": "{}"})),
            ("commands.a.icons", json!("on=sun, moon")),
            ("commands.a.place", json!("top")),
            ("commands.a.when", json!("never")),
            ("commands.a.name", json!("clock")),
            ("commands.a.name", json!("")),
            ("commands.b.run", json!("x")),
        ] {
            let changes = Changes::from([(id.to_owned(), value.clone())]);
            assert!(changed(text, &changes).is_err(), "{id} {value}");
        }
        for id in ["commands.b.remove", "commands.a.run", "bar.left"] {
            assert!(acted(text, id).is_err(), "{id}");
        }
        let same = Changes::from([("commands.a.name".into(), json!("a"))]);
        assert_eq!(changed(text, &same).unwrap(), text);
    }

    #[test]
    fn a_part_runs_all_the_time_with_pauses_or_once() {
        let mut text = String::from("[commands.a]\nrun = \"x\"\nevery = 45\n");
        for (when, every, shown) in [
            ("timed", Some(45), "timed"),
            ("once", Some(0), "once"),
            ("stays", None, "stays"),
            ("timed", Some(30), "timed"),
        ] {
            let changes = Changes::from([("commands.a.when".into(), json!(when))]);
            text = changed(&text, &changes).unwrap();
            let config = Config::read(&text).unwrap();
            assert_eq!(config.commands["a"].every, every, "{when}");
            let description = describe(&config, None, &Look::default());
            let field = description.field("commands.a.when").unwrap();
            assert_eq!(field.value, json!(shown));
        }
        let both = Changes::from([
            ("commands.a.every".into(), json!("5")),
            ("commands.a.when".into(), json!("timed")),
        ]);
        let once = "[commands.a]\nrun = \"x\"\nevery = 0\n";
        let config = Config::read(&changed(once, &both).unwrap()).unwrap();
        assert_eq!(config.commands["a"].every, Some(5));
    }

    #[test]
    fn a_module_of_waybar_is_added() {
        let module = "\"custom/weather\": {\n \"exec\": \"curl x\", \"interval\": 1800,\n \"format\": \"{icon} {}\", \"format-icons\": [\"moon\", \"cloud\"], \"on-click\": \"open x\",\n}";
        let changes = Changes::from([("new-waybar".into(), json!({"module": module}))]);
        let once = changed("", &changes).unwrap();
        let config = Config::read(&once).unwrap();
        let weather = &config.commands["weather"];
        assert_eq!(weather.run.as_deref(), Some("curl x"));
        assert_eq!(weather.every, Some(1800));
        assert_eq!(weather.click.as_deref(), Some("open x"));
        assert!(weather.icons.is_some());
        let twice = changed(&once, &changes).unwrap();
        let config = Config::read(&twice).unwrap();
        assert!(config.commands.contains_key("weather 2"));
        assert_eq!(
            describe(&config, None, &Look::default()).mistakes(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_last_change_of_the_parts_is_undone() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("config.toml");
        let text = "[commands.a]\nrun = \"x\"\n";
        std::fs::write(&file, text).unwrap();
        let mut shell = Shell {
            file: file.clone(),
            pages: describe,
            board: Board::default(),
            undo: None,
            studio: Arc::default(),
            tests: None,
        };
        let read = || std::fs::read_to_string(&file).unwrap();
        let told = |shell: &mut Shell| {
            let pages = shell.describe().pages;
            let own = pages.into_iter().find_map(|page| page.own).unwrap();
            own.undo.map(|undo| (undo.id, undo.label))
        };
        assert_eq!(told(&mut shell), None);
        assert!(shell.run(parts::UNDO).is_err());
        shell.run("commands.a.remove").unwrap();
        assert!(!read().contains("run"));
        let button = (parts::UNDO.to_owned(), "The part is removed.".to_owned());
        assert_eq!(told(&mut shell), Some(button));
        shell.run(parts::UNDO).unwrap();
        assert_eq!(read(), text);
        assert_eq!(told(&mut shell), None);
        let new = json!({"name": "b", "run": ""});
        shell
            .apply(Changes::from([("new-part".into(), new)]))
            .unwrap();
        assert!(told(&mut shell).is_some());
        let name = Changes::from([("commands.b.click".into(), json!("y"))]);
        shell.apply(name).unwrap();
        assert_eq!(told(&mut shell), None);
        assert!(shell.run(parts::UNDO).is_err());
        assert!(read().contains("click"));
    }

    #[test]
    fn folders_and_calendars_are_added_and_removed_with_undo() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("config.toml");
        let mut shell = Shell {
            file: file.clone(),
            pages: describe,
            board: Board::default(),
            undo: None,
            studio: Arc::default(),
            tests: None,
        };
        let read = || std::fs::read_to_string(&file).unwrap_or_default();
        let can = |shell: &mut Shell| -> Vec<(String, bool)> {
            let pages = shell.describe().pages.into_iter();
            let buttons = pages.flat_map(|page| page.buttons);
            let undo = buttons.filter(|button| button.undoes);
            undo.map(|button| (button.id, !button.disabled)).collect()
        };
        let usual = Config::default().wallpapers.folders;
        for (id, undo) in [
            ("wallpapers.folders", "undo.wallpapers"),
            ("launcher.folders", "undo.launcher"),
            ("calendars.sources", "undo.calendars"),
        ] {
            assert!(can(&mut shell).iter().all(|(_, can)| !can));
            let new = |word: &str| Changes::from([(format!("new.{id}"), json!({"word": word}))]);
            shell.apply(new("~/one two")).unwrap();
            assert!(shell.apply(new("~/one two")).is_err());
            assert_eq!(shell.describe().mistakes(), Vec::<String>::new());
            let is_only = can(&mut shell).iter().all(|(id, can)| *can == (id == undo));
            assert!(is_only && read().contains("~/one two"));
            assert!(shell.run(parts::UNDO).is_err());
            shell.run(&format!("{id}:~/one two.remove")).unwrap();
            assert!(!read().contains("~/one two"));
            shell.run(undo).unwrap();
            assert!(read().contains("~/one two"));
            shell.run(&format!("{id}:~/one two.remove")).unwrap();
            shell
                .run("wallpapers.folders:~/nothing.remove")
                .unwrap_err();
            std::fs::write(&file, "").unwrap();
        }
        for folder in &usual {
            shell
                .run(&format!("wallpapers.folders:{folder}.remove"))
                .unwrap();
        }
        assert!(Config::load(&file).unwrap().wallpapers.folders.is_empty());
    }

    #[test]
    fn questions_are_answered() {
        let board = Board::default();
        board.write("a", "7");
        let mut shell = Shell {
            file: PathBuf::new(),
            pages: describe,
            board,
            undo: None,
            studio: Arc::default(),
            tests: None,
        };
        let mut ask = |question: Value| shell.ask(question).and_then(|answer| answer());
        assert_eq!(ask(json!({"say": "a"})).unwrap()["raw"], json!("7"));
        assert_eq!(ask(json!({"say": "b"})).unwrap(), Value::Null);
        let answer = ask(json!({"try": {"run": "exit 3", "stays": false}})).unwrap();
        assert_eq!(
            (&answer["code"], &answer["failed"]),
            (&json!(3), &json!(true))
        );
        for wrong in [json!({}), json!({"try": {"run": " "}}), json!("a")] {
            assert!(ask(wrong).is_err());
        }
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
        let description = describe(&Config::read(before).unwrap(), None, &Look::default());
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
        let description = describe(&Config::read(before).unwrap(), None, &Look::default());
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
            ("new.calendars.sources".into(), json!({"word": "~/a, b"})),
            ("calendars.remind-minutes".into(), json!(5)),
            ("notifications.quiet-in-fullscreen".into(), json!(false)),
            ("notifications.kept".into(), json!(20)),
            ("night.enabled".into(), json!(true)),
            ("night.from".into(), json!("21:30")),
            ("night.temperature".into(), json!(3000)),
            ("brightness.monitors".into(), json!(false)),
            ("batteries.low".into(), json!(20)),
            ("captures.frames".into(), json!(30)),
            ("new.launcher.folders".into(), json!({"word": "~/work"})),
            ("sleep.minutes".into(), json!(30)),
            ("sleep.only-on-battery".into(), json!(true)),
            ("screens.controllers-keep-awake".into(), json!(false)),
        ]);
        let config = Config::read(&changed("", &changes).unwrap()).unwrap();
        assert!(config.bar.place.is_upright());
        assert_eq!((config.bar.style.name(), config.bar.width), ("solid", 60));
        assert_eq!(config.animations.name(), "short");
        assert_eq!(config.language.as_deref(), Some("de"));
        assert_eq!(config.calendars.sources, ["~/a, b"]);
        assert_eq!(config.night.from, "21:30");
        assert_eq!(config.launcher.folders, ["~", "~/work"]);
        assert_eq!((config.sleep.minutes, config.captures.frames), (30, 30));
        assert!(!config.screens.controllers_keep_awake);
        let wrong = Changes::from([("night.from".into(), json!("half past nine"))]);
        assert!(changed("", &wrong).is_err());
    }

    #[test]
    fn the_fonts_are_written() {
        let before = "font = \"A\"\n[bar]\nheight = 40\n";
        let description = describe(&Config::read(before).unwrap(), None, &Look::default());
        let page = description.pages.iter();
        let mut page = page.filter(|page| page.fields().any(|field| field.id == "font"));
        assert_eq!(page.next().unwrap().title, "Fonts");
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
        let description = idle(&Config::read(before).unwrap(), None, &Look::default());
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

    #[test]
    fn another_preset_takes_back_the_own_changes() {
        let before =
            "[bar]\nheight = 40\nopacity = 0.5\n[bar.look]\npreset = \"flat\"\ncorners = 3\n";
        let config = Config::read(before).unwrap();
        assert_eq!(config.bar.dress(&Look::default()).opacity, 0.5);
        let after = |changes: Value| {
            let changes = serde_json::from_value(changes).unwrap();
            changed(before, &changes).unwrap()
        };
        let neon = after(json!({"bar.look.preset": "neon", "bar.look.glow": 4}));
        let own = Config::read(&neon).unwrap().bar;
        assert_eq!((own.look.preset, own.look.glow), (Preset::Neon, Some(4.0)));
        assert_eq!(
            (own.look.corners, own.opacity, own.height),
            (None, None, 40)
        );
        let one = after(json!({"bar.look.corners": 9, "bar.look.opacity": 0.9}));
        let own = Config::read(&one).unwrap().bar;
        assert_eq!(
            (own.look.preset, own.look.corners),
            (Preset::Flat, Some(9.0))
        );
        assert_eq!((own.look.opacity, own.opacity), (Some(0.9), None));
        let none = after(json!({"bar.look.preset": null, "bar.height": null}));
        assert_eq!(Config::read(&none).unwrap(), Config::default());
        let note = after(json!({"notifications.look.colour": "#102030"}));
        let own = Config::read(&note).unwrap().notifications;
        assert_eq!(own.look.colour.as_deref(), Some("#102030"));
        let wrong = Changes::from([("bar.look.colour".into(), json!("red"))]);
        assert!(changed(before, &wrong).is_err());
    }

    #[test]
    fn presets_and_notifications_are_drawn() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("config.toml");
        std::fs::write(&file, "[bar.look]\ncorners = 3\n").unwrap();
        let shell = Shell {
            file,
            pages: describe,
            board: Board::default(),
            undo: None,
            studio: Arc::default(),
            tests: None,
        };
        let draw = |id: &str, option: Option<&str>, changes: Value| {
            let draw = Draw {
                id: id.into(),
                option: option.map(str::to_owned),
                width: 230.0,
                height: 110.0,
                scale: 1.0,
                changes: serde_json::from_value(changes).unwrap(),
                ..Draw::default()
            };
            let look = Look::default();
            shell.drawing(&draw, look).map(|(config, subject, drawn)| {
                let mut studio = Studio::default();
                let size = (draw.width, draw.height);
                let picture = studio.draw(&config, look, subject, size, 1.0).unwrap();
                (picture, drawn)
            })
        };
        let preset = "bar.look.preset";
        let (glass, own) = draw(preset, Some("theme"), json!({})).unwrap();
        assert_eq!(glass.dimensions(), (230, 110));
        assert_eq!(own.values["bar.look.corners"], json!(3.0));
        assert_eq!(own.usual["bar.look.corners"], json!(14.0));
        let (flat, other) = draw(preset, Some("flat"), json!({})).unwrap();
        assert!(glass != flat && other.values.is_empty());
        let changes = json!({"bar.look.preset": "flat", "bar.look.corners": 20});
        let (_, own) = draw(preset, Some("flat"), changes).unwrap();
        assert_eq!(own.values["bar.look.corners"], json!(8.0));
        let (_, notes) = draw("notifications.preview", None, json!({})).unwrap();
        assert_eq!(notes.values["notifications.look.corners"], json!(18.0));
        assert!(draw(preset, None, json!({})).is_err());
        assert!(draw(preset, Some("paper"), json!({})).is_err());
    }
}
