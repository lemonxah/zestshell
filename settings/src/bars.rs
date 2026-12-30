use crate::app::{Message, Open, field_id};
use crate::columns::BROAD;
use crate::fonts;
use crate::outline::{has_reset, of_field, stop, ticked};
use crate::page::{AROUND, Look, line, picker, small, symbol_of};
use crate::signs::sign;
use crate::style;
use crate::wall::{Wall, part};
use iced::border;
use iced::widget::{
    Column, Row, button, center, column, container, mouse_area, row, space, stack, text, toggler,
};
use iced::{Center, Element, Fill, Shrink};
use serde_json::Value as Json;
use zestshell_common::tr;
use zestshell_settings_protocol::{BarScreen, Bars, Changes, Choice, Field, Kind};
use zestshell_ui::Icon;

pub const CLOCK: &str = "clock";
pub const TIME: &str = "21:45";
const NAMES: f32 = 0.3;
const MOST: f32 = 360.0;
const LEAST: f32 = 130.0;
const HIGH: f32 = 52.0;
const LOW: f32 = 38.0;
const BOX: f32 = 20.0;
const PICKER: f32 = 190.0;
const NARROW: f32 = 620.0;
const UPRIGHT: f32 = 30.0;
const TINY: f32 = 9.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    On(String, bool),
    Main(String),
    Same(String, Option<String>),
    Part(String, String),
    Every(String),
    All,
}

#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub open: &'a Open,
    pub bars: &'a Bars,
}

fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => tr!("{} and {}", first.join(", "), last),
    }
}

impl<'a> Table<'a> {
    pub fn of(open: &'a Open, bars: &'a Bars) -> Self {
        Self { open, bars }
    }

    pub fn screens(self) -> impl Iterator<Item = &'a BarScreen> {
        self.bars.screens.iter().filter(|screen| !screen.away)
    }

    fn names(self) -> Vec<&'a str> {
        self.screens().map(|screen| &*screen.monitor.name).collect()
    }

    fn screen(self, name: &str) -> Option<&'a BarScreen> {
        let mut screens = self.bars.screens.iter();
        screens.find(|screen| screen.monitor.name == name)
    }

    fn field(self, id: &str) -> Option<&'a Field> {
        self.open.description.field(id)
    }

    fn items(self, id: &str) -> Vec<&'a str> {
        self.field(id)
            .map_or_else(Vec::new, |field| self.open.items(field))
    }

    pub fn is_on(self, name: &str) -> bool {
        let on = self.items(&self.bars.on);
        on.is_empty() || on.contains(&name)
    }

    pub fn is_last(self, name: &str) -> bool {
        let names = self.names();
        self.is_on(name) && names.iter().filter(|name| self.is_on(name)).count() < 2
    }

    pub fn main(self) -> Option<&'a str> {
        let chosen = self.field(&self.bars.main)?;
        let chosen = self.open.value(chosen).as_str();
        chosen.or_else(|| {
            let main = self.screens().find(|screen| screen.monitor.main);
            main.map(|screen| &*screen.monitor.name)
        })
    }

    pub fn chief(self) -> Option<&'a BarScreen> {
        let main = self.main();
        let is_main = |screen: &&BarScreen| Some(&*screen.monitor.name) == main;
        self.screens()
            .find(is_main)
            .or_else(|| self.screens().next())
    }

    pub fn copied(self, name: &str) -> Option<&'a str> {
        let same = self.field(&self.screen(name)?.same)?;
        self.open.value(same).as_str()
    }

    pub fn source(self, name: &'a str) -> &'a str {
        let mut source = name;
        for _ in &self.bars.screens {
            match self.copied(source) {
                Some(next) => source = next,
                None => return source,
            }
        }
        name
    }

    fn parts_id(self, name: &'a str) -> Option<&'a str> {
        Some(&self.screen(self.source(name))?.parts)
    }

    pub fn options(self) -> &'a [Choice] {
        let first = self.screens().next();
        let field = first.and_then(|screen| self.field(&screen.parts));
        match field.map(|field| &field.kind) {
            Some(Kind::Several { options }) => options,
            _ => &[],
        }
    }

    pub fn shown(self, name: &'a str) -> Vec<&'a str> {
        self.parts_id(name)
            .map_or_else(Vec::new, |id| self.items(id))
    }

    pub fn shows(self, part: &str, name: &'a str) -> bool {
        self.shown(name).contains(&part)
    }

    pub fn is_everywhere(self, part: &str) -> bool {
        self.screens()
            .all(|screen| self.shows(part, &screen.monitor.name))
    }

    pub fn can_show_all(self) -> bool {
        let mut parts = self.options().iter();
        parts.any(|part| !self.is_everywhere(&part.value))
    }

    fn sources(self) -> Vec<&'a str> {
        let mut ids: Vec<&str> = Vec::new();
        for name in self.names() {
            ids.extend(self.parts_id(name).filter(|id| !ids.contains(id)));
        }
        ids
    }

    fn ticked(self, id: &str, part: &str, is_on: bool) -> (String, Json) {
        let value = ticked(self.options(), &self.items(id), part, is_on);
        (id.to_owned(), value)
    }

    fn label(self, part: &'a str) -> &'a str {
        let mut options = self.options().iter();
        let option = options.find(|option| option.value == part);
        option.map_or(part, |option| &option.label)
    }

    fn put(self, act: &'a Act) -> Option<(Vec<(String, Json)>, String)> {
        Some(match act {
            Act::On(name, is_on) => {
                let names = self.names();
                let mut on = self.items(&self.bars.on);
                if on.is_empty() {
                    on.clone_from(&names);
                }
                on.retain(|one| *one != name.as_str());
                if *is_on {
                    on.push(name);
                }
                if on.is_empty() {
                    return None;
                }
                let place = |one: &&str| names.iter().position(|name| name == one);
                on.sort_by_key(|one| place(one).unwrap_or(names.len()));
                if names.iter().all(|name| on.contains(name)) {
                    on.clear();
                }
                let words = if *is_on {
                    tr!("The bar is shown on {}.", name)
                } else {
                    tr!("The bar is hidden on {}.", name)
                };
                (vec![(self.bars.on.clone(), on.into())], words)
            }
            Act::Main(name) => {
                let words = tr!("{} is the main screen now.", name);
                (vec![(self.bars.main.clone(), name.as_str().into())], words)
            }
            Act::Same(name, Some(source)) => {
                let names = self.names();
                let copying = names.iter().filter(|other| {
                    **other == name.as_str() || self.copied(other) == Some(name.as_str())
                });
                let copying = copying.filter(|other| **other != source.as_str());
                let copying = copying.filter_map(|other| self.screen(other));
                let set = copying.map(|screen| (screen.same.clone(), source.as_str().into()));
                (set.collect(), tr!("{} copies {} now.", name, source))
            }
            Act::Same(name, None) => {
                let screen = self.screen(name)?;
                let own = self.shown(name);
                let set = vec![
                    (screen.same.clone(), Json::Null),
                    (screen.parts.clone(), own.into()),
                ];
                (set, tr!("{} has its own parts now.", name))
            }
            Act::Part(part, name) => {
                let is_on = !self.shows(part, name);
                let source = self.source(name);
                let mut names = self.names();
                let count = names.len();
                names.retain(|name| self.source(name) == source);
                let (label, id) = (self.label(part), self.parts_id(name)?);
                let words = match (names.len() == count && count > 1, is_on) {
                    (true, true) => tr!("{} is shown on every screen.", label),
                    (true, false) => tr!("{} is hidden on every screen.", label),
                    (false, true) => tr!("{} is shown on {}.", label, listed(&names)),
                    (false, false) => tr!("{} is hidden on {}.", label, listed(&names)),
                };
                (vec![self.ticked(id, part, is_on)], words)
            }
            Act::Every(part) => {
                let is_on = !self.is_everywhere(part);
                let label = self.label(part);
                let words = if is_on {
                    tr!("{} is shown on every screen.", label)
                } else {
                    tr!("{} is hidden on every screen.", label)
                };
                let sources = self.sources().into_iter();
                let set = sources.map(|id| self.ticked(id, part, is_on));
                (set.collect(), words)
            }
            Act::All => {
                let all: Vec<&str> = self.options().iter().map(|part| &*part.value).collect();
                let all = Json::from(all);
                let sources = self.sources().into_iter();
                let set = sources.map(|id| (id.to_owned(), all.clone()));
                let words = tr!("Every part is shown on every screen.").to_owned();
                (set.collect(), words)
            }
        })
    }
}

pub fn act(open: &mut Open, bars: &Bars, act: &Act) -> Option<(Changes, String)> {
    let before = open.changes.clone();
    let (set, words) = Table::of(open, bars).put(act)?;
    for (id, value) in set {
        open.set(&id, value);
    }
    Some((before, words))
}

pub fn of_cell(row: &str, screen: &str) -> String {
    of_field(row, &format!("on {screen}"))
}

pub fn of_every(part: &str) -> String {
    of_field("bars", &format!("part {part}"))
}

pub const EVERYTHING: &str = "bars everything";

impl<'a> Look<'a> {
    fn zones(&self, table: Table<'a>, screen: &'a BarScreen) -> [Vec<&'a Choice>; 3] {
        let name = &screen.monitor.name;
        let shown = table.shown(name);
        let options = table.options();
        let mut known: Vec<&str> = Vec::new();
        let mut zones = [const { Vec::new() }; 3];
        for at in [1, 0, 2] {
            let id = table.bars.lists.get(at).map_or("", String::as_str);
            for part in table.items(id) {
                if known.contains(&part) || !shown.contains(&part) {
                    continue;
                }
                known.push(part);
                zones[at].extend(options.iter().find(|option| option.value == part));
            }
        }
        zones
    }

    fn mini(
        &self,
        table: Table<'a>,
        screen: &'a BarScreen,
        wide: f32,
        high: f32,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let edge = table.bars.edge.as_deref().and_then(|id| table.field(id));
        let edge = edge.and_then(|field| self.open.value(field).as_str());
        let edge = edge.unwrap_or("top");
        let is_upright = matches!(edge, "left" | "right");
        let zones = self.zones(table, screen);
        let gap = (wide * 0.01).round().max(2.0);
        let words = fonts::width(TIME, 11.0).ceil();
        let long = |part: &Choice, side: f32| match part.value == CLOCK {
            true if is_upright => 14.0,
            true => words + 4.0,
            false => side + 2.0,
        };
        let taken = |side: f32| {
            let [first, middle, last] = [0, 1, 2].map(|at| {
                let parts = zones[at].iter().map(|part| long(part, side) + gap);
                parts.sum::<f32>()
            });
            2.0 * first.max(last) + middle + 3.0 * gap
        };
        let length = if is_upright { high } else { wide };
        let largest = (wide * 0.055).round().clamp(TINY, 16.0);
        let mut sides = (TINY as u32..=largest as u32).rev().map(|side| side as f32);
        let side = sides.find(|side| taken(*side) <= length);
        let pointed = self.app.pointed.as_deref();
        let face = |part: &'a Choice, side: f32| -> Element<'a, Message> {
            let is_lit = pointed == Some(part.value.as_str());
            let ink = if is_lit {
                palette.accent_text
            } else {
                palette.text
            };
            let shown: Element<'a, Message> = if part.value == CLOCK {
                let size = if is_upright { 9.0 } else { 11.0 };
                let time = text(TIME).size(size).color(ink);
                time.wrapping(text::Wrapping::None).into()
            } else {
                sign(symbol_of(part), side, ink).into()
            };
            container(shown)
                .padding(1)
                .style(move |_| style::spot(&palette, is_lit))
                .into()
        };
        let inside: Element<'a, Message> = match side {
            Some(side) => {
                let aligns = [
                    iced::Alignment::Start,
                    iced::Alignment::Center,
                    iced::Alignment::End,
                ];
                let sides = [Fill, Shrink, Fill];
                let zones = zones.into_iter().zip(aligns).zip(sides);
                let zones = zones.map(|((parts, align), long)| {
                    let parts = parts.into_iter().map(|part| face(part, side));
                    if is_upright {
                        let parts = Column::with_children(parts).spacing(gap).align_x(Center);
                        container(parts)
                            .width(Fill)
                            .height(long)
                            .align_x(Center)
                            .align_y(align)
                    } else {
                        let parts = Row::with_children(parts).spacing(gap).align_y(Center);
                        container(parts)
                            .width(long)
                            .height(Fill)
                            .align_y(Center)
                            .align_x(align)
                    }
                });
                let zones = zones.map(Element::from);
                if is_upright {
                    Column::with_children(zones).into()
                } else {
                    Row::with_children(zones).into()
                }
            }
            None => {
                let count: usize = zones.iter().map(Vec::len).sum();
                let all = table.options().len();
                let words = if is_upright {
                    format!("{count}/{all}")
                } else {
                    tr!("{} of {}", count, all)
                };
                let words = text(words).size(if is_upright { 10.0 } else { 11.0 });
                center(words.color(palette.text)).into()
            }
        };
        let thick = (wide * 0.09).round().clamp(24.0, 34.0);
        let inside = container(inside).padding(if is_upright {
            [2.0 * gap, 0.0]
        } else {
            [0.0, 2.0 * gap]
        });
        let radius = style::RADIUS;
        let corners = match edge {
            "bottom" => border::bottom(radius),
            "left" => border::left(radius),
            "right" => border::right(radius),
            _ => border::top(radius),
        };
        let bar = if is_upright {
            inside.width(UPRIGHT).height(Fill)
        } else {
            inside.width(Fill).height(thick)
        };
        let bar = bar.style(move |_| style::strip(&palette, corners));
        let place = container(bar).width(Fill).height(Fill);
        match edge {
            "bottom" => place.align_bottom(Fill).into(),
            "right" => place.align_right(Fill).into(),
            _ => place.into(),
        }
    }

    fn screen_head(
        &self,
        table: Table<'a>,
        screen: &'a BarScreen,
        wide: f32,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let monitor = &screen.monitor;
        let high = (self.room * 0.09).round().clamp(84.0, 150.0);
        let wall = Wall {
            picture: part(self.open, table.bars, screen, false),
            back: palette.raised,
            high,
        };
        let bar = table
            .is_on(&monitor.name)
            .then(|| self.mini(table, screen, wide, high));
        let frame = container(space()).width(Fill).height(high);
        let frame = frame.style(move |_| style::outline(&palette));
        let place = screen.place.as_deref();
        let place = place.map_or_else(
            || monitor.name.clone(),
            |place| format!("{}, {place}", monitor.name),
        );
        let title = monitor.label.as_deref().unwrap_or(&monitor.name);
        let title = text(title).size(14).font(fonts::heading());
        let words = column![
            title.wrapping(text::Wrapping::None),
            small(place, &palette)
                .size(12)
                .wrapping(text::Wrapping::None)
        ];
        let words = container(words.align_x(Center).spacing(2));
        let is_lit = self.app.is_lit(&screen.parts);
        let head = column![
            stack![wall, bar.map(|bar| container(bar).height(high)), frame],
            words.width(Fill).center_x(Fill).clip(true)
        ];
        container(head.spacing(10))
            .id(field_id(&screen.parts))
            .width(Fill)
            .style(move |_| style::lit(&palette, is_lit))
            .into()
    }

    fn table_row(
        &self,
        name: Element<'a, Message>,
        cells: Vec<Element<'a, Message>>,
        sizes: (f32, f32),
        high: f32,
    ) -> Element<'a, Message> {
        let name = container(name).width(sizes.0).height(high).align_y(Center);
        let cells = cells.into_iter().map(|cell| {
            let cell = container(cell).width(sizes.1).height(high);
            cell.center_x(sizes.1).center_y(high).into()
        });
        row![name].extend(cells).into()
    }

    fn named(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let help = help.map(|help| small(help, &palette).size(12));
        let reset = (has_reset(field) && !self.open.is_usual(field)).then_some(field);
        let words = column![text(field.label.as_str()).size(14), help].spacing(1);
        row![words.width(Fill), self.back(reset)]
            .spacing(4)
            .align_y(Center)
            .into()
    }

    fn marked_row(&self, id: &str, shown: Element<'a, Message>) -> Element<'a, Message> {
        let palette = self.palette;
        let is_lit = self.app.is_lit(id);
        container(shown)
            .id(field_id(id))
            .style(move |_| style::lit(&palette, is_lit))
            .into()
    }

    fn cell(
        &self,
        id: String,
        mark: Element<'a, Message>,
        press: Option<Message>,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let cell = button(center(mark))
            .width(Fill)
            .height(Fill)
            .padding(0)
            .style(move |_, status| style::bare(&palette, status))
            .on_press_maybe(press.filter(|_| self.is_free));
        container(stop(id, cell)).padding([2, 6]).into()
    }

    fn common(&self, table: Table<'a>, sizes: (f32, f32)) -> Vec<Element<'a, Message>> {
        let palette = self.palette;
        let bars = table.bars;
        let mut rows = Vec::new();
        if let Some(on) = table.field(&bars.on) {
            let cells = table.screens().map(|screen| {
                let name = &screen.monitor.name;
                let can = self.is_free && !table.is_last(name);
                let turn = move |is_on| Message::Bars(Act::On(name.clone(), is_on));
                let switch = toggler(table.is_on(name))
                    .on_toggle_maybe(can.then_some(turn))
                    .size(22)
                    .style(style::switch(if can { palette } else { palette.dim() }));
                stop(of_cell(&bars.on, name), switch)
            });
            let shown = self.table_row(self.named(on), cells.collect(), sizes, HIGH);
            rows.push(self.marked_row(&bars.on, shown));
        }
        if let Some(main) = table.field(&bars.main) {
            let chosen = table.main();
            let cells = table.screens().map(|screen| {
                let name = &screen.monitor.name;
                let is_main = chosen == Some(name);
                let press = (!is_main).then(|| Message::Bars(Act::Main(name.clone())));
                let inner = is_main.then(|| {
                    let inner = container(space()).width(10).height(10);
                    inner.style(move |_| style::pill(palette.accent, palette.accent, 5.0))
                });
                let mark = container(inner).center(BOX);
                let colour = if is_main {
                    palette.accent
                } else {
                    palette.muted
                };
                let mark = mark.style(move |_| style::pill(palette.background, colour, BOX / 2.0));
                self.cell(of_cell(&bars.main, name), mark.into(), press)
            });
            let shown = self.table_row(self.named(main), cells.collect(), sizes, HIGH);
            rows.push(self.marked_row(&bars.main, shown));
        }
        let first = table.screens().next();
        let first = first.and_then(|screen| table.field(&screen.same));
        if table.screens().count() > 1
            && let Some(first) = first
        {
            let cells = table.screens().map(|screen| {
                let Some(field) = table.field(&screen.same) else {
                    return space().into();
                };
                let is_on = table.is_on(&screen.monitor.name);
                let colours = if is_on { palette } else { palette.dim() };
                let face = text(crate::outline::face(self.open, field)).size(14);
                let face = face.wrapping(text::Wrapping::None).color(colours.text);
                let face = container(face).width(Fill).clip(true).into();
                let can = self.is_free && is_on;
                let pick = picker(self.open, field, None, face, None, can, colours);
                let pick = container(pick).width(PICKER.min(sizes.1 - 12.0));
                self.marked_row(&field.id, pick.into())
            });
            let help = first.help.as_deref();
            let help = help.map(|help| small(help, &palette).size(12));
            let name = column![text(tr!("Parts")).size(14), help].spacing(1);
            rows.push(self.table_row(name.into(), cells.collect(), sizes, HIGH));
        }
        rows
    }

    fn part_row(
        &self,
        table: Table<'a>,
        part: &'a Choice,
        sizes: (f32, f32),
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let value = &part.value;
        let label = text(part.label.as_str()).size(14).color(palette.text);
        let label = container(label.wrapping(text::Wrapping::None));
        let name = row![
            sign(symbol_of(part), 18.0, palette.muted),
            label.width(Fill).clip(true)
        ];
        let every = Message::Bars(Act::Every(value.clone()));
        let name = button(name.spacing(12).height(Fill).align_y(Center))
            .width(Fill)
            .height(Fill)
            .padding([0, 6])
            .style(move |_, status| style::bare(&palette, status))
            .on_press_maybe(self.is_free.then_some(every));
        let cells = table.screens().map(|screen| {
            let name = &screen.monitor.name;
            let is_free = table.is_on(name);
            let colours = if is_free { palette } else { palette.dim() };
            let is_shown = table.shows(value, name);
            let check = is_shown.then(|| sign(Icon::Check, 14.0, colours.accent_text));
            let mark = container(check).center(BOX);
            let mark = mark.style(move |_| style::tick(&colours, is_shown));
            let press = Message::Bars(Act::Part(value.clone(), name.clone()));
            let id = of_cell(&of_every(value), name);
            self.cell(id, mark.into(), is_free.then_some(press))
        });
        let is_pointed = self.app.pointed.as_ref() == Some(value);
        let shown = self.table_row(stop(of_every(value), name), cells.collect(), sizes, LOW);
        let shown = container(shown).style(move |_| style::pointed(&palette, is_pointed));
        mouse_area(shown)
            .on_enter(Message::Point(value.clone()))
            .on_exit(Message::Unpoint(value.clone()))
            .into()
    }

    pub fn table(self, bars: &'a Bars, width: f32) -> Element<'a, Message> {
        let room = (width - 2.0 * AROUND).min(BROAD);
        let look = Self { room, ..self };
        let palette = look.palette;
        let table = Table::of(look.open, bars);
        let count = table.screens().count().max(1) as f32;
        let first = (room * NAMES).round().max(LEAST);
        let sizes = (first, ((room - first) / count).floor().min(MOST));
        let hint = small(tr!("Your screens, left to right"), &palette).size(12);
        let heads = table.screens().map(|screen| {
            let head = look.screen_head(table, screen, sizes.1 - 12.0);
            container(head).width(sizes.1).padding([0, 6]).into()
        });
        let hint = container(hint)
            .width(sizes.0)
            .align_bottom(Fill)
            .height(Fill);
        let heads = row![hint].extend(heads).height(Shrink);
        let mut whole = column![heads].spacing(0);
        for (at, one) in look.common(table, sizes).into_iter().enumerate() {
            let above = if at == 0 { 14.0 } else { 0.0 };
            whole = whole
                .push(space().height(above))
                .push(line(palette))
                .push(one);
        }
        let hint = if room < NARROW {
            tr!("Click a name for all screens.")
        } else {
            tr!("Point at a row to find it above. Click a name for all screens.")
        };
        let can = look.is_free && table.can_show_all();
        let all = button(text(tr!("Show everything everywhere")).size(13))
            .padding([6, 12])
            .style(move |_, status| style::reset(&palette, status))
            .on_press_maybe(can.then_some(Message::Bars(Act::All)));
        let title = text(tr!("Parts on the bar"))
            .size(16)
            .font(fonts::heading());
        let head = row![
            title,
            small(hint, &palette).size(12).width(Fill),
            stop(EVERYTHING, all)
        ];
        let head = head.spacing(20).align_y(Center);
        let mut parts = Column::new();
        for part in table.options() {
            parts = parts
                .push(line(palette))
                .push(look.part_row(table, part, sizes));
        }
        let parts = column![head, parts].spacing(10);
        let whole = column![look.head()]
            .extend(look.notes())
            .push(whole)
            .push(parts);
        Self::framed(whole.spacing(24), BROAD, palette)
    }
}
