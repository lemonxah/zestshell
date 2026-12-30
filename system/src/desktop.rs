use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;
use zestshell_common::{files, hyprland};
use zestshell_settings_protocol::{Changes, Choice, Field, Group, Page};

const ID: &str = "hyprland.";

pub type Store = BTreeMap<String, toml::Table>;

#[derive(Clone, Copy)]
enum Shape {
    Toggle,
    Text,
    Number(f64, f64, f64, &'static str),
    Choice(&'static [(&'static str, &'static str)]),
}

struct Knob {
    key: &'static str,
    label: &'static str,
    help: &'static str,
    shape: Shape,
    usual: &'static str,
}

const fn knob(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    shape: Shape,
    usual: &'static str,
) -> Knob {
    Knob {
        key,
        label,
        help,
        shape,
        usual,
    }
}

const KEYBOARD: [Knob; 6] = [
    knob(
        "input.kb_layout",
        "Layout",
        "Codes such as us, de or za, separated by commas.",
        Shape::Text,
        "us",
    ),
    knob(
        "input.kb_variant",
        "Variant",
        "Such as intl, one for each layout.",
        Shape::Text,
        "",
    ),
    knob(
        "input.kb_options",
        "Options",
        "Such as grp:alt_shift_toggle to change the layout or caps:escape.",
        Shape::Text,
        "",
    ),
    knob(
        "input.repeat_delay",
        "Time until a key repeats",
        "",
        Shape::Number(100.0, 2000.0, 20.0, "ms"),
        "600",
    ),
    knob(
        "input.repeat_rate",
        "Repeats in a second",
        "",
        Shape::Number(1.0, 100.0, 1.0, ""),
        "25",
    ),
    knob(
        "input.numlock_by_default",
        "Num lock is on at the start",
        "",
        Shape::Toggle,
        "false",
    ),
];

const POINTER: [Knob; 6] = [
    knob(
        "input.sensitivity",
        "Speed",
        "",
        Shape::Number(-1.0, 1.0, 0.05, ""),
        "0",
    ),
    knob(
        "input.accel_profile",
        "Acceleration",
        "",
        Shape::Choice(&[("flat", "None"), ("adaptive", "Faster when moved fast")]),
        "adaptive",
    ),
    knob(
        "input.natural_scroll",
        "Turn the scroll direction around",
        "",
        Shape::Toggle,
        "false",
    ),
    knob(
        "input.left_handed",
        "Swap the left and the right button",
        "",
        Shape::Toggle,
        "false",
    ),
    knob(
        "input.scroll_factor",
        "Scroll speed",
        "",
        Shape::Number(0.1, 5.0, 0.1, ""),
        "1",
    ),
    knob(
        "cursor.inactive_timeout",
        "Hide the pointer after",
        "0 never hides it.",
        Shape::Number(0.0, 60.0, 1.0, "s"),
        "0",
    ),
];

const TOUCHPAD: [Knob; 4] = [
    knob(
        "input.touchpad.natural_scroll",
        "Turn the scroll direction around",
        "",
        Shape::Toggle,
        "false",
    ),
    knob(
        "input.touchpad.tap_to_click",
        "Tap to click",
        "",
        Shape::Toggle,
        "true",
    ),
    knob(
        "input.touchpad.disable_while_typing",
        "Off while typing",
        "",
        Shape::Toggle,
        "true",
    ),
    knob(
        "input.touchpad.scroll_factor",
        "Scroll speed",
        "",
        Shape::Number(0.1, 5.0, 0.1, ""),
        "1",
    ),
];

const FRAMES: [Knob; 6] = [
    knob(
        "general.gaps_in",
        "Space between windows",
        "",
        Shape::Number(0.0, 60.0, 1.0, "px"),
        "5",
    ),
    knob(
        "general.gaps_out",
        "Space to the edge of the screen",
        "",
        Shape::Number(0.0, 100.0, 1.0, "px"),
        "20",
    ),
    knob(
        "general.border_size",
        "Border",
        "",
        Shape::Number(0.0, 20.0, 1.0, "px"),
        "1",
    ),
    knob(
        "decoration.rounding",
        "Round corners",
        "",
        Shape::Number(0.0, 40.0, 1.0, "px"),
        "0",
    ),
    knob(
        "decoration.inactive_opacity",
        "Opacity of windows without focus",
        "",
        Shape::Number(0.3, 1.0, 0.01, ""),
        "1",
    ),
    knob(
        "general.layout",
        "Layout",
        "",
        Shape::Choice(&[
            ("dwindle", "Split the last window"),
            ("master", "One main window"),
            ("scrolling", "Scrolling columns"),
            ("monocle", "One window at a time"),
        ]),
        "dwindle",
    ),
];

const EFFECTS: [Knob; 6] = [
    knob(
        "animations.enabled",
        "Animations",
        "",
        Shape::Toggle,
        "true",
    ),
    knob(
        "decoration.blur.enabled",
        "Blur behind windows",
        "",
        Shape::Toggle,
        "true",
    ),
    knob(
        "decoration.blur.size",
        "Size of the blur",
        "",
        Shape::Number(1.0, 20.0, 1.0, ""),
        "8",
    ),
    knob(
        "decoration.blur.passes",
        "Passes of the blur",
        "More need more of the graphics card.",
        Shape::Number(1.0, 6.0, 1.0, ""),
        "1",
    ),
    knob(
        "decoration.shadow.enabled",
        "Shadows",
        "",
        Shape::Toggle,
        "true",
    ),
    knob(
        "decoration.dim_inactive",
        "Dim windows without focus",
        "",
        Shape::Toggle,
        "false",
    ),
];

const FOCUS: [Knob; 1] = [knob(
    "input.follow_mouse",
    "Focus",
    "",
    Shape::Choice(&[
        ("1", "The window under the pointer"),
        ("2", "The window that was clicked"),
    ]),
    "1",
)];

fn all() -> impl Iterator<Item = &'static Knob> {
    KEYBOARD
        .iter()
        .chain(&POINTER)
        .chain(&TOUCHPAD)
        .chain(&FRAMES)
        .chain(&EFFECTS)
        .chain(&FOCUS)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Setting {
    option: String,
    int: Option<i64>,
    float: Option<f64>,
    #[serde(rename = "bool")]
    is_on: Option<bool>,
    #[serde(rename = "str")]
    text: Option<String>,
    css: Option<String>,
}

impl Setting {
    fn words(&self) -> String {
        if let Some(int) = self.int {
            return int.to_string();
        }
        if let Some(float) = self.float {
            return float.to_string();
        }
        if let Some(is_on) = self.is_on {
            return is_on.to_string();
        }
        if let Some(css) = &self.css {
            return css.split(' ').next().unwrap_or_default().to_owned();
        }
        let text = self.text.as_deref().unwrap_or_default();
        text.trim_start_matches("[[EMPTY]]").to_owned()
    }
}

impl Knob {
    fn field(&self) -> Option<Field> {
        let name = self.key.replace('.', ":");
        let setting: Setting = hyprland::read(&format!("getoption {name}")).ok()?;
        (!setting.option.is_empty()).then(|| self.with(&setting.words()))
    }

    fn with(&self, value: &str) -> Field {
        let id = format!("{ID}{}", self.key);
        let number = |text: &str| text.parse::<f64>().unwrap_or(0.0);
        let is_on = |text: &str| text == "true" || text == "1";
        let field = match self.shape {
            Shape::Toggle => Field::toggle(&id, self.label, is_on(value), is_on(self.usual)),
            Shape::Text => Field::text(&id, self.label, value, self.usual),
            Shape::Number(min, max, step, unit) => {
                let value = (number(value) * 100.0).round() / 100.0;
                let field = Field::number(
                    &id,
                    self.label,
                    value.clamp(min, max),
                    number(self.usual),
                    (min, max, step),
                );
                if unit.is_empty() {
                    field
                } else {
                    field.unit(unit)
                }
            }
            Shape::Choice(options) if value.is_empty() => {
                let mut options = Choice::list(options);
                options.insert(0, Choice::new("", "By the device"));
                Field::choice(&id, self.label, "", "", options)
            }
            Shape::Choice(options) => {
                Field::choice(&id, self.label, value, self.usual, Choice::list(options))
            }
        };
        field.help(self.help)
    }

    fn lua(&self, value: &Value) -> Option<toml::Value> {
        Some(match (self.shape, value) {
            (Shape::Toggle, Value::Bool(value)) => (*value).into(),
            (Shape::Number(_, _, step, _), Value::Number(number)) => {
                let number = number.as_f64()?;
                if step.fract() == 0.0 {
                    (number.round() as i64).into()
                } else {
                    number.into()
                }
            }
            (Shape::Choice(_), Value::String(text)) => text
                .parse::<i64>()
                .map_or_else(|_| text.as_str().into(), Into::into),
            (Shape::Text, Value::String(text)) => text.trim().into(),
            _ => return None,
        })
    }
}

fn is_a_name(key: &str) -> bool {
    key.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn key(name: &str) -> String {
    if is_a_name(name) {
        name.to_owned()
    } else {
        format!("[{}]", hyprland::text(name))
    }
}

pub fn value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => hyprland::text(text),
        toml::Value::Float(number) => format!("{number:?}"),
        other => other.to_string(),
    }
}

pub fn setting(name: &str, content: &toml::Value) -> String {
    let nested = name.rsplit('.').fold(value(content), |inside, name| {
        format!("{{ {} = {inside} }}", key(name))
    });
    format!("hl.config({nested})")
}

pub fn monitor(name: &str, rules: &toml::Table) -> String {
    let mut text = format!("hl.monitor({{ output = {}", hyprland::text(name));
    for (name, content) in rules {
        let _ = write!(text, ", {} = {}", key(name), value(content));
    }
    text.push_str(" })");
    text
}

fn store_file() -> PathBuf {
    files::config().join("system.toml")
}

fn lua_file() -> PathBuf {
    files::config_home().join("hypr/zestshell.lua")
}

pub fn load() -> Result<Store, String> {
    let file = store_file();
    match std::fs::read_to_string(&file) {
        Ok(text) => toml::from_str(&text).map_err(|error| format!("{}: {error}", file.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Store::new()),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

fn lines(store: &Store) -> Vec<String> {
    let settings = store.get("hyprland").into_iter().flatten();
    let monitors = store.get("monitors").into_iter().flatten();
    settings
        .map(|(name, content)| setting(name, content))
        .chain(monitors.filter_map(|(name, rules)| Some(monitor(name, rules.as_table()?))))
        .collect()
}

pub fn save(store: &Store) -> Result<(), String> {
    let text = toml::to_string(store).map_err(|error| error.to_string())?;
    let mut lua = lines(store).join("\n");
    lua.push('\n');
    for (file, text) in [(store_file(), &text), (lua_file(), &lua)] {
        files::replace(&file, text).map_err(|error| format!("{}: {error}", file.display()))?;
    }
    Ok(())
}

pub fn is_loaded() -> bool {
    let main = files::config_home().join("hypr/hyprland.lua");
    std::fs::read_to_string(main).is_ok_and(|text| {
        text.lines()
            .filter(|line| !line.trim_start().starts_with("--"))
            .any(|line| line.contains("require") && line.contains("zestshell"))
    })
}

pub fn noted(page: Page) -> Page {
    if is_loaded() {
        page
    } else {
        page.note(
            "To keep these settings, add require(\"zestshell\") as the last line of ~/.config/hypr/hyprland.lua.",
        )
    }
}

const DEVICES: &str = "Keyboard and mouse";

fn group(title: &str, knobs: &[Knob]) -> Group {
    Group::new(title, knobs.iter().filter_map(Knob::field).collect())
}

fn page(title: &str, groups: Vec<Group>) -> Option<Page> {
    let groups: Vec<Group> = groups
        .into_iter()
        .filter(|group| !group.fields.is_empty())
        .collect();
    (!groups.is_empty()).then(|| noted(Page::new(title, groups)))
}

pub fn keyboard() -> Option<Page> {
    page(DEVICES, vec![group("Keyboard", &KEYBOARD)])
}

pub fn mouse() -> Option<Page> {
    page(
        DEVICES,
        vec![
            group("Pointer", &POINTER),
            group("Touchpad", &TOUCHPAD),
            group("Windows", &FOCUS),
        ],
    )
}

pub fn windows() -> Option<Page> {
    page(
        "Windows",
        vec![group("Frame", &FRAMES), group("Effects", &EFFECTS)],
    )
}

pub fn apply(changes: &Changes) -> Result<(), String> {
    let wanted: Vec<_> = changes
        .iter()
        .filter_map(|(id, value)| {
            let name = id.strip_prefix(ID)?;
            let knob = all().find(|knob| knob.key == name)?;
            Some((name, knob.lua(value)?))
        })
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut store = load()?;
    for (name, content) in &wanted {
        hyprland::eval(&setting(name, content)).map_err(|error| format!("Hyprland: {error}"))?;
        store
            .entry("hyprland".into())
            .or_default()
            .insert((*name).to_owned(), content.clone());
    }
    save(&store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings_become_nested_tables() {
        assert_eq!(
            setting("decoration.blur.enabled", &true.into()),
            "hl.config({ decoration = { blur = { enabled = true } } })"
        );
        assert_eq!(
            setting("input.a-b", &false.into()),
            "hl.config({ input = { [\"a-b\"] = false } })"
        );
        assert_eq!(
            setting("input.kb_layout", &"a\"b".into()),
            "hl.config({ input = { kb_layout = \"a\\\"b\" } })"
        );
        assert_eq!(
            setting("input.sensitivity", &1.0.into()),
            "hl.config({ input = { sensitivity = 1.0 } })"
        );
    }

    #[test]
    fn a_monitor_has_all_its_rules() {
        let mut rules = toml::Table::new();
        rules.insert("mode".into(), "1920x1080@60".into());
        rules.insert("scale".into(), 1.5.into());
        assert_eq!(
            monitor("DP-1", &rules),
            "hl.monitor({ output = \"DP-1\", mode = \"1920x1080@60\", scale = 1.5 })"
        );
    }

    #[test]
    fn answers_of_hyprland_are_read() {
        for (answer, words) in [
            (r#"{"option": "a", "css": "4 4 4 4", "set": true}"#, "4"),
            (r#"{"option": "a", "int": 2}"#, "2"),
            (r#"{"option": "a", "float": 0.500000}"#, "0.5"),
            (r#"{"option": "a", "bool": true}"#, "true"),
            (r#"{"option": "a", "str": "[[EMPTY]]"}"#, ""),
            (r#"{"option": "a", "str": "us"}"#, "us"),
        ] {
            let setting: Setting = serde_json::from_str(answer).unwrap();
            assert_eq!(setting.words(), words);
        }
    }

    #[test]
    fn every_field_fits_its_usual_value_and_its_change() {
        let mut keys = std::collections::BTreeSet::new();
        for knob in all() {
            assert!(keys.insert(knob.key), "{}", knob.key);
            let field = knob.with(knob.usual);
            assert!(field.accepts(&field.value), "{}", knob.key);
            assert!(field.accepts(&field.usual), "{}", knob.key);
            assert!(knob.lua(&field.value).is_some(), "{}", knob.key);
        }
        assert_eq!(FOCUS[0].lua(&json!("2")), Some(2.into()));
    }

    #[test]
    fn a_choice_without_a_value_is_shown_but_not_offered_again() {
        let knob = &POINTER[1];
        let empty = knob.with("");
        assert!(empty.accepts(&json!("")) && empty.accepts(&json!("flat")));
        let flat = knob.with("flat");
        assert!(!flat.accepts(&json!("")));
        assert_eq!(flat.usual, json!("adaptive"));
    }

    #[test]
    fn the_file_for_hyprland_has_a_line_for_each_setting() {
        let mut store = Store::new();
        let table = store.entry("hyprland".into()).or_default();
        table.insert("general.gaps_in".into(), 4.into());
        let mut rules = toml::Table::new();
        rules.insert("disabled".into(), true.into());
        store
            .entry("monitors".into())
            .or_default()
            .insert("DP-1".into(), rules.into());
        let text = toml::to_string(&store).unwrap();
        let again: Store = toml::from_str(&text).unwrap();
        assert_eq!(
            lines(&again),
            [
                "hl.config({ general = { gaps_in = 4 } })",
                "hl.monitor({ output = \"DP-1\", disabled = true })"
            ]
        );
    }
}
