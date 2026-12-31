use crate::app::{Message, Open, field_id, press};
use crate::bars::Table;
use crate::carry::{Carry, Face};
use crate::columns::{BROAD, GAP};
use crate::dashed::dashed;
use crate::desk::Towards;
use crate::fonts;
use crate::outline::{of_button, stop};
use crate::page::{AROUND, Frame, Look, small, symbol_of};
use crate::palette::{Palette, colour};
use crate::shadow::below;
use crate::signs::{sign, turned_sign};
use crate::spread;
use crate::style;
use crate::wall::{Wall, part};
use iced::gradient::Linear;
use iced::widget::{
    Column, Row, button, center, column, container, image, row, space, stack, text,
};
use iced::{Alignment, Center, Element, Fill, Padding, Shrink};
use iced::{Background, Color, Shadow, Vector, border};
use serde_json::Value as Json;
use std::f32::consts::PI;
use zestshell_common::tr;
use zestshell_settings_protocol::{Changes, Choice, Field, Group, Kind, Page, Strip};
use zestshell_ui::Icon;

pub const USUAL: &str = "strip usual";
const MARKED: &str = "strip";
const HIGH: f32 = 320.0;
const ENDS: f32 = 8.0;
const APART: f32 = 5.0;
const PAD: f32 = 4.0;
const ROUND: f32 = 14.0;
const SLOT: f32 = 30.0;
const TIGHT: f32 = 14.0;
const STEPS: usize = 14;
const DOT: f32 = 8.0;
const SLIM: f32 = 180.0;
const SIGN: f32 = 16.0;
const CLOCK: f32 = 14.0;
const ROW: f32 = 42.0;
const LINE: f32 = 18.0;
const TOOLS: f32 = 40.0;
const TITLE: f32 = 36.0;
const EMPTY: f32 = 48.0;
const SMALL: f32 = 260.0;
const WIDE: f32 = 760.0;
const LEAST: f32 = 220.0;
const PICTURES: usize = 5;
pub const WAYS: [Towards; 4] = [Towards::Left, Towards::Up, Towards::Down, Towards::Right];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Mark(String),
    Add(String),
    Out(String),
    Put(String, usize, usize),
    Step(String, Towards),
    Usual,
}

pub fn split<'a>(page: &'a Page, strip: &Strip) -> (&'a [Group], &'a [Group]) {
    let first = strip.lists.first();
    let has_parts = |group: &Group| group.fields.iter().any(|field| Some(&field.id) == first);
    let at = page.groups.iter().position(has_parts).unwrap_or(0);
    page.groups.split_at(at)
}

pub fn of_part(part: &str) -> String {
    format!("strip part {part}")
}

pub fn of_spot(part: &str) -> String {
    format!("strip spot {part}")
}

pub fn of_zone(zone: &str) -> String {
    format!("strip zone {zone}")
}

pub fn of_side(side: &str) -> String {
    format!("strip side {side}")
}

pub fn of_out(part: &str) -> String {
    format!("strip out {part}")
}

pub fn of_step(part: &str, towards: Towards) -> String {
    format!("strip step {towards:?} {part}")
}

pub fn step_words(towards: Towards) -> &'static str {
    match towards {
        Towards::Left => tr!("Move to the section before"),
        Towards::Up => tr!("Move earlier"),
        Towards::Down => tr!("Move later"),
        Towards::Right => tr!("Move to the section after"),
    }
}

#[derive(Clone, Copy)]
pub struct Order<'a> {
    pub open: &'a Open,
    pub strip: &'a Strip,
}

type Zones<'a> = [Vec<&'a str>; 3];

impl<'a> Order<'a> {
    pub fn of(open: &'a Open, strip: &'a Strip) -> Self {
        Self { open, strip }
    }

    fn field(self, id: &str) -> Option<&'a Field> {
        self.open.description.field(id)
    }

    fn word(self, id: &str) -> &'a str {
        let field = self.field(id);
        let word = field.and_then(|field| self.open.value(field).as_str());
        word.unwrap_or_default()
    }

    fn number(self, id: &str) -> f32 {
        let field = self.field(id);
        let number = field.and_then(|field| self.open.value(field).as_f64());
        number.unwrap_or_default() as f32
    }

    pub fn is_upright(self) -> bool {
        matches!(self.word(&self.strip.edge), "left" | "right")
    }

    pub fn thick(self) -> &'a str {
        if self.is_upright() {
            &self.strip.wide
        } else {
            &self.strip.high
        }
    }

    pub fn zones(self) -> Zones<'a> {
        let mut known: Vec<&str> = Vec::new();
        let mut zones = [const { Vec::new() }; 3];
        for at in [1, 0, 2] {
            let field = self.strip.lists.get(at).and_then(|id| self.field(id));
            for part in field.map_or_else(Vec::new, |field| self.open.items(field)) {
                if !known.contains(&part) {
                    known.push(part);
                    zones[at].push(part);
                }
            }
        }
        zones
    }

    pub fn options(self) -> &'a [Choice] {
        let field = self.strip.lists.first().and_then(|id| self.field(id));
        match field.map(|field| &field.kind) {
            Some(Kind::List { options, .. }) => options,
            _ => &[],
        }
    }

    pub fn option(self, part: &str) -> Option<&'a Choice> {
        self.options().iter().find(|option| option.value == part)
    }

    pub fn label(self, part: &'a str) -> &'a str {
        self.option(part).map_or(part, |option| &option.label)
    }

    pub fn off(self) -> Vec<&'a Choice> {
        let zones = self.zones();
        let is_off = |option: &&Choice| !zones.iter().flatten().any(|part| *part == option.value);
        self.options().iter().filter(is_off).collect()
    }

    pub fn names(self) -> [&'static str; 3] {
        if self.is_upright() {
            [tr!("Top"), tr!("Middle"), tr!("Bottom")]
        } else {
            [tr!("Left"), tr!("Middle"), tr!("Right")]
        }
    }

    pub fn marked(self) -> Option<&'a str> {
        let marked = self.open.marked.get(MARKED)?.as_str();
        let zones = self.zones();
        zones
            .iter()
            .flatten()
            .any(|part| *part == marked)
            .then_some(marked)
    }

    pub fn is_usual(self) -> bool {
        let lists = self.strip.lists.iter().filter_map(|id| self.field(id));
        lists.into_iter().all(|field| self.open.is_usual(field))
    }

    pub fn next(self, part: &str, towards: Towards) -> Option<(usize, usize)> {
        let zones = self.zones();
        let (zone, at) = zones.iter().enumerate().find_map(|(zone, parts)| {
            Some((zone, parts.iter().position(|known| *known == part)?))
        })?;
        let within = |zone: usize| at.min(zones[zone].len());
        match towards {
            Towards::Up if at > 0 => Some((zone, at - 1)),
            Towards::Up => zone.checked_sub(1).map(|zone| (zone, zones[zone].len())),
            Towards::Down if at + 1 < zones[zone].len() => Some((zone, at + 1)),
            Towards::Down => (zone < 2).then_some((zone + 1, 0)),
            Towards::Left => zone.checked_sub(1).map(|zone| (zone, within(zone))),
            Towards::Right => (zone < 2).then(|| (zone + 1, within(zone + 1))),
        }
    }

    fn moved(self, part: &'a str, to: Option<(usize, usize)>) -> Option<(Zones<'a>, String)> {
        let before = self.zones();
        let from = before.iter().position(|parts| parts.contains(&part));
        let mut zones = before.clone();
        for parts in &mut zones {
            parts.retain(|known| *known != part);
        }
        if let Some((zone, at)) = to {
            let at = at.min(zones[zone].len());
            zones[zone].insert(at, part);
        }
        if zones == before {
            return None;
        }
        let label = self.label(part);
        let words = match (to, self.is_upright()) {
            (None, _) => tr!("{} is not in the bar now.", label),
            (Some((zone, _)), _) if from == Some(zone) => tr!("{} is moved.", label),
            (Some((0, _)), false) => tr!("{} is on the left now.", label),
            (Some((0, _)), true) => tr!("{} is at the top now.", label),
            (Some((1, _)), _) => tr!("{} is in the middle now.", label),
            (Some(_), false) => tr!("{} is on the right now.", label),
            (Some(_), true) => tr!("{} is at the bottom now.", label),
        };
        Some((zones, words))
    }

    fn put(self, act: &'a Act) -> Option<(Vec<Json>, String)> {
        let moved = match act {
            Act::Mark(_) => None,
            Act::Add(part) => self.moved(part, Some((2, usize::MAX))),
            Act::Out(part) => self.moved(part, None),
            Act::Put(part, zone, at) => self.moved(part, Some((*zone, *at))),
            Act::Step(part, towards) => self.moved(part, Some(self.next(part, *towards)?)),
            Act::Usual => {
                let lists = self.strip.lists.iter().filter_map(|id| self.field(id));
                let usual = lists.map(|field| field.usual.clone());
                let words = tr!("The parts are as they were at first.").to_owned();
                return Some((usual.collect(), words));
            }
        };
        let (zones, words) = moved?;
        Some((zones.into_iter().map(Json::from).collect(), words))
    }
}

pub fn act(open: &mut Open, strip: &Strip, act: &Act) -> Option<(Changes, String)> {
    if let Act::Mark(part) = act {
        let old = open.marked.remove(MARKED);
        if old.as_ref() != Some(part) {
            open.marked.insert(MARKED.to_owned(), part.clone());
        }
        return None;
    }
    let (lists, words) = Order::of(open, strip).put(act)?;
    let names = strip.lists.iter().cloned();
    let values = names.zip(lists).collect();
    if let Act::Put(part, ..) | Act::Add(part) = act {
        open.marked.insert(MARKED.to_owned(), part.clone());
    }
    Some((values, words))
}

fn along(is_upright: bool, parts: Vec<Element<'_, Message>>, gap: f32) -> Element<'_, Message> {
    if is_upright {
        Column::with_children(parts)
            .spacing(gap)
            .align_x(Center)
            .into()
    } else {
        Row::with_children(parts)
            .spacing(gap)
            .align_y(Center)
            .into()
    }
}

struct Line {
    pad: f32,
    before: f32,
    gap: f32,
    out: f32,
    letters: f32,
    spare: f32,
    has_grip: bool,
}

impl Line {
    fn of(own: f32) -> Self {
        let is_slim = own < SLIM;
        Self {
            pad: if is_slim { 5.0 } else { 8.0 },
            before: if is_slim { 2.0 } else { 8.0 },
            gap: if is_slim { 6.0 } else { 10.0 },
            out: if is_slim { 20.0 } else { 28.0 },
            letters: if is_slim { 13.0 } else { 14.0 },
            spare: if is_slim { 1.4 } else { 1.12 },
            has_grip: own >= SMALL,
        }
    }

    fn room(&self, own: f32) -> f32 {
        let grip = if self.has_grip { 14.0 + self.gap } else { 0.0 };
        let around = 2.0 * self.pad + self.before + 18.0 + self.gap + self.out;
        (own - around - grip).max(24.0)
    }
}

#[derive(Clone, Copy)]
struct Robe {
    back: Color,
    end: Color,
    ink: Color,
    line: Color,
    border: f32,
    corners: f32,
    glow: f32,
    is_upright: bool,
}

impl Robe {
    fn of(order: Order<'_>, palette: &Palette) -> Self {
        let opacity = order.number(&order.strip.opacity);
        let is_upright = order.is_upright();
        let Some(look) = &order.strip.look else {
            let back = style::fade(palette.background, opacity);
            return Self {
                back,
                end: back,
                ink: palette.text,
                line: style::fade(palette.border, 0.8),
                border: 1.0,
                corners: ROUND,
                glow: 0.0,
                is_upright,
            };
        };
        let read = |id: &str, usual: Color| colour(order.word(id)).unwrap_or(usual);
        let back = read(&look.colour, palette.background);
        Self {
            back: style::fade(back, opacity),
            end: style::fade(read(&look.second, back), opacity),
            ink: read(&look.text, palette.text),
            line: read(&look.line, palette.border),
            border: order.number(&look.border),
            corners: order.number(&look.corners),
            glow: order.number(&look.glow),
            is_upright,
        }
    }

    fn worn(self, corners: f32, border: f32) -> container::Style {
        let angle = if self.is_upright { PI } else { PI / 2.0 };
        let across = Linear::new(angle);
        let across = across.add_stop(0.0, self.back).add_stop(1.0, self.end);
        let back = if self.back == self.end {
            Background::from(self.back)
        } else {
            across.into()
        };
        container::Style {
            background: Some(back),
            text_color: Some(self.ink),
            border: border::rounded(corners).color(self.line).width(border),
            ..container::Style::default()
        }
    }

    fn lit<'a>(self, corners: f32, shown: Element<'a, Message>) -> Element<'a, Message> {
        if self.glow < 1.0 {
            return shown;
        }
        let shadow = Shadow {
            color: style::fade(self.line, 0.6),
            offset: Vector::ZERO,
            blur_radius: self.glow,
        };
        stack![shown].push_under(below(corners, shadow)).into()
    }
}

#[derive(Clone, Copy)]
struct Sizes {
    letters: f32,
    slot: f32,
    sign: f32,
    pad: f32,
    gap: f32,
    room: f32,
    has_words: bool,
    is_brief: bool,
}

impl Sizes {
    fn tight(self, part: f32) -> Self {
        let between = |least: f32, most: f32| least + (most - least) * part;
        Self {
            slot: between(TIGHT, SLOT),
            sign: between(TIGHT - 1.0, SIGN).min(SIGN),
            pad: between(1.0, PAD),
            gap: between(1.0, 6.0),
            has_words: false,
            is_brief: true,
            ..self
        }
    }

    fn inner(self) -> f32 {
        self.gap.min(4.0)
    }
}

struct Live<'a, 'b> {
    order: Order<'a>,
    sizes: &'b Sizes,
    ink: Color,
    is_upright: bool,
}

fn runs<'a>(strip: &Strip, style: &str, parts: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut runs: Vec<Vec<&str>> = Vec::new();
    let mut was_alone = true;
    for part in parts {
        let sample = strip.samples.get(*part);
        let is_alone = sample.is_some_and(|sample| sample.alone);
        let is_first = sample.is_some_and(|sample| sample.first);
        let is_new = match style {
            "parts" => true,
            "islands" => is_alone || was_alone || is_first,
            _ => false,
        };
        if is_new || runs.is_empty() {
            runs.push(Vec::new());
        }
        if let Some(run) = runs.last_mut() {
            run.push(part);
        }
        was_alone = is_alone;
    }
    runs
}

impl<'a> Look<'a> {
    fn samples(&self, live: &Live<'a, '_>, part: &'a str) -> Vec<Element<'a, Message>> {
        let palette = self.palette;
        let (order, sizes) = (live.order, live.sizes);
        let sample = order.strip.samples.get(part);
        let list = sample.and_then(|sample| sample.pictures.as_deref());
        let list = list.and_then(|id| order.field(id));
        let apps = list.map_or_else(Vec::new, |field| {
            let Kind::List { options, .. } = &field.kind else {
                return Vec::new();
            };
            let chosen = self.open.items(field).into_iter();
            let chosen = chosen.filter_map(|item| options.iter().find(|one| one.value == item));
            let shown = chosen.filter_map(|one| self.open.icon(one.picture.as_deref()?));
            let side = (sizes.sign + 4.0).min(sizes.slot);
            let shown = shown.map(|icon| image(icon.clone()).width(side).height(side).into());
            let count = if sizes.is_brief { 1 } else { PICTURES };
            shown.take(count).collect()
        });
        if !apps.is_empty() {
            return apps;
        }
        let dots = sample.map_or(0, |sample| sample.dots);
        if dots > 0 {
            let dots = (0..dots).map(|dot| {
                let is_long = dot == 0 && !live.is_upright;
                let long = if is_long { 2.5 * DOT } else { DOT };
                let ink = if dot == 0 {
                    palette.accent
                } else {
                    palette.muted
                };
                let dot = container(space()).width(long).height(DOT);
                dot.style(move |_| style::pill(ink, ink, DOT / 2.0)).into()
            });
            let count = if live.is_upright { 1 } else { usize::MAX };
            return dots.take(count).collect();
        }
        let known = sample.map_or(&[][..], |sample| &sample.signs);
        let icons = known.iter().filter_map(|name| Icon::named(name));
        let mut icons: Vec<Icon> = icons.collect();
        if icons.is_empty() && sample.is_none_or(|sample| sample.text.is_none()) {
            icons.push(order.option(part).map_or(Icon::Terminal, symbol_of));
        }
        if sizes.is_brief {
            icons.truncate(1);
        }
        let icons = icons
            .into_iter()
            .map(|icon| sign(icon, sizes.sign, live.ink).into());
        let mut shown: Vec<Element<'a, Message>> = icons.collect();
        let words = sample.and_then(|sample| {
            if sizes.has_words {
                sample.text.as_deref()
            } else {
                sample.short.as_deref()
            }
        });
        shown.extend(words.map(|words| {
            let size = if live.is_upright {
                sizes.letters.min(CLOCK)
            } else {
                sizes.letters
            };
            let words = text(words).size(size).font(fonts::heading());
            words.color(live.ink).wrapping(text::Wrapping::None).into()
        }));
        shown
    }

    pub fn brief(&self, order: Order<'a>, part: &'a str) -> (f32, Vec<Element<'a, Message>>) {
        let sizes = Sizes {
            letters: CLOCK,
            slot: SLOT,
            sign: SIGN,
            pad: PAD,
            gap: 6.0,
            room: SLOT,
            has_words: false,
            is_brief: true,
        };
        let live = Live {
            order,
            sizes: &sizes,
            ink: self.palette.text,
            is_upright: false,
        };
        let sample = order.strip.samples.get(part);
        let dots = sample.map_or(0, |sample| sample.dots) as f32;
        let words = sample.and_then(|sample| sample.short.as_deref());
        let wide = match words {
            _ if dots > 0.0 => 1.5 * DOT + dots * (DOT + 6.0) - 6.0,
            Some(words) => fonts::width(words, CLOCK) * 1.1,
            None => SIGN + 4.0,
        };
        (wide, self.samples(&live, part))
    }

    fn live_part(&self, live: &Live<'a, '_>, part: &'a str) -> Element<'a, Message> {
        let palette = self.palette;
        let sizes = live.sizes;
        let is_marked = live.order.marked() == Some(part);
        let inside = along(live.is_upright, self.samples(live, part), 6.0);
        let shown = if live.is_upright {
            container(inside).center_x(sizes.room).center_y(sizes.slot)
        } else {
            let inset = (sizes.slot - sizes.sign) / 2.0;
            container(inside).padding([0.0, inset]).center_y(sizes.room)
        };
        let shown = shown.style(move |_| style::carried(&palette, is_marked));
        container(shown).id(of_spot(part)).into()
    }

    fn live_zone(
        &self,
        live: &Live<'a, '_>,
        zone: usize,
        parts: &[&'a str],
        style: &str,
        robe: Robe,
    ) -> Element<'a, Message> {
        let sizes = live.sizes;
        let is_whole = style == "solid";
        let islands = runs(live.order.strip, style, parts).into_iter().map(|run| {
            let run = run.into_iter().map(|part| self.live_part(live, part));
            let run = container(along(live.is_upright, run.collect(), sizes.inner()));
            if is_whole {
                run.into()
            } else {
                let run = run
                    .padding(sizes.pad)
                    .style(move |_| robe.worn(robe.corners, robe.border));
                robe.lit(robe.corners, run.into())
            }
        });
        let islands = along(live.is_upright, islands.collect(), sizes.gap);
        let least = container(islands).id(of_side(&zone.to_string()));
        let align = [Alignment::Start, Alignment::Center, Alignment::End][zone];
        let long = if zone == 1 { Shrink } else { Fill };
        if live.is_upright {
            let zone = container(least.center_x(Fill)).width(Fill).height(long);
            zone.align_y(align).into()
        } else {
            let zone = container(least.center_y(Fill)).width(long).height(Fill);
            zone.align_x(align).into()
        }
    }

    fn sizes(&self, order: Order<'a>, zones: &Zones<'a>, style: &str, room: f32) -> Sizes {
        let strip = order.strip;
        let is_upright = order.is_upright();
        let is_whole = style == "solid";
        let thick = order.number(order.thick());
        let around = if is_whole { 12.0 } else { APART + 2.0 * PAD };
        let whole = Sizes {
            letters: order.number(&strip.text),
            slot: SLOT,
            sign: SIGN,
            pad: PAD,
            gap: 6.0,
            room: (thick - around).max(SIGN),
            has_words: !is_upright,
            is_brief: is_upright,
        };
        let long = |sizes: &Sizes, part: &str| {
            if is_upright {
                return sizes.slot;
            }
            let sample = strip.samples.get(part);
            let words = sample.and_then(|sample| {
                let words = if sizes.has_words {
                    &sample.text
                } else {
                    &sample.short
                };
                words.as_deref()
            });
            let words = words.map(|words| fonts::width(words, sizes.letters) * 1.1);
            let dots = sample.map_or(0, |sample| sample.dots);
            let count = sample.map_or(0, |sample| sample.signs.len());
            let has_pictures = sample.is_some_and(|sample| sample.pictures.is_some());
            let signs = match () {
                () if dots > 0 => dots,
                () if words.is_some() => count,
                () if sizes.is_brief => 1,
                () if has_pictures => PICTURES,
                () => count.max(1),
            };
            let between = signs + usize::from(words.is_some());
            let between = 6.0 * between.saturating_sub(1) as f32;
            let signs = signs as f32 * sizes.sign;
            sizes.slot - sizes.sign + signs + words.unwrap_or_default() + between
        };
        let taken = |sizes: &Sizes| {
            let [first, middle, last] = [0, 1, 2].map(|zone| {
                let runs = runs(strip, style, &zones[zone]);
                let pad = if is_whole { 0.0 } else { 2.0 * sizes.pad };
                let runs = runs.iter().map(|run| {
                    let parts = run.iter().map(|part| long(sizes, part) + sizes.inner());
                    parts.sum::<f32>() - sizes.inner() + pad + sizes.gap
                });
                runs.sum::<f32>()
            });
            2.0 * first.max(last) + middle
        };
        let shorter = Sizes {
            has_words: false,
            ..whole
        };
        let steps = (0..=STEPS).rev();
        let steps = steps.map(|step| whole.tight(step as f32 / STEPS as f32));
        let mut fitting = [whole, shorter].into_iter().chain(steps);
        let fitting = fitting.find(|sizes| taken(sizes) <= room);
        fitting.unwrap_or_else(|| whole.tight(0.0))
    }

    fn preview(&self, order: Order<'a>, zones: &Zones<'a>, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let strip = order.strip;
        let edge = order.word(&strip.edge);
        let style = order.word(&strip.style);
        let is_whole = style == "solid";
        let is_upright = order.is_upright();
        let thick = order.number(order.thick());
        let robe = Robe::of(order, &palette);
        let along = if is_upright { HIGH } else { room };
        let sizes = self.sizes(order, zones, style, along - 2.0 * ENDS);
        let live = Live {
            order,
            sizes: &sizes,
            ink: robe.ink,
            is_upright,
        };
        let shown = zones
            .iter()
            .enumerate()
            .map(|(zone, parts)| self.live_zone(&live, zone, parts, style, robe));
        let shown: Element<'a, Message> = if is_upright {
            Column::with_children(shown).into()
        } else {
            Row::with_children(shown).into()
        };
        let apart = if is_whole { 0.0 } else { APART };
        let around = match edge {
            "bottom" => Padding::from([0.0, ENDS]).bottom(apart),
            "left" => Padding::from([ENDS, 0.0]).left(apart),
            "right" => Padding::from([ENDS, 0.0]).right(apart),
            _ => Padding::from([0.0, ENDS]).top(apart),
        };
        let bar = container(shown).padding(around).clip(true);
        let bar = if is_upright {
            bar.width(thick).height(Fill)
        } else {
            bar.width(Fill).height(thick)
        };
        let bar = bar.style(move |_| {
            if is_whole {
                robe.worn(0.0, robe.border)
            } else {
                container::Style::default()
            }
        });
        let bar: Element<'a, Message> = container(bar).id(of_side("all")).into();
        let bar = if is_whole { robe.lit(0.0, bar) } else { bar };
        let place = container(bar).width(Fill).height(HIGH);
        let place = match edge {
            "bottom" => place.align_bottom(HIGH),
            "right" => place.align_right(Fill),
            _ => place,
        };
        let bars = self.open.description.pages.iter();
        let bars = bars.filter_map(|page| page.bars.as_ref()).next();
        let picture = bars.and_then(|bars| {
            let main = Table::of(self.open, bars).chief()?;
            part(self.open, bars, main, true)
        });
        let wall = Wall {
            picture,
            back: palette.raised,
            high: HIGH,
        };
        let frame = container(space()).width(Fill).height(HIGH);
        let frame = frame.style(move |_| style::outline(&palette));
        stack![wall, place, frame].into()
    }

    fn inline(&self, id: &str) -> Option<Element<'a, Message>> {
        let field = self.open.description.field(id)?;
        let look = self.of(field);
        let Kind::Choice { options, .. } = &field.kind else {
            return None;
        };
        let wide = spread::width(options);
        let segments = look.segments(field, wide);
        let label = text(field.label.as_str()).size(14).color(look.palette.text);
        let can = !self.open.is_usual(field);
        let line = row![
            label,
            container(segments).width(wide),
            look.back(can.then_some(field))
        ];
        let is_lit = self.app.is_lit(&field.id);
        let palette = self.palette;
        let line = container(line.spacing(10).align_y(Center))
            .style(move |_| style::lit(&palette, is_lit));
        Some(container(line).id(field_id(&field.id)).into())
    }

    fn sliders(&self, order: Order<'a>, room: f32) -> Element<'a, Message> {
        let strip = order.strip;
        let count = (((room + GAP) / (LEAST + GAP)) as usize).clamp(1, 3);
        let own = (room - GAP * (count as f32 - 1.0)) / count as f32;
        let look = self.with(Frame::Column, own);
        let fields = [order.thick(), &strip.text, &strip.opacity];
        let fields = fields.into_iter().filter_map(|id| order.field(id));
        let fields = fields.map(|field| container(look.stacked(field)).width(own).into());
        let fields = Row::with_children(fields).spacing(GAP);
        fields.wrap().vertical_spacing(14.0).into()
    }

    fn part_height(&self, order: Order<'a>, part: &'a str, own: f32) -> f32 {
        let line = Line::of(own);
        let words = fonts::width(order.label(part), line.letters);
        let lines = (words * line.spare / line.room(own)).ceil();
        let extra = if order.marked() == Some(part) {
            TOOLS
        } else {
            0.0
        };
        (lines * LINE + 10.0).max(ROW) + extra
    }

    fn part_line(&self, order: Order<'a>, part: &'a str, own: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let shape = Line::of(own);
        let is_marked = order.marked() == Some(part);
        let icon = order.option(part).map_or(Icon::Terminal, symbol_of);
        let ink = if is_marked {
            palette.accent
        } else {
            palette.muted
        };
        let grip = shape.has_grip;
        let grip = grip.then(|| sign(Icon::GripVertical, 14.0, palette.muted));
        let high = self.part_height(order, part, own) - if is_marked { TOOLS } else { 0.0 };
        let name = text(order.label(part)).size(shape.letters);
        let name = name
            .color(palette.text)
            .wrapping(text::Wrapping::WordOrGlyph);
        let name = row![grip, sign(icon, 18.0, ink), name.width(Fill)];
        let name = name.spacing(shape.gap).align_y(Center).height(high);
        let name = container(name.width(Fill)).padding(Padding::ZERO.left(shape.before));
        let name = stop(of_part(part), name);
        let act = |act: Act| self.is_free.then_some(Message::Strip(act));
        let out = button(center(sign(Icon::X, 14.0, palette.muted)))
            .width(shape.out)
            .height(high)
            .padding(0)
            .style(move |_, status| style::quiet(&palette, status, false))
            .on_press_maybe(act(Act::Out(part.to_owned())));
        let line = row![container(name).width(Fill), stop(of_out(part), out)];
        let tools = is_marked.then(|| {
            let tools = WAYS.map(|towards| {
                let turns = match towards {
                    Towards::Up => 0,
                    Towards::Right => 1,
                    Towards::Down => 2,
                    Towards::Left => 3,
                };
                let can = order.next(part, towards).is_some();
                let ink = if can { palette.text } else { palette.muted };
                let face = turned_sign((Icon::ArrowUp, turns), 16.0, ink);
                let step = act(Act::Step(part.to_owned(), towards)).filter(|_| can);
                let tool = button(center(face))
                    .width(Fill)
                    .height(32)
                    .padding(0)
                    .style(move |_, status| style::soft(&palette, status))
                    .on_press_maybe(step);
                container(stop(of_step(part, towards), tool))
                    .width(Fill)
                    .into()
            });
            let tools = Row::with_children(tools).spacing(6);
            container(tools)
                .height(TOOLS)
                .padding(Padding::from([0, 8]))
        });
        container(column![line, tools])
            .width(Fill)
            .style(move |_| style::carried(&palette, is_marked))
            .into()
    }

    fn cards(&self, order: Order<'a>, zones: &Zones<'a>, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let gap = if room < WIDE { 10.0 } else { 16.0 };
        let own = (room - 2.0 * gap) / 3.0;
        let heights = zones.iter().map(|parts| {
            let parts = parts
                .iter()
                .map(|part| self.part_height(order, part, own) + 4.0);
            parts.sum::<f32>().max(EMPTY)
        });
        let high = heights.fold(0.0, f32::max) + TITLE + 22.0;
        let cards = zones.iter().zip(order.names()).enumerate();
        let cards = cards.map(|(zone, (parts, name))| {
            let title = text(name)
                .size(14)
                .font(fonts::heading())
                .color(palette.muted);
            let title = container(title).height(TITLE).padding([4, 6]);
            let rows = parts.iter().map(|part| self.part_line(order, part, own));
            let rows = Column::with_children(rows).spacing(4);
            let empty = parts.is_empty().then(|| {
                let words = small(tr!("Drop a part here"), &palette).size(12);
                dashed(center(words).height(EMPTY), palette.muted, 8.0)
            });
            let id = order.strip.lists.get(zone).map(|id| field_id(id));
            let inside = container(column![title, rows, empty])
                .width(Fill)
                .height(Fill);
            let inside = match id {
                Some(id) => inside.id(id),
                None => inside,
            };
            container(inside)
                .id(of_zone(&zone.to_string()))
                .width(own)
                .height(high)
                .padding([10.0, Line::of(own).pad])
                .style(move |_| style::panel(&palette))
                .into()
        });
        Row::with_children(cards).spacing(gap).into()
    }

    fn spare(&self, order: Order<'a>, page: &'a Page) -> Element<'a, Message> {
        let palette = self.palette;
        let off = order.off();
        let none = off.is_empty().then(|| {
            let words = small(tr!("Every part is in the bar."), &palette);
            container(words).height(38).align_y(Center).into()
        });
        let chips = off.into_iter().map(|option| {
            let face = row![
                sign(symbol_of(option), 18.0, palette.muted),
                text(option.label.as_str()).size(14).color(palette.text)
            ];
            let chip = container(face.spacing(10).align_y(Center))
                .height(38)
                .padding([0, 14])
                .align_y(Center)
                .style(move |_| style::chip(&palette));
            stop(of_part(&option.value), chip)
        });
        let title = text(tr!("Not in the bar")).size(14).font(fonts::heading());
        let title = container(title.color(palette.muted))
            .height(38)
            .align_y(Center);
        let chips = std::iter::once(title.padding(Padding::ZERO.right(8)).into())
            .chain(none)
            .chain(chips);
        let chips = Row::with_children(chips).spacing(10).align_y(Center);
        let makes = order.strip.makes.as_ref().map(|makes| {
            let link = button(text(makes.label.as_str()).size(14))
                .padding([9, 8])
                .style(move |_, status| style::reset(&palette, status))
                .on_press_maybe(press(makes, None));
            stop(of_button(&page.title, makes), link)
        });
        let inside = row![
            container(chips.wrap().vertical_spacing(8.0)).width(Fill),
            makes
        ];
        let inside = container(inside.spacing(12).align_y(Center))
            .width(Fill)
            .padding([10, 16]);
        let inside = container(inside).id(of_zone("off")).width(Fill);
        dashed(inside, palette.muted, 12.0)
    }

    pub fn strip(self, strip: &'a Strip, width: f32) -> Element<'a, Message> {
        let room = (width - 2.0 * AROUND).min(BROAD);
        let look = Self { room, ..self };
        let palette = look.palette;
        let order = Order::of(look.open, strip);
        let zones = order.zones();
        let inside = room - 32.0;
        let places = [&strip.edge, &strip.style].into_iter();
        let places = places.filter_map(|id| look.inline(id));
        let places = Row::with_children(places).spacing(24).align_y(Center);
        let shape = column![
            places.wrap().vertical_spacing(10.0),
            look.preview(order, &zones, inside),
            look.sliders(order, inside)
        ];
        let shape = container(shape.spacing(16).width(Fill))
            .padding(16)
            .style(move |_| style::panel(&palette));
        let hint = tr!(
            "Drag them here or in the bar above. Arrow keys work too, and Delete takes a part out."
        );
        let can = look.is_free && !order.is_usual();
        let usual = button(text(tr!("Reset the parts")).size(13))
            .padding([6, 12])
            .style(move |_, status| style::reset(&palette, status))
            .on_press_maybe(can.then_some(Message::Strip(Act::Usual)));
        let title = text(tr!("Parts")).size(16).font(fonts::heading());
        let head = row![
            title,
            small(hint, &palette).size(12).width(Fill),
            stop(USUAL, usual)
        ];
        let head = head.spacing(20).align_y(Center);
        let (above, below) = split(look.page, strip);
        let parts = column![
            head,
            look.cards(order, &zones, room),
            look.spare(order, look.page)
        ];
        let face = |part: &str| Face {
            part: part.to_owned(),
            label: order.label_of(part),
            icon: order.option(part).map_or(Icon::Terminal, symbol_of),
        };
        let carry = Carry {
            content: column![shape, look.sections(above.iter(), room), parts.spacing(12)]
                .spacing(22)
                .into(),
            zones: zones
                .clone()
                .map(|parts| parts.into_iter().map(face).collect()),
            off: order
                .off()
                .iter()
                .map(|option| face(&option.value))
                .collect(),
            is_upright: order.is_upright(),
            is_free: look.is_free,
            palette,
        };
        let whole = column![look.head()]
            .extend(look.notes())
            .push(carry)
            .push(look.sections(below.iter(), room));
        Self::framed(whole.spacing(22), BROAD, palette)
    }
}

impl Order<'_> {
    fn label_of(self, part: &str) -> String {
        let option = self.option(part);
        option.map_or_else(|| part.to_owned(), |option| option.label.clone())
    }
}
