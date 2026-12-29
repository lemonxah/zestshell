use crate::app::{App, LONG_LIST, List, Message, Notice, Open, Section, State};
use crate::desk::{self, Towards};
use accesskit::{Live, Role};
use iced::Element;
use iced::advanced::widget::Id;
use iced::widget::container;
use serde_json::Value as Json;
use std::path::Path;
use zestshell_common::tr;
use zestshell_settings_protocol::{Button, Choice, Field, Group, Kind, Monitor, Page};

pub const FIND: &str = "find";
const BEFORE: usize = 10;
const LINES: usize = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    pub field: String,
    pub now: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone)]
pub struct Part {
    pub id: String,
    pub role: Role,
    pub name: String,
    pub about: String,
    pub value: Option<String>,
    pub is_on: Option<bool>,
    pub is_chosen: Option<bool>,
    pub is_open: Option<bool>,
    pub is_wrong: bool,
    pub is_stop: bool,
    pub is_off: bool,
    pub is_listed: bool,
    pub live: Option<Live>,
    pub range: Option<Range>,
    pub press: Option<Message>,
    pub order: Option<usize>,
    pub count: Option<usize>,
    pub parts: Vec<Part>,
}

impl Part {
    fn new(id: impl Into<String>, role: Role, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            role,
            name: name.into(),
            about: String::new(),
            value: None,
            is_on: None,
            is_chosen: None,
            is_open: None,
            is_wrong: false,
            is_stop: false,
            is_off: false,
            is_listed: false,
            live: None,
            range: None,
            press: None,
            order: None,
            count: None,
            parts: Vec::new(),
        }
    }

    fn control(
        id: impl Into<String>,
        role: Role,
        name: impl Into<String>,
        press: Option<Message>,
    ) -> Self {
        Self {
            is_stop: true,
            is_off: press.is_none(),
            press,
            ..Self::new(id, role, name)
        }
    }

    fn input(id: impl Into<String>, name: impl Into<String>, words: &str, can: bool) -> Self {
        Self {
            is_stop: true,
            is_off: !can,
            value: Some(words.to_owned()),
            ..Self::new(id, Role::TextInput, name)
        }
    }

    fn about(self, about: impl Into<String>) -> Self {
        Self {
            about: about.into(),
            ..self
        }
    }

    fn live(self, live: Live) -> Self {
        Self {
            live: Some(live),
            ..self
        }
    }

    fn holding(self, parts: Vec<Self>) -> Self {
        Self { parts, ..self }
    }

    fn list(self, parts: Vec<Self>, count: usize) -> Self {
        Self {
            count: Some(count),
            ..self.holding(parts)
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.role, Role::TextInput | Role::SearchInput)
    }

    fn gather<'a>(&'a self, stops: &mut Vec<&'a Self>) {
        if self.is_stop {
            stops.push(self);
        }
        self.parts.iter().for_each(|part| part.gather(stops));
    }
}

pub fn stops(parts: &[Part]) -> Vec<&Part> {
    let mut stops = Vec::new();
    parts.iter().for_each(|part| part.gather(&mut stops));
    stops
}

pub fn find<'a>(parts: &'a [Part], is_it: &dyn Fn(&Part) -> bool) -> Option<&'a Part> {
    parts.iter().find_map(|part| {
        if is_it(part) {
            Some(part)
        } else {
            find(&part.parts, is_it)
        }
    })
}

pub fn stop<'a>(
    id: impl Into<String>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let id: Id = id.into().into();
    container(control).id(id).into()
}

pub fn of_place(at: usize) -> String {
    format!("place {at}")
}

pub fn of_page(at: usize) -> String {
    format!("page {at}")
}

pub fn of_field(field: &str, what: &str) -> String {
    format!("field {field}/{what}")
}

pub fn of_button(field: &str, button: &Button) -> String {
    of_field(field, &format!("button {}", button.id))
}

pub fn of_item(field: &str, at: usize, what: &str) -> String {
    of_field(field, &format!("item {at}{what}"))
}

pub fn of_picker(field: &Field, slot: Option<usize>) -> String {
    match (&field.kind, slot) {
        (_, Some(at)) => of_item(&field.id, at, ""),
        (Kind::List { .. }, None) => of_field(&field.id, "add"),
        _ => of_field(&field.id, "control"),
    }
}

pub fn number(number: f64, step: f64) -> Json {
    let places = (1.0 / step).max(1.0).log10().ceil().min(6.0);
    let factor = 10f64.powf(places);
    let number = (number * factor).round() / factor;
    if number.fract() == 0.0 {
        (number as i64).into()
    } else {
        number.into()
    }
}

pub fn ticked(options: &[Choice], chosen: &[&str], value: &str, is_on: bool) -> Json {
    let stays = |option: &&str| {
        if *option == value {
            is_on
        } else {
            chosen.contains(option)
        }
    };
    let all = options.iter().map(|option| option.value.as_str());
    all.filter(stays).collect::<Vec<_>>().into()
}

pub fn face<'a>(open: &'a Open, field: &'a Field) -> &'a str {
    let value = open.picked(field, None);
    let picks = open.picks(&field.id, None, "");
    let pick = picks.into_iter().find(|pick| pick.value == value);
    pick.map_or(value.unwrap_or_default(), |pick| pick.label)
}

pub fn is_long(field: &Field, lines: usize) -> bool {
    matches!(field.kind, Kind::Font { .. } | Kind::List { .. }) || lines > LONG_LIST
}

pub fn has_reset(field: &Field) -> bool {
    let has_own = matches!(
        field.kind,
        Kind::File { .. } | Kind::Action { .. } | Kind::Buttons { .. }
    );
    !has_own && (field.can_be_empty() || !field.usual.is_null())
}

pub fn status(section: &Section) -> String {
    let Some(open) = section.open() else {
        return String::new();
    };
    let count = open.changes.len();
    let needs_admin = open.needs_admin();
    let what = match &section.notice {
        _ if section.saving && needs_admin => tr!("Waiting for the password"),
        _ if section.saving => tr!("Saving"),
        Some(Notice::Saved) if count == 0 => tr!("Saved"),
        _ if count == 0 => tr!("No changes"),
        _ if !open.can_apply() => tr!("A colour or value is not complete"),
        _ => {
            let what = if count == 1 {
                tr!("1 change").to_owned()
            } else {
                tr!("{} changes", count)
            };
            return if needs_admin {
                tr!("{}. This needs the password of an administrator", what)
            } else {
                what
            };
        }
    };
    what.to_owned()
}

pub fn count(count: usize) -> String {
    match count {
        1 => tr!("1 result").to_owned(),
        count => tr!("{} results", count),
    }
}

pub fn extent(app: &App) -> String {
    let unread = app.unread();
    if app.is_reading() {
        tr!("The settings are still being read").to_owned()
    } else if unread.is_empty() {
        tr!("Settings of all programs").to_owned()
    } else {
        tr!("Without {}, which cannot be read", unread.join(", "))
    }
}

pub fn nothing(app: &App) -> (&'static str, &str) {
    match &app.problem {
        Some(problem) => (tr!("The settings cannot be shown"), problem.as_str()),
        None if app.listed => (
            tr!("No program has settings here"),
            tr!("Programs add theirs with a file in /usr/share/zestshell/settings."),
        ),
        None => ("", ""),
    }
}

fn words(id: impl Into<String>, words: impl Into<String>) -> Part {
    Part::new(id, Role::Label, words)
}

fn heading(name: impl Into<String>) -> Part {
    Part::new("title", Role::Heading, name)
}

fn around(marked: usize, count: usize) -> std::ops::Range<usize> {
    let first = marked.saturating_sub(BEFORE).min(count);
    first..(first + LINES).min(count)
}

fn line(id: String, name: &str, at: usize, marked: usize, press: Message) -> Part {
    Part {
        is_chosen: Some(at == marked),
        order: Some(at),
        press: Some(press),
        ..Part::new(id, Role::ListBoxOption, name)
    }
}

fn joined(parts: &[&str]) -> String {
    let mut whole = String::new();
    for part in parts.iter().filter(|part| !part.is_empty()) {
        if !whole.is_empty() {
            whole.push_str(if whole.ends_with('.') { " " } else { ". " });
        }
        whole.push_str(part);
    }
    whole
}

impl App {
    pub fn outline(&self) -> Vec<Part> {
        let searches = self.search.is_on();
        let is_narrow = self.walk.is_narrow;
        let is_menu = is_narrow && self.shows_menu && !searches;
        let mut parts = Vec::new();
        if is_narrow {
            let menu = Part::control("menu", Role::Button, tr!("Programs"), Some(Message::Menu));
            let news = tr!("Another program has changes or a mistake");
            parts.push(Part {
                is_open: Some(is_menu),
                ..menu.about(if self.has_news() { news } else { "" })
            });
        }
        parts.push(Part {
            role: Role::SearchInput,
            ..Part::input(FIND, tr!("Search all settings"), &self.search.words, true)
        });
        if searches {
            let name = tr!("Clear the search");
            let leave = Some(Message::Leave);
            parts.push(Part::control("clear", Role::Button, name, leave));
        }
        let section = self.section();
        if !is_narrow || is_menu {
            let places = Part::new("places", Role::ListBox, tr!("Programs"));
            parts.push(places.holding(self.entries()));
            if section.is_some() {
                parts.extend(self.mistaken());
            }
        }
        if searches {
            parts.extend(self.results());
        } else if !is_menu {
            parts.extend(match section {
                Some(section) => self.main(section),
                None => self.nothing(),
            });
        }
        parts.extend(section.into_iter().flat_map(ending));
        parts
    }

    fn mistaken(&self) -> impl Iterator<Item = Part> {
        let mistakes = self.mistakes.iter().enumerate();
        mistakes.map(|(at, mistake)| words(format!("mistake {at}"), mistake.as_str()))
    }

    fn nothing(&self) -> Vec<Part> {
        let (title, about) = nothing(self);
        let parts = [heading(title), words("about", about)];
        parts.into_iter().chain(self.mistaken()).collect()
    }

    fn entries(&self) -> Vec<Part> {
        let entry = |id, name: &str, is_changed, is_chosen, message| Part {
            is_listed: true,
            is_chosen: Some(is_chosen),
            ..Part::control(id, Role::ListBoxOption, name, Some(message)).about(if is_changed {
                tr!("Has changes")
            } else {
                ""
            })
        };
        let mut entries = Vec::new();
        for (at, place) in self.places.iter().enumerate().filter(|_| self.is_ready) {
            let section = self.sections.get(&at);
            let is_changed = section.is_some_and(Section::has_changes);
            let is_chosen = at == self.chosen;
            let pages = section
                .filter(|section| is_chosen && section.has_pages())
                .and_then(|section| Some((section, &section.open()?.description.pages)));
            let (id, message) = (of_place(at), Message::Choose(at));
            let is_last = is_chosen && pages.is_none();
            entries.push(entry(id, &place.name, is_changed, is_last, message));
            let Some((section, pages)) = pages else {
                continue;
            };
            entries.extend(pages.iter().enumerate().map(|(at, page)| {
                let (is_changed, is_chosen) = (section.has_changes_on(at), at == section.page);
                let (id, message) = (of_page(at), Message::Page(at));
                entry(id, &page.title, is_changed, is_chosen, message)
            }));
        }
        entries
    }

    fn results(&self) -> Vec<Part> {
        let hits = &self.search.hits;
        let (marked, all) = (self.search.marked, hits.len());
        let lines = around(marked, all).map(|at| {
            let hit = &hits[at];
            let about = [hit.path.as_str(), hit.option.as_deref().unwrap_or_default()];
            let id = format!("hit {} {}", hit.place, hit.id);
            line(id, &hit.label, at, marked, Message::Jump(at)).about(joined(&about))
        });
        let name = tr!("Results");
        vec![
            heading(name),
            words("extent", extent(self)),
            Part::new("count", Role::Status, count(all)).live(Live::Polite),
            Part::new("hits", Role::ListBox, name).list(lines.collect(), all),
        ]
    }

    fn main(&self, section: &Section) -> Vec<Part> {
        let open = match &section.state {
            State::Loading => return vec![words("title", tr!("Loading"))],
            State::Broken(error) => {
                let again = Some(Message::Reload);
                return vec![
                    heading(tr!("These settings cannot be shown")),
                    words("about", error.as_str()),
                    Part::control("again", Role::Button, tr!("Try again"), again),
                ];
            }
            State::Open(open) => open,
        };
        let Some(page) = open.description.pages.get(section.page) else {
            return vec![words("title", tr!("There are no settings"))];
        };
        let mut parts = vec![heading(page.title.as_str())];
        for (id, note) in [("problem", &open.description.problem), ("note", &page.note)] {
            parts.extend(note.as_deref().map(|note| words(id, note)));
        }
        parts.extend(groups(open, page, !section.saving));
        parts
    }
}

fn ending(section: &Section) -> Vec<Part> {
    let mut parts = Vec::new();
    if let Some(Notice::Failed(error)) = &section.notice {
        let close = Part::control("close", Role::Button, tr!("Close"), Some(Message::Dismiss));
        let failure = Part::new("failure", Role::Alert, error.as_str()).live(Live::Assertive);
        parts.push(failure.holding(vec![close]));
    }
    let open = section.open().filter(|_| !section.saving);
    let has_changes = open.is_some_and(|open| !open.changes.is_empty());
    let can_apply = open.is_some_and(Open::can_apply);
    let act = |id, name, can: bool, message| {
        Part::control(id, Role::Button, name, can.then_some(message))
    };
    parts.extend([
        Part::new("status", Role::Status, status(section)).live(Live::Polite),
        act("discard", tr!("Discard"), has_changes, Message::Discard),
        act("apply", tr!("Apply"), can_apply, Message::Apply),
    ]);
    parts
}

fn groups(open: &Open, page: &Page, is_free: bool) -> impl Iterator<Item = Part> {
    page.groups.iter().enumerate().map(move |(at, group)| {
        let Group { title, note, .. } = group;
        let look = Look { open, is_free };
        let fields = group.fields.iter().flat_map(|field| look.field(field));
        let title = title.as_deref().unwrap_or(&page.title);
        Part::new(format!("group {at}"), Role::Group, title)
            .about(note.as_deref().unwrap_or_default())
            .holding(fields.collect())
    })
}

struct Look<'a> {
    open: &'a Open,
    is_free: bool,
}

impl Look<'_> {
    fn about(&self, field: &Field) -> String {
        let is_changed = self.open.changes.contains_key(&field.id);
        let changed = is_changed.then(|| tr!("Changed, not applied"));
        let wrong = self.open.is_wrong(field).then(|| tr!("Not complete"));
        let help = field.help.as_deref();
        let parts = [changed, wrong, help].map(Option::unwrap_or_default);
        joined(&parts)
    }

    fn act(&self, id: String, name: String, can: bool, message: Message) -> Part {
        let press = (self.is_free && can).then_some(message);
        Part::control(id, Role::Button, name, press)
    }

    fn set(&self, field: &Field, value: Json) -> Option<Message> {
        self.is_free.then(|| Message::Set(field.id.clone(), value))
    }

    fn field(&self, field: &Field) -> Vec<Part> {
        let mut parts = Vec::new();
        if has_reset(field) && !self.open.is_usual(field) {
            let (id, name) = (of_field(&field.id, "reset"), tr!("Reset {}", field.label));
            parts.push(self.act(id, name, true, Message::Reset(field.id.clone())));
        }
        parts.extend(self.control(field));
        parts
    }

    fn control(&self, field: &Field) -> Vec<Part> {
        let (id, label) = (of_field(&field.id, "control"), field.label.as_str());
        let value = self.open.value(field);
        let about = self.about(field);
        match &field.kind {
            Kind::Toggle => {
                let is_on = value.as_bool().unwrap_or(false);
                let press = self.set(field, (!is_on).into());
                vec![Part {
                    is_on: Some(is_on),
                    ..Part::control(id, Role::Switch, label, press).about(about)
                }]
            }
            Kind::Text | Kind::Colour => {
                let words = value.as_str().unwrap_or_default();
                vec![Part {
                    is_wrong: self.open.is_wrong(field),
                    ..Part::input(id, label, words, self.is_free).about(about)
                }]
            }
            Kind::Number {
                min,
                max,
                step,
                unit,
            } => {
                let name = unit.as_ref().map(|unit| format!("{label} ({unit})"));
                let range = Range {
                    field: field.id.clone(),
                    now: value.as_f64().unwrap_or(*min),
                    min: *min,
                    max: *max,
                    step: *step,
                };
                vec![Part {
                    is_stop: true,
                    is_off: !self.is_free,
                    range: Some(range),
                    ..Part::new(id, Role::Slider, name.unwrap_or_else(|| label.to_owned()))
                        .about(about)
                }]
            }
            Kind::Choice { .. } | Kind::Font { .. } => self.choice(field, about),
            Kind::Several { options } => vec![self.boxes(field, options, about)],
            Kind::File { .. } => self.file(field, about),
            Kind::Action { button, disabled } => {
                let name = if button == label {
                    label.to_owned()
                } else {
                    format!("{label}, {button}")
                };
                let press = (!disabled).then(|| Message::Run(field.id.clone()));
                vec![Part::control(id, Role::Button, name, press).about(about)]
            }
            Kind::Buttons { buttons } => {
                let parts = buttons.iter().map(|button| {
                    let press = (!button.disabled).then(|| Message::Run(button.id.clone()));
                    let name = format!("{label}, {}", button.label);
                    Part::control(of_button(&field.id, button), Role::Button, name, press)
                        .about(about.clone())
                });
                parts.collect()
            }
            Kind::Monitors { monitors } => vec![self.desk(field, monitors, about)],
            Kind::List { options, add } => {
                let add = add.as_deref().unwrap_or(tr!("Add"));
                let mut parts = self.picker(field, None, format!("{label}, {add}"), about);
                parts.push(self.items(field, options));
                parts
            }
            Kind::Unknown => {
                vec![words(id, label).about(tr!("This needs a newer settings app"))]
            }
        }
    }

    fn whole(&self, field: &Field, about: String, parts: Vec<Part>) -> Part {
        let id = of_field(&field.id, "whole");
        let whole = Part::new(id, Role::Group, field.label.as_str());
        whole.about(about).holding(parts)
    }

    fn choice(&self, field: &Field, about: String) -> Vec<Part> {
        let label = &field.label;
        let name = joined_name(label, face(self.open, field));
        let mut parts = self.picker(field, None, name, about);
        if let Kind::Font { sized: true, .. } = field.kind {
            let (id, name) = (of_field(&field.id, "size"), tr!("Size of {}", label));
            parts.push(Part {
                is_wrong: self.open.is_wrong(field),
                ..Part::input(id, name, self.open.size(field), self.is_free)
            });
        }
        parts
    }

    fn boxes(&self, field: &Field, options: &[Choice], about: String) -> Part {
        let chosen = self.open.items(field);
        let boxes = options.iter().map(|option| {
            let is_on = chosen.contains(&option.value.as_str());
            let press = self.set(field, ticked(options, &chosen, &option.value, !is_on));
            let id = of_field(&field.id, &format!("option {}", option.value));
            Part {
                is_on: Some(is_on),
                ..Part::control(id, Role::CheckBox, option.label.as_str(), press)
            }
        });
        self.whole(field, about, boxes.collect())
    }

    fn file(&self, field: &Field, about: String) -> Vec<Part> {
        let (id, label) = (&field.id, &field.label);
        let path = self.open.value(field).as_str();
        let is_new = self.open.changes.contains_key(id);
        let shown = match path.map(Path::new) {
            None => tr!("Not set").into(),
            Some(path) if is_new => {
                let name = path.file_name().unwrap_or_default();
                name.to_string_lossy()
            }
            Some(_) => tr!("Set").into(),
        };
        let choose = Message::Browse(id.clone());
        let choose = self.act(
            of_field(id, "choose"),
            tr!("Choose {}", label),
            true,
            choose,
        );
        let remove = Message::Reset(id.clone());
        let name = tr!("Remove {}", label);
        vec![
            choose.about(joined(&[&shown, &about])),
            self.act(of_field(id, "remove"), name, path.is_some(), remove),
        ]
    }

    fn picker(&self, field: &Field, slot: Option<usize>, name: String, about: String) -> Vec<Part> {
        let list = self.open.list.as_ref();
        let list = list.filter(|list| list.field == field.id && list.slot == slot);
        let press = match list {
            Some(_) => Message::Fold,
            None => Message::Unfold(field.id.clone(), slot),
        };
        let role = if of_picker(field, slot).ends_with("/add") {
            Role::Button
        } else {
            Role::ComboBox
        };
        let press = self.is_free.then_some(press);
        let picker = Part {
            is_open: Some(list.is_some()),
            ..Part::control(of_picker(field, slot), role, name, press).about(about)
        };
        let lines = list.into_iter().flat_map(|list| self.lines(field, list));
        std::iter::once(picker).chain(lines).collect()
    }

    fn lines(&self, field: &Field, list: &List) -> Vec<Part> {
        let List { slot, marked, .. } = *list;
        let found = self.open.picks(&field.id, slot, &list.words);
        let all = found.len();
        let lines = around(marked, all).map(|at| {
            let value = found[at].value.map(str::to_owned);
            let id = value
                .as_ref()
                .map_or_else(|| "pick".to_owned(), |value| format!("pick {value}"));
            let press = Message::Pick(field.id.clone(), value);
            line(id, found[at].label, at, marked, press)
        });
        let lines =
            Part::new("picks", Role::ListBox, field.label.as_str()).list(lines.collect(), all);
        let mut parts = Vec::new();
        if is_long(field, self.open.picks(&field.id, slot, "").len()) {
            parts.push(Part {
                role: Role::SearchInput,
                is_stop: false,
                ..Part::input("search", tr!("Type to search"), &list.words, true)
            });
            if !list.words.is_empty() {
                parts.push(Part::new("found", Role::Status, count(all)).live(Live::Polite));
            }
        }
        parts.push(lines);
        parts
    }

    fn items(&self, field: &Field, options: &[Choice]) -> Part {
        let id = &field.id;
        let items = self.open.items(field);
        let last = items.len().saturating_sub(1);
        let mut parts = Vec::new();
        for (at, item) in items.into_iter().enumerate() {
            let option = options.iter().find(|option| option.value == item);
            let label = option.map_or(item, |option| option.label.as_str());
            let name = joined_name(&(at + 1).to_string(), label);
            parts.extend(self.picker(field, Some(at), name, String::new()));
            let up = Message::Swap(id.clone(), at, at.saturating_sub(1));
            let down = Message::Swap(id.clone(), at, at + 1);
            let own = |what| of_item(id, at, what);
            parts.extend([
                self.act(own(" up"), tr!("Move {} up", label), at > 0, up),
                self.act(own(" down"), tr!("Move {} down", label), at < last, down),
                self.act(
                    own(" remove"),
                    tr!("Remove {}", label),
                    true,
                    Message::Drop(id.clone(), at),
                ),
            ]);
        }
        let about = if parts.is_empty() {
            tr!("The list is empty")
        } else {
            ""
        };
        self.whole(field, about.to_owned(), parts)
    }

    fn desk(&self, field: &Field, monitors: &[Monitor], about: String) -> Part {
        let id = &field.id;
        let rows = desk::rows(self.open.value(field));
        let marked = self.open.mark(field);
        let known = rows
            .iter()
            .flatten()
            .filter_map(|name| monitors.iter().find(|monitor| monitor.name == *name));
        let monitors = known.map(|monitor| {
            let own = of_field(id, &format!("monitor {}", monitor.name));
            let press = Message::Mark(id.clone(), monitor.name.clone());
            let name = monitor.name.as_str();
            Part {
                is_on: Some(marked == Some(name)),
                ..Part::control(own, Role::RadioButton, name, Some(press))
                    .about(monitor.label.as_deref().unwrap_or_default())
            }
        });
        let name = marked.unwrap_or_default();
        let shifts = [
            (tr!("Move {} left", name), Towards::Left),
            (tr!("Move {} right", name), Towards::Right),
            (tr!("Move {} up", name), Towards::Up),
            (tr!("Move {} down", name), Towards::Down),
        ];
        let shifts = shifts.into_iter().map(|(name_of, towards)| {
            let can = desk::can_shift(&rows, name, towards);
            let shift = Message::Shift(id.clone(), towards);
            self.act(of_shift(id, towards), name_of, can, shift)
        });
        self.whole(field, about, monitors.chain(shifts).collect())
    }
}

pub fn of_shift(field: &str, towards: Towards) -> String {
    of_field(field, &format!("shift {towards:?}"))
}

fn joined_name(label: &str, value: &str) -> String {
    if value.is_empty() {
        label.to_owned()
    } else {
        format!("{label}, {value}")
    }
}
