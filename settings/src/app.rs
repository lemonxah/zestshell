use crate::bus::{self, Listed};
use crate::desk::{self, Towards};
use crate::fonts::{self, Fonts};
use crate::palette::{self, Palette};
use crate::reveal::{keep_in_view, reveal};
use crate::search::{self, Entry, Hit, Search};
use crate::thumbnail;
use crate::walk::{self, Act, Walk};
use iced::advanced::widget::Id;
use iced::theme::{self, Style};
use iced::widget::image::Handle;
use iced::widget::operation::{AbsoluteOffset, focus, scroll_to, select_all};
use iced::{Subscription, Task, Theme};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use zestshell_common::tr;
use zestshell_settings_protocol::{
    Changes, Choice, Description, Field, Kind, Registration, folders,
};

pub const LONG_LIST: usize = 12;
const SETTLED: Duration = Duration::from_secs(1);
pub const LIST: f32 = 320.0;
pub const LINE: f32 = 34.0;
pub const HIT: f32 = 58.0;
const LIT: Duration = Duration::from_millis(1800);
const SAVED: Duration = Duration::from_secs(4);
const WAIT: Duration = Duration::from_millis(300);
const TOP: AbsoluteOffset = AbsoluteOffset { x: 0.0, y: 0.0 };
const SHADE: f32 = 1e-6;
const USUAL_SIZE: &str = "11";
const FIRST: &str = "shell";

#[derive(Debug, Clone)]
pub enum Message {
    Listed(Result<Listed, String>),
    Choose(usize),
    Described(usize, u64, Box<Result<Description, String>>),
    Changed,
    Reload,
    Page(usize),
    Set(String, Json),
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
    Thumbnail(usize, String, PathBuf, Option<Handle>),
    Mark(String, String),
    Shift(String, Towards),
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

pub struct Open {
    pub description: Description,
    pub changes: Changes,
    pub list: Option<List>,
    pub marked: BTreeMap<String, String>,
    pub fonts: Arc<Fonts>,
    icons: BTreeMap<PathBuf, Option<Handle>>,
    thumbnails: BTreeMap<String, (PathBuf, Option<Handle>)>,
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
    index: Vec<Entry>,
    turn: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Lit {
    place: usize,
    field: String,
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
    pub(crate) walk: Walk,
    lit: Option<Lit>,
    jumps: u64,
    fonts: Arc<Fonts>,
    worn: Option<String>,
    wanted: Option<String>,
    goal: Option<String>,
    turns: u8,
}

fn same(one: &Json, other: &Json) -> bool {
    let number = |value: &Json| value.as_f64();
    one == other || (number(one).is_some() && number(one) == number(other))
}

impl Open {
    pub fn new(description: Description) -> Self {
        Self {
            description,
            changes: Changes::new(),
            list: None,
            marked: BTreeMap::new(),
            fonts: Arc::default(),
            icons: BTreeMap::new(),
            thumbnails: BTreeMap::new(),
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
            Kind::Choice { options, unset } => picks(options, unset.as_deref(), words),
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

    pub fn items<'a>(&'a self, field: &'a Field) -> Vec<&'a str> {
        let items = self.value(field).as_array();
        let items = items.into_iter().flatten();
        items.filter_map(Json::as_str).collect()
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

    fn take(&mut self) {
        let Some(list) = self.list.take() else {
            return;
        };
        let picks = self.picks(&list.field, list.slot, &list.words);
        if let Some(pick) = picks.get(list.marked) {
            let value = pick.value.map(str::to_owned);
            self.pick(&list.field, list.slot, value);
        }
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
            _ => value,
        }
    }

    pub fn size<'a>(&'a self, field: &'a Field) -> &'a str {
        let value = self.value(field).as_str().unwrap_or_default();
        fonts::split(value).1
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
        if let (Kind::List { .. }, Some(value)) = (&field.kind, value.clone()) {
            return self.arrange(id, |items| match slot {
                Some(slot) if slot < items.len() => items[slot] = value,
                Some(_) => {}
                None => items.push(value),
            });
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
        let (path, handle) = self.thumbnails.get(&field.id)?;
        (Some(path) == self.picture(field).as_ref()).then_some(handle.as_ref()?)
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

    fn set(&mut self, id: &str, value: Json) {
        let Some(field) = self.description.field(id) else {
            return;
        };
        if same(&value, &field.value) {
            self.changes.remove(id);
        } else if same(&value, &field.usual) {
            self.changes.insert(id.to_owned(), Json::Null);
        } else {
            self.changes.insert(id.to_owned(), value);
        }
    }

    pub fn mark<'a>(&'a self, field: &'a Field) -> Option<&'a str> {
        let Kind::Monitors { monitors } = &field.kind else {
            return None;
        };
        let marked = self.marked.get(&field.id).map(String::as_str);
        marked.or_else(|| monitors.first().map(|monitor| monitor.name.as_str()))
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

impl Section {
    fn new() -> Self {
        Self {
            state: State::Loading,
            page: 0,
            saving: false,
            notice: None,
            index: Vec::new(),
            turn: 0,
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

    pub fn has_pages(&self) -> bool {
        self.open()
            .is_none_or(|open| open.description.pages.len() > 1)
    }

    pub fn has_changes_on(&self, page: usize) -> bool {
        let page = self
            .open()
            .and_then(|open| Some((open, open.description.pages.get(page)?)));
        page.is_some_and(|(open, page)| {
            let mut fields = page.groups.iter().flat_map(|group| &group.fields);
            fields.any(|field| open.changes.contains_key(&field.id))
        })
    }

    fn show(&mut self, id: &str) {
        let Some(open) = self.open() else {
            return;
        };
        let page = open.description.pages.iter().position(|page| {
            let mut fields = page.groups.iter().flat_map(|group| &group.fields);
            fields.any(|field| field.id == id)
        });
        self.page = page.unwrap_or(self.page);
    }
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
        let Some(goal) = self.goal.take() else {
            return Task::none();
        };
        let inside = format!("{goal}.");
        let section = self.sections.get_mut(&self.chosen);
        let found = section.and_then(|section| {
            let fields = section.open()?.description.fields();
            let ids: Vec<&str> = fields.map(|(_, field)| field.id.as_str()).collect();
            let exact = ids.iter().find(|id| **id == goal);
            let id = exact.or_else(|| ids.iter().find(|id| id.starts_with(&inside)))?;
            let (id, is_exact) = ((*id).to_owned(), exact.is_some());
            section.show(&id);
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
        section.turn += 1;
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
        let is_free = self
            .sections
            .get(&at)
            .is_none_or(|section| !section.saving && !section.has_changes());
        if is_free { self.load(at) } else { Task::none() }
    }

    fn thumbnails(&mut self, at: usize) -> Task<Message> {
        let Some(State::Open(open)) = self.sections.get_mut(&at).map(|section| &mut section.state)
        else {
            return Task::none();
        };
        let wanted: Vec<(String, PathBuf)> = open
            .description
            .fields()
            .filter_map(|(_, field)| Some((field.id.clone(), open.picture(field)?)))
            .filter(|(id, path)| {
                open.thumbnails
                    .get(id)
                    .is_none_or(|(known, _)| known != path)
            })
            .collect();
        let tasks = wanted.into_iter().map(|(id, path)| {
            open.thumbnails.insert(id.clone(), (path.clone(), None));
            Task::perform(thumbnail::load(path.clone()), move |handle| {
                Message::Thumbnail(at, id.clone(), path.clone(), handle)
            })
        });
        Task::batch(tasks.collect::<Vec<_>>())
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

    pub(crate) fn obey(&mut self, message: Message) -> Task<Message> {
        self.turn();
        let at = self.chosen;
        match message {
            Message::Rolled => {}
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
                    self.mistakes
                        .push(tr!("{} has no settings here", wanted.unwrap_or_default()));
                }
                self.chosen = place.unwrap_or(first);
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
                let has_pages = self.sections.get(&at).is_some_and(Section::has_pages);
                self.shows_menu &= has_pages;
                let top = if at == self.chosen {
                    Task::none()
                } else {
                    scroll_to(page_id(), TOP)
                };
                return Task::batch([top, self.choose(at)]);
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
            Message::Waited => self.is_ready = true,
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
                    self.worn = family;
                }
            }
            Message::Reload => {
                self.sections.remove(&at);
                return self.load(at);
            }
            Message::Described(at, turn, described) => {
                let Some(section) = self.sections.get_mut(&at) else {
                    return Task::none();
                };
                if section.turn != turn || section.saving || section.has_changes() {
                    return Task::none();
                }
                let kept = section
                    .open()
                    .map(|open| (open.marked.clone(), open.list.clone(), open.icons.clone()));
                section.index.clear();
                section.state = match *described {
                    Ok(description) => {
                        section.index = search::index(&description);
                        section.page = section.page.min(description.pages.len().saturating_sub(1));
                        let mut open = Open::new(description);
                        (open.marked, open.list, open.icons) = kept.unwrap_or_default();
                        open.fonts = Arc::clone(&self.fonts);
                        State::Open(Box::new(open))
                    }
                    Err(error) => State::Broken(error),
                };
                self.seek();
                self.is_ready |= at == self.chosen;
                if at != self.chosen {
                    return Task::none();
                }
                let reach = self.reach();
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
            Message::Thumbnail(at, id, path, handle) => {
                if let Some(State::Open(open)) =
                    self.sections.get_mut(&at).map(|one| &mut one.state)
                    && let Some(place) = open.thumbnails.get_mut(&id)
                    && place.0 == path
                {
                    place.1 = handle;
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
            message => return self.edit(message),
        }
        Task::none()
    }

    fn edit(&mut self, message: Message) -> Task<Message> {
        let at = self.chosen;
        let (Some(section), Some(place)) = (self.sections.get_mut(&at), self.places.get(at)) else {
            return Task::none();
        };
        match message {
            Message::Page(page) => {
                self.search = Search::default();
                self.shows_menu = false;
                if section.page != page {
                    section.page = page;
                    return scroll_to(page_id(), TOP);
                }
            }
            Message::Dismiss => section.notice = None,
            Message::Run(action) => {
                let place = place.clone();
                return Task::perform(
                    async move { bus::run_in_place(bus::session().await?, &place, &action).await },
                    move |ran| Message::Ran(at, ran),
                );
            }
            Message::Apply => {
                if let Some(open) = section.open_mut().filter(|open| open.can_apply()) {
                    let (place, changes) = (place.clone(), open.changes.clone());
                    section.saving = true;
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
                match message {
                    Message::Take => open.take(),
                    Message::Pick(id, value) => {
                        let slot = open.list.take().and_then(|list| list.slot);
                        open.pick(&id, slot, value);
                    }
                    Message::Drop(id, slot) => open.arrange(&id, |items| {
                        if slot < items.len() {
                            items.remove(slot);
                        }
                    }),
                    Message::Swap(id, one, other) => open.arrange(&id, |items| {
                        if one.max(other) < items.len() {
                            items.swap(one, other);
                        }
                    }),
                    Message::Set(id, value) => {
                        open.list = None;
                        open.set(&id, value);
                    }
                    Message::Reset(id) => {
                        let usual = open.description.field(&id).map(|field| field.usual.clone());
                        open.set(&id, usual.unwrap_or_default());
                    }
                    Message::Mark(id, monitor) => {
                        open.marked.insert(id, monitor);
                    }
                    Message::Shift(id, towards) => open.shift(&id, towards),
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
                section.notice = None;
                return Task::batch([self.load_icons(at), self.thumbnails(at)]);
            }
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let place = self.places.get(self.chosen).map(|place| {
            Subscription::run_with(place.clone(), bus::watch_place).map(|()| Message::Changed)
        });
        let colours = palette::file().map(|file| {
            Subscription::run_with(file, |file| palette::watch(file)).map(Message::Painted)
        });
        let font = Subscription::run_with(fonts::file(), |file| fonts::watch(file));
        let font = font.map(Message::Worn);
        Subscription::batch(
            place
                .into_iter()
                .chain(colours)
                .chain([font, walk::watch()]),
        )
    }
}
