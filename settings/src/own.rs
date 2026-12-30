use crate::app::Open;
use iced::widget::text_editor;
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use zestshell_common::command::{Face, Output, Printed, Signs, read};
use zestshell_common::tr;
use zestshell_settings_protocol::{Changes, Field, Group, Item, Kind, Page, Typed};

pub const TEST: &str = "own test";
pub const PLACE: &str = "place";
pub const RUN: &str = "run";
pub const WHEN: &str = "when";
pub const EVERY: &str = "every";
pub const NAME: &str = "name";
pub const BATTERY: &str = "battery";
pub const COPY: &str = "copy";
pub const REMOVE: &str = "remove";
pub const ICON: &str = "icon";
pub const ICONS: &str = "icons";
pub const TEXT: &str = "text";
pub const TIP: &str = "tip";
pub const LONGEST: &str = "longest";
pub const CLICK: &str = "click";
pub const MOUSE: [&str; 5] = [
    CLICK,
    "right-click",
    "middle-click",
    "wheel-up",
    "wheel-down",
];
pub const NOWHERE: &str = "none";
pub const FEWEST: usize = 2;
pub const MOST: usize = 5;
const STAYS: &str = "stays";
const BATTERIES: &str = "battery-low, battery-medium, battery-full";
const SWITCHED: &str = "power";
const ROOM: &str = "100%";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    One,
    Steps,
    States,
}

pub const WAYS: [Way; 3] = [Way::One, Way::Steps, Way::States];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    One,
    At(usize),
}

#[derive(Debug, Clone)]
pub enum Act {
    Said(String, Option<Printed>),
    Try(String),
    Tried(String, String, Result<Printed, String>),
    Test(u8),
    Live,
    Press(&'static str),
    Slot(Slot),
    Sign(&'static str),
    Way(Way),
    More,
    Less,
    State(usize, String),
    AddState,
    DropState(usize),
    Write(&'static str, String),
    Hold(&'static str, bool),
    Back(&'static str),
    Paste(text_editor::Action),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trial {
    pub command: String,
    pub printed: Printed,
}

#[derive(Debug, Default)]
pub struct Bench {
    pub part: String,
    pub printed: Option<Printed>,
    pub trial: Option<Trial>,
    pub is_running: bool,
    pub test: Option<u8>,
    pub slot: Option<Slot>,
    pub paste: text_editor::Content,
    held: BTreeSet<&'static str>,
    kept: BTreeMap<&'static str, String>,
    ways: BTreeMap<Way, String>,
}

impl Bench {
    pub fn of(part: &str) -> Self {
        Self {
            part: part.to_owned(),
            ..Self::default()
        }
    }

    pub fn forget(&mut self) {
        self.held.clear();
        self.kept.clear();
        self.ways.clear();
        self.trial = None;
        self.slot = None;
    }

    pub fn say(&mut self, printed: Option<Printed>, saved: &str) {
        if self.printed == printed {
            return;
        }
        self.printed = printed;
        self.trial.take_if(|trial| trial.command == saved);
    }
}

#[derive(Clone, Copy)]
pub struct Own<'a> {
    pub open: &'a Open,
    pub item: &'a Item,
    pub bench: &'a Bench,
}

fn some(words: &str) -> Option<&str> {
    Some(words).filter(|words| !words.is_empty())
}

fn joined(pairs: &[(String, String)], way: Way) -> String {
    let pairs = pairs.iter().map(|(state, sign)| match way {
        Way::States => format!("{state}={sign}"),
        _ => sign.clone(),
    });
    pairs.collect::<Vec<_>>().join(", ")
}

impl<'a> Own<'a> {
    pub fn field(self, role: &str) -> Option<&'a Field> {
        let id = format!("{}.{role}", self.item.id);
        self.open.description.field(&id)
    }

    pub fn group(self, role: &str) -> Option<&'a Group> {
        let id = format!("{}.{role}", self.item.id);
        let mut groups = self.item.groups();
        groups.find(|group| group.fields.iter().any(|field| field.id == id))
    }

    pub fn word(self, role: &str) -> &'a str {
        let field = self.field(role);
        let word = field.and_then(|field| self.open.value(field).as_str());
        word.unwrap_or_default()
    }

    pub fn saved(self, role: &str) -> &'a str {
        let field = self.field(role);
        let word = field.and_then(|field| field.value.as_str());
        word.unwrap_or_default()
    }

    pub fn is_changed(self, role: &str) -> bool {
        let field = self.field(role);
        field.is_some_and(|field| self.open.changes.contains_key(&field.id))
    }

    pub fn can_go_back(self, role: &str) -> bool {
        self.is_changed(role) || (role == ICON && self.is_changed(ICONS))
    }

    pub fn holds(self, role: &'static str) -> bool {
        self.bench.held.contains(role) || !self.word(role).is_empty()
    }

    pub fn has_command(self) -> bool {
        !self.word(RUN).trim().is_empty()
    }

    pub fn stays(self) -> bool {
        self.word(WHEN) == STAYS
    }

    pub fn is_in_bar(self) -> bool {
        self.word(PLACE) != NOWHERE
    }

    pub fn way(self) -> Way {
        let icons = self.word(ICONS);
        if icons.contains('=') {
            Way::States
        } else if icons.trim().is_empty() {
            Way::One
        } else {
            Way::Steps
        }
    }

    pub fn pairs(self) -> Vec<(String, String)> {
        Signs::pairs(self.word(ICONS))
    }

    pub fn trial(self) -> Option<&'a Trial> {
        let saved = self.saved(RUN);
        let is_saved = self.word(RUN) == saved;
        let trial = self.bench.trial.as_ref();
        trial.filter(|trial| (trial.command == saved) == is_saved)
    }

    pub fn failed(self) -> Option<&'a Printed> {
        let trial = self.trial().map(|trial| &trial.printed);
        let shown = trial.or(self.bench.printed.as_ref());
        shown.filter(|printed| printed.failed && self.has_command())
    }

    pub fn output(self) -> Output {
        if !self.has_command() {
            return Output::default();
        }
        let trial = self.trial().map(|trial| &trial.printed);
        let known = [trial, self.bench.printed.as_ref()];
        let mut known = known.into_iter().flatten().filter(|one| !one.failed);
        known.next().map(|one| read(&one.raw)).unwrap_or_default()
    }

    pub fn shown(self) -> Output {
        let output = self.output();
        match self.bench.test.filter(|_| self.has_command()) {
            Some(percent) => output.at(percent),
            None => output,
        }
    }

    pub fn signs(self) -> Option<Signs> {
        let pairs = self.pairs().into_iter();
        let is_whole = |(state, sign): &(String, String)| !(state.is_empty() || sign.is_empty());
        match self.way() {
            Way::One => None,
            Way::Steps => Some(Signs::Steps(pairs.map(|(_, sign)| sign).collect())),
            Way::States => Some(Signs::States(pairs.filter(is_whole).collect())),
        }
    }

    pub fn face<'b>(self, signs: Option<&'b Signs>) -> Face<'b>
    where
        'a: 'b,
    {
        Face {
            runs: self.has_command(),
            text: some(self.word(TEXT)),
            icon: some(self.word(ICON)),
            icons: signs,
        }
    }

    pub fn name(self) -> &'a str {
        some(self.word(NAME).trim()).unwrap_or(&self.item.title)
    }

    pub fn is_trying(self) -> bool {
        let now = self.word(RUN).trim();
        now != self.saved(RUN) && !now.is_empty()
    }

    pub fn can_try(self) -> bool {
        let tried = self.trial().map(|trial| trial.command.as_str());
        self.is_trying() && !self.bench.is_running && tried != Some(self.word(RUN).trim())
    }

    pub fn again(self) -> Option<&'a str> {
        let shown = self.trial().map(|trial| trial.command.as_str());
        let command = shown.or(some(self.saved(RUN)));
        command.filter(|_| self.has_command() && !self.bench.is_running)
    }

    pub fn told(self, role: &str) -> String {
        let label = self.field(role).map_or(role, |field| &field.label);
        match some(self.word(role).trim()) {
            Some(command) => tr!("{} runs {}.", label, command),
            None if role == CLICK && self.has_command() && !self.stays() => {
                tr!("{} runs the command again.", label)
            }
            None => tr!("{} does nothing yet.", label),
        }
    }

    fn usual(self, way: Way) -> String {
        match way {
            Way::One => String::new(),
            Way::Steps => BATTERIES.to_owned(),
            Way::States => {
                let output = self.output();
                let state = some(output.state()).unwrap_or("on");
                let icon = some(self.word(ICON)).unwrap_or(SWITCHED);
                format!("{state}={icon}")
            }
        }
    }
}

type Edits = Vec<(&'static str, String)>;

fn edits(own: Own<'_>, act: &Act) -> Edits {
    let mut pairs = own.pairs();
    let way = own.way();
    match act {
        Act::Way(new) if *new != way => {
            let kept = own.bench.ways.get(new).cloned();
            let icons = kept.unwrap_or_else(|| own.usual(*new));
            let first = pairs.first().map(|(_, sign)| sign.clone());
            let first = first.filter(|_| *new == Way::One && own.word(ICON).is_empty());
            let icon = first.map(|icon| (ICON, icon));
            return icon.into_iter().chain([(ICONS, icons)]).collect();
        }
        Act::Sign(name) => match own.bench.slot {
            Some(Slot::One) => return vec![(ICON, (*name).to_owned())],
            Some(Slot::At(at)) if at < pairs.len() => pairs[at].1 = (*name).to_owned(),
            _ => return Vec::new(),
        },
        Act::More if way == Way::Steps && pairs.len() < MOST => {
            pairs.extend(pairs.last().cloned());
        }
        Act::Less if way == Way::Steps && pairs.len() > FEWEST => {
            pairs.pop();
        }
        Act::State(at, words) if *at < pairs.len() => {
            let words = words.chars().filter(|letter| ![',', '='].contains(letter));
            pairs[*at].0 = words.collect();
        }
        Act::AddState if way == Way::States => {
            let icon = some(own.word(ICON)).unwrap_or(SWITCHED);
            pairs.push((String::new(), icon.to_owned()));
        }
        Act::DropState(at) if way == Way::States && pairs.len() > 1 && *at < pairs.len() => {
            pairs.remove(*at);
        }
        Act::Write(role, words) => return vec![(role, words.clone())],
        Act::Hold(role, false) => return vec![(role, String::new())],
        Act::Hold(role, true) if own.word(role).is_empty() => {
            let known = own.bench.kept.get(role).cloned();
            let words = known.unwrap_or_else(|| match *role {
                BATTERY => own.name().to_owned(),
                LONGEST => {
                    let output = own.output();
                    let words = own.face(None).words("", &output);
                    some(words.trim()).unwrap_or(ROOM).to_owned()
                }
                _ => String::new(),
            });
            return vec![(role, words)];
        }
        Act::Back(role) => {
            let icons = (*role == ICON).then_some(ICONS);
            let roles = [*role].into_iter().chain(icons);
            return roles
                .map(|role| (role, own.saved(role).to_owned()))
                .collect();
        }
        _ => return Vec::new(),
    }
    vec![(ICONS, joined(&pairs, way))]
}

fn remember(own: Own<'_>, act: &Act) -> Option<(Way, String)> {
    let is_other = matches!(act, Act::Way(way) if *way != own.way());
    is_other.then(|| (own.way(), own.word(ICONS).to_owned()))
}

pub fn act(open: &mut Open, item: &Item, bench: &mut Bench, act: &Act) -> Option<Changes> {
    let own = Own {
        open,
        item,
        bench: &*bench,
    };
    let edits = edits(own, act);
    let way = remember(own, act);
    let old = match act {
        Act::Hold(role, false) => some(own.word(role)).map(|word| (*role, word.to_owned())),
        _ => None,
    };
    bench.ways.extend(way);
    bench.kept.extend(old);
    match act {
        Act::Test(percent) => bench.test = Some(*percent),
        Act::Live => bench.test = None,
        Act::Slot(slot) => bench.slot = (bench.slot != Some(*slot)).then_some(*slot),
        Act::Way(_) | Act::Less | Act::DropState(_) => bench.slot = None,
        Act::Write(role, _) => {
            bench.held.insert(role);
        }
        Act::Hold(role, true) => {
            bench.held.insert(role);
        }
        Act::Hold(role, false) => {
            bench.held.remove(role);
        }
        Act::Back(role) => {
            bench.held.remove(role);
            bench.kept.remove(role);
            if *role == RUN {
                bench.trial = None;
            }
            if *role == ICON {
                bench.ways.clear();
                bench.slot = None;
            }
        }
        _ => {}
    }
    if edits.is_empty() {
        return None;
    }
    let before = open.changes.clone();
    for (role, words) in edits {
        open.set(&format!("{}.{role}", item.id), Json::from(words));
    }
    Some(before)
}

fn item_of<'a>(page: &'a Page, field: &'a Field) -> Option<(&'a Item, &'a str)> {
    let (id, role) = field.id.rsplit_once('.')?;
    let item = page.items.iter().find(|item| item.id == id)?;
    Some((item, role))
}

pub fn is_wrong(open: &Open, field: &Field) -> bool {
    let mut pages = open.description.pages.iter();
    let page = pages.find(|page| page.own.is_some() && item_of(page, field).is_some());
    let Some((page, (item, role))) = page.and_then(|page| Some((page, item_of(page, field)?)))
    else {
        return false;
    };
    let words = open.value(field).as_str().unwrap_or_default();
    match role {
        NAME => {
            let name_of = |item: &Item| {
                let field = open.description.field(&format!("{}.{NAME}", item.id));
                let word = field.and_then(|field| open.value(field).as_str());
                word.unwrap_or(&item.title).trim().to_owned()
            };
            let name = words.trim();
            let mut others = page.items.iter().filter(|one| one.id != item.id);
            name.is_empty() || others.any(|one| !one.adds && name_of(one) == name)
        }
        ICONS if words.contains('=') => {
            let pairs = Signs::pairs(words);
            let states: BTreeSet<&str> = pairs.iter().map(|(state, _)| state.as_str()).collect();
            states.contains("") || states.len() < pairs.len()
        }
        _ => false,
    }
}

pub fn form_with<'a>(item: &'a Item, input: &str) -> Option<&'a Field> {
    let mut fields = item.groups().flat_map(|group| &group.fields);
    fields.find(|field| match &field.kind {
        Kind::Form { inputs, .. } => inputs.iter().any(|one| one.id == input),
        _ => false,
    })
}

pub fn pasted(item: &Item) -> Option<(&Field, &str)> {
    let mut fields = item.groups().flat_map(|group| &group.fields);
    fields.find_map(|field| {
        let Kind::Form { inputs, .. } = &field.kind else {
            return None;
        };
        let input = inputs
            .iter()
            .find(|one| one.tall && one.kind == Typed::Text)?;
        Some((field, input.id.as_str()))
    })
}
