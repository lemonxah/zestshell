use crate::desktop;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use toml::Table;
use zestshell_common::hyprland;
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Changes, Choice, Field, Free, Group, Monitor, Page};

pub const ID: &str = "displays.";
const ORDER: &str = "displays.order";
const PARTS: f64 = 120.0;
const SMALLEST: f64 = 0.5;
const LARGEST: f64 = 4.0;
const UNDONE_AFTER: Duration = Duration::from_secs(20);
const SCALES: [f64; 14] = [
    0.5,
    1.0,
    1.0 + 1.0 / 15.0,
    1.2,
    1.25,
    4.0 / 3.0,
    1.5,
    1.6,
    5.0 / 3.0,
    1.75,
    2.0,
    2.4,
    2.5,
    3.0,
];

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Display {
    name: String,
    make: String,
    model: String,
    width: u32,
    height: u32,
    refresh_rate: f64,
    x: i32,
    y: i32,
    scale: f64,
    transform: i64,
    vrr: bool,
    disabled: bool,
    current_format: String,
    mirror_of: String,
    available_modes: Vec<String>,
    color_management_preset: String,
    sdr_brightness: f64,
    sdr_saturation: f64,
    sdr_min_luminance: f64,
    sdr_max_luminance: f64,
}

struct Pending {
    number: u64,
    before: Vec<String>,
    after: desktop::Store,
}

#[derive(Default)]
struct Shared {
    pending: Option<Pending>,
    count: u64,
}

#[derive(Clone, Default)]
pub struct Displays {
    shared: Arc<Mutex<Shared>>,
    pub tell: Option<Tell>,
}

fn read() -> Vec<Display> {
    let mut displays: Vec<Display> = hyprland::read("monitors all").unwrap_or_default();
    displays.sort_by(|one, other| one.name.cmp(&other.name));
    displays
}

fn short(number: f64) -> String {
    let text = format!("{number:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn plain_mode(mode: &str) -> String {
    mode.trim_end_matches("Hz")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn mode_label(mode: &str) -> String {
    let (size, rate) = mode.split_once('@').unwrap_or((mode, "60"));
    format!("{}, {rate} Hz", size.replace('x', " × "))
}

impl Display {
    fn label(&self) -> String {
        let model = if self.model.is_empty() {
            &self.make
        } else {
            &self.model
        };
        format!("{} {model}", self.name).trim().to_owned()
    }

    fn mode(&self) -> String {
        let size = format!("{}x{}@", self.width, self.height);
        let rate = |mode: &str| {
            let rate = mode.strip_prefix(&size)?.trim_end_matches("Hz");
            rate.parse::<f64>().ok()
        };
        let near = self
            .available_modes
            .iter()
            .filter_map(|mode| Some((mode, (rate(mode)? - self.refresh_rate).abs())))
            .min_by(|one, other| one.1.total_cmp(&other.1))
            .filter(|(_, far)| *far < 0.5);
        near.map_or_else(
            || format!("{size}{}", short(self.refresh_rate)),
            |(mode, _)| plain_mode(mode),
        )
    }

    fn size(&self) -> (f64, f64) {
        size(&self.mode(), self.scale, self.transform).unwrap_or((1.0, 1.0))
    }

    fn rules(&self, beside: &Self) -> Table {
        if self.disabled {
            return Table::from_iter([("disabled".to_owned(), true.into())]);
        }
        let mut rules = Table::new();
        let mut rule = |name: &str, value: toml::Value| {
            rules.insert(name.into(), value);
        };
        rule("mode", self.mode().into());
        rule("position", format!("{}x{}", self.x, self.y).into());
        rule("scale", self.scale.into());
        rule("transform", self.transform.into());
        rule("disabled", false.into());
        if self.vrr != beside.vrr {
            rule("vrr", i64::from(self.vrr).into());
        }
        if self.current_format.contains("2101010") {
            rule("bitdepth", 10.into());
        }
        let preset = self.color_management_preset.as_str();
        if !(preset.is_empty() || preset == "srgb") {
            rule("cm", preset.into());
        }
        for (name, value, usual) in [
            ("sdrbrightness", self.sdr_brightness, 1.0),
            ("sdrsaturation", self.sdr_saturation, 1.0),
            ("sdr_min_luminance", self.sdr_min_luminance, 0.2),
        ] {
            if value > 0.0 && (value - usual).abs() > 0.001 {
                rule(name, ((value * 1000.0).round() / 1000.0).into());
            }
        }
        if self.sdr_max_luminance > 0.0 && (self.sdr_max_luminance - 80.0).abs() > 0.5 {
            rule(
                "sdr_max_luminance",
                (self.sdr_max_luminance.round() as i64).into(),
            );
        }
        if !(self.mirror_of.is_empty() || self.mirror_of == "none") {
            rule("mirror", self.mirror_of.as_str().into());
        }
        rules
    }

    fn scales(&self, mode: &str) -> Vec<Choice> {
        let (width, height) = pixels(mode).unwrap_or((self.width, self.height));
        let name = |scale: f64| {
            let percent = format!("{}%", (scale * 100.0).round());
            Choice::new(scale_text(scale), percent)
        };
        SCALES
            .into_iter()
            .filter(|scale| fits(*scale, width, height) || (*scale - 1.0).abs() < 0.001)
            .map(name)
            .collect()
    }
}

fn fits(scale: f64, width: u32, height: u32) -> bool {
    [width, height].into_iter().all(|side| {
        let side = f64::from(side) / scale;
        (side - side.round()).abs() < 0.001
    })
}

fn nearest(scale: f64, width: u32, height: u32) -> f64 {
    let ends = [SMALLEST, LARGEST].map(|end| (end * PARTS) as u32);
    (ends[0]..=ends[1])
        .map(|part| f64::from(part) / PARTS)
        .filter(|one| fits(*one, width, height))
        .min_by(|one, other| (one - scale).abs().total_cmp(&(other - scale).abs()))
        .unwrap_or(1.0)
}

fn scale_text(scale: f64) -> String {
    let text = format!("{scale:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn pixels(mode: &str) -> Option<(u32, u32)> {
    let (width, height) = mode.split('@').next()?.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

fn size(mode: &str, scale: f64, transform: i64) -> Option<(f64, f64)> {
    let (width, height) = pixels(mode)?;
    let side = |side: u32| (f64::from(side) / scale.max(0.1)).round();
    Some(if transform % 2 == 0 {
        (side(width), side(height))
    } else {
        (side(height), side(width))
    })
}

fn rows(displays: &[Display]) -> Vec<Vec<String>> {
    let shown = displays.iter().filter(|display| !display.disabled);
    hyprland::rows(shown.map(|display| hyprland::Spot {
        name: &display.name,
        x: display.x,
        y: display.y,
        height: display.size().1,
    }))
}

fn places(
    rows: &[Vec<String>],
    sizes: &BTreeMap<String, (f64, f64)>,
) -> BTreeMap<String, (i32, i32)> {
    let size = |name: &String| sizes.get(name).copied().unwrap_or_default();
    let width = |row: &[String]| row.iter().map(|name| size(name).0).sum::<f64>();
    let widest = rows.iter().map(|row| width(row)).fold(0.0, f64::max);
    let mut places = BTreeMap::new();
    let mut y = 0.0;
    for row in rows {
        let mut x = ((widest - width(row)) / 2.0).round();
        let mut height: f64 = 0.0;
        for name in row {
            places.insert(name.clone(), (x as i32, y as i32));
            x += size(name).0;
            height = height.max(size(name).1);
        }
        y += height;
    }
    places
}

fn page(displays: &[Display], is_pending: bool) -> Option<Page> {
    let shown: Vec<&Display> = displays
        .iter()
        .filter(|display| !display.disabled)
        .collect();
    if displays.is_empty() {
        return None;
    }
    let mut groups = Vec::new();
    let fields = vec![
        Field::action("displays.keep", "Keep these display settings", "Keep").only_if(is_pending),
        Field::action("displays.undo", "Go back to the settings before", "Undo")
            .only_if(is_pending),
    ];
    groups.push(
        Group::new("New display settings", fields)
            .note("They are undone after 20 seconds if they are not kept."),
    );
    if shown.len() > 1 {
        let monitors = shown.iter().map(|display| Monitor {
            name: display.name.clone(),
            label: Some(display.model.clone()).filter(|model| !model.is_empty()),
            width: display.size().0,
            height: display.size().1,
            ..Monitor::default()
        });
        let order = Field::monitors(ORDER, "Places", &rows(displays), monitors.collect());
        groups.push(Group::new("", vec![order]));
    }
    for display in displays {
        let id = |name: &str| format!("{ID}{}.{name}", display.name);
        let mut fields = Vec::new();
        if displays.len() > 1 {
            fields.push(Field::toggle(&id("on"), "In use", !display.disabled, true));
        }
        if !display.disabled {
            let mode = display.mode();
            let mut modes: Vec<Choice> = Vec::new();
            for name in display.available_modes.iter().chain([&mode]) {
                let name = plain_mode(name);
                if !modes.iter().any(|mode| mode.value == name) {
                    modes.push(Choice::new(name.clone(), mode_label(&name)));
                }
            }
            let transform = display.transform.to_string();
            let scale = scale_text(display.scale);
            fields.extend([
                Field::choice(&id("mode"), "Resolution", &mode, "", modes),
                Field::free_choice(
                    &id("scale"),
                    "Scale",
                    &scale,
                    "1",
                    display.scales(&mode),
                    Free {
                        min: SMALLEST,
                        max: LARGEST,
                        times: 100.0,
                        unit: Some("%".into()),
                    },
                )
                .help("The nearest one that gives whole pixels is used."),
                Field::choice(
                    &id("turn"),
                    "Rotation",
                    &transform,
                    "0",
                    Choice::list(&[
                        ("0", "None"),
                        ("1", "90°"),
                        ("2", "180°"),
                        ("3", "270°"),
                        ("4", "Mirrored"),
                        ("5", "Mirrored, 90°"),
                        ("6", "Mirrored, 180°"),
                        ("7", "Mirrored, 270°"),
                    ]),
                ),
                Field::toggle(&id("vrr"), "Variable refresh rate", display.vrr, false),
            ]);
        }
        groups.push(Group::new(&display.label(), fields));
    }
    Some(desktop::noted(Page::new("Displays", groups)))
}

fn wanted(displays: &[Display], changes: &Changes) -> Result<Vec<Display>, String> {
    let mut new = displays.to_vec();
    let mut is_moved = changes.contains_key(ORDER);
    for display in &mut new {
        let change = |name: &str| changes.get(&format!("{ID}{}.{name}", display.name));
        let text = |name: &str| change(name).and_then(Value::as_str);
        let is_on = change("on").and_then(Value::as_bool);
        let mode = text("mode").map(str::to_owned);
        let scale = text("scale").and_then(|text| text.parse::<f64>().ok());
        let transform = text("turn").and_then(|text| text.parse().ok());
        let vrr = change("vrr").and_then(Value::as_bool);
        is_moved |= is_on.is_some() || mode.is_some() || scale.is_some() || transform.is_some();
        if let Some(mode) = mode {
            let (size, rate) = mode.split_once('@').unwrap_or((&mode, "60"));
            (display.width, display.height) = pixels(size).ok_or("this mode is not known")?;
            display.refresh_rate = rate.parse().map_err(|_| "this mode is not known")?;
        }
        display.disabled = is_on.map_or(display.disabled, |is_on| !is_on);
        display.scale = scale.map_or(display.scale, |scale| {
            nearest(scale, display.width, display.height)
        });
        if !display.disabled && display.scale <= 0.0 {
            display.scale = 1.0;
        }
        display.transform = transform.unwrap_or(display.transform);
        display.vrr = vrr.unwrap_or(display.vrr);
    }
    if new.iter().all(|display| display.disabled) {
        return Err("one monitor has to stay in use".into());
    }
    if is_moved {
        let mut rows: Vec<Vec<String>> = changes
            .get(ORDER)
            .and_then(|rows| serde_json::from_value(rows.clone()).ok())
            .unwrap_or_else(|| rows(displays));
        let is_shown = |name: &String| {
            new.iter()
                .any(|display| display.name == *name && !display.disabled)
        };
        for row in &mut rows {
            row.retain(is_shown);
        }
        rows.retain(|row| !row.is_empty());
        let is_missing = |display: &&Display| {
            !display.disabled && !rows.iter().flatten().any(|name| *name == display.name)
        };
        let missing: Vec<String> = new
            .iter()
            .filter(is_missing)
            .map(|display| display.name.clone())
            .collect();
        match rows.last_mut() {
            Some(last) => last.extend(missing),
            None => rows.push(missing),
        }
        let sizes = new
            .iter()
            .map(|display| (display.name.clone(), display.size()))
            .collect();
        let places = places(&rows, &sizes);
        for display in &mut new {
            if let Some((x, y)) = places.get(&display.name) {
                (display.x, display.y) = (*x, *y);
            }
        }
    }
    Ok(new)
}

fn use_all(lines: &[String]) -> Result<(), String> {
    let mut result = Ok(());
    for line in lines {
        let done = hyprland::eval(line).map_err(|error| format!("Hyprland: {error}"));
        result = result.and(done);
    }
    result
}

fn lines(from: &[Display], to: &[Display]) -> Vec<String> {
    let mut changed: Vec<(&Display, &Display)> = from
        .iter()
        .zip(to)
        .filter(|(from, to)| from != to)
        .collect();
    changed.sort_by_key(|(_, to)| to.disabled);
    changed
        .into_iter()
        .map(|(from, to)| desktop::monitor(&to.name, &to.rules(from)))
        .collect()
}

fn keep(kept: Option<toml::Value>, mut rules: Table) -> toml::Value {
    let vrr = kept.as_ref().and_then(|kept| kept.get("vrr"));
    if let Some(vrr) = vrr
        && !rules.contains_key("vrr")
    {
        rules.insert("vrr".into(), vrr.clone());
    }
    rules.into()
}

impl Displays {
    fn pending(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_tried(&self) -> bool {
        self.pending().pending.is_some()
    }

    pub fn page(&self) -> Option<Page> {
        page(&read(), self.is_tried())
    }

    pub fn apply(&self, changes: &Changes) -> Result<(), String> {
        let old = read();
        let new = wanted(&old, changes)?;
        let mut shared = self.pending();
        let mut store = match &shared.pending {
            Some(pending) => pending.after.clone(),
            None => desktop::load()?,
        };
        let mut before = lines(&new, &old);
        let lines = lines(&old, &new);
        if lines.is_empty() {
            return Ok(());
        }
        let monitors = store.entry("monitors".into()).or_default();
        for (old, new) in old.iter().zip(&new).filter(|(old, new)| old != new) {
            let kept = monitors.remove(&new.name);
            monitors.insert(new.name.clone(), keep(kept, new.rules(old)));
        }
        shared.count += 1;
        let number = shared.count;
        if let Err(error) = use_all(&lines) {
            let _ = use_all(&before);
            return Err(error);
        }
        if let Some(older) = shared.pending.take() {
            before.extend(older.before);
        }
        shared.pending = Some(Pending {
            number,
            before,
            after: store,
        });
        drop(shared);
        let (shared, tell) = (self.shared.clone(), self.tell.clone());
        std::thread::spawn(move || {
            std::thread::sleep(UNDONE_AFTER);
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if shared
                .pending
                .as_ref()
                .is_some_and(|pending| pending.number == number)
                && let Some(pending) = shared.pending.take()
            {
                let _ = use_all(&pending.before);
                drop(shared);
                if let Some(tell) = tell {
                    std::thread::sleep(Duration::from_millis(500));
                    tell.tell();
                }
            }
        });
        std::thread::sleep(Duration::from_millis(400));
        Ok(())
    }

    pub fn run(&self, name: &str) -> Result<(), String> {
        let Some(pending) = self.pending().pending.take() else {
            return Ok(());
        };
        if name == "keep" {
            return desktop::save(&pending.after);
        }
        use_all(&pending.before)?;
        std::thread::sleep(Duration::from_millis(400));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::{Description, PROTOCOL};

    fn display(name: &str, width: u32, height: u32, x: i32, y: i32) -> Display {
        Display {
            name: name.into(),
            width,
            height,
            refresh_rate: 59.99,
            x,
            y,
            scale: 1.0,
            available_modes: vec![
                format!("{width}x{height}@60.00Hz"),
                "1280x720@60.00Hz".into(),
            ],
            color_management_preset: "srgb".into(),
            sdr_brightness: 1.0,
            sdr_saturation: 1.0,
            sdr_min_luminance: 0.2,
            sdr_max_luminance: 80.0,
            mirror_of: "none".into(),
            ..Display::default()
        }
    }

    fn three() -> Vec<Display> {
        let mut middle = display("DP-3", 2560, 1440, 1920, 0);
        middle.current_format = "XRGB2101010".into();
        middle.color_management_preset = "hdr".into();
        middle.sdr_saturation = 1.45;
        middle.sdr_max_luminance = 300.0;
        vec![
            display("DP-1", 1920, 1080, 4480, 0),
            display("DP-2", 1920, 1080, 0, 0),
            middle,
        ]
    }

    #[test]
    fn the_page_has_no_mistakes() {
        let mut displays = three();
        displays[0].disabled = true;
        for is_pending in [true, false] {
            let description = Description {
                protocol: PROTOCOL,
                problem: None,
                pages: vec![page(&displays, is_pending).unwrap()],
            };
            assert_eq!(description.mistakes(), Vec::<String>::new());
        }
    }

    #[test]
    fn modes_are_written_for_people() {
        assert_eq!(plain_mode("2560x1440@120.00Hz"), "2560x1440@120");
        assert_eq!(mode_label("2560x1440@59.94"), "2560 × 1440, 59.94 Hz");
    }

    #[test]
    fn monitors_are_put_into_rows() {
        let mut displays = three();
        assert_eq!(rows(&displays), [["DP-2", "DP-3", "DP-1"]]);
        displays[0].x = 600;
        displays[0].y = -1080;
        assert_eq!(rows(&displays), [vec!["DP-1"], vec!["DP-2", "DP-3"]]);
    }

    #[test]
    fn every_change_can_be_undone() {
        let old = three();
        for (id, value, wanted_line) in [
            ("displays.DP-2.turn", json!("2"), "transform = 0"),
            ("displays.DP-2.on", json!(false), "disabled = false"),
            ("displays.DP-2.vrr", json!(true), "vrr = 0"),
            ("displays.DP-2.scale", json!("1.25"), "scale = 1.0"),
        ] {
            let new = wanted(&old, &Changes::from([(id.to_owned(), value)])).unwrap();
            let name = &old
                .iter()
                .find(|display| id.contains(&display.name))
                .unwrap()
                .name;
            let undone = lines(&new, &old)
                .into_iter()
                .find(|line| line.contains(&format!("output = \"{name}\"")))
                .unwrap();
            assert!(undone.contains(wanted_line), "{id}: {undone}");
        }
    }

    #[test]
    fn monitors_are_turned_on_before_others_are_turned_off() {
        let mut old = three();
        old[2].disabled = true;
        let mut new = three();
        new[0].disabled = true;
        for lines in [lines(&old, &new), lines(&new, &old)] {
            assert_eq!(lines.len(), 2);
            assert!(lines[0].contains("disabled = false"), "{lines:?}");
            assert!(lines[1].contains("disabled = true"), "{lines:?}");
        }
    }

    #[test]
    fn the_refresh_rate_setting_stays_when_something_else_changes() {
        let old = three();
        let mut new = three();
        new[0].scale = 1.25;
        let kept = keep(None, new[0].rules(&old[0]));
        assert!(kept.get("vrr").is_none());
        let before: toml::Value = Table::from_iter([("vrr".to_owned(), 0.into())]).into();
        let kept = keep(Some(before), new[0].rules(&old[0]));
        assert_eq!(kept.get("vrr").and_then(toml::Value::as_integer), Some(0));
    }

    #[test]
    fn hdr_is_kept_when_a_monitor_moves() {
        let changes = Changes::from([(ORDER.to_owned(), json!([["DP-1"], ["DP-3", "DP-2"]]))]);
        let new = wanted(&three(), &changes).unwrap();
        assert_eq!((new[0].x, new[0].y), (1280, 0));
        assert_eq!((new[2].x, new[2].y), (0, 1080));
        assert_eq!((new[1].x, new[1].y), (2560, 1080));
        assert_eq!(
            desktop::monitor("DP-3", &new[2].rules(&three()[2])),
            "hl.monitor({ output = \"DP-3\", bitdepth = 10, cm = \"hdr\", disabled = false, mode = \"2560x1440@60\", position = \"0x1080\", scale = 1.0, sdr_max_luminance = 300, sdrsaturation = 1.45, transform = 0 })"
        );
    }

    #[test]
    fn a_new_scale_moves_the_neighbours() {
        let changes = Changes::from([
            ("displays.DP-3.scale".to_owned(), json!("1.25")),
            ("displays.DP-1.turn".to_owned(), json!("1")),
        ]);
        let new = wanted(&three(), &changes).unwrap();
        assert_eq!(new[0].x, 1920 + 2048);
        assert_eq!(new[0].size(), (1080.0, 1920.0));
        assert_eq!(new[1], three()[1]);
    }

    #[test]
    fn one_monitor_stays_in_use() {
        let off = |names: &[&str]| -> Changes {
            names
                .iter()
                .map(|name| (format!("displays.{name}.on"), json!(false)))
                .collect()
        };
        let new = wanted(&three(), &off(&["DP-2"])).unwrap();
        assert_eq!((new[2].x, new[0].x), (0, 2560));
        assert_eq!(new[1].rules(&new[1]).len(), 1);
        assert!(wanted(&three(), &off(&["DP-1", "DP-2", "DP-3"])).is_err());
    }

    #[test]
    fn another_scale_becomes_the_nearest_with_whole_sizes() {
        for (wanted, given) in [
            (1.3, 4.0 / 3.0),
            (1.25, 1.25),
            (1.333_333, 4.0 / 3.0),
            (0.1, 0.5),
            (9.0, 4.0),
        ] {
            assert_eq!(nearest(wanted, 2560, 1440), given, "{wanted}");
        }
        let changes = Changes::from([("displays.DP-3.scale".to_owned(), json!("1.3"))]);
        let old = three();
        let new = super::wanted(&old, &changes).unwrap();
        assert_eq!(new[2].size(), (1920.0, 1080.0));
        assert_eq!(new[0].x, 1920 + 1920);
        let page = page(&new, false).unwrap();
        let field = page
            .fields()
            .find(|field| field.id == "displays.DP-3.scale");
        let free = field.unwrap().free.clone().unwrap();
        assert!(free.fits("1.3") && !free.fits("0.4") && !free.fits("4.1"));
    }

    #[test]
    fn only_scales_with_whole_sizes_are_offered() {
        let scales = display("A", 1920, 1080, 0, 0).scales("1920x1080@60");
        let names: Vec<&str> = scales.iter().map(|scale| scale.label.as_str()).collect();
        assert!(names.contains(&"150%") && names.contains(&"125%"));
        assert!(!names.contains(&"175%"));
    }
}
