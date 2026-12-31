use crate::app::{App, Form, LONG_LIST, List, Message, Notice, Open, Section, State, press};
use crate::bars::{Act, EVERYTHING, Table, of_cell, of_every};
use crate::desk;
use crate::drawn::switches;
use crate::page::{UNDO, acts_of, has_undo, said_of, undo_of};
use crate::screens::{about as about_of, item_of, numbers, side_name, told, unplaced};
use crate::strip::{self, Order, USUAL, WAYS, of_out, of_part, of_step, step_words};
use accesskit::{Live, Role};
use iced::Element;
use iced::advanced::widget::Id;
use iced::widget::container;
use serde_json::Value as Json;
use std::borrow::Cow;
use std::path::Path;
use std::ptr;
use zestshell_common::tr;
use zestshell_settings_protocol::{
    Bars, Button, Choice, Field, Free, Group, Input, Item, Kind, Monitor, Page, Strip, Typed,
};

mod parts;

pub const FIND: &str = "find";
const BEFORE: usize = 10;
const LINES: usize = 24;
const SHORT: usize = 7;

#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    pub field: String,
    pub now: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Moves {
    Desk(String),
    Part(String),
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
    pub list: Option<&'static str>,
    pub moves: Option<Moves>,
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
            list: None,
            moves: None,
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
        matches!(
            self.role,
            Role::TextInput | Role::MultilineTextInput | Role::SearchInput | Role::PasswordInput
        )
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

pub fn of_page(place: usize, page: usize) -> String {
    format!("page {place} {page}")
}

pub fn of_entry(item: &str) -> String {
    format!("item {item}")
}

pub fn of_view(field: &str, view: &str) -> String {
    of_field(field, &format!("view {view}"))
}

pub fn of_tab(item: &str, tab: &str) -> String {
    format!("tab {item} {tab}")
}

pub fn of_field(field: &str, what: &str) -> String {
    format!("field {field}/{what}")
}

pub fn of_record(field: &str, input: Option<&str>) -> String {
    let input = input.map(|input| format!(" {input}"));
    of_field(field, &format!("record{}", input.unwrap_or_default()))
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

fn places(step: f64) -> f64 {
    (1.0 / step).max(1.0).log10().ceil().min(6.0)
}

pub fn figure(number: f64, step: f64, unit: Option<&str>) -> String {
    let least = places(step) as usize;
    let plain = number.to_string();
    let own = plain.split_once('.').map_or(0, |(_, part)| part.len());
    let number = if own < least {
        format!("{number:.least$}")
    } else {
        plain
    };
    match unit {
        Some("×") => format!("{number}×"),
        Some(unit) => format!("{number} {unit}"),
        None => number,
    }
}

pub fn number(number: f64, step: f64) -> Json {
    let places = places(step);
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

pub fn face<'a>(open: &'a Open, field: &'a Field) -> Cow<'a, str> {
    let value = open.picked(field, None);
    let picks = open.picks(&field.id, None, "");
    if let Some(pick) = picks.into_iter().find(|pick| pick.value == value) {
        return pick.label.into();
    }
    let value = value.unwrap_or_default();
    let free = field.free.as_ref();
    let number = free.and_then(|free| Some(format!("{}{}", free.shown(value)?, unit_of(free))));
    number.map_or(value.into(), Cow::from)
}

pub fn unit_of(free: &Free) -> &str {
    free.unit.as_deref().unwrap_or_default()
}

pub fn range_of(free: &Free) -> String {
    let [least, most] = [free.min, free.max].map(|end| free.shown(&end.to_string()));
    let [least, most] = [least, most].map(Option::unwrap_or_default);
    format!("{least}–{most}{}", unit_of(free))
}

pub fn offered(options: &[Choice]) -> impl Iterator<Item = &Choice> + Clone {
    options.iter().filter(|option| !option.hidden)
}

pub const FREE: &str = "free";
const FEW: usize = 2;
const LONGER: usize = 16;

fn fits<'a>(mut options: impl Iterator<Item = &'a Choice>, count: usize) -> bool {
    let most = if count <= FEW { LONGER } else { SHORT };
    let is_short = |option: &Choice| option.sign.is_some() || option.label.chars().count() <= most;
    count <= LONG_LIST && options.all(is_short)
}

pub fn is_drawn(field: &Field) -> bool {
    match &field.kind {
        Kind::Choice { unset: None, .. } if field.drawn => field.second.is_none(),
        Kind::Choice {
            options,
            unset: None,
        } => field.second.is_none() && options.iter().any(|option| !option.drawing.is_empty()),
        _ => false,
    }
}

pub fn is_spread(field: &Field) -> bool {
    let Kind::Choice { options, unset } = &field.kind else {
        return false;
    };
    let is_whole = unset.is_none() && field.second.is_none();
    field.spread && is_whole && fits(offered(options), offered(options).count())
}

pub fn are_parts_spread(field: &Field) -> bool {
    let Kind::Choice { options, .. } = &field.kind else {
        return false;
    };
    options.iter().all(|lead| {
        let own = || options.iter().filter(|option| option.group == lead.group);
        fits(own(), own().count())
    })
}

pub fn is_scene(field: &Field) -> bool {
    matches!(field.kind, Kind::Monitors { .. } | Kind::Windows { .. })
}

pub fn is_picture_of(scene: &Field, field: &Field) -> bool {
    let Kind::Monitors {
        monitors,
        live,
        fixed: true,
        ..
    } = &scene.kind
    else {
        return false;
    };
    let common = live.as_ref().and_then(|live| live.fields.get("picture"));
    let mut own = monitors.iter().filter_map(|monitor| monitor.opens.as_ref());
    common == Some(&field.id) || own.any(|id| *id == field.id)
}

pub fn pictures<'a>(page: &'a Page, scene: &Field) -> Option<&'a Group> {
    let has_picture = |group: &&Group| group.fields.iter().any(|field| is_picture_of(scene, field));
    page.groups.iter().find(has_picture)
}

pub fn is_claimed(page: &Page, field: &Field) -> bool {
    let strip = page.strip.as_ref();
    strip.is_some_and(|strip| strip.fields().any(|id| *id == field.id))
}

pub fn is_apart(open: &Open, page: &Page, item: Option<&Item>, field: &Field) -> bool {
    let is_above = page.items.is_empty() && is_scene(field);
    if is_above
        || is_claimed(page, field)
        || !open.is_shown(field)
        || open.is_of_another_monitor(field)
    {
        return true;
    }
    if item.and_then(|item| item.switch.as_ref()) == Some(&field.id) {
        return true;
    }
    let desk = page.picker.as_ref().and_then(|id| {
        let mut fields = page.fields();
        fields.find(|field| field.id == *id)
    });
    desk.is_some_and(|desk| match &desk.kind {
        Kind::Monitors { main, .. } => desk.id == field.id || main.as_ref() == Some(&field.id),
        _ => false,
    })
}

pub fn screen_title(open: &Open, page: &Page, item: &Item, desk: &Field) -> (String, String, bool) {
    let name = item.about.as_deref().unwrap_or_default();
    let Kind::Monitors { monitors, .. } = &desk.kind else {
        return (item.title.clone(), name.to_owned(), false);
    };
    let own = monitors
        .iter()
        .find(|monitor| monitor.opens.as_ref() == Some(&item.id));
    let Some(own) = own else {
        let about = tr!("{} · Not in use", name);
        return (item.title.clone(), about, false);
    };
    let is_twin = |monitor: &&Monitor| {
        let other = item_of(page, monitor);
        other.is_some_and(|other| other.title == item.title)
    };
    let twins = monitors.iter().filter(is_twin);
    let twins: Vec<&str> = twins.map(|monitor| monitor.name.as_str()).collect();
    let rows = desk::rows(open.value(desk));
    let side = desk::side(&rows, &own.name, &twins);
    let is_main = open.main(desk) == Some(own.name.as_str());
    let mut buttons = item.buttons.iter().filter(|button| button.sets.is_some());
    let task = buttons.find_map(|button| button.other.as_deref());
    let about = match task.filter(|_| is_main) {
        Some(task) => format!("{} · {task}", own.name),
        None => own.name.clone(),
    };
    (side_name(&item.title, side), about, is_main)
}

pub fn is_long(field: &Field, lines: usize) -> bool {
    matches!(field.kind, Kind::Font { .. } | Kind::List { .. }) || lines > LONG_LIST
}

pub fn has_reset(field: &Field) -> bool {
    let has_own = matches!(
        field.kind,
        Kind::File { .. }
            | Kind::Action { .. }
            | Kind::Buttons { .. }
            | Kind::Share { .. }
            | Kind::Fact
            | Kind::Form { .. }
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
            list: Some("places"),
            is_chosen: Some(is_chosen),
            ..Part::control(id, Role::ListBoxOption, name, Some(message)).about(if is_changed {
                tr!("Has changes")
            } else {
                ""
            })
        };
        let mut parts = Vec::new();
        let mut others = Vec::new();
        for (at, place, section) in self.programs() {
            let is_here = at == self.chosen;
            let open = section.open();
            let open = open.filter(|open| !open.description.pages.is_empty());
            let Some(open) = open.filter(|_| !self.is_tabbed(at)) else {
                let is_changed = section.has_changes();
                let press = Message::Choose(at);
                others.push(entry(of_place(at), &place.name, is_changed, is_here, press));
                continue;
            };
            let pages = open.description.entries().map(|mut tabs| {
                let page = tabs.start;
                let is_chosen = is_here && tabs.contains(&section.page);
                let is_changed = tabs.any(|page| section.has_changes_on(page));
                let press = Message::Page(at, page);
                entry(
                    of_page(at, page),
                    open.description.pages[page].entry(),
                    is_changed,
                    is_chosen,
                    press,
                )
            });
            let name = place.name.as_str();
            let group = Part::new(format!("program {at}"), Role::Group, name);
            parts.push(group.holding(pages.collect()));
        }
        if !others.is_empty() {
            let group = Part::new("programs", Role::Group, tr!("Other programs"));
            parts.push(group.holding(others));
        }
        parts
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
        let mut parts = vec![heading(page.entry())];
        let problems = [&open.description.problem, &page.problem];
        let problems = problems.into_iter().flatten();
        parts.extend(problems.map(|problem| words("problem", problem.as_str())));
        let note = said_of(section, page).or(page.note.as_deref());
        let mut note = note.map(|note| words("note", note).live(Live::Polite));
        let tabs = self.tabs();
        let is_tabbed = tabs.len() > 1;
        parts.extend(note.take_if(|_| !is_tabbed));
        let look = Look {
            app: self,
            section,
            open,
            page,
            item: section.item(),
            is_free: !section.saving,
        };
        if is_tabbed {
            let pages = open.description.pages.iter().enumerate();
            let pages = pages.filter(|(at, _)| tabs.contains(at));
            let pages = pages.map(|(at, about)| Part {
                list: Some("pages"),
                is_chosen: Some(at == section.page),
                ..Part::control(
                    of_page(self.chosen, at),
                    Role::Tab,
                    about.title.as_str(),
                    Some(Message::Page(self.chosen, at)),
                )
                .about(if section.has_changes_on(at) {
                    tr!("Has changes")
                } else {
                    ""
                })
            });
            let list = Part::new("pages", Role::TabList, "");
            parts.push(list.holding(pages.collect()));
            parts.extend(note);
        }
        parts.extend(look.buttons(&page.title, acts_of(page)));
        if has_undo(page) {
            let undo = undo_of(self, section, page).filter(|_| look.is_free);
            parts.push(Part::control(UNDO, Role::Button, tr!("Undo"), undo));
        }
        match look.item {
            Some(item) if page.picker.is_some() => parts.extend(look.screens(item)),
            Some(item) if page.own.is_some() => parts.extend(look.own(item)),
            Some(item) => parts.extend(look.listed(item)),
            None if page.bars.is_some() => {
                let bars = page.bars.iter();
                parts.extend(bars.flat_map(|bars| look.bars(bars)));
            }
            None => {
                let split = page.strip.as_ref().map(|strip| {
                    parts.extend(look.strip(strip));
                    strip::split(page, strip).1
                });
                let mut placed = Vec::new();
                for field in page.fields().filter(|field| is_scene(field)) {
                    parts.extend(look.scene(field));
                    placed.extend(pictures(page, field));
                }
                let is_placed = |group: &&Group| placed.iter().any(|one| ptr::eq(*one, *group));
                let (first, others): (Vec<&Group>, Vec<&Group>) =
                    split.unwrap_or(&page.groups).iter().partition(is_placed);
                parts.extend(look.groups("", first.into_iter().chain(others)));
            }
        }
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

#[derive(Clone, Copy)]
struct Look<'a> {
    app: &'a App,
    section: &'a Section,
    open: &'a Open,
    page: &'a Page,
    item: Option<&'a Item>,
    is_free: bool,
}

impl<'a> Look<'a> {
    fn groups(
        self,
        within: &str,
        groups: impl Iterator<Item = &'a Group>,
    ) -> impl Iterator<Item = Part> {
        let shown = groups.enumerate().filter_map(move |(at, group)| {
            let own = |field: &&Field| !is_apart(self.open, self.page, self.item, field);
            let mut fields: Vec<&Field> = group.fields.iter().filter(own).collect();
            fields.sort_by_key(|field| !is_drawn(field));
            if fields.is_empty() && !group.fields.is_empty() {
                return None;
            }
            let fields = fields.into_iter().flat_map(|field| self.field(field));
            let title = group.title.as_deref().unwrap_or(&self.page.title);
            let about = group.note.as_deref().unwrap_or_default();
            let part = Part::new(at.to_string(), Role::Group, title);
            Some(part.about(about).holding(fields.collect()))
        });
        let start = format!("group {within}");
        shown.map(move |part| Part {
            id: format!("{start}{}", part.id),
            ..part
        })
    }

    fn buttons<B: IntoIterator<Item = &'a Button>>(
        &self,
        of: &str,
        buttons: B,
    ) -> impl Iterator<Item = Part> + use<'a, B> {
        let of = of.to_owned();
        buttons.into_iter().map(move |button| {
            let press = press(button, None);
            Part::control(
                of_button(&of, button),
                Role::Button,
                button.label.as_str(),
                press,
            )
        })
    }

    fn entry(&self, item: &Item) -> Part {
        let chosen = self
            .item
            .map(|item| item.within.as_ref().unwrap_or(&item.id));
        let changed = self.open.has_changes_in(self.page, item);
        let changed = if changed { tr!("Has changes") } else { "" };
        let state = item.state.as_deref().unwrap_or_default();
        let press = Some(Message::Item(item.id.clone()));
        let part = Part::control(
            of_entry(&item.id),
            Role::ListBoxOption,
            item.title.as_str(),
            press,
        );
        Part {
            list: Some("items"),
            is_chosen: Some(chosen == Some(&item.id)),
            ..part.about(joined(&[state, changed]))
        }
    }

    fn switch(&self, item: &Item) -> Vec<Part> {
        let field = item.switch.as_deref();
        let field = field.and_then(|id| self.open.description.field(id));
        field.map_or_else(Vec::new, |field| self.of(field).control(field))
    }

    fn of(&self, field: &Field) -> Self {
        Self {
            is_free: self.is_free && self.open.is_usable(field),
            ..*self
        }
    }

    fn listed(&self, item: &'a Item) -> Vec<Part> {
        let mut parts = Vec::new();
        let listed = self.page.items.iter().filter(|item| item.within.is_none());
        let listed: Vec<Part> = listed.map(|item| self.entry(item)).collect();
        if listed.len() > 1 {
            let list = Part::new("items", Role::ListBox, self.page.title.as_str());
            parts.push(list.holding(listed));
        }
        if let Some(outer) = &item.within {
            let back = Some(Message::Item(outer.clone()));
            parts.push(Part::control("back", Role::Button, tr!("Back"), back));
        }
        let about = item.about.as_deref().unwrap_or_default();
        parts.push(Part::new("details", Role::Heading, item.title.as_str()).about(about));
        parts.extend(self.buttons(&item.id, &item.buttons));
        parts.extend(self.switch(item));
        let steps = item.steps.iter().enumerate().map(|(at, step)| {
            let step = format!("{}: {}", step.label, step.value);
            words(format!("step {at}"), step)
        });
        parts.extend(steps);
        let tab = self.section.tab(item);
        if item.tabs.len() > 1 {
            let tabs = item.tabs.iter().map(|one| {
                let press = Message::Tab(item.id.clone(), one.title.clone());
                let id = of_tab(&item.id, &one.title);
                Part {
                    list: Some("tabs"),
                    is_chosen: Some(tab.is_some_and(|tab| tab.title == one.title)),
                    ..Part::control(id, Role::Tab, one.title.as_str(), Some(press))
                }
            });
            let list = Part::new("tabs", Role::TabList, item.title.as_str());
            parts.push(list.holding(tabs.collect()));
        }
        parts.extend(self.groups("", self.page.groups.iter()));
        let own = tab.into_iter().flat_map(|tab| &tab.groups);
        parts.extend(self.groups("of the item ", own));
        parts
    }

    fn screens(&self, item: &'a Item) -> Vec<Part> {
        let mut fields = self.page.groups.iter().flat_map(|group| &group.fields);
        let desk = fields.find(|field| self.page.picker.as_ref() == Some(&field.id));
        let Some((desk, Kind::Monitors { monitors, .. })) = desk.map(|desk| (desk, &desk.kind))
        else {
            return self.listed(item);
        };
        let mut parts = self.field(desk);
        let off = unplaced(self.page, monitors).into_iter().map(|item| {
            let name = item.about.as_deref().unwrap_or(&item.title);
            let is_chosen = self.item.is_some_and(|chosen| chosen.id == item.id);
            let press = Some(Message::Item(item.id.clone()));
            let part = Part::control(of_entry(&item.id), Role::RadioButton, name, press);
            Part {
                is_on: Some(is_chosen),
                ..part.about(tr!("Not in use"))
            }
        });
        parts.extend(off);
        let (title, about, is_main) = screen_title(self.open, self.page, item, desk);
        parts.push(Part::new("details", Role::Heading, title).about(about));
        let acts = self.buttons(&item.id, &item.buttons);
        let sets = item.buttons.iter().map(|button| button.sets.is_some());
        let shown = acts.zip(sets).filter(|(_, sets)| !(is_main && *sets));
        parts.extend(shown.map(|(part, _)| part));
        parts.extend(self.switch(item));
        parts.extend(self.groups("of the item ", item.groups()));
        parts.extend(self.groups("", self.page.groups.iter()));
        parts
    }

    fn bars(&self, bars: &'a Bars) -> Vec<Part> {
        let table = Table::of(self.open, bars);
        let field = |id: &str| self.open.description.field(id);
        let screens: Vec<&str> = table.screens().map(|one| &*one.monitor.name).collect();
        let mut parts = Vec::new();
        if let Some(on) = field(&bars.on) {
            parts.extend(self.reset(on));
            parts.extend(screens.iter().map(|name| {
                let is_on = table.is_on(name);
                let can = self.is_free && !table.is_last(name);
                let press = Message::Bars(Act::On((*name).into(), !is_on));
                let label = format!("{}, {name}", on.label);
                let id = of_cell(&bars.on, name);
                Part {
                    is_on: Some(is_on),
                    ..Part::control(id, Role::Switch, label, can.then_some(press))
                }
            }));
        }
        if let Some(main) = field(&bars.main) {
            parts.extend(self.reset(main));
            let chosen = table.main();
            parts.extend(screens.iter().map(|name| {
                let is_main = chosen == Some(name);
                let press = Message::Bars(Act::Main((*name).into()));
                let press = (self.is_free && !is_main).then_some(press);
                let label = format!("{}, {name}", main.label);
                Part {
                    is_on: Some(is_main),
                    ..Part::control(of_cell(&bars.main, name), Role::RadioButton, label, press)
                }
            }));
        }
        if screens.len() > 1 {
            for screen in table.screens() {
                let Some(same) = field(&screen.same) else {
                    continue;
                };
                let look = Self {
                    is_free: self.is_free && table.is_on(&screen.monitor.name),
                    ..*self
                };
                let about = same.help.clone().unwrap_or_default();
                let mut own = look.picker(same, None, same.label.clone(), about);
                if let Some(first) = own.first_mut() {
                    first.value = Some(face(self.open, same).into_owned());
                }
                parts.extend(own);
            }
        }
        let can = self.is_free && table.can_show_all();
        let all = can.then_some(Message::Bars(Act::All));
        let name = tr!("Show everything everywhere");
        parts.push(Part::control(EVERYTHING, Role::Button, name, all));
        for part in table.options() {
            let value = &part.value;
            let every = Message::Bars(Act::Every(value.clone()));
            let every = self.is_free.then_some(every);
            let every = Part::control(of_every(value), Role::Button, &*part.label, every);
            parts.push(every.about(tr!("On every screen")));
            parts.extend(screens.iter().map(|name| {
                let press = Message::Bars(Act::Part(value.clone(), (*name).into()));
                let can = self.is_free && table.is_on(name);
                let label = format!("{}, {name}", part.label);
                let id = of_cell(&of_every(value), name);
                Part {
                    is_on: Some(table.shows(value, name)),
                    ..Part::control(id, Role::CheckBox, label, can.then_some(press))
                }
            }));
        }
        parts
    }

    fn strip(&self, strip: &'a Strip) -> Vec<Part> {
        let order = Order::of(self.open, strip);
        let act = |act: strip::Act| self.is_free.then_some(Message::Strip(act));
        let fields = [
            &strip.edge,
            &strip.style,
            order.thick(),
            &strip.text,
            &strip.opacity,
        ];
        let fields = fields
            .into_iter()
            .filter_map(|id| self.open.description.field(id));
        let mut parts: Vec<Part> = Vec::new();
        for field in fields {
            let look = self.of(field);
            if let Kind::Choice { options, .. } = &field.kind {
                let (label, about) = (field.label.as_str(), look.about(field));
                parts.push(look.options(field, label, options.iter(), about));
                parts.extend(self.reset(field));
            } else {
                parts.extend(self.reset(field));
                parts.extend(look.control(field));
            }
        }
        let (above, _) = strip::split(self.page, strip);
        parts.extend(self.groups("above ", above.iter()));
        let usual = act(strip::Act::Usual).filter(|_| !order.is_usual());
        parts.push(Part::control(
            USUAL,
            Role::Button,
            tr!("Reset the parts"),
            usual,
        ));
        for (parts_of, name) in order.zones().into_iter().zip(order.names()) {
            for part in parts_of {
                let (label, own) = (order.label(part), part.to_owned());
                let is_marked = order.marked() == Some(part);
                let help = tr!("Arrow keys move it, Delete takes it out.");
                parts.push(Part {
                    is_open: Some(is_marked),
                    moves: self.is_free.then(|| Moves::Part(own.clone())),
                    value: Some(name.to_owned()),
                    ..Part::control(
                        of_part(part),
                        Role::Button,
                        label,
                        act(strip::Act::Mark(own.clone())),
                    )
                    .about(help)
                });
                let out = tr!("Take {} out of the bar", label);
                let press = act(strip::Act::Out(own.clone()));
                parts.push(Part::control(of_out(part), Role::Button, out, press));
                if !is_marked {
                    continue;
                }
                parts.extend(WAYS.map(|towards| {
                    let can = order.next(part, towards).is_some();
                    let press = act(strip::Act::Step(own.clone(), towards)).filter(|_| can);
                    let name = format!("{}: {label}", step_words(towards));
                    Part::control(of_step(part, towards), Role::Button, name, press)
                }));
            }
        }
        parts.extend(order.off().into_iter().map(|option| {
            let name = tr!("Add {} to the bar", option.label);
            let press = act(strip::Act::Add(option.value.clone()));
            Part::control(of_part(&option.value), Role::Button, name, press)
        }));
        let makes = strip.makes.as_slice();
        parts.extend(self.buttons(&self.page.title, makes));
        parts
    }

    fn scene(&self, field: &'a Field) -> Vec<Part> {
        let live = match &field.kind {
            Kind::Monitors { live, .. } => live.as_deref(),
            _ => None,
        };
        let mut parts = Vec::new();
        if let Some(card) = live.and_then(|live| live.card.as_ref()) {
            let chosen = self.open.view(field, card).map(|view| &view.value);
            let views = card.views.iter().map(|view| {
                let press = Message::View(field.id.clone(), view.value.clone());
                let id = of_view(&field.id, &view.value);
                Part {
                    is_on: Some(chosen == Some(&view.value)),
                    ..Part::control(id, Role::RadioButton, view.label.as_str(), Some(press))
                }
            });
            if card.views.len() > 1 {
                let whole = of_field(&field.id, "views");
                let whole = Part::new(whole, Role::RadioGroup, field.label.as_str());
                parts.push(whole.holding(views.collect()));
            }
            let button = card.button.as_ref().map(std::slice::from_ref);
            parts.extend(self.buttons(&field.id, button.unwrap_or_default()));
        }
        parts.extend(self.field(field));
        parts
    }

    fn fact(&self, field: &Field) -> Vec<Part> {
        let value = self.open.value(field).as_str().unwrap_or_default();
        let help = field.help.as_deref().unwrap_or_default();
        let shown = if value.is_empty() {
            tr!("Not known")
        } else {
            value
        };
        let name = if self.app.is_copied(&field.id) {
            tr!("Copied")
        } else {
            tr!("Copy")
        };
        let copy = Message::Copy(field.id.clone(), value.to_owned());
        let copy = (!value.is_empty()).then_some(copy);
        let id = of_field(&field.id, "copy");
        vec![
            words(
                of_field(&field.id, "value"),
                format!("{}: {shown}", field.label),
            )
            .about(help),
            Part::control(id, Role::Button, format!("{name}, {}", field.label), copy),
        ]
    }

    fn form(&self, field: &Field) -> Vec<Part> {
        let Kind::Form {
            note,
            about,
            problem,
            inputs,
            buttons,
            ..
        } = &field.kind
        else {
            return Vec::new();
        };
        let form = self.section.form_of(&field.id);
        let own = [&field.help, note].map(|words| words.as_deref().unwrap_or_default());
        let fold = Some(Message::Form(field.id.clone()));
        let id = of_field(&field.id, "form");
        let line = Part {
            is_open: Some(form.is_some()),
            ..Part::control(id, Role::Button, field.label.as_str(), fold).about(joined(&own))
        };
        let is_alone = self.section.is_alone(&field.id);
        let mut parts = Vec::from_iter((!is_alone).then_some(line));
        let Some(form) = form else {
            return parts;
        };
        for input in inputs {
            parts.extend(self.input(field, form, inputs, input));
        }
        let buttons = buttons.iter().map(|button| {
            let can = !button.sends || form.can_send(inputs);
            let press = press(button, Some(&field.id)).filter(|_| can);
            let name = format!("{}, {}", button.label, field.label);
            Part::control(of_button(&field.id, button), Role::Button, name, press)
        });
        parts.extend(buttons);
        let id = of_field(&field.id, "about");
        let problem = form.problem.as_ref().or(problem.as_ref());
        parts.extend(match (problem, about) {
            (Some(problem), _) => Some(Part::new(id, Role::Alert, problem.as_str())),
            (None, Some(about)) => Some(words(id, about.as_str())),
            (None, None) => None,
        });
        parts
    }

    fn record(&self, field: &str, input: Option<&str>, label: &str, can: bool) -> Part {
        let name = if self.app.is_recording(field, input) {
            tr!("Cancel")
        } else {
            tr!("Record")
        };
        let press = Message::Record(field.to_owned(), input.map(str::to_owned));
        let name = format!("{name}, {label}");
        let id = of_record(field, input);
        Part::control(id, Role::Button, name, can.then_some(press))
    }

    fn input(&self, field: &Field, form: &Form, inputs: &[Input], input: &Input) -> Vec<Part> {
        let id = of_field(&field.id, &format!("input {}", input.id));
        let help = input.help.as_deref().unwrap_or_default();
        let is_free = self.is_free && !form.is_sent && form.is_usable(inputs, input);
        let word = form.word(input);
        match &input.kind {
            Typed::File { .. } => Vec::new(),
            Typed::Choice { options } => {
                let options = options.iter().map(|option| {
                    let press = Message::Type(input.id.clone(), option.value.clone());
                    let own = format!("{id} {}", option.value);
                    let press = is_free.then_some(press);
                    Part {
                        is_on: Some(option.value == word),
                        ..Part::control(own, Role::RadioButton, option.label.as_str(), press)
                    }
                });
                let whole = Part::new(format!("{id} whole"), Role::RadioGroup, &*input.label);
                vec![whole.about(help).holding(options.collect())]
            }
            Typed::Text => {
                let is_recording = self.app.is_recording(&field.id, Some(&input.id));
                let (word, help) = if is_recording {
                    ("", tr!("Press the keys"))
                } else {
                    (word, help)
                };
                let can = is_free && !is_recording;
                let line = Part::input(id, &*input.label, word, can).about(help);
                let can = is_recording || (self.is_free && !form.is_sent);
                let record = input
                    .keys
                    .then(|| self.record(&field.id, Some(&input.id), &input.label, can));
                std::iter::once(line).chain(record).collect()
            }
            Typed::Secret => {
                let shown = if form.is_bare {
                    word.to_owned()
                } else {
                    "•".repeat(word.chars().count())
                };
                let name = if form.is_bare {
                    tr!("Hide")
                } else {
                    tr!("Show")
                };
                let press = is_free.then_some(Message::Bare);
                let bare = of_field(&field.id, "bare");
                vec![
                    Part {
                        role: Role::PasswordInput,
                        ..Part::input(id, &*input.label, &shown, is_free).about(help)
                    },
                    Part::control(
                        bare,
                        Role::Button,
                        format!("{name}, {}", input.label),
                        press,
                    ),
                ]
            }
        }
    }

    fn options<'b>(
        &self,
        field: &Field,
        label: &str,
        options: impl Iterator<Item = &'b Choice>,
        about: String,
    ) -> Part {
        let value = self.open.value(field).as_str();
        let options = options.map(|option| {
            let press = self.set(field, option.value.as_str().into());
            let id = of_field(&field.id, &format!("option {}", option.value));
            Part {
                is_on: Some(value == Some(option.value.as_str())),
                ..Part::control(id, Role::RadioButton, option.label.as_str(), press)
            }
        });
        let id = of_field(&field.id, "whole");
        let whole = Part::new(id, Role::RadioGroup, label);
        whole.about(about).holding(options.collect())
    }

    fn halves(&self, field: &Field, about: String) -> Vec<Part> {
        let mut parts = self.choice(field, about);
        let label = field.second.as_deref().unwrap_or_default();
        let own = self.open.parts(field);
        if are_parts_spread(field) {
            parts.push(self.options(field, label, own.into_iter(), String::new()));
        } else {
            let value = self.open.value(field).as_str();
            let mut own = own.into_iter();
            let part = own.find(|part| Some(part.value.as_str()) == value);
            let name = joined_name(label, part.map_or("", |part| &part.label));
            parts.extend(self.picker(field, Some(0), name, String::new()));
        }
        parts
    }

    fn shares(&self, field: &Field, options: &[Choice], about: String) -> Part {
        let own = self.open.items(field);
        let cells = options.iter().map(|option| {
            let is_here = own.contains(&option.value.as_str());
            let holder = self.open.holder(field, &option.value);
            let place = match holder {
                _ if is_here => tr!("here"),
                Some(holder) => holder.label.as_str(),
                None => tr!("any"),
            };
            let press = Message::Share(field.id.clone(), option.value.clone());
            let id = of_field(&field.id, &format!("option {}", option.value));
            let name = format!("{}, {place}", option.label);
            Part {
                is_on: Some(is_here),
                ..Part::control(id, Role::CheckBox, name, self.is_free.then_some(press))
            }
        });
        self.whole(field, about, cells.collect())
    }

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
        let mut parts: Vec<Part> = self.reset(field).into_iter().collect();
        parts.extend(self.of(field).control(field));
        parts
    }

    fn reset(&self, field: &Field) -> Option<Part> {
        let can = has_reset(field) && !self.open.is_usual(field);
        can.then(|| {
            let (id, name) = (of_field(&field.id, "reset"), tr!("Reset {}", field.label));
            let look = self.of(field);
            look.act(id, name, true, Message::Reset(field.id.clone()))
        })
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
                let is_recording = self.app.is_recording(&field.id, None);
                let words = value.as_str().unwrap_or_default();
                let words = if is_recording { "" } else { words };
                let about = if is_recording {
                    tr!("Press the keys").to_owned()
                } else {
                    about
                };
                let is_free = self.is_free && !is_recording;
                let input = Part {
                    is_wrong: self.open.is_wrong(field),
                    ..Part::input(id, label, words, is_free).about(about)
                };
                let record = field
                    .keys
                    .then(|| self.record(&field.id, None, label, self.is_free));
                std::iter::once(input).chain(record).collect()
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
            Kind::Choice { options, .. } => {
                let mut parts = if field.second.is_some() {
                    self.halves(field, about)
                } else if is_spread(field) || is_drawn(field) {
                    vec![self.options(field, label, offered(options), about)]
                } else {
                    self.choice(field, about)
                };
                parts.extend(field.free.as_ref().map(|free| self.free(field, free)));
                parts
            }
            Kind::Font { .. } => self.choice(field, about),
            Kind::Share { options, .. } => vec![self.shares(field, options, about)],
            Kind::Fact => self.fact(field),
            Kind::Form { .. } => self.form(field),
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
                    let press = press(button, None);
                    let name = format!("{label}, {}", button.label);
                    Part::control(of_button(&field.id, button), Role::Button, name, press)
                        .about(about.clone())
                });
                parts.collect()
            }
            Kind::Monitors { monitors, .. } => vec![self.desk(field, monitors, about)],
            Kind::List { options, add } => {
                let add = add.as_deref().unwrap_or(tr!("Add"));
                let mut parts = self.picker(field, None, format!("{label}, {add}"), about);
                parts.push(self.items(field, options));
                parts
            }
            Kind::Windows { live } => {
                let about = joined(&[&about, live.tip.as_deref().unwrap_or_default()]);
                let shown = Part::new(of_field(&field.id, "preview"), Role::Image, label);
                let switches = switches(self.open, field).map(|target| {
                    let id = of_field(&field.id, &format!("switch {}", target.id));
                    let is_on = self.open.value(target).as_bool().unwrap_or(false);
                    let press = self.set(target, (!is_on).into());
                    let press = press.filter(|_| self.open.is_usable(target));
                    Part {
                        is_on: Some(is_on),
                        ..Part::control(id, Role::Switch, target.label.as_str(), press)
                            .about(self.about(target))
                    }
                });
                std::iter::once(shown.about(about))
                    .chain(switches)
                    .collect()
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
        let name = joined_name(label, &face(self.open, field));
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

    fn free(&self, field: &Field, free: &Free) -> Part {
        let name = format!("{}, {}", field.label, tr!("Custom"));
        let words = self.open.written(field, free);
        Part {
            is_wrong: self.open.is_wrong(field),
            ..Part::input(of_field(&field.id, FREE), name, &words, self.is_free)
                .about(range_of(free))
        }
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

    fn offers(&self, field: &Field) -> Option<Part> {
        let chosen = self.open.value(field).as_str();
        let offers = self.open.offers(field).into_iter().enumerate();
        let offers = offers.map(|(at, path)| {
            let file = path.to_string_lossy();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let press = self.set(field, Json::from(&*file));
            let id = of_field(&field.id, &format!("offer {at}"));
            Part {
                is_on: Some(chosen == Some(&*file)),
                ..Part::control(id, Role::RadioButton, name, press)
            }
        });
        let offers: Vec<Part> = offers.collect();
        let whole = of_field(&field.id, "whole");
        let whole = Part::new(whole, Role::RadioGroup, field.label.as_str());
        (!offers.is_empty()).then(|| whole.holding(offers))
    }

    fn file(&self, field: &Field, about: String) -> Vec<Part> {
        let (id, label) = (&field.id, &field.label);
        let path = self.open.value(field).as_str();
        let is_new = self.open.changes.contains_key(id);
        let chooser = match &field.kind {
            Kind::File { chooser, .. } => chooser.as_ref(),
            _ => None,
        };
        let present = chooser.and_then(|_| self.open.present(field));
        let shown = match present.as_deref().or(path.map(Path::new)) {
            None => tr!("Not set").into(),
            Some(path) if chooser.is_some() => {
                let name = path.file_name().unwrap_or_default();
                name.to_string_lossy()
            }
            Some(path) if is_new => {
                let name = path.file_name().unwrap_or_default();
                name.to_string_lossy()
            }
            Some(_) => tr!("Set").into(),
        };
        let choose = match chooser {
            Some(chooser) => Message::Run(chooser.clone()),
            None => Message::Browse(id.clone()),
        };
        let choose = self.act(
            of_field(id, "choose"),
            tr!("Choose {}", label),
            true,
            choose,
        );
        let remove = Message::Reset(id.clone());
        let name = tr!("Remove {}", label);
        let mut parts = vec![
            choose.about(joined(&[&shown, &about])),
            self.act(of_field(id, "remove"), name, path.is_some(), remove),
        ];
        let is_plain = chooser.is_none()
            && !matches!(
                field.kind,
                Kind::File { round: true, .. } | Kind::File { offers: true, .. }
            );
        let is_stacked = self.item.is_none() || self.page.picker.is_some();
        if is_plain && is_stacked {
            parts.reverse();
        }
        let offers = is_stacked.then(|| self.offers(field)).flatten();
        offers.into_iter().chain(parts).collect()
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
        let main = self.open.main(field);
        let (live, is_fixed) = match &field.kind {
            Kind::Monitors { live, fixed, .. } => (live.as_deref(), *fixed),
            _ => (None, false),
        };
        let monitors = known.map(|monitor| {
            let own = of_field(id, &format!("monitor {}", monitor.name));
            let press = Message::Mark(id.clone(), monitor.name.clone());
            let name = monitor.name.as_str();
            let item = item_of(self.page, monitor);
            let label = item.map_or(monitor.label.as_deref(), |item| Some(&item.title));
            let numbers = live.and_then(|live| numbers(self.open, live, name));
            if let Some(numbers) = numbers {
                let numbers = told(&numbers);
                let words = [label.unwrap_or_default(), &numbers];
                return Part::new(own, Role::Image, name).about(joined(&words));
            }
            let main = (main == Some(name)).then(|| tr!("Main screen"));
            let [_, shares] = about_of(self.open, item, monitor);
            let words = [
                label.unwrap_or_default(),
                main.unwrap_or_default(),
                &shares,
                if is_fixed {
                    ""
                } else {
                    tr!("The arrow keys move it")
                },
            ];
            Part {
                is_on: Some(marked == Some(name)),
                moves: (self.is_free && !is_fixed).then(|| Moves::Desk(id.clone())),
                ..Part::control(own, Role::RadioButton, name, Some(press)).about(joined(&words))
            }
        });
        self.whole(field, about, monitors.collect())
    }
}

fn joined_name(label: &str, value: &str) -> String {
    if value.is_empty() {
        label.to_owned()
    } else {
        format!("{label}, {value}")
    }
}
