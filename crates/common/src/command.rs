use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

const LONGEST: usize = 400;
const MODULE: &str = "custom/";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    pub text: String,
    pub tip: String,
    pub classes: Vec<String>,
    pub alt: String,
    pub part: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Printed {
    pub raw: String,
    #[serde(default)]
    pub code: Option<i32>,
    #[serde(default)]
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Signs {
    Steps(Vec<String>),
    States(BTreeMap<String, String>),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Face<'a> {
    pub runs: bool,
    pub text: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub icons: Option<&'a Signs>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Module {
    pub name: String,
    pub keys: BTreeMap<&'static str, String>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Unfinished,
    Empty,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Classes {
    One(String),
    Many(Vec<String>),
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Written {
    text: Option<Value>,
    tooltip: Option<String>,
    class: Option<Classes>,
    alt: Option<String>,
    percentage: Option<f32>,
}

pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let tag = &rest[start + 1..];
        let is_tag = tag.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '/');
        match tag.find('>').filter(|_| is_tag) {
            Some(end) => {
                plain.push_str(&rest[..start]);
                if tag[..end]
                    .trim_end_matches(['/', ' '])
                    .eq_ignore_ascii_case("br")
                {
                    plain.push('\n');
                }
                rest = &tag[end + 1..];
            }
            None => {
                plain.push_str(&rest[..=start]);
                rest = tag;
            }
        }
    }
    plain.push_str(rest);
    if !plain.contains('&') {
        return plain;
    }
    plain
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

pub fn read(line: &str) -> Output {
    let line = line.trim();
    if line.starts_with('{')
        && let Ok(written) = serde_json::from_str::<Written>(line)
    {
        let text = match written.text {
            Some(Value::String(text)) => text,
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        return Output {
            text: plain(&text).trim().chars().take(LONGEST).collect(),
            tip: plain(&written.tooltip.unwrap_or_default()),
            classes: match written.class {
                Some(Classes::One(class)) => class.split_whitespace().map(str::to_owned).collect(),
                Some(Classes::Many(classes)) => classes,
                None => Vec::new(),
            },
            alt: written.alt.unwrap_or_default(),
            part: written
                .percentage
                .map(|part| (part / 100.0).clamp(0.0, 1.0)),
        };
    }
    Output {
        text: line.chars().take(LONGEST).collect(),
        ..Output::default()
    }
}

pub fn filled(pattern: &str, output: &Output) -> String {
    let mut filled = String::with_capacity(pattern.len() + output.text.len());
    let mut rest = pattern;
    while let Some(start) = rest.find('{') {
        let (before, inside) = rest.split_at(start);
        filled.push_str(before);
        let end = inside.find('}').map_or(inside.len(), |end| end + 1);
        let (mark, after) = inside.split_at(end);
        match mark {
            "{}" | "{text}" => filled.push_str(&output.text),
            "{alt}" => filled.push_str(&output.alt),
            "{percentage}" => {
                if let Some(part) = output.part {
                    filled.push_str(&format!("{:.0}", part * 100.0));
                }
            }
            other => filled.push_str(other),
        }
        rest = after;
    }
    filled.push_str(rest);
    filled
}

impl Output {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.alt.is_empty()
    }

    pub fn state(&self) -> &str {
        if self.alt.is_empty() {
            self.classes.first().map_or("", String::as_str)
        } else {
            &self.alt
        }
    }

    pub fn at(&self, percent: u8) -> Self {
        let digits = |letter: char| letter.is_ascii_digit();
        let text = match self.text.find(digits) {
            Some(start) => {
                let after = self.text[start..].trim_start_matches(digits);
                format!("{}{percent}{after}", &self.text[..start])
            }
            None if self.is_empty() => format!("{percent}%"),
            None => self.text.clone(),
        };
        Self {
            text,
            part: Some(f32::from(percent) / 100.0),
            ..self.clone()
        }
    }
}

impl<'a> Face<'a> {
    pub fn is_empty(&self, output: &Output) -> bool {
        self.runs && output.is_empty()
    }

    pub fn words(&self, name: &str, output: &Output) -> String {
        if self.is_empty(output) {
            return String::new();
        }
        match self.text {
            Some(pattern) => filled(pattern, output),
            None if !self.runs && self.icon.is_none() => name.to_owned(),
            None => output.text.clone(),
        }
    }

    pub fn sign(&self, output: &Output) -> Option<&'a str> {
        let own = self.icons.and_then(|icons| icons.pick(output));
        own.map(String::as_str).or(self.icon)
    }
}

impl Signs {
    pub fn pairs(words: &str) -> Vec<(String, String)> {
        let words = words.split(',').map(str::trim);
        let words = words.filter(|word| !word.is_empty());
        let pairs = words.map(|word| {
            let (state, sign) = word.split_once('=').unwrap_or(("", word));
            (state.trim().to_owned(), sign.trim().to_owned())
        });
        pairs.collect()
    }

    pub fn read(words: &str) -> Result<Option<Self>, String> {
        let pairs = Self::pairs(words);
        if pairs.is_empty() {
            return Ok(None);
        }
        if !words.contains('=') {
            let steps = pairs.into_iter().map(|(_, sign)| sign);
            return Ok(Some(Self::Steps(steps.collect())));
        }
        let is_whole = |(state, sign): &(String, String)| !(state.is_empty() || sign.is_empty());
        if let Some((state, sign)) = pairs.iter().find(|pair| !is_whole(pair)) {
            return Err(format!("{state}={sign} is not a state and an icon"));
        }
        Ok(Some(Self::States(pairs.into_iter().collect())))
    }

    pub fn text(&self) -> String {
        match self {
            Self::Steps(steps) => steps.join(", "),
            Self::States(states) => {
                let states = states.iter().map(|(state, sign)| format!("{state}={sign}"));
                states.collect::<Vec<_>>().join(", ")
            }
        }
    }

    pub fn first(&self) -> Option<&String> {
        match self {
            Self::Steps(steps) => steps.first(),
            Self::States(states) => states.get("default").or_else(|| states.values().next()),
        }
    }

    pub fn step(count: usize, part: f32) -> usize {
        ((part * count as f32) as usize).min(count.saturating_sub(1))
    }

    pub fn pick(&self, output: &Output) -> Option<&String> {
        match self {
            Self::Steps(steps) => steps.get(Self::step(steps.len(), output.part?)),
            Self::States(states) => std::iter::once(&output.alt)
                .chain(&output.classes)
                .find_map(|state| states.get(state))
                .or_else(|| states.get("default")),
        }
    }
}

fn tidy(text: &str) -> String {
    let mut tidy = String::with_capacity(text.len() + 2);
    let mut letters = text.chars().peekable();
    let mut is_inside = false;
    while let Some(letter) = letters.next() {
        if is_inside {
            tidy.push(letter);
            match letter {
                '\\' => tidy.extend(letters.next()),
                '"' => is_inside = false,
                _ => {}
            }
            continue;
        }
        match (letter, letters.peek()) {
            ('/', Some('/')) => while letters.next_if(|next| *next != '\n').is_some() {},
            ('/', Some('*')) => {
                letters.next();
                let mut last = ' ';
                for next in letters.by_ref() {
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
            }
            ('}' | ']', _) => {
                let long = tidy.trim_end().trim_end_matches(',').len();
                tidy.truncate(long);
                tidy.push(letter);
            }
            _ => {
                is_inside = letter == '"';
                tidy.push(letter);
            }
        }
    }
    let whole = tidy.trim().trim_end_matches(',');
    if whole.starts_with('{') {
        whole.to_owned()
    } else {
        format!("{{{whole}}}")
    }
}

fn seconds(json: &Value) -> Option<String> {
    let number = json.as_f64().or_else(|| json.as_str()?.parse().ok())?;
    (number > 0.0).then(|| (number.round().max(1.0) as u64).to_string())
}

fn signs(json: &Value) -> Option<(String, Option<String>)> {
    let sign = |json: &Value| match json {
        Value::Array(steps) => steps.last()?.as_str().map(str::to_owned),
        json => json.as_str().map(str::to_owned),
    };
    let sign = |json: &Value| sign(json).filter(|sign| !sign.contains([',', '=']));
    match json {
        Value::Array(steps) => {
            let steps: Vec<String> = steps.iter().filter_map(sign).collect();
            Some((steps.join(", "), None))
        }
        Value::Object(states) => {
            let usual = states.get("default").and_then(sign);
            let states = states.iter().filter(|(state, _)| *state != "default");
            let states =
                states.filter_map(|(state, json)| Some(format!("{state}={}", sign(json)?)));
            Some((states.collect::<Vec<_>>().join(", "), usual))
        }
        json => Some((String::new(), Some(sign(json)?))),
    }
}

pub fn waybar(text: &str) -> Result<Module, Fault> {
    let read: Map<String, Value> =
        serde_json::from_str(&tidy(text)).map_err(|_| Fault::Unfinished)?;
    let inside = read.iter().find_map(|(name, json)| {
        let name = name.strip_prefix(MODULE)?;
        Some((name.to_owned(), json.as_object()?))
    });
    let (name, own) = inside.unwrap_or_else(|| (String::new(), &read));
    let mut module = Module {
        name,
        ..Module::default()
    };
    let mut put = |key: &'static str, value: Option<String>| {
        let value = value.map(|value| value.trim().to_owned());
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            module.keys.insert(key, value);
        }
    };
    let mut skipped = Vec::new();
    for (key, json) in own {
        let words = || json.as_str().map(str::to_owned);
        match key.as_str() {
            "exec" => put("run", words()),
            "interval" if json == "once" => put("every", Some("0".into())),
            "interval" => put("every", seconds(json)),
            "restart-interval" if !own.contains_key("interval") => put("every", seconds(json)),
            "format" => {
                let words = words().map(|words| {
                    let words = plain(&words).replace("{icon}", "").replace("{0}", "{}");
                    words.replace("{text}", "{}").trim().to_owned()
                });
                put("text", words.filter(|words| words != "{}"));
            }
            "format-icons" => {
                let (icons, icon) = signs(json).unwrap_or_default();
                put("icons", Some(icons));
                put("icon", icon);
            }
            "tooltip-format" => put("tip", words().map(|words| plain(&words))),
            "on-click" => put("click", words()),
            "on-click-right" => put("right-click", words()),
            "on-click-middle" => put("middle-click", words()),
            "on-scroll-up" => put("wheel-up", words()),
            "on-scroll-down" => put("wheel-down", words()),
            "return-type" | "tooltip" | "escape" | "exec-on-event" | "restart-interval" => {}
            _ => skipped.push(key.clone()),
        }
    }
    module.skipped = skipped;
    let has = |key: &str| module.keys.contains_key(key);
    if ["run", "text", "click", "icon"].into_iter().any(has) {
        Ok(module)
    } else {
        Err(Fault::Empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_of_waybar_modules_is_read() {
        let line = r#"{"text": "<span size='11pt'>85%</span>", "class": ["charging"], "tooltip": "a &amp; b<br/>c", "alt": "usb", "percentage": 85}"#;
        let output = read(line);
        assert_eq!(output.text, "85%");
        assert_eq!(output.tip, "a & b\nc");
        assert_eq!(output.classes, ["charging"]);
        assert_eq!(output.part, Some(0.85));
        assert_eq!(output.state(), "usb");
        let output = read("{\"text\": 5, \"class\": \"a b\"}");
        assert_eq!(output.classes, ["a", "b"]);
        assert_eq!(output.state(), "a");
        assert_eq!(read("  plain text\n").text, "plain text");
    }

    #[test]
    fn markup_is_removed_and_other_signs_stay() {
        assert_eq!(plain("<b>1 < 2</b> &lt;a&gt;"), "1 < 2 <a>");
        assert_eq!(plain("a < b > c"), "a < b > c");
        assert_eq!(plain("open <b"), "open <b");
    }

    #[test]
    fn an_output_is_tried_with_another_percentage() {
        let output = read(r#"{"text":"CPU 80%","percentage":80}"#).at(15);
        assert_eq!((output.text.as_str(), output.part), ("CPU 15%", Some(0.15)));
        assert_eq!(read("none").at(5).text, "none");
        assert_eq!(Output::default().at(5).text, "5%");
        assert_eq!(read("7").at(100).text, "100");
    }

    #[test]
    fn icons_are_written_as_a_list_or_with_their_states() {
        let read = |words: &str| Signs::read(words).unwrap();
        assert_eq!(read(" , "), None);
        assert_eq!(
            read("moon, sun"),
            Some(Signs::Steps(vec!["moon".into(), "sun".into()]))
        );
        let states = read("on=sun, off = moon").unwrap();
        assert_eq!(states.text(), "off=moon, on=sun");
        for wrong in ["on=sun, moon", "on="] {
            assert!(Signs::read(wrong).is_err(), "{wrong}");
        }
        for (part, at) in [(0.0, 0), (0.33, 0), (0.34, 1), (0.99, 2), (1.0, 2)] {
            assert_eq!(Signs::step(3, part), at);
        }
    }

    #[test]
    fn a_module_of_waybar_becomes_a_part() {
        let text = r#""custom/weather": {
            // from wttr
            "exec": "curl -s 'https://wttr.in/?format=%t' // no",
            "interval": 1800,
            "format": "<b>{icon}</b> {text}°",
            "format-icons": ["moon", "cloud", "sun"],
            "on-click": "xdg-open https://wttr.in", /* open */
            "max-length": 12,
        },"#;
        let module = waybar(text).unwrap();
        assert_eq!(module.name, "weather");
        let wanted = BTreeMap::from([
            (
                "run",
                "curl -s 'https://wttr.in/?format=%t' // no".to_owned(),
            ),
            ("every", "1800".into()),
            ("text", "{}°".into()),
            ("icons", "moon, cloud, sun".into()),
            ("click", "xdg-open https://wttr.in".into()),
        ]);
        assert_eq!(module.keys, wanted);
        assert_eq!(module.skipped, ["max-length"]);
    }

    #[test]
    fn a_module_with_states_or_without_a_name_is_read_too() {
        let text = r#"{"exec": "vpn", "return-type": "json", "interval": "once", "format": "{}",
            "format-icons": {"on": ["a", "shield"], "off": "x", "default": "circle"},
            "on-scroll-up": "up", "on-click-right": "menu", "tooltip-format": "VPN"}"#;
        let module = waybar(text).unwrap();
        assert_eq!(module.name, "");
        let key = |key: &str| module.keys.get(key).map(String::as_str);
        assert_eq!(key("every"), Some("0"));
        assert_eq!(key("text"), None);
        assert_eq!(key("icon"), Some("circle"));
        assert_eq!(key("wheel-up"), Some("up"));
        assert_eq!(key("right-click"), Some("menu"));
        let icons = Signs::read(key("icons").unwrap()).unwrap().unwrap();
        assert_eq!(icons.text(), "off=x, on=shield");
        assert!(module.skipped.is_empty());
    }

    #[test]
    fn text_that_is_no_module_tells_why() {
        for (text, fault) in [
            ("", Fault::Empty),
            ("\"custom/a\": {\"exec\": \"b\"", Fault::Unfinished),
            ("{\"interval\": 5}", Fault::Empty),
            ("[1]", Fault::Unfinished),
            ("hello", Fault::Unfinished),
        ] {
            assert_eq!(waybar(text), Err(fault), "{text}");
        }
    }
}
