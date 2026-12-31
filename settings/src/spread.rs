use crate::app::Message;
use crate::fonts;
use crate::outline::{are_parts_spread, of_field, offered, stop, ticked};
use crate::page::{Look, choice, picker, small};
use crate::palette::Palette;
use crate::signs::{turned, turned_sign};
use crate::style;
use iced::widget::{Column, Row, button, center, column, container, space, text};
use iced::{Center, Element, Fill};
use std::collections::BTreeMap;
use zestshell_common::tr;
use zestshell_settings_protocol::{Choice, Field, Kind};

const HIGH: f32 = 30.0;
const EDGE: f32 = 3.0;
const GAP: f32 = 2.0;
const INSET: f32 = 8.0;
const LEAST: f32 = 40.0;
const LETTERS: f32 = 13.0;
const SIGN: f32 = 18.0;
const SHARES: usize = 5;
const SHARE: f32 = 42.0;
const APART: f32 = 6.0;
const TILE: f32 = 52.0;
const NOTE: f32 = 12.0;
const NOTE_LINE: f32 = 16.0;

pub struct Cell<'a> {
    pub id: String,
    pub label: &'a str,
    pub sign: Option<&'a str>,
    pub is_chosen: bool,
    pub press: Option<Message>,
}

fn columns(count: usize, fitting: usize) -> usize {
    let rows = count.div_ceil(fitting.max(1)).max(1);
    count.div_ceil(rows).max(1)
}

pub fn width(options: &[Choice]) -> f32 {
    let widths = options.iter().map(|option| match option.sign {
        Some(_) => SIGN,
        None => fonts::width(&option.label, LETTERS).ceil(),
    });
    let widest = widths.fold(0.0, f32::max) + 2.0 * (INSET + 2.0);
    let count = options.len() as f32;
    count * (widest.max(LEAST) + GAP) - GAP + 2.0 * EDGE
}

pub fn cells<'a>(
    cells: Vec<Cell<'a>>,
    most: usize,
    room: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let wide = |cell: &Cell| match cell.sign {
        Some(_) => SIGN,
        None => fonts::width(cell.label, LETTERS).ceil(),
    };
    let widest = cells.iter().map(wide).fold(0.0, f32::max) + 2.0 * INSET;
    let fitting = (room - 2.0 * EDGE + GAP) / (widest.max(LEAST) + GAP);
    let fitting = (fitting as usize).max(1);
    let rows = most.div_ceil(fitting).max(1) as f32;
    let across = columns(cells.len(), fitting);
    let buttons = cells.into_iter().map(|cell| {
        let face: Element<'a, Message> = match cell.sign.and_then(turned) {
            Some(icon) => turned_sign(icon, SIGN, palette.text).into(),
            None => text(cell.label)
                .size(LETTERS)
                .wrapping(text::Wrapping::None)
                .into(),
        };
        let is_chosen = cell.is_chosen;
        let button = button(center(face))
            .width(Fill)
            .height(HIGH)
            .padding(0)
            .clip(true)
            .style(move |_, status| {
                let mut style = style::segment(&palette, status, is_chosen);
                style.text_color = palette.text;
                style
            })
            .on_press_maybe(cell.press);
        container(stop(cell.id, button)).width(Fill).into()
    });
    let height = rows * (HIGH + GAP) - GAP + 2.0 * EDGE;
    let shown = container(grid(buttons.collect(), across, GAP))
        .width(Fill)
        .padding(EDGE)
        .style(move |_| style::well(&palette));
    container(shown).width(Fill).height(height).into()
}

fn grid<'a>(mut cells: Vec<Element<'a, Message>>, across: usize, gap: f32) -> Element<'a, Message> {
    let mut rows = Column::new().spacing(gap);
    while !cells.is_empty() {
        let rest = cells.split_off(across.min(cells.len()));
        let empty = across - cells.len();
        let row = Row::with_children(cells).spacing(gap);
        let empty = (0..empty).map(|_| space().width(Fill).into());
        rows = rows.push(row.extend(empty));
        cells = rest;
    }
    rows.into()
}

impl<'a> Look<'a> {
    pub fn spread(
        &self,
        field: &'a Field,
        options: Vec<&'a Choice>,
        most: usize,
        room: f32,
    ) -> Element<'a, Message> {
        let value = self.open.value(field).as_str();
        let shown = options.into_iter().map(|option| Cell {
            id: of_field(&field.id, &format!("option {}", option.value)),
            label: &option.label,
            sign: option.sign.as_deref(),
            is_chosen: value == Some(option.value.as_str()),
            press: self
                .is_free
                .then(|| Message::Set(field.id.clone(), option.value.as_str().into())),
        });
        cells(shown.collect(), most, room, self.palette)
    }

    pub fn segments(&self, field: &'a Field, room: f32) -> Element<'a, Message> {
        let Kind::Choice { options, .. } = &field.kind else {
            return space().into();
        };
        let shown: Vec<&Choice> = offered(options).collect();
        let count = shown.len();
        let segments = self.spread(field, shown, count, room);
        if options.iter().all(|option| option.note.is_none()) {
            return segments;
        }
        let lines = options.iter().filter_map(|option| option.note.as_deref());
        let lines = lines.map(|note| (fonts::width(note, NOTE) / (room * 0.9)).ceil());
        let height = lines.fold(1.0, f32::max) * NOTE_LINE;
        let value = self.open.value(field).as_str();
        let mut chosen = options.iter();
        let chosen = chosen.find(|option| value == Some(option.value.as_str()));
        let note = chosen.and_then(|option| option.note.as_deref());
        let note = small(note.unwrap_or_default(), &self.palette).size(NOTE);
        column![segments, container(note).width(Fill).height(height)]
            .spacing(6)
            .into()
    }

    pub fn tiles(
        &self,
        field: &'a Field,
        options: &'a [Choice],
        room: f32,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let chosen = self.open.items(field);
        let widths = options.iter().map(|one| fonts::width(&one.label, LETTERS));
        let widest = widths.fold(LEAST, f32::max) + 2.0 * INSET;
        let fitting = ((room + APART) / (widest + APART)) as usize;
        let across = columns(options.len(), fitting);
        let tiles = options.iter().map(|option| {
            let is_on = chosen.contains(&option.value.as_str());
            let icon = option.sign.as_deref().and_then(turned);
            let colour = if is_on { palette.accent } else { palette.muted };
            let icon = icon.map(|icon| turned_sign(icon, SIGN, colour));
            let label = text(option.label.as_str()).size(LETTERS);
            let label = label.color(palette.text).wrapping(text::Wrapping::None);
            let value = ticked(options, &chosen, &option.value, !is_on);
            let press = Message::Set(field.id.clone(), value);
            let tile = button(center(column![icon, label].spacing(4).align_x(Center)))
                .width(Fill)
                .height(TILE)
                .padding(0)
                .clip(true)
                .style(move |_, status| style::cell(&palette, status, is_on))
                .on_press_maybe(self.is_free.then_some(press));
            let id = of_field(&field.id, &format!("option {}", option.value));
            container(stop(id, tile)).width(Fill).into()
        });
        grid(tiles.collect(), across, APART)
    }

    pub fn halves(&self, field: &'a Field, room: f32) -> Element<'a, Message> {
        let whole = choice(self.open, field, None, self.is_free, self.palette);
        let label = field.second.as_deref().unwrap_or_default();
        let label = text(label).size(14).color(self.palette.text);
        let parts = self.open.parts(field);
        let part = if are_parts_spread(field) {
            let mut counts: BTreeMap<Option<&str>, usize> = BTreeMap::new();
            if let Kind::Choice { options, .. } = &field.kind {
                for option in options {
                    *counts.entry(option.group.as_deref()).or_default() += 1;
                }
            }
            let most = counts.into_values().max().unwrap_or(1);
            self.spread(field, parts, most, room)
        } else {
            let value = self.open.value(field).as_str();
            let part = parts
                .into_iter()
                .find(|part| Some(part.value.as_str()) == value);
            let words = part.map_or("", |part| part.label.as_str());
            let face = text(words).size(14).wrapping(text::Wrapping::None);
            let face = container(face).width(Fill).clip(true).into();
            picker(
                self.open,
                field,
                Some(0),
                face,
                None,
                self.is_free,
                self.palette,
            )
        };
        column![whole, container(label).padding([6, 0]), part]
            .spacing(6)
            .into()
    }

    pub fn shares(
        &self,
        field: &'a Field,
        options: &'a [Choice],
        room: f32,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let own = self.open.items(field);
        let across = ((room + APART) / (LEAST + APART)) as usize;
        let cells = options.iter().map(|option| {
            let is_here = own.contains(&option.value.as_str());
            let holder = self.open.holder(field, &option.value);
            let where_to = match holder {
                _ if is_here => tr!("here"),
                Some(holder) => holder.label.as_str(),
                None => tr!("any"),
            };
            let colour = if is_here { palette.text } else { palette.muted };
            let line = |words: text::Text<'a>| words.wrapping(text::Wrapping::None);
            let face = column![
                line(text(option.label.as_str()).size(13).color(palette.text)),
                line(text(where_to).size(10.5).color(colour))
            ];
            let press = Message::Share(field.id.clone(), option.value.clone());
            let cell = button(center(face.align_x(Center)))
                .width(Fill)
                .height(SHARE)
                .padding(0)
                .clip(true)
                .style(move |_, status| style::cell(&palette, status, is_here))
                .on_press_maybe(self.is_free.then_some(press));
            let id = of_field(&field.id, &format!("option {}", option.value));
            container(stop(id, cell)).width(Fill).into()
        });
        grid(cells.collect(), across.clamp(1, SHARES), APART)
    }
}
