use crate::app::{App, Message, failure_id, page_id};
use crate::desk::Towards;
use crate::outline::{FIND, Moves, Part, find, number, of_field, of_item, stops};
use crate::reader::{self, Ask, Reader, id_of};
use crate::spots::{Spot, show};
use crate::strip;
use accesskit::{Action, ActionData, ActionRequest, Role};
use iced::advanced::widget::Id;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::operation::{AbsoluteOffset, focus, scroll_by};
use iced::{Event, Subscription, Task, event, window};

const PAGE: f32 = 400.0;
const LINES: f32 = 60.0;
const FAR: isize = 10;

#[derive(Debug, Clone)]
pub enum Act {
    Narrow(bool),
    Touch(String),
    Hide,
    Go(String),
    Tab(isize),
    Walk(isize),
    Press,
    Nudge(isize),
    Scroll(f32),
    Shift(Towards),
    Delete,
    Awake(bool),
    Placed(Vec<Spot>),
    Ask(Ask),
}

#[derive(Default)]
pub struct Walk {
    on: Option<String>,
    at: usize,
    shows: bool,
    pub(crate) is_narrow: bool,
    is_awake: bool,
    reader: Option<Reader>,
    spots: Vec<Spot>,
}

fn place(stops: &[&Part], on: &str, last: usize) -> Option<usize> {
    let is_it = |at: &usize| stops[*at].id == on;
    let kept = Some(last).filter(|last| *last < stops.len() && is_it(last));
    let found = kept.or_else(|| (0..stops.len()).find(is_it));
    let is_usable = |at: &usize| !stops[*at].is_off;
    if found.is_some_and(|at| is_usable(&at)) {
        return found;
    }
    let listed = ["place ", "page ", "item ", "tab "];
    let has_left = found.is_none() && listed.iter().any(|start| on.starts_with(start));
    let from = if has_left {
        let first = stops.iter().position(|part| part.id.starts_with("field "));
        first.unwrap_or(0)
    } else {
        found.unwrap_or(last)
    };
    let from = from.min(stops.len().saturating_sub(1));
    (0..=from).rev().chain(from..stops.len()).find(is_usable)
}

fn tabs(stops: &[&Part], now: Option<usize>) -> Vec<usize> {
    let usable = || (0..stops.len()).filter(|at| !stops[*at].is_off);
    let kept = |list: &str| {
        let listed = |at: &usize| stops[*at].list == Some(list);
        let chosen = |at: &usize| listed(at) && stops[*at].is_chosen == Some(true);
        now.filter(listed)
            .or_else(|| usable().find(chosen))
            .or_else(|| usable().find(listed))
    };
    let is_kept = |at: &usize| stops[*at].list.is_none_or(|list| kept(list) == Some(*at));
    usable().filter(is_kept).collect()
}

fn next(stops: &[&Part], now: Option<usize>, by: isize, is_tab: bool) -> Option<usize> {
    let all = if is_tab {
        tabs(stops, now)
    } else {
        (0..stops.len()).filter(|at| !stops[*at].is_off).collect()
    };
    let place = now.and_then(|now| all.iter().position(|at| *at == now));
    let next = match place {
        Some(place) => (place as isize + by).rem_euclid(all.len().max(1) as isize) as usize,
        None if by > 0 => 0,
        None => all.len().checked_sub(1)?,
    };
    all.get(next).copied()
}

fn nudged(part: &Part, by: isize) -> Option<Message> {
    let range = part.range.as_ref()?;
    set(part, range.now + by as f64 * range.step)
}

fn set(part: &Part, wanted: f64) -> Option<Message> {
    let range = part.range.as_ref().filter(|_| !part.is_off)?;
    let steps = ((wanted.clamp(range.min, range.max) - range.min) / range.step).round();
    let value = (range.min + steps * range.step).min(range.max);
    let value = number(value, range.step);
    Some(Message::Set(range.field.clone(), value))
}

fn wanted(parts: &[Part], request: &ActionRequest) -> Option<Message> {
    let part = find(parts, &|part| id_of(&part.id) == request.target_node)?;
    let go = || Message::Act(Act::Go(part.id.clone()));
    match (request.action, &request.data) {
        (Action::Click, _) if part.is_text() => Some(go()),
        (Action::Click, _) => part.press.clone(),
        (Action::Expand, _) if part.is_open == Some(false) => part.press.clone(),
        (Action::Collapse, _) if part.is_open == Some(true) => part.press.clone(),
        (Action::Increment, _) => nudged(part, 1),
        (Action::Decrement, _) => nudged(part, -1),
        (Action::SetValue, Some(ActionData::NumericValue(value))) => set(part, *value),
        (Action::Focus | Action::ScrollIntoView, _) => (part.is_stop && !part.is_off).then(go),
        _ => None,
    }
}

fn awake(event: Event, _: event::Status, id: window::Id) -> Option<Message> {
    let is_awake = match event {
        Event::Window(window::Event::Opened { .. }) => return Some(Message::Opened(id)),
        Event::Window(window::Event::Rescaled(scale)) => return Some(Message::Scaled(scale)),
        Event::Window(window::Event::Focused) => true,
        Event::Window(window::Event::Unfocused) => false,
        _ => return None,
    };
    Some(Message::Act(Act::Awake(is_awake)))
}

pub fn watch() -> Subscription<Message> {
    let asks = Subscription::run(reader::asks).map(|ask| Message::Act(Act::Ask(ask)));
    Subscription::batch([asks, event::listen_with(awake)])
}

impl App {
    pub fn ring(&self) -> Option<&str> {
        self.walk.on.as_deref().filter(|_| self.walk.shows)
    }

    pub fn touched(&self) -> Option<&str> {
        self.walk.on.as_deref()
    }

    fn has_list(&self) -> bool {
        let open = self.section().and_then(|section| section.open());
        open.is_some_and(|open| open.list.is_some())
    }

    pub fn key(&self, event: &Event) -> Option<Message> {
        let Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            repeat,
            ..
        }) = event
        else {
            return None;
        };
        let letter = key.to_latin(*physical_key);
        let is_f = letter.is_some_and(|letter| letter.eq_ignore_ascii_case(&'f'));
        if *modifiers == Modifiers::CTRL && is_f {
            return Some(Message::Find);
        }
        let key = match key {
            Key::Named(key) => *key,
            Key::Character(letter) if letter == " " => Named::Space,
            _ => return None,
        };
        let is_plain = modifiers.is_empty();
        let has_shift = *modifiers == Modifiers::SHIFT;
        if key == Named::Tab && (is_plain || has_shift) {
            return Some(Message::Act(Act::Tab(if has_shift { -1 } else { 1 })));
        }
        if self.has_list() {
            return (key == Named::Space && is_plain).then_some(Message::Take);
        }
        let searches = self.search.is_on();
        let is_in_search = searches && self.ring().is_none_or(|on| on == FIND);
        match key {
            Named::Escape if searches || self.shows_menu => Some(Message::Leave),
            Named::Enter if is_in_search => Some(Message::Enter),
            Named::ArrowUp if is_in_search => Some(Message::Move(-1)),
            Named::ArrowDown if is_in_search => Some(Message::Move(1)),
            Named::PageUp if is_in_search => Some(Message::Move(-8)),
            Named::PageDown if is_in_search => Some(Message::Move(8)),
            Named::PageUp if !searches || self.ring() == Some("close") => {
                Some(Message::Act(Act::Scroll(-1.0)))
            }
            Named::PageDown if !searches || self.ring() == Some("close") => {
                Some(Message::Act(Act::Scroll(1.0)))
            }
            _ if is_plain || has_shift => {
                self.control_key(key, has_shift, *repeat).map(Message::Act)
            }
            _ => None,
        }
    }

    fn control_key(&self, key: Named, has_shift: bool, is_repeat: bool) -> Option<Act> {
        let on = self.ring()?;
        let parts = self.outline();
        let part = find(&parts, &|part| part.id == on)?;
        let by = match key {
            Named::ArrowUp | Named::ArrowLeft => -1,
            Named::ArrowDown | Named::ArrowRight => 1,
            _ => 0,
        };
        let towards = match key {
            Named::ArrowUp => Some(Towards::Up),
            Named::ArrowDown => Some(Towards::Down),
            Named::ArrowLeft => Some(Towards::Left),
            Named::ArrowRight => Some(Towards::Right),
            _ => None,
        };
        if let (Some(towards), Some(_)) = (towards, &part.moves) {
            return Some(Act::Shift(towards));
        }
        let is_carried = matches!(part.moves, Some(Moves::Part(_)));
        if part.role == Role::MultilineTextInput {
            return None;
        }
        match key {
            Named::Delete if is_carried && !is_repeat => Some(Act::Delete),
            Named::ArrowUp | Named::ArrowDown => Some(Act::Walk(by)),
            _ if part.is_text() => None,
            Named::ArrowLeft | Named::ArrowRight if part.range.is_some() => {
                Some(Act::Nudge(if has_shift { by * FAR } else { by }))
            }
            Named::ArrowLeft | Named::ArrowRight => Some(Act::Walk(by)),
            Named::Enter | Named::Space if !is_repeat && !has_shift => Some(Act::Press),
            _ => None,
        }
    }

    fn meant(&self, message: Message) -> Message {
        let Message::Act(act) = &message else {
            return message;
        };
        let on = |part: &Part| Some(part.id.as_str()) == self.touched();
        let meant = match act {
            Act::Press => find(&self.outline(), &on).and_then(|part| part.press.clone()),
            Act::Shift(towards) => {
                let parts = self.outline();
                let moves = find(&parts, &on).and_then(|part| part.moves.clone());
                moves.map(|moves| match moves {
                    Moves::Desk(field) => Message::Shift(field, *towards),
                    Moves::Part(part) => Message::Strip(strip::Act::Step(part, *towards)),
                })
            }
            Act::Delete => {
                let parts = self.outline();
                let moves = find(&parts, &on).and_then(|part| part.moves.clone());
                moves.and_then(|moves| match moves {
                    Moves::Desk(_) => None,
                    Moves::Part(part) => Some(Message::Strip(strip::Act::Out(part))),
                })
            }
            Act::Nudge(by) => find(&self.outline(), &on).and_then(|part| nudged(part, *by)),
            Act::Ask(Ask::Do(request)) => wanted(&self.outline(), request),
            _ => None,
        };
        meant.unwrap_or(message)
    }

    fn follow(&mut self, message: &Message) {
        let walk = &mut self.walk;
        match message {
            Message::Find | Message::Seek(_) => {
                walk.on = Some(FIND.to_owned());
                walk.shows = false;
            }
            Message::Leave if walk.on.as_deref() == Some("clear") => {
                walk.on = Some(FIND.to_owned());
            }
            Message::Swap(field, from, to) => {
                let moved = [" up", " down", " remove", ""]
                    .into_iter()
                    .find(|what| walk.on == Some(of_item(field, *from, what)));
                if let Some(what) = moved {
                    walk.on = Some(of_item(field, *to, what));
                }
            }
            _ => {}
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let message = self.meant(message);
        let is_still = matches!(
            message,
            Message::Rolled | Message::Scrolled(_) | Message::Seen(_)
        );
        let before = self.ring().map(str::to_owned);
        self.follow(&message);
        let task = match message {
            Message::Act(act) => self.act(act),
            message => self.obey(message),
        };
        if is_still {
            return task;
        }
        let task = Task::batch([task, self.draw()]);
        self.settle();
        self.set_bench();
        self.tell();
        match self.ring() {
            Some(on) if before.as_deref() != Some(on) => Task::batch([
                task,
                focus(Id::from(on.to_owned())),
                show(on.to_owned().into()),
            ]),
            _ => task,
        }
    }

    fn act(&mut self, act: Act) -> Task<Message> {
        self.turn();
        match act {
            Act::Narrow(is_narrow) => self.walk.is_narrow = is_narrow,
            Act::Touch(on) => {
                self.stand(on);
                self.walk.shows = false;
            }
            Act::Hide => self.walk.shows = false,
            Act::Go(on) => {
                self.stand(on.clone());
                self.walk.shows = true;
                return focus(Id::from(on));
            }
            Act::Tab(by) => self.move_on(by, true),
            Act::Walk(by) => self.move_on(by, false),
            Act::Press => {
                let on = self.touched().map(str::to_owned);
                return on.map_or_else(Task::none, |on| focus(Id::from(on)));
            }
            Act::Scroll(by) => {
                let (area, far) = if self.ring() == Some("close") {
                    (failure_id(), LINES)
                } else {
                    (page_id(), PAGE)
                };
                let y = by * far;
                return scroll_by(area, AbsoluteOffset { x: 0.0, y });
            }
            Act::Awake(is_awake) => {
                self.walk.is_awake = is_awake;
                if let Some(reader) = &mut self.walk.reader {
                    reader.use_keys(is_awake);
                }
            }
            Act::Ask(Ask::Here(sender)) => {
                let mut reader = Reader::new(&sender);
                reader.use_keys(self.walk.is_awake);
                self.walk.reader = Some(reader);
            }
            Act::Placed(spots) => self.walk.spots = spots,
            Act::Ask(Ask::Start) => self.turn_reader(true),
            Act::Ask(Ask::Stop) => self.turn_reader(false),
            Act::Nudge(_) | Act::Shift(_) | Act::Delete | Act::Ask(Ask::Do(_)) => {}
        }
        Task::none()
    }

    fn turn_reader(&mut self, is_on: bool) {
        self.walk.spots.clear();
        if let Some(reader) = &mut self.walk.reader {
            reader.turn(is_on);
        }
    }

    fn stand(&mut self, on: String) {
        let parts = self.outline();
        let at = stops(&parts).iter().position(|part| part.id == on);
        if let Some(at) = at {
            self.walk.at = at;
            self.walk.on = Some(on);
        }
    }

    fn move_on(&mut self, by: isize, is_tab: bool) {
        self.fold();
        let parts = self.outline();
        let stops = stops(&parts);
        let on = self.walk.on.as_deref();
        let now = on.and_then(|on| place(&stops, on, self.walk.at));
        if let Some(at) = next(&stops, now, by, is_tab) {
            self.walk.on = Some(stops[at].id.clone());
            self.walk.at = at;
            self.walk.shows = true;
        }
    }

    fn settle(&mut self) {
        let is_saving = self.section().is_some_and(|section| section.saving);
        let Some(on) = self.ring().filter(|_| !is_saving) else {
            return;
        };
        let parts = self.outline();
        let stops = stops(&parts);
        if let Some(at) = place(&stops, on, self.walk.at) {
            self.walk.at = at;
            self.walk.on = Some(stops[at].id.clone());
        }
    }

    pub(crate) fn land(&mut self, field: &str) -> Id {
        let start = of_field(field, "");
        let reset = of_field(field, "reset");
        let parts = self.outline();
        let is_it = |part: &&Part| part.id.starts_with(&start) && part.id != reset;
        let Some(on) = stops(&parts).into_iter().find(is_it) else {
            return Id::unique();
        };
        self.stand(on.id.clone());
        self.ring()
            .map_or_else(Id::unique, |on| Id::from(on.to_owned()))
    }

    pub(crate) fn light_ring(&mut self) {
        self.walk.shows = true;
    }

    pub fn reads(&self, parts: &[Part]) -> Option<String> {
        let marked = |list: &str| {
            let list = find(parts, &|part| part.id == list)?;
            let marked = list.parts.iter().find(|part| part.is_chosen == Some(true));
            marked.map(|part| part.id.clone())
        };
        let is_in_search = self.ring().is_none_or(|on| on == FIND);
        let hit = marked("hits").filter(|_| is_in_search);
        let on = || self.touched().map(str::to_owned);
        marked("picks").or(hit).or_else(on)
    }

    pub(crate) fn is_read(&self) -> bool {
        self.walk.reader.as_ref().is_some_and(Reader::is_on)
    }

    pub fn spots(&self) -> &[Spot] {
        &self.walk.spots
    }

    fn tell(&mut self) {
        if !self.is_read() {
            return;
        }
        let parts = self.outline();
        let tree = reader::tree(&parts, self.reads(&parts).as_deref(), self.spots());
        if let Some(reader) = &mut self.walk.reader {
            reader.tell(tree);
        }
    }

    pub(crate) fn is_narrow(&self) -> bool {
        self.walk.is_narrow
    }

    pub(crate) fn control_of(&self, ids: &[&Id]) -> Option<String> {
        let parts = self.outline();
        let stops = stops(&parts).into_iter();
        let mut stops = stops.filter(|part| !part.is_off);
        let is_there = |part: &&Part| ids.contains(&&Id::from(part.id.clone()));
        stops.find(is_there).map(|part| part.id.clone())
    }
}
