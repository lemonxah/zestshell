use crate::bars::{self, Table};
use crate::bus::{self, Listed};
use crate::desk::{self, Rows, Towards};
use crate::drawn::{Pictures, Shown, Slot};
use crate::fonts::{self, Fonts};
use crate::outline::{of_page, of_place, offered};
use crate::own::{self, Bench, Own};
use crate::page::has_undo;
use crate::palette::{self, Palette};
use crate::reveal::{keep_in_view, reveal};
use crate::search::{self, Entry, Hit, Search};
use crate::spots::show;
use crate::strip;
use crate::thumbnail::{self, Shape};
use crate::view;
use crate::walk::{self, Act, Walk};
use iced::advanced::widget::Id;
use iced::theme::{self, Style};
use iced::widget::image::Handle;
use iced::widget::operation::{AbsoluteOffset, focus, scroll_to, select_all};
use iced::{Size, Subscription, Task, Theme, window};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use zestshell_common::tr;
use zestshell_settings_protocol::{
    Bars, Button, Card, Changes, Choice, Description, Field, Free, Input, Item, Kind, Live,
    Monitor, Page, Registration, Tab, Typed, View, folders,
};
use zestwall_engine::{Falling, Fit, Settings};

pub const LONG_LIST: usize = 12;
const LONGEST_NUMBER: usize = 6;
const SETTLED: Duration = Duration::from_secs(1);
pub const LIST: f32 = 320.0;
pub const LINE: f32 = 34.0;
pub const HIT: f32 = 58.0;
const LIT: Duration = Duration::from_millis(1800);
const SAVED: Duration = Duration::from_secs(4);
const WAIT: Duration = Duration::from_millis(1500);
const COPIED: Duration = Duration::from_secs(2);
const TOP: AbsoluteOffset = AbsoluteOffset { x: 0.0, y: 0.0 };
const SHADE: f32 = 1e-6;
const USUAL_SIZE: &str = "11";
const FIRST: &str = "system";
const LARGE: [&str; 2] = ["shell", "system"];
const MOST_TABS: usize = 6;
pub const OFFERS: usize = 4;
const EACH: &str = "each";

pub type Small = (PathBuf, Shape);

#[derive(Debug, Clone)]
pub enum Message {
    Listed(Result<Listed, String>),
    Choose(usize),
    Described(usize, u64, Box<Result<Description, String>>),
    Changed,
    Reload,
    Page(usize, usize),
    Item(String),
    Tab(String, String),
    Go(String),
    Form(String),
    Type(String, String),
    Bare,
    Record(String, Option<String>),
    Recorded(u64, Result<Option<String>, String>),
    Stopped,
    Send(String),
    Picked(usize, String, Option<PathBuf>),
    Sent(usize, String, Result<(), String>),
    Used(usize, u64, Vec<String>, Result<(), String>),
    Copy(String, String),
    Uncopy(u64),
    Set(String, Json),
    Write(String, String),
    Unfold(String, Option<usize>),
    Fold,
    Search(String),
    Scrolled(f32),
    Rolled,
    Step(isize),
    Take,
    Pick(String, Option<String>),
    Drop(String, usize),
    Swap(String, usize, usize),
    Fonts(Arc<Fonts>),
    Icons(usize, Vec<(PathBuf, Option<Handle>)>),
    Reset(String),
    Browse(String),
    Browsed(usize, String, Option<PathBuf>),
    Thumbnail(usize, Small, Option<Handle>),
    Mark(String, String),
    View(String, String),
    Shift(String, Towards),
    Place(String, Rows),
    Share(String, String),
    Run(String),
    Ran(usize, Result<(), String>),
    Apply,
    Applied(usize, Result<(), String>),
    Discard,
    Dismiss,
    Painted(Palette),
    Worn(Option<String>),
    Menu,
    Find,
    Leave,
    Seek(String),
    Seen(f32),
    Move(isize),
    Enter,
    Jump(usize),
    Dim(u64),
    Fade(usize),
    Waited,
    Act(Act),
    Bars(bars::Act),
    Strip(strip::Act),
    Own(own::Act),
    Point(String),
    Unpoint(String),
    Undo,
    Opened(window::Id),
    Scaled(f32),
    Want(Slot, Size),
    Drawn(usize, Slot, Box<Result<Shown, String>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick<'a> {
    pub value: Option<&'a str>,
    pub label: &'a str,
    pub picture: Option<&'a Path>,
}

impl<'a> Pick<'a> {
    fn unset(label: &'a str) -> Self {
        Self {
            value: None,
            label,
            picture: None,
        }
    }

    fn font(name: &'a str) -> Self {
        Self {
            value: Some(name),
            label: name,
            picture: None,
        }
    }

    fn option(option: &'a Choice) -> Self {
        Self {
            value: Some(&option.value),
            label: &option.label,
            picture: option.picture.as_deref(),
        }
    }
}

pub fn picks<'a>(options: &'a [Choice], unset: Option<&'a str>, words: &str) -> Vec<Pick<'a>> {
    let unset = unset.map(Pick::unset);
    let options = options.iter().map(Pick::option);
    found(unset.into_iter().chain(options), words)
}

fn found<'a>(picks: impl Iterator<Item = Pick<'a>>, words: &str) -> Vec<Pick<'a>> {
    let words = words.to_lowercase();
    let words: Vec<&str> = words.split_whitespace().collect();
    let mut found: Vec<(bool, Pick<'a>)> = picks
        .filter_map(|pick| {
            let label = pick.label.to_lowercase();
            let starts = |word: &&str| {
                let mut parts = label.split(|letter: char| !letter.is_alphanumeric());
                parts.any(|part| part.starts_with(word)) || label.starts_with(word)
            };
            let fits = words.iter().all(|word| label.contains(word));
            fits.then(|| (!words.iter().all(starts), pick))
        })
        .collect();
    found.sort_by_key(|(is_inside, _)| *is_inside);
    found.into_iter().map(|(_, pick)| pick).collect()
}

pub fn search_id() -> Id {
    Id::new("search")
}

pub fn list_id() -> Id {
    Id::new("list")
}

pub fn find_id() -> Id {
    Id::new("find")
}

pub fn hits_id() -> Id {
    Id::new("hits")
}

pub fn failure_id() -> Id {
    Id::new("failure")
}

pub fn page_id() -> Id {
    Id::new("page")
}

pub fn details_id() -> Id {
    Id::new("details")
}

pub fn field_id(id: &str) -> Id {
    format!("field {id}").into()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct List {
    pub field: String,
    pub slot: Option<usize>,
    pub words: String,
    pub marked: usize,
    pub top: f32,
}

impl List {
    fn show(&mut self, lines: usize) -> Task<Message> {
        let last = (lines as f32 * LINE - LIST).max(0.0);
        self.top = (self.marked as f32 * LINE - (LIST - LINE) / 2.0).clamp(0.0, last);
        let offset = AbsoluteOffset {
            x: 0.0,
            y: self.top,
        };
        scroll_to(list_id(), offset)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Saved,
    Failed(String),
}

#[derive(Debug, Clone)]
struct Used {
    value: Json,
    turn: u64,
    is_done: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Before {
    Waiting(Changes),
    Saved(Changes),
}

pub struct Open {
    pub description: Description,
    pub changes: Changes,
    pub list: Option<List>,
    pub marked: BTreeMap<String, String>,
    pub fonts: Arc<Fonts>,
    pub(crate) pictures: Pictures,
    written: BTreeMap<String, String>,
    used: BTreeMap<String, Used>,
    icons: BTreeMap<PathBuf, Option<Handle>>,
    thumbnails: BTreeMap<Small, (Option<Handle>, bool)>,
    offers: Vec<PathBuf>,
}

pub enum State {
    Loading,
    Broken(String),
    Open(Box<Open>),
}

pub struct Section {
    pub state: State,
    pub page: usize,
    pub saving: bool,
    pub notice: Option<Notice>,
    items: BTreeMap<String, String>,
    tabs: BTreeMap<String, String>,
    pub form: Option<Form>,
    pub said: Option<String>,
    pub bench: Bench,
    follows: bool,
    before: Option<Before>,
    acted: Option<String>,
    uses: u64,
    touched: Option<String>,
    index: Vec<Entry>,
    turn: u64,
    sent: u64,
    is_asked: bool,
    asks_again: bool,
}

#[derive(Debug, Default)]
pub struct Form {
    pub field: String,
    pub is_bare: bool,
    pub is_sent: bool,
    pub problem: Option<String>,
    words: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Lit {
    place: usize,
    field: String,
    turn: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Recording {
    place: usize,
    field: String,
    input: Option<String>,
    turn: u64,
}

#[derive(Default)]
pub struct App {
    pub palette: Palette,
    pub places: Vec<Registration>,
    pub mistakes: Vec<String>,
    pub listed: bool,
    pub problem: Option<String>,
    pub chosen: usize,
    pub sections: BTreeMap<usize, Section>,
    pub search: Search,
    pub shows_menu: bool,
    pub is_ready: bool,
    pub pointed: Option<String>,
    pub(crate) side: f32,
    pub(crate) walk: Walk,
    pub(crate) scale: Option<f32>,
    lit: Option<Lit>,
    jumps: u64,
    copied: Option<(String, u64)>,
    copies: u64,
    fonts: Arc<Fonts>,
    worn: Option<String>,
    wanted: Option<String>,
    goal: Option<String>,
    guest: Option<String>,
    recording: Option<Recording>,
    records: u64,
    turns: u8,
}

fn same(one: &Json, other: &Json) -> bool {
    let number = |value: &Json| value.as_f64();
    one == other || (number(one).is_some() && number(one) == number(other))
}

fn value_of(free: &Free, words: &str) -> String {
    free.value(words).unwrap_or_else(|| words.to_owned())
}

fn shape_of(field: &Field) -> Shape {
    match field.kind {
        Kind::File { round: true, .. } => Shape::Round,
        _ => Shape::Small,
    }
}

impl Open {
    pub fn new(description: Description) -> Self {
        Self {
            description,
            changes: Changes::new(),
            list: None,
            marked: BTreeMap::new(),
            fonts: Arc::default(),
            pictures: Pictures::default(),
            written: BTreeMap::new(),
            used: BTreeMap::new(),
            icons: BTreeMap::new(),
            thumbnails: BTreeMap::new(),
            offers: Vec::new(),
        }
    }

    pub fn picks(&self, id: &str, slot: Option<usize>, words: &str) -> Vec<Pick<'_>> {
        let Some(field) = self.description.field(id) else {
            return Vec::new();
        };
        match &field.kind {
            Kind::Font { fixed, unset, .. } => {
                let families = self.fonts.families.iter();
                let fits = families.filter(|family| family.is_fixed || !fixed);
                let fonts = fits.map(|family| Pick::font(family.name));
                let unset = unset.as_deref().map(Pick::unset);
                found(unset.into_iter().chain(fonts), words)
            }
            Kind::Choice { options, unset } if field.second.is_some() => {
                if slot.is_some() {
                    let parts = self.parts(field).into_iter();
                    return found(parts.map(Pick::option), words);
                }
                let whole = leads(options).into_iter().map(|lead| Pick {
                    label: lead.group.as_deref().unwrap_or(&lead.label),
                    ..Pick::option(lead)
                });
                let unset = unset.as_deref().map(Pick::unset);
                found(unset.into_iter().chain(whole), words)
            }
            Kind::Choice { options, unset } => {
                let offered = offered(options).filter(|option| self.is_offered(id, option));
                let unset = unset.as_deref().map(Pick::unset);
                found(unset.into_iter().chain(offered.map(Pick::option)), words)
            }
            Kind::List { options, .. } => {
                let mut taken = self.items(field);
                if let Some(slot) = slot.filter(|slot| *slot < taken.len()) {
                    taken.remove(slot);
                }
                let free = options
                    .iter()
                    .filter(|option| !taken.contains(&option.value.as_str()));
                found(free.map(Pick::option), words)
            }
            _ => Vec::new(),
        }
    }

    fn copy_of(&self, id: &str) -> Option<(&Bars, &str)> {
        let mut bars = self
            .description
            .pages
            .iter()
            .filter_map(|page| page.bars.as_ref());
        bars.find_map(|bars| {
            let screen = bars.screens.iter().find(|screen| screen.same == id)?;
            Some((bars, screen.monitor.name.as_str()))
        })
    }

    fn is_offered(&self, id: &str, option: &Choice) -> bool {
        let Some((bars, name)) = self.copy_of(id) else {
            return true;
        };
        let table = Table::of(self, bars);
        table.copied(&option.value).is_none() || table.copied(name) == Some(&option.value)
    }

    fn option<'a>(&'a self, field: &'a Field) -> Option<&'a Choice> {
        let Kind::Choice { options, .. } = &field.kind else {
            return None;
        };
        let value = self.value(field).as_str()?;
        options.iter().find(|option| option.value == value)
    }

    pub fn parts<'a>(&'a self, field: &'a Field) -> Vec<&'a Choice> {
        let Kind::Choice { options, .. } = &field.kind else {
            return Vec::new();
        };
        let known = self.option(field).or(options.first());
        let whole = known.map(|option| &option.group);
        let parts = options.iter();
        parts
            .filter(|option| Some(&option.group) == whole)
            .collect()
    }

    pub fn holder<'a>(&'a self, field: &'a Field, option: &str) -> Option<&'a Choice> {
        let Kind::Share { holders, .. } = &field.kind else {
            return None;
        };
        holders.iter().find(|holder| {
            let other = self.description.field(&holder.value);
            other.is_some_and(|other| self.items(other).contains(&option))
        })
    }

    fn share(&mut self, id: &str, option: &str) {
        let Some(field) = self.description.field(id) else {
            return;
        };
        let Kind::Share { options, holders } = &field.kind else {
            return;
        };
        let place = |value: &String| options.iter().position(|known| known.value == *value);
        let is_here = self.items(field).contains(&option);
        let has = |holder: &&Choice| {
            let other = self.description.field(&holder.value);
            holder.value != id && other.is_some_and(|other| self.items(other).contains(&option))
        };
        let others: Vec<String> = holders
            .iter()
            .filter(has)
            .map(|holder| holder.value.clone())
            .collect();
        let mut own: Vec<String> = self.items(field).into_iter().map(Into::into).collect();
        let is_in_order = own.is_sorted_by_key(place);
        if is_here {
            own.retain(|one| one != option);
        } else {
            own.push(option.to_owned());
        }
        if is_in_order {
            own.sort_by_key(place);
        }
        for other in others {
            self.arrange(&other, |items| items.retain(|one| one != option));
        }
        self.set(id, own.into());
    }

    pub fn items<'a>(&'a self, field: &'a Field) -> Vec<&'a str> {
        let items = self.value(field).as_array();
        let items = items.into_iter().flatten();
        items.filter_map(Json::as_str).collect()
    }

    pub fn is_usable(&self, field: &Field) -> bool {
        let Some(when) = &field.when else {
            return true;
        };
        let Some(other) = self.description.field(&when.id) else {
            return true;
        };
        match self.value(other) {
            Json::Bool(is_on) => when.fits(&is_on.to_string()),
            value => when.fits(value.as_str().unwrap_or_default()),
        }
    }

    fn drop_unusable(&mut self) {
        let fields = self.description.fields().map(|(_, field)| field);
        let unusable = fields.filter(|field| !self.is_usable(field) && self.is_shown(field));
        let unusable: Vec<String> = unusable.map(|field| field.id.clone()).collect();
        for id in unusable {
            self.changes.remove(&id);
        }
    }

    fn carry(&mut self, old: &Self) {
        self.pictures = old.pictures.carried(!old.changes.is_empty());
        self.pictures.put_bases(&mut self.description);
        self.used.extend(
            old.used
                .iter()
                .filter(|(_, one)| !one.is_done)
                .map(|(id, one)| (id.clone(), one.clone())),
        );
        for (id, value) in &old.changes {
            let Some(field) = self.description.field(id) else {
                continue;
            };
            let is_shown = same(
                value,
                old.description
                    .field(id)
                    .map_or(&Json::Null, |one| &one.value),
            );
            let is_kept = !is_shown && !same(value, &field.value);
            let still_fits = value.is_null() || field.accepts(value) || old.is_wrong(field);
            if is_kept && still_fits {
                self.changes.insert(id.clone(), value.clone());
            }
        }
        self.marked.clone_from(&old.marked);
        self.written.clone_from(&old.written);
        self.list.clone_from(&old.list);
        self.icons.clone_from(&old.icons);
        self.offers.clone_from(&old.offers);
        let known = old.thumbnails.iter();
        self.thumbnails = known
            .map(|(path, (handle, _))| (path.clone(), (handle.clone(), false)))
            .collect();
    }

    pub fn has_changes_in(&self, page: &Page, item: &Item) -> bool {
        let is_part = |one: &&Item| one.id == item.id || one.within.as_ref() == Some(&item.id);
        let groups = page.items.iter().filter(is_part).flat_map(Item::groups);
        let mut fields = groups.flat_map(|group| &group.fields);
        fields.any(|field| self.changes.contains_key(&field.id))
    }

    pub fn icon(&self, path: &Path) -> Option<&Handle> {
        self.icons.get(path)?.as_ref()
    }

    fn unfold(&mut self, id: String, slot: Option<usize>) -> Task<Message> {
        let Some(field) = self.description.field(&id) else {
            return Task::none();
        };
        let value = self.picked(field, slot);
        let picks = self.picks(&id, slot, "");
        let marked = picks.iter().position(|pick| pick.value == value);
        let lines = picks.len();
        let mut list = List {
            marked: marked.unwrap_or(0),
            field: id,
            slot,
            words: String::new(),
            top: 0.0,
        };
        let show = list.show(lines);
        self.list = Some(list);
        Task::batch([focus(search_id()), show])
    }

    fn search(&mut self, words: String) -> Task<Message> {
        let Some(mut list) = self.list.take() else {
            return Task::none();
        };
        list.words = words;
        list.marked = 0;
        let lines = self.picks(&list.field, list.slot, &list.words).len();
        let show = list.show(lines);
        self.list = Some(list);
        show
    }

    fn step(&mut self, far: isize) -> Task<Message> {
        let Some(mut list) = self.list.take() else {
            return Task::none();
        };
        let lines = self.picks(&list.field, list.slot, &list.words).len();
        let marked = list.marked.saturating_add_signed(far);
        list.marked = marked.min(lines.saturating_sub(1));
        let show = list.show(lines);
        self.list = Some(list);
        show
    }

    fn taken(&self) -> Option<Message> {
        let list = self.list.as_ref()?;
        let picks = self.picks(&list.field, list.slot, &list.words);
        let pick = picks.get(list.marked)?;
        let value = pick.value.map(str::to_owned);
        Some(Message::Pick(list.field.clone(), value))
    }

    pub fn picked<'a>(&'a self, field: &'a Field, slot: Option<usize>) -> Option<&'a str> {
        let value = self.value(field).as_str();
        match field.kind {
            Kind::Font { .. } if value.is_none() && field.can_be_empty() => None,
            Kind::Font { sized, .. } => {
                let value = value.unwrap_or_default();
                let name = if sized { fonts::split(value).0 } else { value };
                Some(self.fonts.used(name).unwrap_or(name))
            }
            Kind::List { .. } => self.items(field).get(slot?).copied(),
            Kind::Choice { ref options, .. } if field.second.is_some() && slot.is_none() => {
                let group = &self.option(field)?.group;
                let mut leads = leads(options).into_iter();
                leads
                    .find(|lead| lead.group == *group)
                    .map(|lead| lead.value.as_str())
            }
            _ => value,
        }
    }

    pub fn written(&self, field: &Field, free: &Free) -> String {
        let value = self.value(field).as_str().unwrap_or_default();
        let words = self.written.get(&field.id);
        let words = words.filter(|words| value_of(free, words) == value);
        let words = words.cloned().or_else(|| free.shown(value));
        words.unwrap_or_default()
    }

    fn write(&mut self, id: &str, words: &str) -> Option<Json> {
        let free = self.description.field(id)?.free.as_ref()?;
        let words = words.replace(',', ".");
        let is_part = |letter: &char| letter.is_ascii_digit() || *letter == '.';
        let words: String = words.chars().filter(is_part).take(LONGEST_NUMBER).collect();
        let value = value_of(free, &words);
        self.written.insert(id.to_owned(), words);
        Some(value.into())
    }

    pub fn size<'a>(&'a self, field: &'a Field) -> &'a str {
        let value = self.value(field).as_str().unwrap_or_default();
        fonts::split(value).1
    }

    fn new_list(&mut self, message: &Message) -> Option<(String, Json)> {
        let (Message::Pick(id, Some(_))
        | Message::Drop(id, _)
        | Message::Swap(id, ..)
        | Message::Reset(id)) = message
        else {
            return None;
        };
        let field = self.description.field(id)?;
        if !matches!(field.kind, Kind::List { .. }) {
            return None;
        }
        let usual = field.usual.clone();
        let mut items: Vec<String> = self.items(field).into_iter().map(Into::into).collect();
        let count = items.len();
        match message {
            Message::Pick(_, Some(value)) => match self.list.take().and_then(|list| list.slot) {
                Some(slot) if slot < count => items[slot].clone_from(value),
                Some(_) => {}
                None => items.push(value.clone()),
            },
            Message::Drop(_, slot) if *slot < count => {
                items.remove(*slot);
            }
            Message::Swap(_, one, other) if *one.max(other) < count => items.swap(*one, *other),
            Message::Reset(_) => return Some((id.clone(), usual)),
            _ => {}
        }
        Some((id.clone(), items.into()))
    }

    fn arrange(&mut self, id: &str, change: impl FnOnce(&mut Vec<String>)) {
        let Some(field) = self.description.field(id) else {
            return;
        };
        let mut items: Vec<String> = self.items(field).into_iter().map(Into::into).collect();
        change(&mut items);
        let items: Json = items.into();
        self.set(id, items);
    }

    fn pick(&mut self, id: &str, slot: Option<usize>, value: Option<String>) {
        let Some(field) = self.description.field(id) else {
            return;
        };
        if let (Kind::Choice { options, .. }, Some(lead), true, None) =
            (&field.kind, &value, field.second.is_some(), slot)
        {
            if self.picked(field, None) == Some(lead.as_str()) {
                return;
            }
            let whole = options.iter().find(|option| option.value == *lead);
            let whole = whole.map(|option| &option.group);
            let now = self.option(field).map(|option| &option.label);
            let mut parts = options
                .iter()
                .filter(|option| Some(&option.group) == whole && Some(&option.label) == now);
            let part = parts.next().map_or(lead, |option| &option.value).clone();
            return self.set(id, part.into());
        }
        let (Kind::Font { sized, .. }, Some(name)) = (&field.kind, &value) else {
            return self.set(id, value.into());
        };
        let now = self.value(field).as_str().unwrap_or_default();
        let whole = if *sized { fonts::split(now).0 } else { now };
        let is_the_same =
            whole == name || (whole.contains(',') && self.fonts.used(whole) == Some(name.as_str()));
        if is_the_same {
            return;
        }
        let usual = field.usual.as_str().unwrap_or_default();
        let sizes = [self.size(field), fonts::split(usual).1, USUAL_SIZE];
        let size = sizes.into_iter().find(|size| fonts::is_a_size(size));
        let value = match size.filter(|_| *sized) {
            Some(size) => format!("{name} {size}"),
            None => name.clone(),
        };
        self.set(id, value.into());
    }

    pub fn value<'a>(&'a self, field: &'a Field) -> &'a Json {
        if let Some(used) = self.used.get(&field.id) {
            return &used.value;
        }
        match self.changes.get(&field.id) {
            Some(Json::Null) => &field.usual,
            Some(changed) => changed,
            None => &field.value,
        }
    }

    pub fn is_usual(&self, field: &Field) -> bool {
        same(self.value(field), &field.usual)
    }

    pub fn is_wrong(&self, field: &Field) -> bool {
        let is_wrong = |changed: &Json| match field.kind {
            Kind::Font { sized: true, .. } => !fonts::is_a_size(self.size(field)),
            Kind::Text => !field.accepts(changed) || own::is_wrong(self, field),
            _ => !field.accepts(changed),
        };
        let changed = self.changes.get(&field.id);
        changed.is_some_and(|changed| !changed.is_null() && is_wrong(changed))
    }

    pub fn can_apply(&self) -> bool {
        let fields = self.description.fields();
        !self.changes.is_empty() && !fields.into_iter().any(|(_, field)| self.is_wrong(field))
    }

    pub fn needs_admin(&self) -> bool {
        self.description
            .fields()
            .any(|(group, field)| group.admin && self.changes.contains_key(&field.id))
    }

    pub fn thumbnail(&self, field: &Field) -> Option<&Handle> {
        self.drawn(self.picture(field)?, shape_of(field))
    }

    pub fn small(&self, path: &Path) -> Option<&Handle> {
        self.drawn(path.to_owned(), Shape::Small)
    }

    pub fn slot(&self, path: &Path) -> Option<&Handle> {
        self.drawn(path.to_owned(), Shape::Slot)
    }

    pub fn present(&self, field: &Field) -> Option<PathBuf> {
        let on_monitor = self.monitor_of(&field.id).and_then(|(desk, name)| {
            let Kind::Monitors { monitors, live, .. } = &desk.kind else {
                return None;
            };
            let monitor = monitors.iter().find(|monitor| monitor.name == name)?;
            self.backdrop(live.as_deref()?, monitor)
        });
        match on_monitor {
            Some((path, _)) => Some(path),
            None => self.picture(field),
        }
    }

    pub fn wide(&self, path: &Path) -> Option<&Handle> {
        self.drawn(path.to_owned(), Shape::Wide)
    }

    pub fn broad(&self, path: &Path) -> Option<&Handle> {
        self.drawn(path.to_owned(), Shape::Broad)
    }

    fn drawn(&self, path: PathBuf, shape: Shape) -> Option<&Handle> {
        self.thumbnails.get(&(path, shape))?.0.as_ref()
    }

    pub fn role<'a>(&'a self, live: &'a Live, role: &str) -> Option<&'a Json> {
        let field = live.fields.get(role);
        let field = field.and_then(|id| self.description.field(id));
        let value = field.map(|field| self.value(field));
        value
            .or_else(|| live.values.get(role))
            .filter(|value| !value.is_null())
    }

    pub fn role_picture(&self, live: &Live, role: &str) -> Option<PathBuf> {
        let field = live.fields.get(role);
        match field.and_then(|id| self.description.field(id)) {
            Some(field) => self.picture(field),
            None => self.role(live, role)?.as_str().map(PathBuf::from),
        }
    }

    pub fn face(&self, live: &Live) -> Option<&Handle> {
        self.drawn(self.role_picture(live, "face")?, Shape::Round)
    }

    pub fn backdrop(&self, live: &Live, monitor: &Monitor) -> Option<(PathBuf, Fit)> {
        if let Some(picture) = &monitor.picture {
            return Some((picture.clone(), Fit::Repeat));
        }
        let way = self.role(live, "way").and_then(Json::as_str);
        if way == Some(EACH) {
            let field = monitor.opens.as_deref();
            let field = field.and_then(|id| self.description.field(id));
            if let Some(own) = field.and_then(|field| self.picture(field)) {
                return Some((own, Fit::Repeat));
            }
        }
        let fit = way.and_then(Fit::named).unwrap_or_default();
        Some((self.role_picture(live, "picture")?, fit))
    }

    pub fn effects(&self, live: &Live) -> Settings {
        let trails = self.role(live, "pointer").and_then(Json::as_array);
        let has = |name: &str| trails.is_some_and(|trails| trails.iter().any(|one| one == name));
        let number = |role: &str, usual: f32| {
            let number = self.role(live, role).and_then(Json::as_f64);
            number.map_or(usual, |number| number as f32)
        };
        let falling = self.role(live, "falling").and_then(Json::as_str);
        let usual = Settings::default();
        Settings {
            ripples: has("ripples"),
            gas: has("gas"),
            particles: has("particles"),
            falling: falling.and_then(Falling::named).unwrap_or_default(),
            amount: number("amount", usual.amount),
            wind: number("wind", usual.wind),
        }
    }

    pub fn view<'a>(&'a self, field: &Field, card: &'a Card) -> Option<&'a View> {
        let chosen = self.marked.get(&format!("{} view", field.id));
        let mut views = card.views.iter();
        let chosen = chosen.and_then(|value| views.find(|view| view.value == *value));
        chosen.or(card.views.first())
    }

    pub fn offers(&self, field: &Field) -> Vec<&Path> {
        let Kind::File {
            endings,
            offers: true,
            ..
        } = &field.kind
        else {
            return Vec::new();
        };
        let fits = |path: &Path| {
            let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
            endings.iter().any(|known| *known.as_str() == *ending)
        };
        let own = self.description.fields().map(|(_, field)| field);
        let own = own.filter(|field| matches!(field.kind, Kind::File { offers: true, .. }));
        let own = own.filter_map(|field| match &field.kind {
            Kind::File { picture, .. } => picture.as_deref(),
            _ => None,
        });
        let mut offers: Vec<&Path> = Vec::new();
        for path in own.chain(self.offers.iter().map(PathBuf::as_path)) {
            if fits(path) && !offers.contains(&path) {
                offers.push(path);
            }
        }
        offers.truncate(OFFERS);
        let chosen = self.changes.get(&field.id).and_then(Json::as_str);
        if let Some(chosen) = chosen.map(Path::new)
            && !offers.contains(&chosen)
        {
            offers.truncate(OFFERS - 1);
            offers.push(chosen);
        }
        offers
    }

    fn all_pictures(&self) -> BTreeSet<Small> {
        let mut all = BTreeSet::new();
        for bars in self
            .description
            .pages
            .iter()
            .filter_map(|page| page.bars.as_ref())
        {
            let screens = bars.screens.iter().filter(|screen| !screen.away);
            let backs = screens.filter_map(|one| self.backdrop(&bars.live, &one.monitor));
            all.extend(backs.map(|(path, _)| (path, Shape::Small)));
            let is_live = |page: &Page| page.strip.is_some();
            if self.description.pages.iter().any(is_live)
                && let Some(main) = Table::of(self, bars).chief()
                && let Some((path, _)) = self.backdrop(&bars.live, &main.monitor)
            {
                all.insert((path, Shape::Broad));
            }
        }
        for (_, field) in self.description.fields() {
            all.extend(self.picture(field).map(|path| (path, shape_of(field))));
            let offers = self.offers(field).into_iter();
            all.extend(offers.map(|path| (path.to_owned(), Shape::Slot)));
            if let Kind::File {
                chooser: Some(_), ..
            } = &field.kind
            {
                all.extend(self.present(field).map(|path| (path, Shape::Wide)));
            }
            if let Kind::Monitors {
                monitors,
                live: Some(live),
                ..
            } = &field.kind
            {
                let backs = monitors.iter();
                all.extend(
                    backs.filter_map(|one| Some((self.backdrop(live, one)?.0, Shape::Small))),
                );
                all.extend(
                    self.role_picture(live, "face")
                        .map(|path| (path, Shape::Round)),
                );
            }
            if let Kind::Windows { live } = &field.kind {
                all.extend(
                    self.role_picture(live, "picture")
                        .map(|path| (path, Shape::Small)),
                );
            }
        }
        all
    }

    pub fn is_shown(&self, field: &Field) -> bool {
        field.when.as_ref().is_none_or(|when| !when.hides) || self.is_usable(field)
    }

    pub fn is_of_another_monitor(&self, field: &Field) -> bool {
        self.monitor_of(&field.id)
            .is_some_and(|(desk, monitor)| self.mark(desk) != Some(monitor))
    }

    fn monitor_of(&self, id: &str) -> Option<(&Field, &str)> {
        self.description.fields().find_map(|(_, field)| {
            let Kind::Monitors {
                monitors,
                fixed: true,
                ..
            } = &field.kind
            else {
                return None;
            };
            let mut monitors = monitors.iter();
            let monitor = monitors.find(|one| one.opens.as_deref() == Some(id))?;
            Some((field, monitor.name.as_str()))
        })
    }

    pub fn wanted(&self) -> Changes {
        let is_wanted = |id: &str| {
            let field = self.description.field(id);
            field.is_none_or(|field| self.is_usable(field))
        };
        let changes = self.changes.iter().filter(|(id, _)| is_wanted(id));
        changes
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect()
    }

    fn picture(&self, field: &Field) -> Option<PathBuf> {
        let Kind::File { picture, .. } = &field.kind else {
            return None;
        };
        match self.changes.get(&field.id) {
            Some(changed) => changed.as_str().map(PathBuf::from),
            None => picture.clone(),
        }
    }

    fn leave_to(&mut self, action: &str) {
        let fields = self.description.fields().map(|(_, field)| field);
        let chosen = fields.filter(
            |field| matches!(&field.kind, Kind::File { chooser: Some(id), .. } if id == action),
        );
        let ids: Vec<String> = chosen.map(|field| field.id.clone()).collect();
        for id in ids {
            self.changes.remove(&id);
        }
    }

    pub(crate) fn set(&mut self, id: &str, value: Json) {
        let Some(field) = self.description.field(id) else {
            return;
        };
        if !same(&value, self.value(field)) {
            for follower in self.pictures.follows(id) {
                self.changes.remove(follower);
            }
        }
        if same(&value, &field.value) {
            self.changes.remove(id);
        } else if same(&value, &field.usual) {
            self.changes.insert(id.to_owned(), Json::Null);
        } else {
            self.changes.insert(id.to_owned(), value);
        }
    }

    pub fn mark<'a>(&'a self, field: &'a Field) -> Option<&'a str> {
        let Kind::Monitors { monitors, .. } = &field.kind else {
            return None;
        };
        let is_there = |name: &&str| monitors.iter().any(|monitor| monitor.name == **name);
        let marked = self.marked.get(&field.id).map(String::as_str);
        marked
            .filter(is_there)
            .or_else(|| self.main(field))
            .or_else(|| monitors.first().map(|monitor| monitor.name.as_str()))
    }

    pub fn main<'a>(&'a self, field: &'a Field) -> Option<&'a str> {
        let Kind::Monitors { monitors, main, .. } = &field.kind else {
            return None;
        };
        let chosen = main.as_deref().and_then(|id| self.description.field(id));
        let chosen = chosen.and_then(|field| self.value(field).as_str());
        let known = monitors
            .iter()
            .find(|one| Some(one.name.as_str()) == chosen);
        let known = known.or_else(|| monitors.iter().find(|one| one.main));
        known.map(|monitor| monitor.name.as_str())
    }

    fn main_item<'a>(&'a self, page: &'a Page) -> Option<&'a Item> {
        let desk = self.description.field(page.picker.as_deref()?)?;
        let Kind::Monitors { monitors, .. } = &desk.kind else {
            return None;
        };
        let main = self.main(desk)?;
        let monitor = monitors.iter().find(|monitor| monitor.name == main)?;
        page.item(monitor.opens.as_deref()?)
    }

    fn shift(&mut self, id: &str, towards: Towards) {
        let Some(field) = self.description.field(id) else {
            return;
        };
        let Some(name) = self.mark(field) else {
            return;
        };
        let mut rows = desk::rows(self.value(field));
        desk::shift(&mut rows, name, towards);
        self.set(id, rows.into());
    }
}

impl Form {
    fn new(field: String) -> Self {
        Self {
            field,
            ..Self::default()
        }
    }

    pub fn word<'a>(&'a self, input: &'a Input) -> &'a str {
        self.words.get(&input.id).unwrap_or(&input.value)
    }

    pub fn is_usable(&self, inputs: &[Input], input: &Input) -> bool {
        let Some(when) = &input.when else {
            return true;
        };
        let other = inputs.iter().find(|other| other.id == when.id);
        other.is_none_or(|other| when.fits(self.word(other)))
    }

    pub fn can_send(&self, inputs: &[Input]) -> bool {
        let is_right = |input: &Input| {
            let is_asked = matches!(input.kind, Typed::File { .. });
            is_asked || !self.is_usable(inputs, input) || input.accepts(self.word(input))
        };
        !self.is_sent && inputs.iter().all(is_right)
    }

    fn filled(&self, inputs: &[Input]) -> Json {
        let used = inputs.iter().filter(|input| self.is_usable(inputs, input));
        let words = used.map(|input| (input.id.clone(), self.word(input).into()));
        Json::Object(words.collect())
    }
}

pub fn press(button: &Button, form: Option<&str>) -> Option<Message> {
    if button.disabled {
        return None;
    }
    if let Some(sets) = &button.sets {
        return Some(Message::Set(sets.id.clone(), sets.value.as_str().into()));
    }
    Some(match (&button.opens, form) {
        (Some(id), _) => Message::Go(id.clone()),
        (None, Some(field)) if button.sends => Message::Send(field.to_owned()),
        _ => Message::Run(button.id.clone()),
    })
}

fn leads(options: &[Choice]) -> Vec<&Choice> {
    let mut leads: Vec<&Choice> = Vec::new();
    for option in options {
        if leads.iter().all(|lead| lead.group != option.group) {
            leads.push(option);
        }
    }
    leads
}

fn closes(field: &Field) -> bool {
    let Kind::Form { buttons, .. } = &field.kind else {
        return false;
    };
    buttons.iter().any(|button| button.sends && button.closes)
}

fn only_form(item: &Item) -> Option<&Field> {
    let mut fields = item.groups().flat_map(|group| &group.fields);
    let first = fields.next()?;
    let is_form = matches!(first.kind, Kind::Form { .. });
    (item.adds && is_form && fields.next().is_none()).then_some(first)
}

fn ends_recording(message: &Message) -> bool {
    !matches!(
        message,
        Message::Act(_)
            | Message::Applied(..)
            | Message::Changed
            | Message::Described(..)
            | Message::Dim(_)
            | Message::Drawn(..)
            | Message::Fade(_)
            | Message::Fonts(_)
            | Message::Icons(..)
            | Message::Listed(_)
            | Message::Opened(_)
            | Message::Own(own::Act::Said(..))
            | Message::Painted(_)
            | Message::Point(_)
            | Message::Ran(..)
            | Message::Record(..)
            | Message::Recorded(..)
            | Message::Rolled
            | Message::Scaled(_)
            | Message::Scrolled(_)
            | Message::Seen(_)
            | Message::Sent(..)
            | Message::Stopped
            | Message::Thumbnail(..)
            | Message::Uncopy(_)
            | Message::Unpoint(_)
            | Message::Used(..)
            | Message::Waited
            | Message::Want(..)
            | Message::Worn(_)
    )
}

fn inputs(field: &Field) -> &[Input] {
    match &field.kind {
        Kind::Form { inputs, .. } => inputs,
        _ => &[],
    }
}

impl Section {
    fn arrange(&mut self, act: &strip::Act) -> Option<(Changes, String)> {
        let strip = self.shown_page().and_then(|page| page.strip.clone())?;
        strip::act(self.open_mut()?, &strip, act)
    }

    fn put(&mut self, act: &bars::Act) -> Option<(Changes, String)> {
        let bars = self.shown_page().and_then(|page| page.bars.clone())?;
        bars::act(self.open_mut()?, &bars, act)
    }

    fn swap_in(&mut self, mut values: Changes) -> Option<(Changes, Changes)> {
        let open = self.open()?;
        let now = |id: &str| Some(open.value(open.description.field(id)?).clone());
        values.retain(|id, value| now(id).is_some_and(|now| !same(&now, value)));
        let old = values.keys().filter_map(|id| Some((id.clone(), now(id)?)));
        let old: Changes = old.collect();
        (!values.is_empty()).then_some((values, old))
    }

    fn keep(&mut self, before: Changes, field: Option<String>) {
        let has_undo = self.shown_page().is_some_and(has_undo);
        let is_new = self.open().is_some_and(|open| open.changes != before);
        if !has_undo || !is_new {
            return;
        }
        if field.is_none() || self.touched != field || self.before.is_none() {
            self.before = Some(Before::Waiting(before));
        }
        self.touched = field;
        self.said = None;
    }

    pub fn can_undo(&self) -> bool {
        self.before.is_some()
    }

    pub fn acted(&self) -> Option<&str> {
        self.acted.as_deref()
    }

    fn undo(&mut self) -> Option<Changes> {
        let before = self.before.take();
        let (before, open) = (before?, self.open_mut()?);
        let saved = match before {
            Before::Waiting(changes) => {
                open.changes = changes;
                None
            }
            Before::Saved(values) => Some(values),
        };
        self.said = Some(tr!("Undone.").to_owned());
        self.notice = None;
        saved
    }

    fn forget(&mut self) {
        self.before = None;
        self.touched = None;
        self.said = None;
    }

    fn new() -> Self {
        Self {
            state: State::Loading,
            page: 0,
            saving: false,
            notice: None,
            items: BTreeMap::new(),
            tabs: BTreeMap::new(),
            form: None,
            said: None,
            bench: Bench::default(),
            follows: false,
            before: None,
            acted: None,
            uses: 0,
            touched: None,
            index: Vec::new(),
            turn: 0,
            sent: 0,
            is_asked: false,
            asks_again: false,
        }
    }

    pub fn open(&self) -> Option<&Open> {
        match &self.state {
            State::Open(open) => Some(open),
            State::Loading | State::Broken(_) => None,
        }
    }

    fn open_mut(&mut self) -> Option<&mut Open> {
        match &mut self.state {
            State::Open(open) if !self.saving => Some(open),
            _ => None,
        }
    }

    pub fn has_changes(&self) -> bool {
        self.open().is_some_and(|open| !open.changes.is_empty())
    }

    pub fn has_changes_on(&self, page: usize) -> bool {
        let page = self
            .open()
            .and_then(|open| Some((open, open.description.pages.get(page)?)));
        page.is_some_and(|(open, page)| {
            let mut fields = page.fields();
            fields.any(|field| open.changes.contains_key(&field.id))
        })
    }

    fn shown_page(&self) -> Option<&Page> {
        self.open()?.description.pages.get(self.page)
    }

    pub fn item(&self) -> Option<&Item> {
        let page = self.shown_page()?;
        let chosen = self.items.get(&page.title);
        chosen
            .and_then(|id| page.item(id))
            .or_else(|| self.open()?.main_item(page))
            .or_else(|| first_item(page))
    }

    pub fn tab<'a>(&'a self, item: &'a Item) -> Option<&'a Tab> {
        let chosen = self.tabs.get(&item.id);
        let chosen = chosen.and_then(|title| item.tabs.iter().find(|tab| tab.title == *title));
        chosen.or(item.tabs.first())
    }

    fn show(&mut self, id: &str) {
        self.form = None;
        let Some(open) = self.open() else {
            return;
        };
        let pages = &open.description.pages;
        let page = pages
            .iter()
            .position(|page| page.fields().any(|field| field.id == id));
        let Some(at) = page else {
            return;
        };
        let title = pages[at].title.clone();
        let item = pages[at].items.iter().find(|item| item.holds(id));
        let item = item.map(|item| {
            let tab = item.tabs.iter().find(|tab| tab.holds(id));
            (item.id.clone(), tab.map(|tab| tab.title.clone()))
        });
        self.page = at;
        let marks = self.open().and_then(|open| open.monitor_of(id));
        let marks = marks.map(|(desk, monitor)| (desk.id.clone(), monitor.to_owned()));
        if let State::Open(open) = &mut self.state {
            open.marked.extend(marks);
        }
        if let Some((item, tab)) = item {
            self.tabs
                .extend(tab.into_iter().map(|tab| (item.clone(), tab)));
            self.items.insert(title, item);
        }
        self.open_only_form();
    }

    fn is_at_once(&self, id: &str) -> bool {
        let field = self.open().and_then(|open| open.description.field(id));
        field.is_some_and(|field| field.at_once)
    }

    pub fn form_of(&self, field: &str) -> Option<&Form> {
        self.form.as_ref().filter(|form| form.field == field)
    }

    fn go(&mut self, id: &str) -> Task<Message> {
        self.form = None;
        self.forget();
        let page = self.shown_page();
        let page = page.filter(|page| page.item(id).is_some());
        if let Some(title) = page.map(|page| page.title.clone()) {
            self.items.insert(title, id.to_owned());
            self.mark_item();
            return reveal(page_id(), details_id());
        }
        self.show(id);
        let field = self.open().and_then(|open| open.description.field(id));
        if field.is_some_and(|field| matches!(field.kind, Kind::Form { .. })) {
            self.form = Some(Form::new(id.to_owned()));
        }
        reveal(page_id(), field_id(id))
    }

    pub fn is_alone(&self, form: &str) -> bool {
        let only = self.item().and_then(only_form);
        only.is_some_and(|only| only.id == form)
    }

    fn open_only_form(&mut self) {
        let form = self.item().and_then(only_form).map(|form| form.id.clone());
        if let Some(form) = form.filter(|_| self.form.is_none()) {
            self.form = Some(Form::new(form));
        }
    }

    fn mark_item(&mut self) {
        self.open_only_form();
        let Some(item) = self.item().map(|item| item.id.clone()) else {
            return;
        };
        let Some(page) = self.shown_page() else {
            return;
        };
        let marks: Vec<(String, String)> = page
            .fields()
            .filter_map(|field| {
                let Kind::Monitors { monitors, .. } = &field.kind else {
                    return None;
                };
                let monitor = monitors
                    .iter()
                    .find(|one| one.opens.as_ref() == Some(&item));
                Some((field.id.clone(), monitor?.name.clone()))
            })
            .collect();
        if let State::Open(open) = &mut self.state {
            open.marked.extend(marks);
        }
    }

    fn show_part(&mut self, start: &str) {
        let has = |item: &Item| {
            let mut fields = item.groups().flat_map(|group| &group.fields);
            fields.any(|field| field.id.starts_with(start))
        };
        let Some(open) = self.open() else {
            return;
        };
        let pages = &open.description.pages;
        let page = pages
            .iter()
            .position(|page| page.fields().any(|field| field.id.starts_with(start)));
        let Some(at) = page else {
            return;
        };
        self.page = at;
        if self.item().is_some_and(|item| !has(item))
            && let Some(page) = self.shown_page()
            && let Some(item) = page.items.iter().find(|item| has(item))
        {
            let (title, item) = (page.title.clone(), item.id.clone());
            self.items.insert(title, item);
        }
    }

    fn follow_items(&mut self, new: &Description) {
        for page in new.pages.iter().filter(|page| !page.items.is_empty()) {
            let old = self.open().map(|open| &open.description.pages);
            let old = old.and_then(|pages| pages.iter().find(|one| one.title == page.title));
            let chosen = self.items.get(&page.title);
            let is_there = chosen.is_some_and(|id| page.item(id).is_some());
            let was = old.zip(chosen).and_then(|(old, id)| old.item(id));
            let follows = self.follows && page.own.is_some();
            if is_there && !(follows || was.is_some_and(|was| was.adds)) {
                continue;
            }
            let is_new =
                |item: &&Item| was.is_some() && old.is_some_and(|old| old.item(&item.id).is_none());
            let outer = was.and_then(|was| page.item(was.within.as_ref()?));
            let next = outer.or_else(|| page.items.iter().find(is_new));
            let Some(next) = next.map(|item| item.id.clone()) else {
                if !is_there {
                    self.items.remove(&page.title);
                }
                continue;
            };
            self.items.insert(page.title.clone(), next);
            self.form = None;
            self.follows = false;
        }
    }

    fn aim(&mut self, field: &str) {
        if self.shown_page().is_some_and(|page| page.own.is_some()) {
            let form = self.form.get_or_insert_with(Form::default);
            form.field = field.to_owned();
        }
    }

    fn aim_at(&mut self, input: &str) {
        let field = self.item().and_then(|item| own::form_with(item, input));
        if let Some(field) = field.map(|field| field.id.clone()) {
            self.aim(&field);
        }
    }

    fn own_part(&self) -> Option<&Item> {
        self.shown_page()?.own.as_ref()?;
        self.item()
    }

    pub(crate) fn set_bench(&mut self) {
        let part = self.own_part().map(|item| item.id.as_str());
        if part.unwrap_or_default() != self.bench.part {
            self.bench = Bench::of(part.unwrap_or_default());
        }
    }
}

fn first_item(page: &Page) -> Option<&Item> {
    let mut listed = page.items.iter().filter(|item| item.within.is_none());
    let on = listed.clone().find(|item| item.on);
    on.or_else(|| listed.next())
}

async fn pause(time: Duration) {
    tokio::time::sleep(time).await;
}

fn starts_in(open: &Open, id: &str) -> Option<PathBuf> {
    let field = open.description.field(id)?;
    let path = PathBuf::from(open.value(field).as_str()?);
    let is_new = open.changes.contains_key(id);
    is_new.then(|| path.parent().map(PathBuf::from)).flatten()
}

async fn browse(title: String, endings: Vec<String>, folder: Option<PathBuf>) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
    if !endings.is_empty() {
        let capitals = endings.iter().map(|ending| ending.to_uppercase());
        let all: Vec<String> = endings.iter().cloned().chain(capitals).collect();
        dialog = dialog.add_filter(tr!("Files that can be used"), &all);
    }
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    let file = dialog.pick_file().await?;
    Some(file.path().to_owned())
}

impl App {
    pub fn new(palette: Palette, wanted: Option<String>) -> Self {
        Self {
            palette,
            wanted,
            side: view::side(),
            ..Self::default()
        }
    }

    pub fn at(mut self, goal: Option<String>) -> Self {
        self.goal = goal;
        self
    }

    pub fn start(
        palette: Palette,
        wanted: Option<String>,
        goal: Option<String>,
    ) -> (Self, Task<Message>) {
        let app = Self::new(palette, wanted).at(goal);
        (
            app,
            Task::perform(
                async { bus::list(bus::session().await?, &folders()).await },
                Message::Listed,
            ),
        )
    }

    pub fn section(&self) -> Option<&Section> {
        self.sections.get(&self.chosen)
    }

    pub fn programs(&self) -> impl Iterator<Item = (usize, &Registration, &Section)> {
        self.places.iter().enumerate().map_while(|(at, place)| {
            let section = self.sections.get(&at)?;
            let is_read = !matches!(section.state, State::Loading);
            (is_read || self.is_ready).then_some((at, place, section))
        })
    }

    pub fn is_tabbed(&self, at: usize) -> bool {
        let is_large = self
            .places
            .get(at)
            .is_some_and(|place| LARGE.contains(&place.id.as_str()));
        let open = self.sections.get(&at).and_then(Section::open);
        let pages = open.map_or(0, |open| open.description.pages.len());
        !is_large && pages <= MOST_TABS
    }

    pub fn tabs(&self) -> Range<usize> {
        let section = self.section();
        let open = section.and_then(|section| Some((section.page, section.open()?)));
        let Some((page, open)) = open else {
            return 0..0;
        };
        if self.is_tabbed(self.chosen) {
            0..open.description.pages.len()
        } else {
            open.description.beside(page)
        }
    }

    fn is_listed(&self) -> bool {
        self.programs().any(|(at, ..)| at == self.chosen)
    }

    fn show_place(&self, was_listed: bool) -> Task<Message> {
        let Some(section) = self.section().filter(|_| !was_listed && self.is_listed()) else {
            return Task::none();
        };
        let line = if self.is_tabbed(self.chosen) {
            of_place(self.chosen)
        } else {
            let tabs = section
                .open()
                .map(|open| open.description.beside(section.page));
            of_page(self.chosen, tabs.map_or(section.page, |tabs| tabs.start))
        };
        show(line.into())
    }

    pub fn is_copied(&self, field: &str) -> bool {
        self.copied.as_ref().is_some_and(|(id, _)| id == field)
    }

    pub fn is_lit(&self, field: &str) -> bool {
        let lit = self.lit.as_ref();
        lit.is_some_and(|lit| lit.place == self.chosen && lit.field == field)
    }

    pub fn has_news(&self) -> bool {
        let mut others = self.sections.iter().filter(|(at, _)| **at != self.chosen);
        !self.mistakes.is_empty() || others.any(|(_, section)| section.has_changes())
    }

    pub fn unread(&self) -> Vec<&str> {
        let is_broken = |at: &usize| {
            let section = self.sections.get(at);
            section.is_some_and(|section| matches!(section.state, State::Broken(_)))
        };
        let places = self.places.iter().enumerate();
        places
            .filter(|(at, _)| is_broken(at))
            .map(|(_, place)| place.name.as_str())
            .collect()
    }

    pub fn is_reading(&self) -> bool {
        let is_loading = |at: usize| {
            let section = self.sections.get(&at);
            section.is_none_or(|section| matches!(section.state, State::Loading))
        };
        (0..self.places.len()).any(is_loading)
    }

    fn seek(&mut self) {
        let places = self.places.iter().enumerate().filter_map(|(at, place)| {
            let section = self.sections.get(&at)?;
            Some((at, place.name.as_str(), section.index.as_slice()))
        });
        let hits = search::find(places, &self.search.words);
        let search = &mut self.search;
        let marked = search.hits.get(search.marked).filter(|_| search.marked > 0);
        let marked = marked.and_then(|old| {
            let is_the_same = |hit: &Hit| hit.place == old.place && hit.id == old.id;
            hits.iter().position(is_the_same)
        });
        search.marked = marked.unwrap_or(0);
        search.hits = hits;
    }

    fn write(&mut self, words: String) -> Task<Message> {
        self.search = Search {
            words,
            ..Search::default()
        };
        self.seek();
        if self.search.is_on() {
            self.shows_menu = false;
            self.fold();
        }
        scroll_to(hits_id(), TOP)
    }

    pub(crate) fn fold(&mut self) {
        if let Some(State::Open(open)) = self
            .sections
            .get_mut(&self.chosen)
            .map(|section| &mut section.state)
        {
            open.list = None;
        }
    }

    fn step(&mut self, far: isize) -> Task<Message> {
        let search = &mut self.search;
        let last = search.hits.len().saturating_sub(1);
        search.marked = search.marked.saturating_add_signed(far).min(last);
        keep_in_view(hits_id(), search.marked as f32 * HIT, HIT).map(Message::Seen)
    }

    fn jump(&mut self, hit: &Hit) -> Task<Message> {
        self.search = Search::default();
        self.shows_menu = false;
        self.jumps += 1;
        let turn = self.jumps;
        self.lit = Some(Lit {
            place: hit.place,
            field: hit.id.clone(),
            turn,
        });
        if let Some(section) = self.sections.get_mut(&hit.place) {
            section.show(&hit.id);
        }
        let choose = self.choose(hit.place);
        Task::batch([
            focus(self.land(&hit.id)),
            choose,
            reveal(page_id(), field_id(&hit.id)),
            Task::perform(pause(LIT), move |()| Message::Dim(turn)),
        ])
    }

    fn reach(&mut self) -> Task<Message> {
        let guest = self.guest.take().map(|bus| format!("{bus}/"));
        let section = self.sections.get_mut(&self.chosen);
        let Some(goal) = self.goal.take() else {
            if let (Some(section), Some(guest)) = (section, guest) {
                section.show_part(&guest);
            }
            return Task::none();
        };
        let goals = [
            guest.map(|guest| format!("{guest}{goal}")),
            Some(goal.clone()),
        ];
        let goals: Vec<String> = goals.into_iter().flatten().collect();
        let found = section.and_then(|section| {
            let fields = section.open()?.description.fields();
            let ids: Vec<&str> = fields.map(|(_, field)| field.id.as_str()).collect();
            let (id, is_exact, inside) = goals.iter().find_map(|goal| {
                let inside = format!("{goal}.");
                let exact = ids.iter().find(|id| *id == goal);
                let id = exact.or_else(|| ids.iter().find(|id| id.starts_with(&inside)))?;
                Some(((*id).to_owned(), exact.is_some(), inside))
            })?;
            if is_exact {
                section.show(&id);
            } else {
                section.show_part(&inside);
            }
            Some((id, is_exact))
        });
        match found {
            Some((id, true)) => reveal(page_id(), field_id(&id)),
            Some(_) => Task::none(),
            None => {
                self.mistakes.push(tr!("{} has no settings here", goal));
                Task::none()
            }
        }
    }

    fn choose(&mut self, at: usize) -> Task<Message> {
        self.chosen = at;
        let section = self.sections.get(&at);
        if section.is_some_and(|section| matches!(section.state, State::Loading)) {
            return Task::none();
        }
        Task::batch([
            self.load_fonts(at),
            self.load_icons(at),
            self.thumbnails(at),
            self.refresh(at),
        ])
    }

    fn load(&mut self, at: usize) -> Task<Message> {
        let Some(place) = self.places.get(at).cloned() else {
            return Task::none();
        };
        let section = self.sections.entry(at).or_insert_with(Section::new);
        if section.is_asked {
            section.asks_again = true;
            return Task::none();
        }
        section.turn += 1;
        section.is_asked = true;
        let turn = section.turn;
        Task::perform(
            async move { bus::describe_place(bus::session().await?, &place).await },
            move |described| Message::Described(at, turn, Box::new(described)),
        )
    }

    fn load_icons(&mut self, at: usize) -> Task<Message> {
        let Some(State::Open(open)) = self.sections.get_mut(&at).map(|section| &mut section.state)
        else {
            return Task::none();
        };
        let mut wanted: Vec<PathBuf> = Vec::new();
        for (_, field) in open.description.fields() {
            let (Kind::List { options, .. } | Kind::Choice { options, .. }) = &field.kind else {
                continue;
            };
            let is_open = open
                .list
                .as_ref()
                .is_some_and(|list| list.field == field.id);
            let items = open.items(field);
            let value = open.value(field).as_str();
            let is_shown = |option: &&Choice| {
                let option = option.value.as_str();
                is_open || items.contains(&option) || value == Some(option)
            };
            let shown = options.iter().filter(is_shown);
            wanted.extend(shown.filter_map(|option| option.picture.clone()));
        }
        wanted.retain(|path| !open.icons.contains_key(path));
        if wanted.is_empty() {
            return Task::none();
        }
        for path in &wanted {
            open.icons.insert(path.clone(), None);
        }
        Task::perform(thumbnail::icons(wanted), move |icons| {
            Message::Icons(at, icons)
        })
    }

    fn load_fonts(&self, at: usize) -> Task<Message> {
        let open = self.sections.get(&at).and_then(Section::open);
        let has_fonts = open.is_some_and(|open| {
            let mut fields = open.description.fields();
            fields.any(|(_, field)| matches!(field.kind, Kind::Font { .. }))
        });
        if has_fonts {
            Task::perform(Fonts::load(), |fonts| Message::Fonts(Arc::new(fonts)))
        } else {
            Task::none()
        }
    }

    fn refresh(&mut self, at: usize) -> Task<Message> {
        let is_free = self.sections.get(&at).is_none_or(|section| !section.saving);
        if is_free { self.load(at) } else { Task::none() }
    }

    fn pictures_of_others(&self, at: usize) -> Vec<PathBuf> {
        let others = self.sections.iter().filter(|(other, _)| **other != at);
        let open = others.filter_map(|(_, section)| section.open());
        let fields = open.flat_map(|open| open.description.fields());
        let pictures = fields.filter_map(|(_, field)| match &field.kind {
            Kind::File {
                picture,
                round: false,
                ..
            } => picture.clone(),
            _ => None,
        });
        pictures.collect()
    }

    fn thumbnails(&mut self, at: usize) -> Task<Message> {
        let offers = self.pictures_of_others(at);
        let Some(State::Open(open)) = self.sections.get_mut(&at).map(|section| &mut section.state)
        else {
            return Task::none();
        };
        open.offers.clone_from(&offers);
        let wanted = open.all_pictures();
        open.thumbnails.retain(|small, _| wanted.contains(small));
        let mut tasks = Vec::new();
        for small in wanted {
            let known = open.thumbnails.entry(small.clone()).or_default();
            if known.1 {
                continue;
            }
            known.1 = true;
            let (path, shape) = small.clone();
            tasks.push(Task::perform(thumbnail::load(path, shape), move |handle| {
                Message::Thumbnail(at, small.clone(), handle)
            }));
        }
        Task::batch(tasks)
    }

    pub fn style(&self, theme: &Theme) -> Style {
        let mut style = theme::default(theme);
        let red = &mut style.background_color.r;
        let shade = f32::from(self.turns) * SHADE;
        *red += if *red > 0.5 { -shade } else { shade };
        style
    }

    pub(crate) fn turn(&mut self) {
        self.turns = self.turns.wrapping_add(1);
    }

    pub fn is_recording(&self, field: &str, input: Option<&str>) -> bool {
        self.recording.as_ref().is_some_and(|one| {
            one.place == self.chosen && one.field == field && one.input.as_deref() == input
        })
    }

    fn stop_recording(&mut self) -> Task<Message> {
        let Some(one) = self.recording.take() else {
            return Task::none();
        };
        let Some(place) = self.places.get(one.place).cloned() else {
            return Task::none();
        };
        Task::perform(
            async move { bus::stop_in_place(&place, &one.field).await },
            |_| Message::Stopped,
        )
    }

    fn record(&mut self, field: String, input: Option<String>) -> Task<Message> {
        let was_on = self.is_recording(&field, input.as_deref());
        if was_on {
            return self.stop_recording();
        }
        let Some(place) = self.places.get(self.chosen).cloned() else {
            return Task::none();
        };
        self.records += 1;
        let turn = self.records;
        self.recording = Some(Recording {
            place: self.chosen,
            field: field.clone(),
            input,
            turn,
        });
        Task::perform(
            async move { bus::record_in_place(&place, &field).await },
            move |keys| Message::Recorded(turn, keys),
        )
    }

    fn recorded(&mut self, turn: u64, keys: Result<Option<String>, String>) -> Task<Message> {
        let Some(one) = self.recording.take_if(|one| one.turn == turn) else {
            return Task::none();
        };
        if one.place != self.chosen {
            return Task::none();
        }
        let section = self.sections.get_mut(&one.place);
        match (keys, one.input, section) {
            (Ok(Some(keys)), None, _) => self.edit(Message::Set(one.field, keys.into())),
            (Ok(Some(keys)), Some(input), Some(section)) => {
                if section.form_of(&one.field).is_some() {
                    return self.edit(Message::Type(input, keys));
                }
                Task::none()
            }
            (Err(error), _, Some(section)) => {
                section.notice = Some(Notice::Failed(error));
                Task::none()
            }
            _ => Task::none(),
        }
    }

    pub(crate) fn obey(&mut self, message: Message) -> Task<Message> {
        if !ends_recording(&message) || self.recording.is_none() {
            return self.carry_out(message);
        }
        let stop = self.stop_recording();
        Task::batch([stop, self.carry_out(message)])
    }

    fn carry_out(&mut self, message: Message) -> Task<Message> {
        self.turn();
        let at = self.chosen;
        match message {
            Message::Rolled | Message::Stopped => {}
            Message::Record(field, input) => return self.record(field, input),
            Message::Recorded(turn, keys) => return self.recorded(turn, keys),
            Message::Listed(Ok(listed)) => {
                self.listed = true;
                self.places = listed.places;
                self.mistakes = listed.mistakes;
                let wanted = self.wanted.take();
                let position = |id: &str| {
                    let is_here = |place: &Registration| {
                        place.id == id || place.guests.iter().any(|guest| guest.id == id)
                    };
                    self.places.iter().position(is_here)
                };
                let place = wanted.as_deref().and_then(position);
                let first = position(FIRST).unwrap_or(0);
                if wanted.is_some() && place.is_none() {
                    let wanted = wanted.as_deref().unwrap_or_default();
                    self.mistakes.push(tr!("{} has no settings here", wanted));
                }
                self.chosen = place.unwrap_or(first);
                let guests = self.places.get(self.chosen).map(|place| &place.guests);
                let guest = guests.into_iter().flatten();
                let mut guest = guest.filter(|guest| Some(&guest.id) == wanted.as_ref());
                self.guest = guest.next().map(|guest| guest.bus.clone());
                let others = (0..self.places.len()).filter(|at| *at != self.chosen);
                let order: Vec<usize> = std::iter::once(self.chosen).chain(others).collect();
                let mut tasks: Vec<_> = order.into_iter().map(|at| self.load(at)).collect();
                tasks.push(Task::perform(pause(WAIT), |()| Message::Waited));
                return Task::batch(tasks);
            }
            Message::Listed(Err(error)) => {
                self.listed = true;
                self.problem = Some(error);
            }
            Message::Choose(at) => {
                self.search = Search::default();
                self.shows_menu = false;
                let top = if at == self.chosen {
                    Task::none()
                } else {
                    scroll_to(page_id(), TOP)
                };
                return Task::batch([top, self.choose(at)]);
            }
            Message::Page(place, page) => {
                self.fold();
                self.search = Search::default();
                self.shows_menu = false;
                let Some(section) = self.sections.get_mut(&place) else {
                    return Task::none();
                };
                let is_other = place != at;
                if !is_other && section.page == page {
                    return Task::none();
                }
                section.page = page;
                section.forget();
                section.form = None;
                section.mark_item();
                let choose = if is_other {
                    self.choose(place)
                } else {
                    Task::none()
                };
                return Task::batch([scroll_to(page_id(), TOP), choose]);
            }
            Message::Copy(id, words) => {
                self.copies += 1;
                let turn = self.copies;
                self.copied = Some((id, turn));
                return Task::batch([
                    iced::clipboard::write(words),
                    Task::perform(pause(COPIED), move |()| Message::Uncopy(turn)),
                ]);
            }
            Message::Uncopy(turn) => {
                self.copied.take_if(|(_, last)| *last == turn);
            }
            Message::Menu => {
                self.shows_menu = !self.shows_menu;
                self.search = Search::default();
                self.fold();
            }
            Message::Find => {
                self.fold();
                return Task::batch([focus(find_id()), select_all(find_id())]);
            }
            Message::Leave => {
                self.shows_menu = false;
                self.search = Search::default();
            }
            Message::Seek(words) => return self.write(words),
            Message::Seen(top) => self.search.top = top,
            Message::Move(far) => return self.step(far),
            Message::Enter => {
                if let Some(hit) = self.search.hits.get(self.search.marked).cloned() {
                    self.light_ring();
                    return self.jump(&hit);
                }
            }
            Message::Jump(at) => {
                if let Some(hit) = self.search.hits.get(at).cloned() {
                    return self.jump(&hit);
                }
            }
            Message::Dim(turn) => {
                self.lit.take_if(|lit| lit.turn == turn);
            }
            Message::Fade(at) => {
                if let Some(section) = self.sections.get_mut(&at) {
                    section.notice.take_if(|notice| *notice == Notice::Saved);
                }
            }
            Message::Waited => {
                let was_listed = self.is_listed();
                self.is_ready = true;
                return self.show_place(was_listed);
            }
            Message::Changed => return self.refresh(at),
            Message::Painted(palette) => {
                if self.palette != palette {
                    self.palette = palette;
                    return Task::perform(pause(SETTLED), |()| Message::Changed);
                }
            }
            Message::Worn(family) => {
                if let Some(name) = family.as_deref().filter(|_| self.worn != family) {
                    fonts::wear(name);
                    self.side = view::side();
                    self.worn = family;
                }
            }
            Message::Reload => {
                self.sections.remove(&at);
                return self.load(at);
            }
            Message::Described(at, turn, described) => {
                let was_listed = self.is_listed();
                let Some(section) = self.sections.get_mut(&at) else {
                    return Task::none();
                };
                if section.turn != turn {
                    return Task::none();
                }
                let is_old = section.is_asked && turn <= section.sent;
                section.is_asked = false;
                if section.saving {
                    return Task::none();
                }
                let again = if std::mem::take(&mut section.asks_again) || is_old {
                    self.load(at)
                } else {
                    Task::none()
                };
                if is_old {
                    return again;
                }
                let Some(section) = self.sections.get_mut(&at) else {
                    return Task::none();
                };
                if let Ok(description) = described.as_ref() {
                    section.follow_items(description);
                }
                let is_first = self.places.get(at).is_some_and(|place| place.id == FIRST);
                let shown = section.shown_page();
                let shown = shown.map(|page| (page.title.clone(), page.under.clone()));
                let first = (is_first && section.page == 0).then(|| tr!("Appearance"));
                section.index.clear();
                section.state = match *described {
                    Ok(description) => {
                        section.index = search::index(&description);
                        let mut pages = description.pages.iter();
                        let same = pages.position(|page| match &shown {
                            Some((title, under)) => page.title == *title && page.under == *under,
                            None => first == Some(page.entry()),
                        });
                        let last = description.pages.len().saturating_sub(1);
                        section.page = same.unwrap_or(section.page.min(last));
                        let mut open = Open::new(description);
                        if let Some(old) = section.open() {
                            open.carry(old);
                        }
                        open.fonts = Arc::clone(&self.fonts);
                        State::Open(Box::new(open))
                    }
                    Err(error) => State::Broken(error),
                };
                let field = section.form.as_ref().map(|form| form.field.clone());
                let is_there = |id: &String| {
                    let open = section.open();
                    open.is_some_and(|open| open.description.field(id).is_some())
                };
                if field.is_some_and(|field| !is_there(&field)) {
                    section.form = None;
                }
                section.mark_item();
                self.seek();
                if at != self.chosen {
                    let pictures = self.thumbnails(self.chosen);
                    return Task::batch([again, self.show_place(was_listed), pictures]);
                }
                let reach = Task::batch([again, self.reach(), self.show_place(was_listed)]);
                return Task::batch([
                    reach,
                    self.load_fonts(at),
                    self.load_icons(at),
                    self.thumbnails(at),
                ]);
            }
            Message::Icons(at, icons) => {
                if let Some(State::Open(open)) =
                    self.sections.get_mut(&at).map(|one| &mut one.state)
                {
                    open.icons.extend(icons);
                }
            }
            Message::Fonts(fonts) => {
                for section in self.sections.values_mut() {
                    if let State::Open(open) = &mut section.state {
                        open.fonts = Arc::clone(&fonts);
                    }
                }
                self.fonts = fonts;
            }
            Message::Thumbnail(at, small, handle) => {
                if let Some(State::Open(open)) =
                    self.sections.get_mut(&at).map(|one| &mut one.state)
                    && let Some(place) = open.thumbnails.get_mut(&small)
                {
                    place.0 = handle;
                }
            }
            Message::Browsed(at, id, Some(path)) => {
                if let Some(open) = self.sections.get_mut(&at).and_then(Section::open_mut) {
                    open.set(&id, path.to_string_lossy().into_owned().into());
                }
                return self.thumbnails(at);
            }
            Message::Browsed(_, _, None) => {}
            Message::Applied(at, applied) => {
                let Some(section) = self.sections.get_mut(&at) else {
                    return Task::none();
                };
                section.saving = false;
                match applied {
                    Ok(()) => {
                        if let Some(open) = section.open_mut() {
                            open.changes.clear();
                        }
                        section.forget();
                        section.notice = Some(Notice::Saved);
                        let fade = Task::perform(pause(SAVED), move |()| Message::Fade(at));
                        return Task::batch([self.load(at), fade]);
                    }
                    Err(error) => section.notice = Some(Notice::Failed(error)),
                }
            }
            Message::Ran(at, Err(error)) => {
                if let Some(section) = self.sections.get_mut(&at) {
                    section.notice = Some(Notice::Failed(error));
                }
            }
            Message::Ran(_, Ok(())) => {}
            Message::Used(at, turn, ids, done) => {
                let Some(section) = self.sections.get_mut(&at) else {
                    return Task::none();
                };
                if let State::Open(open) = &mut section.state {
                    for id in &ids {
                        let is_last = open.used.get(id).is_some_and(|used| used.turn == turn);
                        if is_last && done.is_err() {
                            open.used.remove(id);
                        } else if let Some(used) = open.used.get_mut(id).filter(|_| is_last) {
                            used.is_done = true;
                        }
                    }
                }
                match done {
                    Ok(()) => return self.load(at),
                    Err(error) => {
                        section.forget();
                        section.notice = Some(Notice::Failed(error));
                    }
                }
            }
            Message::Sent(at, field, done) => {
                let Some(section) = self.sections.get_mut(&at) else {
                    return Task::none();
                };
                let known = section
                    .open()
                    .and_then(|open| open.description.field(&field));
                let is_over = known.is_some_and(closes);
                let secrets: Vec<String> = known
                    .into_iter()
                    .flat_map(inputs)
                    .filter(|input| input.kind == Typed::Secret)
                    .map(|input| input.id.clone())
                    .collect();
                if let Some(form) = section.form.as_mut().filter(|form| form.field == field) {
                    form.is_sent = false;
                    if done.is_ok() {
                        form.words.retain(|id, _| !secrets.contains(id));
                        form.is_bare = false;
                    }
                }
                let form = section.form.as_mut().filter(|form| form.field == field);
                match (done, form) {
                    (Ok(()), form) if is_over => {
                        section.before = None;
                        section.said = None;
                        if form.is_some() {
                            section.form = None;
                        }
                        section.notice = Some(Notice::Saved);
                        let fade = Task::perform(pause(SAVED), move |()| Message::Fade(at));
                        return Task::batch([self.load(at), fade]);
                    }
                    (Ok(()), _) => return self.load(at),
                    (Err(error), Some(form)) if is_over => form.problem = Some(error),
                    (Err(error), _) => section.notice = Some(Notice::Failed(error)),
                }
            }
            Message::Picked(at, field, Some(path)) => {
                let Some(section) = self.sections.get(&at) else {
                    return Task::none();
                };
                let known = section
                    .open()
                    .and_then(|open| open.description.field(&field));
                let is_file = |input: &&Input| matches!(input.kind, Typed::File { .. });
                let input = known.and_then(|known| inputs(known).iter().find(is_file));
                let Some(input) = input.map(|input| input.id.clone()) else {
                    return Task::none();
                };
                let mut form = Form::new(field);
                form.words
                    .insert(input, path.to_string_lossy().into_owned());
                return self.send(at, form);
            }
            Message::Picked(..) => {}
            Message::Opened(id) => return window::scale_factor(id).map(Message::Scaled),
            Message::Scaled(scale) => self.scale = Some(scale),
            Message::Want(slot, size) => {
                if let Some(State::Open(open)) =
                    self.sections.get_mut(&at).map(|one| &mut one.state)
                {
                    open.pictures.want(slot, size);
                }
            }
            Message::Drawn(at, slot, shown) => {
                if let Some(State::Open(open)) =
                    self.sections.get_mut(&at).map(|one| &mut one.state)
                {
                    open.show(&slot, *shown);
                }
            }
            Message::Point(part) => self.pointed = Some(part),
            Message::Unpoint(part) => {
                if self.pointed.as_ref() == Some(&part) {
                    self.pointed = None;
                }
            }
            message => return self.edit(message),
        }
        Task::none()
    }

    fn put_now(&mut self, at: usize, done: Option<(Changes, String)>) -> Task<Message> {
        let Some(section) = self.sections.get_mut(&at) else {
            return Task::none();
        };
        let Some((values, words)) = done else {
            return Task::none();
        };
        section.said = Some(words).filter(|words| !words.is_empty());
        section.touched = None;
        section.notice = None;
        let Some((values, old)) = section.swap_in(values) else {
            return Task::none();
        };
        section.before = Some(Before::Saved(old));
        self.use_now(at, values)
    }

    fn use_now(&mut self, at: usize, values: Changes) -> Task<Message> {
        let (Some(section), Some(place)) = (self.sections.get_mut(&at), self.places.get(at)) else {
            return Task::none();
        };
        let State::Open(open) = &mut section.state else {
            return Task::none();
        };
        section.uses += 1;
        section.sent = section.turn;
        let turn = section.uses;
        let ids: Vec<String> = values.keys().cloned().collect();
        let mut changes = Changes::new();
        for (id, value) in values {
            let field = open.description.field(&id);
            let is_usual = field.is_some_and(|field| !field.at_once && same(&value, &field.usual));
            let sent = if is_usual { Json::Null } else { value.clone() };
            changes.insert(id.clone(), sent);
            open.changes.remove(&id);
            let used = Used {
                value,
                turn,
                is_done: false,
            };
            open.used.insert(id, used);
        }
        section.notice = None;
        let place = place.clone();
        let send = Task::perform(
            async move { bus::apply_to_place(bus::session().await?, &place, &changes).await },
            move |done| Message::Used(at, turn, ids.clone(), done),
        );
        Task::batch([send, self.load_icons(at), self.thumbnails(at)])
    }

    fn send(&mut self, at: usize, mut form: Form) -> Task<Message> {
        let (Some(section), Some(place)) = (self.sections.get_mut(&at), self.places.get(at)) else {
            return Task::none();
        };
        let field = section
            .open()
            .and_then(|open| open.description.field(&form.field));
        let Some(field) = field else {
            return Task::none();
        };
        let changes = Changes::from([(field.id.clone(), form.filled(inputs(field)))]);
        let (place, id) = (place.clone(), field.id.clone());
        section.acted = bus::guest_of(&place, &id).map(str::to_owned);
        section.sent = section.turn;
        form.is_sent = true;
        form.problem = None;
        section.form = Some(form);
        section.notice = None;
        Task::perform(
            async move { bus::apply_to_place(bus::session().await?, &place, &changes).await },
            move |done| Message::Sent(at, id.clone(), done),
        )
    }

    fn edit(&mut self, message: Message) -> Task<Message> {
        let at = self.chosen;
        let (Some(section), Some(place)) = (self.sections.get_mut(&at), self.places.get(at)) else {
            return Task::none();
        };
        match message {
            Message::Item(id) | Message::Go(id) => {
                let go = section.go(&id);
                self.fold();
                return go;
            }
            Message::Tab(item, tab) => {
                section.tabs.insert(item, tab);
                self.fold();
            }
            Message::Form(field) => {
                let is_open = section.form_of(&field).is_some();
                section.form = (!is_open).then(|| Form::new(field));
                self.fold();
            }
            Message::Type(input, words) => {
                section.aim_at(&input);
                if let Some(form) = section.form.as_mut().filter(|form| !form.is_sent) {
                    form.words.insert(input, words);
                    form.problem = None;
                }
            }
            Message::Bare => {
                if let Some(form) = &mut section.form {
                    form.is_bare = !form.is_bare;
                }
            }
            Message::Send(field) => {
                section.aim(&field);
                let known = section
                    .open()
                    .and_then(|open| open.description.field(&field));
                let all = known.map(inputs).unwrap_or_default();
                let can = |form: &Form| form.can_send(all);
                if !section.form_of(&field).is_some_and(can) {
                    return Task::none();
                }
                let file = all.iter().find_map(|input| match &input.kind {
                    Typed::File { endings } => Some((input.label.clone(), endings.clone())),
                    _ => None,
                });
                if let Some((label, endings)) = file {
                    let chosen = browse(label, endings, None);
                    return Task::perform(chosen, move |path| {
                        Message::Picked(at, field.clone(), path)
                    });
                }
                if let Some(form) = section.form.take() {
                    return self.send(at, form);
                }
            }
            Message::Set(id, value) if id == own::TEST => {
                let percent = value.as_f64().unwrap_or_default().clamp(0.0, 100.0);
                return self.own(own::Act::Test(percent as u8));
            }
            Message::Own(act) => return self.own(act),
            Message::Set(id, value) if section.is_at_once(&id) => {
                return self.use_now(at, Changes::from([(id, value)]));
            }
            Message::Write(id, words) => {
                let open = section.open_mut();
                let Some(value) = open.and_then(|open| open.write(&id, &words)) else {
                    return Task::none();
                };
                return self.edit(Message::Set(id, value));
            }
            Message::Dismiss => section.notice = None,
            Message::Bars(act) => {
                let done = section.put(&act);
                return self.put_now(at, done);
            }
            Message::Strip(act) => {
                let done = section.arrange(&act);
                return self.put_now(at, done);
            }
            Message::Undo => {
                if let Some(values) = section.undo() {
                    return self.use_now(at, values);
                }
            }
            Message::Run(action) => {
                if let Some(item) = section.own_part() {
                    section.follows = action == format!("{}.{}", item.id, own::COPY);
                }
                section.forget();
                section.sent = section.turn;
                section.acted = bus::guest_of(place, &action).map(str::to_owned);
                if let Some(open) = section.open_mut() {
                    open.leave_to(&action);
                }
                let place = place.clone();
                return Task::perform(
                    async move { bus::run_in_place(bus::session().await?, &place, &action).await },
                    move |ran| Message::Ran(at, ran),
                );
            }
            Message::Apply => {
                if let Some(open) = section.open_mut().filter(|open| open.can_apply()) {
                    let (place, changes) = (place.clone(), open.wanted());
                    section.saving = true;
                    section.sent = section.turn;
                    section.notice = None;
                    return Task::perform(
                        async move {
                            bus::apply_to_place(bus::session().await?, &place, &changes).await
                        },
                        move |applied| Message::Applied(at, applied),
                    );
                }
            }
            message => {
                let Some(open) = section.open_mut() else {
                    return Task::none();
                };
                match message {
                    Message::Unfold(id, slot) => {
                        let show = open.unfold(id, slot);
                        return Task::batch([show, self.load_icons(at)]);
                    }
                    Message::Search(words) => return open.search(words),
                    Message::Step(far) => return open.step(far),
                    Message::Scrolled(top) => {
                        if let Some(list) = &mut open.list {
                            list.top = top;
                        }
                        return Task::none();
                    }
                    Message::Fold => {
                        open.list = None;
                        return Task::none();
                    }
                    _ => {}
                }
                if let Some(list) = open.new_list(&message) {
                    return self.put_now(at, Some((Changes::from([list]), String::new())));
                }
                let before = open.changes.clone();
                let is_over = matches!(message, Message::Discard);
                let touched = match &message {
                    Message::Set(id, _) => Some(id.clone()),
                    _ => None,
                };
                match message {
                    Message::Take => {
                        if let Some(pick) = open.taken() {
                            return self.edit(pick);
                        }
                        open.list = None;
                    }
                    Message::Pick(id, value) => {
                        let slot = open.list.take().and_then(|list| list.slot);
                        let copied = open.copy_of(&id);
                        if let Some((bars, name)) =
                            copied.map(|(bars, name)| (bars.clone(), name.to_owned()))
                        {
                            let done = bars::act(open, &bars, &bars::Act::Same(name, value));
                            return self.put_now(at, done);
                        }
                        open.pick(&id, slot, value);
                    }
                    Message::Set(id, value) => {
                        open.list = None;
                        open.set(&id, value);
                    }
                    Message::Reset(id) => {
                        let usual = open.description.field(&id).map(|field| field.usual.clone());
                        open.set(&id, usual.unwrap_or_default());
                    }
                    Message::Mark(id, monitor) => {
                        let field = open.description.field(&id);
                        let item = field.and_then(|field| match &field.kind {
                            Kind::Monitors { monitors, .. } => {
                                let mut monitors = monitors.iter();
                                monitors.find(|one| one.name == monitor)?.opens.clone()
                            }
                            _ => None,
                        });
                        open.marked.insert(id, monitor);
                        let title = section.shown_page().map(|page| page.title.clone());
                        section.items.extend(title.zip(item));
                        return Task::none();
                    }
                    Message::View(id, view) => {
                        open.marked.insert(format!("{id} view"), view);
                        return Task::none();
                    }
                    Message::Shift(id, towards) => open.shift(&id, towards),
                    Message::Place(id, rows) => open.set(&id, rows.into()),
                    Message::Share(id, option) => open.share(&id, &option),
                    Message::Discard => open.changes.clear(),
                    Message::Browse(id) => {
                        let Some(Field {
                            label,
                            kind: Kind::File { endings, .. },
                            ..
                        }) = open.description.field(&id)
                        else {
                            return Task::none();
                        };
                        let chosen = browse(label.clone(), endings.clone(), starts_in(open, &id));
                        return Task::perform(chosen, move |path| {
                            Message::Browsed(at, id.clone(), path)
                        });
                    }
                    _ => {}
                }
                open.drop_unusable();
                if is_over {
                    section.bench.forget();
                    section.forget();
                } else {
                    section.keep(before, touched);
                }
                section.notice = None;
                return Task::batch([self.load_icons(at), self.thumbnails(at)]);
            }
        }
        Task::none()
    }

    pub(crate) fn set_bench(&mut self) {
        if let Some(section) = self.sections.get_mut(&self.chosen) {
            section.set_bench();
        }
    }

    fn own(&mut self, act: own::Act) -> Task<Message> {
        self.set_bench();
        let at = self.chosen;
        let (Some(section), Some(place)) = (self.sections.get_mut(&at), self.places.get(at)) else {
            return Task::none();
        };
        let Some(item) = section.own_part().cloned() else {
            return Task::none();
        };
        let is_saving = section.saving;
        let State::Open(open) = &mut section.state else {
            return Task::none();
        };
        let bench = &mut section.bench;
        let known = Own {
            open: &*open,
            item: &item,
            bench: &*bench,
        };
        match act {
            own::Act::Said(id, printed) => {
                if id == item.id {
                    let saved = known.saved(own::RUN);
                    let saved = saved.to_owned();
                    bench.say(printed, &saved);
                }
            }
            own::Act::Try(command) if !command.is_empty() && !bench.is_running => {
                let (place, id, stays) = (place.clone(), item.id.clone(), known.stays());
                bench.is_running = true;
                let tried = command.clone();
                let part = item.id.clone();
                return Task::perform(
                    async move { bus::try_in_place(&place, &id, &command, stays).await },
                    move |done| Message::Own(own::Act::Tried(part.clone(), tried.clone(), done)),
                );
            }
            own::Act::Try(_) => {}
            own::Act::Tried(id, command, done) => {
                if id != item.id {
                    return Task::none();
                }
                let saved = known.saved(own::RUN);
                let keeps = !saved.is_empty() && saved != command;
                bench.is_running = false;
                match done {
                    Ok(printed) => {
                        section.said = Some(match (printed.failed, keeps) {
                            (true, true) => {
                                tr!("That command failed. The bar still uses the old one.")
                                    .to_owned()
                            }
                            (true, false) => tr!("That command failed.").to_owned(),
                            (false, _) => tr!("The command works.").to_owned(),
                        });
                        bench.trial = Some(own::Trial { command, printed });
                    }
                    Err(error) => section.notice = Some(Notice::Failed(error)),
                }
            }
            own::Act::Press(role) => section.said = Some(known.told(role)),
            own::Act::Paste(action) => {
                let is_edit = action.is_edit();
                bench.paste.perform(action);
                let words = bench.paste.text();
                let input = own::pasted(&item);
                if let Some((_, input)) = input.filter(|_| is_edit) {
                    return self.edit(Message::Type(input.to_owned(), words));
                }
            }
            act if !is_saving => {
                let touched = match &act {
                    own::Act::Write(role, _) => Some(format!("{}.{role}", item.id)),
                    own::Act::State(at, _) => Some(format!("{} state {at}", item.id)),
                    _ => None,
                };
                if let Some(before) = own::act(open, &item, bench, &act) {
                    open.drop_unusable();
                    section.keep(before, touched);
                    section.notice = None;
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let place = self.places.get(self.chosen).map(|place| {
            Subscription::run_with(place.clone(), bus::watch_place).map(|()| Message::Changed)
        });
        let part = self.places.get(self.chosen).and_then(|place| {
            let item = self.section()?.own_part().filter(|item| !item.adds)?;
            Some((place.clone(), item.id.clone(), item.title.clone()))
        });
        let part = part.map(|part| {
            let said = Subscription::run_with(part, bus::follow_part);
            said.map(|(id, printed)| Message::Own(own::Act::Said(id, printed)))
        });
        let colours = palette::file().map(|file| {
            Subscription::run_with(file, |file| palette::watch(file)).map(Message::Painted)
        });
        let font = Subscription::run_with(fonts::file(), |file| fonts::watch(file));
        let font = font.map(Message::Worn);
        Subscription::batch(
            place
                .into_iter()
                .chain(part)
                .chain(colours)
                .chain([font, walk::watch()]),
        )
    }
}
