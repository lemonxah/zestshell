use crate::displays;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeSet;
use zestshell_common::files;
use zestshell_settings_protocol::{
    Button, Changes, Choice, Field, Group, Item, Kind, Live, Monitor, Page, Tab,
};

const MAIN: &str = "main";
const MODE: &str = "mode";
const SWITCH: &str = "on";
const HDR: &str = "hdr";
const PROFILE: &str = "profile";
const WORKSPACES: &str = "workspaces";
const NAMES: &str = "displays.names";
const PICTURE: [&str; 5] = [MODE, "scale", "rotation", "turn", "vrr"];
const COLOURS: [&str; 5] = [HDR, "sdr-brightness", "sdr-saturation", "tearing", PROFILE];
const TURNS: [&str; 4] = ["monitor", "monitor-right", "monitor-down", "monitor-left"];
const PROFILES: [&str; 2] = ["icc", "icm"];
const FEWEST: u32 = 10;

fn name<'a>(start: &str, group: &'a Group) -> Option<&'a str> {
    let part = |field: &'a Field| {
        let rest = field.id.strip_prefix(start)?;
        rest.split_once('.').map(|(name, _)| name)
    };
    let first = part(group.fields.first()?)?;
    let is_own = |field| part(field) == Some(first);
    group.fields.iter().all(is_own).then_some(first)
}

fn part(id: &str) -> &str {
    id.rsplit_once('.').map_or(id, |(_, part)| part)
}

fn numbers(words: &str) -> Vec<String> {
    let words = words.split([',', ' ']).filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

fn with_groups(field: &mut Field) {
    let Kind::Choice { options, unset } = &mut field.kind else {
        return;
    };
    let size = |option: &Choice| -> Option<(u64, u64)> {
        let (size, _) = option.value.split_once('@')?;
        let (width, height) = size.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    };
    if options.iter().any(|option| size(option).is_none()) {
        return;
    }
    let surface = |(width, height): (u64, u64)| width * height;
    let first = options.first().and_then(size);
    let largest = options
        .iter()
        .filter_map(size)
        .max_by_key(|one| surface(*one));
    for option in options.iter_mut() {
        let own = size(option);
        let Some((whole, rate)) = option.label.rsplit_once(", ") else {
            return;
        };
        let rate = rate.trim_end_matches(" Hz").to_owned();
        let is_native = own == first && own == largest && unset.is_some();
        let native = if is_native { " (native)" } else { "" };
        option.group = Some(format!("{whole}{native}"));
        option.label = rate;
    }
    let rate = |option: &Choice| option.label.parse::<f64>().unwrap_or_default();
    let mut sizes: Vec<Option<String>> = Vec::new();
    for option in options.iter() {
        if !sizes.contains(&option.group) {
            sizes.push(option.group.clone());
        }
    }
    options.sort_by(|one, other| {
        let place = |option: &Choice| sizes.iter().position(|size| *size == option.group);
        let sizes = place(one).cmp(&place(other));
        sizes.then(rate(one).total_cmp(&rate(other)))
    });
    let whole = |option: &Choice| (option.group.clone(), rate(option).round() as u64);
    let all: Vec<_> = options.iter().map(whole).collect();
    for (option, own) in options.iter_mut().zip(&all) {
        if all.iter().filter(|other| *other == own).count() == 1 {
            option.label = own.1.to_string();
        }
    }
    field.second = Some("Refresh rate in Hz".into());
}

fn with_signs(field: &mut Field) {
    field.spread = true;
    if let Kind::Choice { options, .. } = &mut field.kind
        && options.len() == TURNS.len()
    {
        for (option, sign) in options.iter_mut().zip(TURNS) {
            option.sign = Some(sign.into());
        }
    }
}

fn dressed(mut field: Field, start: &str, screen: &str, all: &[Field]) -> Field {
    let id = |part: &str| format!("{start}{screen}.{part}");
    let has_hdr = all.iter().any(|field| field.id == id(HDR));
    match part(&field.id) {
        MODE => with_groups(&mut field),
        "rotation" | "turn" => with_signs(&mut field),
        "scale" | "vrr" => field.spread = true,
        "sdr-brightness" | "sdr-saturation" if has_hdr => {
            field = field.when(&id(HDR), &["true"]);
        }
        PROFILE => {
            let path = field.value.as_str().unwrap_or_default().to_owned();
            if path.is_empty() || path.starts_with('/') {
                let path = Some(path.as_str()).filter(|path| !path.is_empty());
                let help = "An ICC file made for this screen. It is not used while HDR is on.";
                field = Field::file(&field.id, &field.label, path, &PROFILES).help(help);
            }
        }
        _ => {}
    }
    field
}

fn shared(field: &Field, screens: &[(String, Vec<String>)], start: &str) -> Field {
    let used = screens.iter().flat_map(|(_, numbers)| numbers);
    let used = used.filter_map(|number| number.parse::<u32>().ok());
    let all: BTreeSet<u32> = (1..=FEWEST).chain(used).collect();
    let options = all.iter().map(|number| {
        let number = number.to_string();
        Choice::new(number.clone(), number)
    });
    let holders = screens
        .iter()
        .map(|(name, _)| Choice::new(format!("{start}{name}.{WORKSPACES}"), name));
    let own = numbers(field.value.as_str().unwrap_or_default());
    let own: Vec<String> = own
        .into_iter()
        .filter(|one| one.parse::<u32>().is_ok())
        .collect();
    let label = "Workspaces that open here";
    Field::share(&field.id, label, &own, options.collect(), holders.collect())
        .help("Click one to move it here or to free it. A free one opens on any screen.")
}

fn item(start: &str, name: &str, group: Group, screens: &[(String, Vec<String>)]) -> Item {
    let id = |part: &str| format!("{start}{name}.{part}");
    let switch = group.fields.iter().find(|field| field.id == id(SWITCH));
    let is_on = switch.is_none_or(|switch| switch.value == true);
    let switch = switch.map(|switch| switch.id.clone());
    let title = group.title.clone().unwrap_or_default();
    let model = title.strip_prefix(name).unwrap_or(&title);
    let model = model.trim_start_matches([',', ' ']);
    let all = group.fields.clone();
    let mut parts = [Vec::new(), Vec::new(), Vec::new()];
    for field in group.fields {
        let kind = part(&field.id).to_owned();
        if kind == WORKSPACES && matches!(field.kind, Kind::Text) {
            parts[2].push(shared(&field, screens, start));
        } else {
            let at = usize::from(!PICTURE.contains(&kind.as_str()) && kind != SWITCH);
            let at = if at == 1 && !COLOURS.contains(&kind.as_str()) {
                2
            } else {
                at
            };
            parts[at].push(dressed(field, start, name, &all));
        }
    }
    let order =
        |known: &[&str], field: &Field| known.iter().position(|one| *one == part(&field.id));
    parts[0].sort_by_key(|field| order(&PICTURE, field));
    parts[1].sort_by_key(|field| order(&COLOURS, field));
    let titles = ["Picture", "Colour and games", "Workspaces"];
    let groups = titles
        .into_iter()
        .zip(parts)
        .filter(|(_, fields)| !fields.is_empty());
    let groups = groups.map(|(title, fields)| Group {
        note: None,
        admin: group.admin,
        ..Group::new(title, fields)
    });
    Item {
        on: is_on,
        switch,
        ..Item::new(
            format!("{start}{name}"),
            if model.is_empty() { name } else { model },
            vec![Tab::new("", groups.collect())],
        )
        .named()
        .sign("monitor")
        .about(name)
    }
}

fn largest(monitors: &[Monitor]) -> Option<String> {
    let size = |monitor: &Monitor| (monitor.width * monitor.height) as i64;
    let first = monitors
        .iter()
        .min_by_key(|one| (Reverse(size(one)), one.name.clone()));
    first.map(|monitor| monitor.name.clone())
}

pub fn dressed_page(mut page: Page) -> Page {
    let start = page
        .fields()
        .find_map(|field| Some(field.id.split_at_checked(field.id.find(displays::ID)?)?.0))
        .map(|prefix| format!("{prefix}{}", displays::ID));
    let Some(start) = start else {
        return page;
    };
    let is_screen = |group: &Group| name(&start, group).is_some();
    let (own, common): (Vec<Group>, Vec<Group>) = std::mem::take(&mut page.groups)
        .into_iter()
        .partition(is_screen);
    let desk = common
        .iter()
        .flat_map(|group| &group.fields)
        .find(|field| matches!(field.kind, Kind::Monitors { .. }))
        .map(|field| field.id.clone());
    let screens: Vec<(String, Vec<String>)> = own
        .iter()
        .filter_map(|group| {
            let name = name(&start, group)?;
            let id = format!("{start}{name}.{WORKSPACES}");
            let field = group.fields.iter().find(|field| field.id == id)?;
            Some((name.to_owned(), numbers(field.value.as_str()?)))
        })
        .collect();
    page.items = own
        .into_iter()
        .filter_map(|group| {
            let name = name(&start, &group)?.to_owned();
            Some(item(&start, &name, group, &screens))
        })
        .collect();
    page.groups = common;
    let Some(desk) = desk else {
        return page;
    };
    let main = format!("{start}{MAIN}");
    let has_main = page
        .groups
        .iter()
        .flat_map(|group| &group.fields)
        .any(|field| field.id == main);
    if has_main {
        for item in &mut page.items {
            let name = item.id.strip_prefix(&start).unwrap_or_default();
            let button = Button::new(format!("{}.{MAIN}", item.id), "Make this the main screen");
            item.buttons = vec![
                button
                    .or("Main screen, where new windows open first")
                    .sets(&main, name),
            ];
        }
    }
    for field in page.groups.iter_mut().flat_map(|group| &mut group.fields) {
        let Kind::Monitors {
            monitors,
            main: own,
            ..
        } = &mut field.kind
        else {
            continue;
        };
        let largest = largest(monitors);
        for monitor in monitors {
            let id = format!("{start}{}", monitor.name);
            monitor.opens = page.items.iter().any(|item| item.id == id).then_some(id);
            monitor.main = has_main && largest.as_ref() == Some(&monitor.name);
        }
        *own = has_main.then(|| main.clone());
    }
    for group in &mut page.groups {
        if group.fields.iter().any(|field| field.id == desk) {
            group.title = None;
        }
    }
    page.buttons = vec![Button::new(NAMES, "Show names on the screens")];
    page.picker = Some(desk);
    page
}

pub fn wallpapers() -> toml::Table {
    let text = std::fs::read_to_string(files::config().join("wallpaper.toml"));
    let table = text.ok().and_then(|text| text.parse().ok());
    table.unwrap_or_default()
}

pub fn with_wallpapers(page: &mut Page, wallpapers: &toml::Table) {
    let path = |value: &toml::Value| value.as_str().map(files::expand);
    let own = wallpapers.get("monitors").and_then(toml::Value::as_table);
    let mut values = Changes::new();
    let every = wallpapers.get("background").and_then(path);
    if let Some(every) = every.as_deref().and_then(|every| every.to_str()) {
        values.insert("picture".into(), every.into());
    }
    if let Some(fit) = wallpapers.get("fit").and_then(toml::Value::as_str) {
        values.insert("way".into(), fit.into());
    }
    let effects = wallpapers.get("effects").and_then(toml::Value::as_table);
    let effect = |name: &str| effects.and_then(|effects| effects.get(name));
    let trails = ["ripples", "gas", "particles"].into_iter();
    let trails: Vec<&str> = trails
        .filter(|name| effect(name).and_then(toml::Value::as_bool) == Some(true))
        .collect();
    values.insert("pointer".into(), trails.into());
    if let Some(falling) = effect("falling").and_then(toml::Value::as_str) {
        values.insert("falling".into(), falling.into());
    }
    for name in ["amount", "wind"] {
        let number = effect(name).and_then(|one| match one {
            toml::Value::Integer(number) => Some(*number as f64),
            other => other.as_float(),
        });
        values.extend(number.map(|number| (name.to_owned(), number.into())));
    }
    for field in page.groups.iter_mut().flat_map(|group| &mut group.fields) {
        let Kind::Monitors { monitors, live, .. } = &mut field.kind else {
            continue;
        };
        for monitor in monitors.iter_mut() {
            let picture = own.and_then(|own| own.get(&monitor.name));
            monitor.picture = picture.and_then(path);
        }
        *live = Some(Box::new(Live {
            values: values.clone(),
            ..Live::default()
        }));
    }
}

pub fn plain(changes: Changes) -> Changes {
    let settle = |(id, value): (String, Value)| {
        let is_own = id.contains(displays::ID);
        let value = match (part(&id), value) {
            (WORKSPACES, Value::Array(all)) if is_own => {
                let all = all.iter().filter_map(Value::as_str);
                all.collect::<Vec<_>>().join(", ").into()
            }
            (PROFILE, Value::Null) if is_own => "".into(),
            (_, value) => value,
        };
        (id, value)
    };
    changes.into_iter().map(settle).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::{Description, PROTOCOL};

    fn page(names: &[&str], prefix: &str) -> Page {
        let id = |rest: &str| format!("{prefix}displays.{rest}");
        let monitor = |name: &&str| Monitor {
            name: (*name).into(),
            width: if *name == "C-1" { 2.0 } else { 1.0 },
            height: 1.0,
            ..Monitor::default()
        };
        let row = [names.iter().map(ToString::to_string).collect()];
        let monitors = names.iter().map(monitor).collect();
        let main = names.iter().map(|name| Choice::new(*name, *name)).collect();
        let common = vec![
            Field::monitors(&id("order"), "Places", &row, monitors),
            Field::choice(&id("main"), "Main screen", "", "", main).unset("The largest"),
        ];
        let mut groups = vec![Group::new("All monitors", common)];
        groups.extend(names.iter().map(|name| {
            let id = |part: &str| id(&format!("{name}.{part}"));
            let modes = Choice::list(&[
                ("2560x1440@170", "2560 × 1440, 170 Hz"),
                ("2560x1440@60", "2560 × 1440, 60 Hz"),
                ("1920x1080@60", "1920 × 1080, 60 Hz"),
            ]);
            let turns = Choice::list(&[("0", "A"), ("90", "B"), ("180", "C"), ("270", "D")]);
            let light = Field::number(&id("sdr-brightness"), "Light", 1.0, 1.0, (0.0, 2.0, 1.0));
            let workspaces = if *name == "A-1" { "1, 12" } else { "" };
            let fields = vec![
                Field::toggle(&id("on"), "In use", true, true),
                Field::choice(&id("mode"), "Resolution", "2560x1440@60", "", modes)
                    .unset("Automatic"),
                Field::choice(&id("rotation"), "Rotation", "0", "0", turns),
                light,
                Field::toggle(&id("hdr"), "HDR", false, false),
                Field::text(&id("profile"), "Colour profile", "", ""),
                Field::text(&id("workspaces"), "Workspaces", workspaces, ""),
                Field::toggle(&id("other"), "Something new", false, false),
            ];
            Group::new(&format!("{name}, Big one"), fields)
        }));
        Page::new("Displays", groups)
    }

    #[test]
    fn the_monitors_have_their_wallpapers() {
        let mut page = dressed_page(page(&["A-1", "B-1"], ""));
        let wallpapers = "background = \"/all.png\"\nfit = \"spread\"\n[monitors]\nB-1 = \"/b.mp4\"\n[effects]\ngas = true\nripples = false\namount = 2\nfalling = \"snow\"\n";
        with_wallpapers(&mut page, &wallpapers.parse().unwrap());
        let desk = field(&page, "displays.order");
        let Kind::Monitors { monitors, live, .. } = &desk.kind else {
            panic!("no monitors");
        };
        let pictures = monitors.iter().map(|monitor| monitor.picture.clone());
        assert_eq!(pictures.collect::<Vec<_>>(), [None, Some("/b.mp4".into())]);
        let values = &live.as_ref().unwrap().values;
        assert_eq!(
            json!(values),
            json!({"picture": "/all.png", "way": "spread", "pointer": ["gas"], "falling": "snow", "amount": 2.0})
        );
    }

    fn field<'a>(page: &'a Page, id: &str) -> &'a Field {
        page.fields().find(|field| field.id == id).unwrap()
    }

    #[test]
    fn the_desk_chooses_the_monitor() {
        for prefix in ["", "zestwm."] {
            let page = dressed_page(page(&["A-1", "C-1"], prefix));
            let known = Description {
                protocol: PROTOCOL,
                pages: vec![page.clone()],
                ..Description::default()
            };
            assert_eq!(known.mistakes(), Vec::<String>::new());
            let id = |rest: &str| format!("{prefix}displays.{rest}");
            assert_eq!(page.picker, Some(id("order")));
            let item = &page.items[0];
            assert_eq!(
                (item.title.as_str(), item.about.as_deref()),
                ("Big one", Some("A-1"))
            );
            assert_eq!(item.switch, Some(id("A-1.on")));
            let titles = item.tabs[0]
                .groups
                .iter()
                .map(|group| group.title.as_deref());
            let wanted = ["Picture", "Colour and games", "Workspaces"].map(Some);
            assert_eq!(titles.collect::<Vec<_>>(), wanted);
            let Kind::Monitors { monitors, main, .. } = &field(&page, &id("order")).kind else {
                panic!("no monitors");
            };
            assert_eq!(*main, Some(id("main")));
            assert_eq!(monitors[0].opens, Some(id("A-1")));
            assert_eq!(
                monitors.iter().map(|one| one.main).collect::<Vec<_>>(),
                [false, true]
            );
            assert_eq!(item.buttons[0].sets.as_ref().unwrap().value, "A-1");
        }
    }

    #[test]
    fn sizes_and_rates_are_apart() {
        let page = dressed_page(page(&["A-1"], ""));
        let mode = field(&page, "displays.A-1.mode");
        let Kind::Choice { options, .. } = &mode.kind else {
            panic!("no choice");
        };
        assert_eq!(mode.second.as_deref(), Some("Refresh rate in Hz"));
        let texts = |at: usize| (options[at].group.as_deref(), options[at].label.as_str());
        assert_eq!(texts(0), (Some("2560 × 1440 (native)"), "60"));
        assert_eq!(texts(1), (Some("2560 × 1440 (native)"), "170"));
        assert_eq!(texts(2), (Some("1920 × 1080"), "60"));
        let light = field(&page, "displays.A-1.sdr-brightness");
        assert_eq!(light.when.as_ref().unwrap().id, "displays.A-1.hdr");
    }

    #[test]
    fn rates_are_sorted_and_rounded_unless_two_would_look_alike() {
        let option = |value: &str, rate: &str| Choice {
            value: value.into(),
            label: format!("{}, {rate} Hz", value.split_once('@').unwrap().0),
            ..Choice::default()
        };
        let options = vec![
            option("20x10@60.00Hz", "60"),
            option("20x10@169.88Hz", "169.88"),
            option("20x10@164.95Hz", "164.95"),
            option("10x10@60.00Hz", "60"),
            option("10x10@59.94Hz", "59.94"),
        ];
        let mut field = Field::toggle("mode", "Mode", false, false);
        field.kind = Kind::Choice {
            options,
            unset: Some("Best".into()),
        };
        with_groups(&mut field);
        let Kind::Choice { options, .. } = &field.kind else {
            panic!("no choice");
        };
        let labels: Vec<_> = options.iter().map(|option| option.label.as_str()).collect();
        assert_eq!(labels, ["60", "165", "170", "59.94", "60"]);
        assert_eq!(options[1].value, "20x10@164.95Hz");
    }

    #[test]
    fn workspaces_are_shared_and_written_back() {
        let page = dressed_page(page(&["A-1", "B-1"], "zestwm."));
        let own = field(&page, "zestwm.displays.A-1.workspaces");
        assert_eq!(own.value, json!(["1", "12"]));
        let Kind::Share { options, holders } = &own.kind else {
            panic!("no share");
        };
        assert_eq!((options.len(), holders.len()), (11, 2));
        let changes = json!({
            "zestwm.displays.A-1.workspaces": ["1", "3"],
            "zestwm.displays.A-1.profile": null,
            "zestwm.displays.A-1.mode": null,
        });
        let changes = plain(serde_json::from_value(changes).unwrap());
        assert_eq!(changes["zestwm.displays.A-1.workspaces"], json!("1, 3"));
        assert_eq!(changes["zestwm.displays.A-1.profile"], json!(""));
        assert_eq!(changes["zestwm.displays.A-1.mode"], Value::Null);
    }

    #[test]
    fn one_monitor_needs_no_desk() {
        let mut one = page(&["A-1"], "");
        one.groups.remove(0);
        let one = dressed_page(one);
        assert_eq!(
            (one.picker, one.items.len(), one.groups.len()),
            (None, 1, 0)
        );
        assert!(one.items[0].buttons.is_empty());
        let none = Page::new("Displays", Vec::new());
        assert_eq!(dressed_page(none.clone()), none);
    }
}
