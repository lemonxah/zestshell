use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub const PROTOCOL: u32 = 1;

pub type Changes = BTreeMap<String, Value>;

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Description {
    pub protocol: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    #[serde(default)]
    pub pages: Vec<Page>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picker: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub columns: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adds: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub tabs: Vec<Tab>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Tab {
    pub title: String,
    #[serde(default)]
    pub groups: Vec<Group>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub state: Health,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Health {
    Good,
    Bad,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Group {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub admin: bool,
    #[serde(default)]
    pub fields: Vec<Field>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Field {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub usual: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_once: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spread: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct When {
    pub id: String,
    pub values: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hides: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Toggle,
    Text,
    Fact,
    Font {
        #[serde(default)]
        fixed: bool,
        #[serde(default)]
        sized: bool,
        #[serde(default)]
        unset: Option<String>,
    },
    Number {
        min: f64,
        max: f64,
        step: f64,
        #[serde(default)]
        unit: Option<String>,
    },
    Choice {
        options: Vec<Choice>,
        #[serde(default)]
        unset: Option<String>,
    },
    Share {
        options: Vec<Choice>,
        holders: Vec<Choice>,
    },
    Several {
        options: Vec<Choice>,
    },
    List {
        options: Vec<Choice>,
        #[serde(default)]
        add: Option<String>,
    },
    Colour,
    File {
        #[serde(default)]
        endings: Vec<String>,
        #[serde(default)]
        picture: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        offers: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        round: bool,
    },
    Monitors {
        monitors: Vec<Monitor>,
        #[serde(default)]
        main: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        live: Option<Box<Live>>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fixed: bool,
    },
    Action {
        button: String,
        #[serde(default)]
        disabled: bool,
    },
    Buttons {
        buttons: Vec<Button>,
    },
    Form {
        #[serde(default)]
        sign: Option<String>,
        #[serde(default)]
        note: Option<String>,
        #[serde(default)]
        about: Option<String>,
        #[serde(default)]
        problem: Option<String>,
        #[serde(default)]
        on: bool,
        #[serde(default)]
        inputs: Vec<Input>,
        #[serde(default)]
        buttons: Vec<Button>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Input {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub least: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
    #[serde(flatten)]
    pub kind: Typed,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Typed {
    #[default]
    Text,
    Secret,
    Choice {
        options: Vec<Choice>,
    },
    File {
        #[serde(default)]
        endings: Vec<String>,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Button {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sends: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sets: Option<Sets>,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Sets {
    pub id: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Monitor {
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub main: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Live {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: Changes,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub clock: String,
    pub date: String,
    pub name: String,
    #[serde(default)]
    pub ask: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<Button>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signs: Vec<String>,
}

pub fn is_a_colour(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|digits| digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn texts(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

impl When {
    pub fn fits(&self, value: &str) -> bool {
        self.values.iter().any(|wanted| wanted == value)
    }
}

impl Input {
    pub fn accepts(&self, words: &str) -> bool {
        match &self.kind {
            _ if words.chars().count() < self.least => false,
            Typed::Choice { options } => options.iter().any(|option| option.value == words),
            Typed::Text | Typed::Secret | Typed::File { .. } => true,
        }
    }
}

fn is_filled(inputs: &[Input], value: &Value) -> bool {
    let Some(words) = value.as_object() else {
        return false;
    };
    let word = |id: &str| words.get(id).and_then(Value::as_str);
    let is_known = |id: &String| inputs.iter().any(|input| input.id == *id);
    let is_right = |input: &Input| {
        let is_used = input
            .when
            .as_ref()
            .is_none_or(|when| when.fits(word(&when.id).unwrap_or_default()));
        !is_used || word(&input.id).is_some_and(|words| input.accepts(words))
    };
    words.values().all(Value::is_string)
        && words.keys().all(is_known)
        && inputs.iter().all(is_right)
}

impl Field {
    pub fn accepts(&self, value: &Value) -> bool {
        let text = value.as_str();
        match &self.kind {
            Kind::Toggle => value.is_boolean(),
            Kind::Text | Kind::Font { .. } => text.is_some(),
            Kind::Number { min, max, .. } => value
                .as_f64()
                .is_some_and(|number| (*min..=*max).contains(&number)),
            Kind::Choice { options, .. } => {
                text.is_some_and(|text| options.iter().any(|option| option.value == text))
            }
            Kind::Several { options }
            | Kind::List { options, .. }
            | Kind::Share { options, .. } => texts(value).is_some_and(|chosen| {
                chosen
                    .iter()
                    .all(|text| options.iter().any(|option| option.value == *text))
            }),
            Kind::Colour => text.is_some_and(is_a_colour),
            Kind::File { .. } => text.is_some_and(|text| text.starts_with('/')),
            Kind::Monitors { monitors, .. } => {
                let rows: Option<Vec<_>> = value
                    .as_array()
                    .and_then(|rows| rows.iter().map(texts).collect());
                rows.is_some_and(|rows| {
                    let mut placed: Vec<&str> = rows.into_iter().flatten().collect();
                    let mut known: Vec<&str> = monitors.iter().map(|m| m.name.as_str()).collect();
                    placed.sort_unstable();
                    known.sort_unstable();
                    placed == known
                })
            }
            Kind::Form {
                inputs, buttons, ..
            } => buttons.iter().any(|button| button.sends) && is_filled(inputs, value),
            Kind::Action { .. } | Kind::Buttons { .. } | Kind::Fact | Kind::Unknown => false,
        }
    }

    pub fn can_be_empty(&self) -> bool {
        matches!(
            self.kind,
            Kind::File { .. }
                | Kind::Choice { unset: Some(_), .. }
                | Kind::Font { unset: Some(_), .. }
        )
    }

    fn mistake(&self) -> Option<String> {
        let id = &self.id;
        match &self.kind {
            Kind::Action { .. } | Kind::Buttons { .. } | Kind::Unknown => return None,
            Kind::Form { inputs, .. } => {
                let mut known = BTreeSet::new();
                let twice = inputs.iter().find(|input| !known.insert(&input.id));
                return twice.map(|input| format!("{id} has the input {} twice", input.id));
            }
            Kind::Fact => {
                let is_wrong = !self.value.is_string();
                return is_wrong.then(|| format!("the value of {id} does not fit its type"));
            }
            Kind::Number { min, max, step, .. } if min >= max || *step <= 0.0 => {
                return Some(format!("{id} has a wrong range"));
            }
            Kind::Monitors { monitors, .. } => {
                let is_wrong = |side: f64| !(1.0..=100_000.0).contains(&side);
                if monitors
                    .iter()
                    .any(|monitor| is_wrong(monitor.width) || is_wrong(monitor.height))
                {
                    return Some(format!("{id} has a monitor with a wrong size"));
                }
            }
            _ => {}
        }
        if !(self.accepts(&self.value) || self.value.is_null() && self.can_be_empty()) {
            return Some(format!("the value of {id} does not fit its type"));
        }
        if !(self.usual.is_null() || self.accepts(&self.usual)) {
            return Some(format!("the usual value of {id} does not fit its type"));
        }
        None
    }
}

impl Item {
    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        self.tabs.iter().flat_map(|tab| &tab.groups)
    }

    pub fn holds(&self, field: &str) -> bool {
        self.tabs.iter().any(|tab| tab.holds(field))
    }
}

impl Tab {
    pub fn holds(&self, field: &str) -> bool {
        let mut fields = self.groups.iter().flat_map(|group| &group.fields);
        fields.any(|one| one.id == field)
    }
}

impl Page {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn all_groups(&self) -> impl Iterator<Item = &Group> {
        let inside = self.items.iter().flat_map(Item::groups);
        self.groups.iter().chain(inside)
    }

    pub fn all_groups_mut(&mut self) -> impl Iterator<Item = &mut Group> {
        let tabs = self.items.iter_mut().flat_map(|item| &mut item.tabs);
        let inside = tabs.flat_map(|tab| &mut tab.groups);
        self.groups.iter_mut().chain(inside)
    }

    pub fn fields(&self) -> impl Iterator<Item = &Field> {
        self.all_groups().flat_map(|group| &group.fields)
    }

    fn mistakes(&self) -> Vec<String> {
        let mut known = BTreeSet::new();
        let twice = self.items.iter().filter(|item| !known.insert(&item.id));
        let twice = twice.map(|item| format!("{} is there twice", item.id));
        let buttons = self.fields().flat_map(|field| match &field.kind {
            Kind::Buttons { buttons } | Kind::Form { buttons, .. } => buttons.as_slice(),
            _ => &[],
        });
        let buttons = buttons.chain(self.items.iter().flat_map(|item| &item.buttons));
        let buttons: Vec<&Button> = buttons.chain(&self.buttons).collect();
        let is_wrong = |sets: &&Sets| {
            let field = self.fields().find(|field| field.id == sets.id);
            field.is_none_or(|field| !field.accepts(&sets.value.as_str().into()))
        };
        let set = buttons.iter().filter_map(|button| button.sets.as_ref());
        let set = set.filter(is_wrong);
        let set = set.map(|sets| format!("{} cannot be set to {}", sets.id, sets.value));
        let is_a_desk = |id: &&String| {
            let mut fields = self.groups.iter().flat_map(|group| &group.fields);
            fields.any(|field| field.id == **id && matches!(field.kind, Kind::Monitors { .. }))
        };
        let picker = self.picker.iter().filter(|id| !is_a_desk(id));
        let picker = picker.map(|id| format!("the picker {id} is not known"));
        let holders = self.fields().flat_map(|field| match &field.kind {
            Kind::Share { holders, .. } => holders.as_slice(),
            _ => &[],
        });
        let is_share = |id: &str| {
            let mut fields = self.fields();
            fields.any(|field| field.id == id && matches!(field.kind, Kind::Share { .. }))
        };
        let holders = holders.filter(|holder| !is_share(&holder.value));
        let holders = holders.map(|holder| format!("{} does not share", holder.value));
        let buttons = buttons.iter().filter_map(|button| button.opens.as_ref());
        let monitors = self.fields().flat_map(|field| match &field.kind {
            Kind::Monitors { monitors, .. } => monitors.as_slice(),
            _ => &[],
        });
        let monitors = monitors.filter_map(|monitor| monitor.opens.as_ref());
        let is_there = |id: &str| self.item(id).is_some() || self.fields().any(|one| one.id == id);
        let missing = buttons.chain(monitors).filter(|id| !is_there(id));
        let missing = missing.map(|id| format!("{id} is not on the page"));
        let live = self.fields().filter_map(|field| match &field.kind {
            Kind::Monitors { live, .. } => live.as_ref(),
            _ => None,
        });
        let live = live.flat_map(|live| live.fields.values());
        let live = live.filter(|id| !is_there(id));
        let live = live.map(|id| format!("{id} is not on the page"));
        let inside = self.items.iter().filter_map(|item| item.within.as_ref());
        let outside = inside.filter(|id| self.item(id).is_none_or(|item| item.within.is_some()));
        let outside = outside.map(|id| format!("{id} is not an item of the page"));
        let switched = self.items.iter().filter(|item| {
            let switch = item.switch.as_ref();
            switch.is_some_and(|id| {
                let mut fields = item.groups().flat_map(|group| &group.fields);
                !fields.any(|field| field.id == *id && matches!(field.kind, Kind::Toggle))
            })
        });
        let switched = switched.map(|item| format!("the switch of {} is not known", item.id));
        let all = twice.chain(missing).chain(outside).chain(switched);
        let all = all.chain(set).chain(picker);
        all.chain(holders).chain(live).collect()
    }
}

impl Description {
    pub fn read(text: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Version {
            protocol: u32,
        }
        let wrong = |error: serde_json::Error| format!("the description cannot be read: {error}");
        let Version { protocol } = serde_json::from_slice(text).map_err(wrong)?;
        if protocol != PROTOCOL {
            return Err(format!(
                "the program uses version {protocol} of the settings protocol, and this settings app version {PROTOCOL}"
            ));
        }
        let description: Self = serde_json::from_slice(text).map_err(wrong)?;
        description
            .mistakes()
            .into_iter()
            .next()
            .map_or(Ok(description), Err)
    }

    pub fn fields(&self) -> impl Iterator<Item = (&Group, &Field)> {
        self.pages
            .iter()
            .flat_map(Page::all_groups)
            .flat_map(|group| group.fields.iter().map(move |field| (group, field)))
    }

    pub fn field(&self, id: &str) -> Option<&Field> {
        self.fields()
            .map(|(_, field)| field)
            .find(|field| field.id == id)
    }

    pub fn settled(&self, changes: Changes) -> Result<Changes, String> {
        let settle = |(id, value): (String, Value)| {
            let field = self
                .field(&id)
                .ok_or_else(|| format!("{id} is not known"))?;
            let value = if value.is_null() {
                field.usual.clone()
            } else {
                value
            };
            if field.accepts(&value) || (value.is_null() && field.can_be_empty()) {
                Ok((id, value))
            } else {
                Err(format!("the value of {} does not fit", field.label))
            }
        };
        changes.into_iter().map(settle).collect()
    }

    pub fn mistakes(&self) -> Vec<String> {
        let mut known = BTreeSet::new();
        let fields = self.fields().flat_map(|(_, field)| {
            let twice = (!known.insert(&field.id)).then(|| format!("{} is there twice", field.id));
            twice.into_iter().chain(field.mistake())
        });
        fields
            .chain(self.pages.iter().flat_map(Page::mistakes))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(fields: &Value) -> Result<Description, String> {
        let description =
            json!({"protocol": 1, "pages": [{"title": "A", "groups": [{"fields": fields}]}]});
        Description::read(description.to_string().as_bytes())
    }

    #[test]
    fn every_type_is_read() {
        let description = read(&json!([
            {"id": "a", "label": "A", "type": "toggle", "value": true},
            {"id": "b", "label": "B", "type": "text", "value": "", "usual": "x"},
            {"id": "c", "label": "C", "type": "number", "value": 3, "min": 0, "max": 5, "step": 0.5},
            {"id": "d", "label": "D", "type": "choice", "value": "1", "options": [{"value": "1", "label": "One"}]},
            {"id": "e", "label": "E", "type": "choice", "value": null, "unset": "None", "options": []},
            {"id": "f", "label": "F", "type": "several", "value": ["1"], "options": [{"value": "1", "label": "One"}]},
            {"id": "g", "label": "G", "type": "colour", "value": "#aAbbcc"},
            {"id": "h", "label": "H", "type": "file"},
            {"id": "i", "label": "I", "type": "monitors", "value": [["DP-2"], ["DP-1"]], "monitors": [
                {"name": "DP-1", "width": 1920, "height": 1080}, {"name": "DP-2", "width": 1920, "height": 1080}]},
            {"id": "j", "label": "J", "type": "action", "button": "Go"},
            {"id": "k", "label": "K", "type": "hologram", "value": 5, "depth": 2},
            {"id": "o", "label": "O", "type": "buttons", "buttons": [{"id": "p", "label": "Go"}, {"id": "q", "label": "Stop", "disabled": true}]},
            {"id": "l", "label": "L", "type": "font", "value": "Inter"},
            {"id": "n", "label": "N", "type": "list", "value": ["1"], "add": "Add", "options": [{"value": "1", "label": "One", "picture": "/a.svg"}]},
            {"id": "m", "label": "M", "type": "font", "value": "Fira Code 11", "fixed": true, "sized": true},
        ]))
        .unwrap();
        assert_eq!(description.fields().count(), 15);
        assert_eq!(description.field("k").unwrap().kind, Kind::Unknown);
        let again = serde_json::to_vec(&description).unwrap();
        assert_eq!(Description::read(&again).unwrap(), description);
    }

    #[test]
    fn mistakes_are_told() {
        let choice = json!([{"value": "1", "label": "One"}]);
        for (wrong, word) in [
            (
                json!([{"id": "a", "label": "A", "type": "toggle", "value": "yes"}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "text"}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "choice", "value": "2", "options": choice}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "choice", "value": null, "options": choice}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "list", "value": ["2"], "options": choice}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "colour", "value": "red"}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "colour", "value": "#ffffff", "usual": 1}]),
                "usual value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "number", "value": 1, "min": 2, "max": 2, "step": 1}]),
                "range",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "monitors", "value": [], "monitors": [{"name": "B", "width": 1, "height": 1}]}]),
                "value of a",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "monitors", "value": [["B"]], "monitors": [{"name": "B", "width": 0, "height": 1}]}]),
                "wrong size",
            ),
            (
                json!([{"id": "a", "label": "A", "type": "file"}, {"id": "a", "label": "B", "type": "file"}]),
                "twice",
            ),
            (json!([{"label": "A", "type": "file"}]), "id"),
        ] {
            let error = read(&wrong).unwrap_err();
            assert!(error.contains(word), "{wrong}: {error}");
        }
    }

    #[test]
    fn items_and_their_tabs_are_read() {
        let text = |within: &str, opens: &str| {
            let buttons = json!([{"id": "go", "label": "Go", "opens": opens}]);
            let fields = json!([
                {"id": "mac", "label": "MAC address", "type": "fact", "value": "00:11"},
                {"id": "own", "label": "Own", "type": "text", "value": "", "when": {"id": "mac", "values": ["b"]}},
                {"id": "row", "label": "Row", "type": "buttons", "buttons": buttons},
            ]);
            let steps = json!([{"label": "DNS", "value": "1.1.1.1", "state": "bad"}, {"label": "A", "value": "B", "state": "new"}]);
            let items = json!([
                {"id": "one", "title": "One", "on": true, "steps": steps, "tabs": [{"title": "All", "groups": [{"fields": fields}]}]},
                {"id": "two", "title": "Two", "within": within, "tabs": []},
            ]);
            json!({"protocol": 1, "pages": [{"title": "A", "items": items}]}).to_string()
        };
        let known = Description::read(text("one", "two").as_bytes()).unwrap();
        let page = &known.pages[0];
        assert_eq!(page.fields().count(), 3);
        assert!(page.item("one").unwrap().holds("mac"));
        assert!(!page.item("two").unwrap().holds("mac"));
        let states = page.items[0].steps.iter().map(|step| step.state);
        assert_eq!(states.collect::<Vec<_>>(), [Health::Bad, Health::Unknown]);
        assert!(known.field("own").unwrap().when.is_some());
        let again = serde_json::to_vec(&known).unwrap();
        assert_eq!(Description::read(&again).unwrap(), known);
        for (within, opens) in [("none", "two"), ("one", "none")] {
            let error = Description::read(text(within, opens).as_bytes()).unwrap_err();
            assert!(error.contains("none is not"), "{error}");
        }
    }

    #[test]
    fn a_form_takes_what_was_typed() {
        let kinds =
            json!([{"value": "open", "label": "None"}, {"value": "psk", "label": "Password"}]);
        let form = json!([{"id": "join", "label": "Join", "type": "form",
            "inputs": [
                {"id": "name", "label": "Name", "type": "text", "least": 1},
                {"id": "kind", "label": "Security", "type": "choice", "value": "psk", "options": kinds},
                {"id": "password", "label": "Password", "type": "secret", "least": 8, "when": {"id": "kind", "values": ["psk"]}},
            ],
            "buttons": [{"id": "send", "label": "Connect", "sends": true}],
        }]);
        let known = read(&form).unwrap();
        let field = known.field("join").unwrap();
        for (value, fits) in [
            (
                json!({"name": "A", "kind": "psk", "password": "12345678"}),
                true,
            ),
            (json!({"name": "A", "kind": "open"}), true),
            (json!({"name": "A", "kind": "open", "password": ""}), true),
            (
                json!({"name": "A", "kind": "psk", "password": "1234567"}),
                false,
            ),
            (json!({"name": "", "kind": "open"}), false),
            (json!({"name": "A", "kind": "other"}), false),
            (json!({"name": "A", "kind": "open", "more": "x"}), false),
            (json!({"name": 5, "kind": "open"}), false),
            (json!("A"), false),
            (Value::Null, false),
        ] {
            assert_eq!(field.accepts(&value), fits, "{value}");
            let changes = Changes::from([("join".to_owned(), value)]);
            assert_eq!(known.settled(changes).is_ok(), fits);
        }
    }

    #[test]
    fn an_empty_change_is_the_usual_value() {
        let description = read(&json!([
            {"id": "a", "label": "A", "type": "number", "value": 0.05, "usual": 0, "min": -1, "max": 1, "step": 0.05},
            {"id": "b", "label": "B", "type": "toggle", "value": true, "usual": false},
            {"id": "c", "label": "C", "type": "file", "value": "/a.png"},
            {"id": "d", "label": "D", "type": "text", "value": "x"},
        ]))
        .unwrap();
        let settled = |id: &str, value: Value| {
            let changes = description.settled(Changes::from([(id.to_owned(), value)]))?;
            Ok::<_, String>(changes[id].clone())
        };
        assert_eq!(settled("a", Value::Null), Ok(json!(0)));
        assert_eq!(settled("a", json!(0.5)), Ok(json!(0.5)));
        assert_eq!(settled("b", Value::Null), Ok(json!(false)));
        assert_eq!(settled("c", Value::Null), Ok(Value::Null));
        for (id, value) in [("a", json!(2)), ("d", Value::Null), ("e", json!(1))] {
            assert!(settled(id, value).is_err(), "{id}");
        }
    }

    #[test]
    fn another_version_is_refused() {
        let error = Description::read(b"{\"protocol\": 2, \"pages\": 5}").unwrap_err();
        assert!(error.contains("version 2"), "{error}");
    }
}
