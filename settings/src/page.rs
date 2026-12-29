use crate::app::{App, LINE, LIST, List, Message, Open, Section, field_id, list_id, search_id};
use crate::desk::{self, Towards};
use crate::fonts;
use crate::outline::{
    self, has_reset, is_long, of_button, of_field, of_item, of_picker, of_shift, stop, ticked,
};
use crate::palette::{Palette, colour};
use crate::popup::Popup;
use crate::room::room_for;
use crate::signs::{self, sign};
use crate::style;
use crate::thumbnail::ICON;
use iced::widget::{
    Column, Row, button, center, checkbox, column, container, image, row, scrollable, slider,
    space, text, text_input, toggler,
};
use iced::{Alignment, Center, Color, Element, Fill, Font, Length, Padding, Size};
use serde_json::Value as Json;
use std::path::Path;
use zestshell_common::tr;
use zestshell_settings_protocol::{Choice, Field, Group, Kind, Monitor, Page};
use zestshell_ui::Icon;

pub const WIDTH: f32 = 780.0;
pub const AROUND: f32 = 24.0;
pub const HEAD: f32 = 44.0;
const CONTROL: f32 = 330.0;
const NARROW: f32 = 600.0;
const TWO_COLUMNS: f32 = 420.0;
const INSIDE: f32 = 18.0;
const EDGE: f32 = 4.0;
const DOT: f32 = 6.0;
const GUTTER: f32 = INSIDE - EDGE;
const DESK_EDGE: f32 = 16.0;
const RESET: Size = Size::new(62.0, 30.0);
const LETTER: f32 = 7.0;
const PICTURE: Size = Size::new(96.0, 54.0);
const ARROW: char = '\u{e800}';
const CHECK: char = '\u{f00c}';
const DESK: Size = Size::new(680.0, 190.0);
const GAP: f32 = 6.0;
const ONE_COLUMN: usize = 6;
const FONT_SIZE: f32 = 58.0;
const SPARE: usize = 3;

pub fn small<'a>(words: impl text::IntoFragment<'a>, palette: &Palette) -> text::Text<'a> {
    text(words).size(13).color(palette.muted)
}

pub fn soft<'a>(
    label: &'a str,
    message: Option<Message>,
    palette: Palette,
) -> Element<'a, Message> {
    button(text(label).size(14))
        .padding([6, 14])
        .style(move |_, status| style::soft(&palette, status))
        .on_press_maybe(message)
        .into()
}

fn with_room<'a>(
    label: &'a str,
    other: &'a str,
    message: Option<Message>,
    palette: Palette,
) -> Element<'a, Message> {
    let label = room_for(text(label).size(14), text(other).size(14));
    button(label)
        .padding([6, 14])
        .style(move |_, status| style::soft(&palette, status))
        .on_press_maybe(message)
        .into()
}

pub fn dot<'a>(is_shown: bool, palette: Palette) -> Element<'a, Message> {
    let dot = container(space()).width(DOT).height(DOT);
    dot.style(move |_| style::dot(&palette, is_shown)).into()
}

pub fn heading<'a>(
    icon: Icon,
    title: &'a str,
    under: impl text::IntoFragment<'a>,
    palette: &Palette,
) -> Row<'a, Message> {
    let colours = *palette;
    let tile = container(sign(icon, 24.0, palette.accent))
        .center(HEAD)
        .style(move |_| style::tile(&colours));
    let title = text(title).size(24).font(fonts::heading()).line_height(1.2);
    let words = column![
        title.wrapping(text::Wrapping::None),
        small(under, palette).line_height(1.2)
    ];
    let words = container(words).width(Fill).clip(true);
    row![tile, words].spacing(14).align_y(Center)
}

pub fn page_view<'a>(
    app: &'a App,
    section: &'a Section,
    open: &'a Open,
    page: &'a Page,
    width: f32,
) -> Element<'a, Message> {
    let palette = app.palette;
    let room = (width - 2.0 * AROUND).min(WIDTH) - 2.0 * INSIDE;
    let program = app.places.get(app.chosen);
    let program = program.map_or("", |place| place.name.as_str());
    let head = heading(signs::of_page(&page.title), &page.title, program, &palette);
    let mut parts = column![head].spacing(20).max_width(WIDTH).width(Fill);
    if let Some(problem) = &open.description.problem {
        let banner = container(text(problem.as_str()).size(14))
            .width(Fill)
            .padding(14)
            .style(move |_| style::banner(&palette, palette.warning));
        parts = parts.push(banner);
    }
    if let Some(note) = &page.note {
        parts = parts.push(small(note.as_str(), &palette));
    }
    let resets = page
        .groups
        .iter()
        .flat_map(|group| &group.fields)
        .any(has_reset);
    let look = Look {
        app,
        open,
        is_free: !section.saving,
        resets,
        room,
        palette,
    };
    for group in &page.groups {
        parts = parts.push(look.group(group));
    }
    parts.into()
}

struct Look<'a> {
    app: &'a App,
    open: &'a Open,
    is_free: bool,
    resets: bool,
    room: f32,
    palette: Palette,
}

impl<'a> Look<'a> {
    fn group(&self, group: &'a Group) -> Element<'a, Message> {
        let palette = self.palette;
        let mut head = Column::new().spacing(3);
        if let Some(title) = &group.title {
            head = head.push(text(title.as_str()).size(15).font(fonts::heading()));
        }
        if let Some(note) = &group.note {
            head = head.push(small(note.as_str(), &palette));
        }
        let has_head = group.title.is_some() || group.note.is_some();
        let head = has_head.then_some(head);
        let mut lines = Column::new().width(Fill);
        for (at, field) in group.fields.iter().enumerate() {
            if at > 0 {
                let line = container(space()).width(Fill).height(1);
                let line = line.style(move |_| style::hairline(&palette));
                lines = lines.push(container(line).padding([0.0, INSIDE]));
            }
            lines = lines.push(self.line(field));
        }
        let card = (!group.fields.is_empty())
            .then(|| container(lines).style(move |_| style::card(&palette)));
        column![head, card].spacing(10).width(Fill).into()
    }

    fn line(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let is_lit = self.app.is_lit(&field.id);
        let inside = container(self.field(field))
            .width(Fill)
            .padding(Padding::from([10.0, GUTTER]).left(0))
            .style(move |_| style::lit(&palette, is_lit));
        container(inside)
            .id(field_id(&field.id))
            .width(Fill)
            .padding(EDGE)
            .into()
    }

    fn reset(&self, field: &'a Field) -> Option<Element<'a, Message>> {
        let palette = self.palette;
        let words = tr!("Reset");
        self.resets.then(|| {
            let can = has_reset(field) && !self.open.is_usual(field);
            let reset = can.then(|| {
                let reset = button(text(words).size(13))
                    .padding([6, 10])
                    .style(move |_, status| style::reset(&palette, status))
                    .on_press_maybe(self.is_free.then(|| Message::Reset(field.id.clone())));
                stop(of_field(&field.id, "reset"), reset)
            });
            container(reset)
                .width(
                    RESET
                        .width
                        .max(20.0 + LETTER * words.chars().count() as f32),
                )
                .height(RESET.height)
                .align_x(Alignment::End)
                .align_y(Center)
                .into()
        })
    }

    fn words(&self, field: &'a Field) -> Element<'a, Message> {
        let is_changed = self.open.changes.contains_key(&field.id);
        let label = text(field.label.as_str()).size(15);
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let help = help.map(|help| small(help, &self.palette));
        let dot = container(dot(is_changed, self.palette))
            .center_x(GUTTER)
            .center_y(20);
        row![dot, column![label, help].spacing(3).width(Fill)]
            .width(Fill)
            .into()
    }

    fn field(&self, field: &'a Field) -> Element<'a, Message> {
        let (open, is_free, room, palette) = (self.open, self.is_free, self.room, self.palette);
        let is_narrow = room < NARROW;
        let (words, reset) = (self.words(field), self.reset(field));
        match &field.kind {
            Kind::Monitors { monitors } => {
                let desk = desk_view(open, field, monitors, is_free, room, palette);
                let head = row![words, reset].spacing(8).align_y(Center);
                column![head, indented(desk)].spacing(12).into()
            }
            Kind::List { options, add } => {
                let add = add.as_deref().unwrap_or(tr!("Add"));
                let face = text(add).size(14).wrapping(text::Wrapping::None);
                let face = container(face).width(Fill).clip(true).into();
                let add = picker(open, field, None, face, None, is_free, palette);
                let head = beside(words, add, CONTROL.into(), reset, is_narrow);
                let items = items(open, field, options, is_free, is_narrow, palette);
                column![head, indented(items)].spacing(10).into()
            }
            Kind::Several { .. } => {
                let head = row![words, reset].spacing(8).align_y(Center);
                let boxes = control(open, field, is_free, room, palette);
                column![head, indented(boxes)].spacing(10).into()
            }
            _ => {
                let width = match field.kind {
                    Kind::Text | Kind::Font { .. } | Kind::Number { .. } | Kind::Choice { .. } => {
                        CONTROL.into()
                    }
                    _ => Length::Shrink,
                };
                let is_below = is_narrow && !matches!(field.kind, Kind::Toggle);
                let control = control(open, field, is_free, room, palette);
                beside(words, control, width, reset, is_below)
            }
        }
    }
}

fn indented(part: Element<'_, Message>) -> Element<'_, Message> {
    container(part)
        .width(Fill)
        .padding(Padding::ZERO.left(GUTTER))
        .into()
}

fn beside<'a>(
    words: Element<'a, Message>,
    control: Element<'a, Message>,
    width: Length,
    reset: Option<Element<'a, Message>>,
    is_below: bool,
) -> Element<'a, Message> {
    if is_below {
        let head = row![words, reset].spacing(8).align_y(Center);
        return column![head, indented(control)].spacing(8).into();
    }
    let control = container(control).width(width).align_x(Alignment::End);
    let control = row![reset, control].spacing(12).align_y(Center);
    row![words, control].spacing(12).align_y(Center).into()
}

fn control<'a>(
    open: &'a Open,
    field: &'a Field,
    is_free: bool,
    room: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let value = open.value(field);
    let id = &field.id;
    let set = move |value: Json| Message::Set(id.clone(), value);
    let own = move |what: &str| of_field(id, what);
    match &field.kind {
        Kind::Toggle => stop(
            own("control"),
            toggler(value.as_bool().unwrap_or(false))
                .on_toggle_maybe(is_free.then_some(move |on: bool| set(on.into())))
                .size(22)
                .style(style::switch(palette)),
        ),
        Kind::Text => stop(
            own("control"),
            text_input("", value.as_str().unwrap_or_default())
                .id(own("control"))
                .on_input_maybe(is_free.then_some(move |words: String| set(words.into())))
                .size(14)
                .padding([9, 12])
                .style(move |_, status| style::input(&palette, status, false)),
        ),
        Kind::Number {
            min,
            max,
            step,
            unit,
        } => {
            let number = value.as_f64().unwrap_or(*min);
            let shown = match unit {
                Some(unit) => format!("{number} {unit}"),
                None => number.to_string(),
            };
            let bar = slider(*min..=*max, number, move |number| {
                set(outline::number(number, *step))
            })
            .step(*step)
            .style(style::rail(palette));
            row![
                stop(own("control"), bar),
                text(shown).size(14).width(70).align_x(Alignment::End)
            ]
            .spacing(12)
            .align_y(Center)
            .into()
        }
        Kind::Choice { .. } => choice(open, field, None, is_free, palette),
        Kind::Font { sized, .. } => {
            let size = sized.then(|| size(open, field, is_free, palette));
            choice(open, field, size, is_free, palette)
        }
        Kind::Several { options } => {
            let chosen: Vec<&str> = value
                .as_array()
                .map(|all| all.iter().filter_map(Json::as_str).collect())
                .unwrap_or_default();
            let lines = options.iter().map(|option| {
                let others = chosen.clone();
                let toggle = move |on: bool| set(ticked(options, &others, &option.value, on));
                let tick = checkbox(chosen.contains(&option.value.as_str()))
                    .label(option.label.as_str())
                    .on_toggle_maybe(is_free.then_some(toggle))
                    .size(18)
                    .text_size(14)
                    .style(move |_, status| style::check(&palette, status));
                stop(own(&format!("option {}", option.value)), tick)
            });
            let has_two = options.len() > ONE_COLUMN && room >= TWO_COLUMNS;
            let columns = if has_two { 2 } else { 1 };
            let most = options.len().div_ceil(columns).max(1);
            let mut lines: Vec<Element<'a, Message>> = lines.collect();
            let mut columns = Row::new().spacing(20);
            while !lines.is_empty() {
                let rest = lines.split_off(most.min(lines.len()));
                columns = columns.push(Column::with_children(lines).spacing(9).width(Fill));
                lines = rest;
            }
            columns.into()
        }
        Kind::Colour => {
            let words = value.as_str().unwrap_or_default();
            let sample = container(space()).width(34).height(34).style(move |_| {
                style::sample(&palette, colour(words).unwrap_or(palette.background))
            });
            let is_wrong = open.is_wrong(field);
            let input = text_input("#rrggbb", words)
                .id(own("control"))
                .on_input_maybe(
                    is_free.then_some(move |words: String| set(words.trim().to_lowercase().into())),
                )
                .size(14)
                .padding(9)
                .width(120)
                .style(move |_, status| style::input(&palette, status, is_wrong));
            row![sample, stop(own("control"), input)]
                .spacing(8)
                .align_y(Center)
                .into()
        }
        Kind::File { .. } => file(open, field, is_free, palette),
        Kind::Action { button, disabled } => {
            let run = (!disabled).then(|| Message::Run(id.clone()));
            stop(own("control"), soft(button, run, palette))
        }
        Kind::Buttons { buttons } => {
            let buttons = buttons.iter().map(|button| {
                let run = (!button.disabled).then(|| Message::Run(button.id.clone()));
                let other = button.other.as_deref().unwrap_or_default();
                let shown = with_room(&button.label, other, run, palette);
                stop(of_button(id, button), shown)
            });
            Row::with_children(buttons).spacing(8).into()
        }
        Kind::Monitors { .. } | Kind::List { .. } => space().into(),
        Kind::Unknown => small(tr!("This needs a newer settings app"), &palette).into(),
    }
}

fn symbol<'a>(letter: char, colour: Color) -> text::Text<'a> {
    text(letter)
        .size(14)
        .font(Font::with_name("Iced-Icons"))
        .shaping(text::Shaping::Basic)
        .color(colour)
}

fn size<'a>(
    open: &'a Open,
    field: &'a Field,
    is_free: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let is_wrong = open.is_wrong(field);
    let write = move |words: String| {
        let is_part = |letter: &char| letter.is_ascii_digit() || *letter == '.';
        let size: String = words.chars().filter(is_part).take(4).collect();
        let name = open.value(field).as_str().unwrap_or_default();
        let value = format!("{} {size}", fonts::split(name).0);
        Message::Set(field.id.clone(), value.into())
    };
    let id = of_field(&field.id, "size");
    let input = text_input("", open.size(field))
        .id(id.clone())
        .on_input_maybe(is_free.then_some(write))
        .size(14)
        .padding([9, 12])
        .width(FONT_SIZE)
        .style(move |_, status| style::input(&palette, status, is_wrong));
    stop(id, input)
}

fn choice<'a>(
    open: &'a Open,
    field: &'a Field,
    beside: Option<Element<'a, Message>>,
    is_free: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let value = open.picked(field, None);
    let mut words = text(outline::face(open, field))
        .size(14)
        .wrapping(text::Wrapping::None);
    if let Some(name) = value.filter(|_| is_font(field)) {
        words = words.font_maybe(open.fonts.used(name).map(Font::with_name));
    }
    let face = container(words).width(Fill).clip(true).into();
    picker(open, field, None, face, beside, is_free, palette)
}

fn picker<'a>(
    open: &'a Open,
    field: &'a Field,
    slot: Option<usize>,
    face: Element<'a, Message>,
    beside: Option<Element<'a, Message>>,
    is_free: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let list = open.list.as_ref();
    let list = list.filter(|list| list.field == field.id && list.slot == slot);
    let is_open = list.is_some();
    let line = row![face, symbol(ARROW, palette.muted)]
        .spacing(8)
        .align_y(Center);
    let head = button(line)
        .width(Fill)
        .padding([9, 12])
        .on_press_maybe(is_free.then(|| Message::Unfold(field.id.clone(), slot)))
        .style(move |_, status| style::list(&palette, status, is_open));
    let list = list.map(|list| unfolded(open, field, list, palette));
    let head = stop(of_picker(field, slot), head);
    Popup::new(row![head, beside].spacing(8).align_y(Center), list).into()
}

fn icon<'a>(open: &'a Open, picture: Option<&Path>) -> Element<'a, Message> {
    let side = ICON as f32;
    let picture = picture.and_then(|path| open.icon(path));
    let picture = picture.map(|handle| image(handle.clone()).width(side).height(side));
    container(picture).width(side).height(side).into()
}

fn items<'a>(
    open: &'a Open,
    field: &'a Field,
    options: &'a [Choice],
    is_free: bool,
    is_narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let items = open.items(field);
    if items.is_empty() {
        return small(tr!("The list is empty"), &palette).into();
    }
    let last = items.len() - 1;
    let has_icons = options.iter().any(|option| option.picture.is_some());
    let lines = items.into_iter().enumerate().map(|(at, item)| {
        let option = options.iter().find(|option| option.value == item);
        let label = option.map_or(item, |option| option.label.as_str());
        let picture = option.and_then(|option| option.picture.as_deref());
        let label = text(label).size(14).wrapping(text::Wrapping::None);
        let label = container(label).width(Fill).clip(true);
        let face = row![has_icons.then(|| icon(open, picture)), label]
            .spacing(10)
            .align_y(Center);
        let id = &field.id;
        let act = |what, label, can: bool, message: Message| {
            let press = (is_free && can).then_some(message);
            stop(of_item(id, at, what), soft(label, press, palette))
        };
        let up = Message::Swap(id.clone(), at, at.saturating_sub(1));
        let down = Message::Swap(id.clone(), at, at + 1);
        let pick = picker(open, field, Some(at), face.into(), None, is_free, palette);
        let acts = row![
            act(" up", tr!("Up"), at > 0, up),
            act(" down", tr!("Down"), at < last, down),
            act(
                " remove",
                tr!("Remove"),
                true,
                Message::Drop(id.clone(), at)
            ),
        ]
        .spacing(8);
        if is_narrow {
            column![pick, acts].spacing(6).into()
        } else {
            row![pick, acts].spacing(8).align_y(Center).into()
        }
    });
    Column::with_children(lines).spacing(8).into()
}

fn is_font(field: &Field) -> bool {
    matches!(field.kind, Kind::Font { .. })
}

fn unfolded<'a>(
    open: &'a Open,
    field: &'a Field,
    list: &'a List,
    palette: Palette,
) -> Element<'a, Message> {
    let value = open.picked(field, list.slot);
    let has_fonts = is_font(field);
    let all = open.picks(&field.id, list.slot, "");
    let has_icons = all.iter().any(|pick| pick.picture.is_some());
    let is_long = is_long(field, all.len());
    let found = open.picks(&field.id, list.slot, &list.words);
    let count = found.len();
    let (first, most) = if is_long {
        let above = (list.top / LINE) as usize;
        (
            above.saturating_sub(SPARE),
            (LIST / LINE) as usize + 2 * SPARE,
        )
    } else {
        (0, count)
    };
    let first = first.min(count);
    let last = (first + most).min(count);
    let lines = found.into_iter().enumerate().take(last).skip(first);
    let lines = lines.map(|(at, pick)| {
        let is_chosen = pick.value == value;
        let is_marked = at == list.marked;
        let sign = if is_chosen {
            symbol(CHECK, palette.accent)
        } else {
            text("")
        };
        let mut label = text(pick.label).size(14).wrapping(text::Wrapping::None);
        if has_fonts {
            let font = pick.value.and_then(|name| open.fonts.used(name));
            let font = font.map(Font::with_name);
            label = label.size(16).font_maybe(font);
        }
        button(
            row![
                has_icons.then(|| icon(open, pick.picture)),
                container(label).width(Fill).clip(true),
                container(sign).width(16)
            ]
            .spacing(8)
            .height(Fill)
            .align_y(Center),
        )
        .width(Fill)
        .height(LINE)
        .padding([0, 10])
        .on_press_with(move || Message::Pick(list.field.clone(), pick.value.map(str::to_owned)))
        .style(move |_, status| style::quiet_line(&palette, status, is_marked))
        .into()
    });
    let room = |lines: usize| Element::from(space().height(lines as f32 * LINE));
    let lines = std::iter::once(room(first))
        .chain(lines)
        .chain([room(count - last)]);
    let nothing = match &open.fonts.problem {
        Some(problem) if has_fonts => problem.as_str(),
        _ => tr!("Nothing has this name"),
    };
    let lines = if count == 0 {
        container(small(nothing, &palette)).padding(10).into()
    } else {
        Element::from(Column::with_children(lines))
    };
    let lines =
        scrollable(container(lines).padding(Padding::ZERO.right(if is_long { 12 } else { 0 })))
            .id(list_id())
            .on_scroll(|seen| Message::Scrolled(seen.absolute_offset().y))
            .width(Fill)
            .direction(style::slim())
            .style(style::scroll(palette));
    let mut parts = Column::new().spacing(4);
    if is_long {
        let search = text_input(tr!("Type to search"), &list.words)
            .id(search_id())
            .on_input(Message::Search)
            .size(14)
            .padding([8, 10])
            .style(move |_, status| style::input(&palette, status, false));
        parts = parts.push(search).push(lines.height(LIST));
    } else {
        parts = parts.push(lines);
    }
    container(parts)
        .padding(4)
        .style(move |_| style::unfolded(&palette))
        .into()
}

fn file<'a>(
    open: &'a Open,
    field: &'a Field,
    is_free: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let value = open.value(field).as_str();
    let is_new = open.changes.contains_key(&field.id);
    let mut parts = Row::new().spacing(8).height(PICTURE.height).align_y(Center);
    if let Some(handle) = open.thumbnail(field) {
        parts = parts.push(
            image(handle.clone())
                .width(PICTURE.width)
                .height(PICTURE.height),
        );
    } else if let Some(value) = value {
        let name = Path::new(value).file_name().unwrap_or_default();
        let words = if is_new {
            name.to_string_lossy().into_owned()
        } else {
            tr!("Set").to_owned()
        };
        let words = small(words, &palette).width(Length::Shrink);
        parts = parts.push(container(words).max_width(130).clip(true));
    }
    let id = || field.id.clone();
    let choose = is_free.then(|| Message::Browse(id()));
    let choose = soft(tr!("Choose"), choose, palette);
    parts = parts.push(stop(of_field(&field.id, "choose"), choose));
    let can_remove = is_free && value.is_some();
    let remove = can_remove.then(|| Message::Reset(id()));
    let remove = soft(tr!("Remove"), remove, palette);
    parts = parts.push(stop(of_field(&field.id, "remove"), remove));
    parts.into()
}

fn desk_view<'a>(
    open: &'a Open,
    field: &'a Field,
    monitors: &'a [Monitor],
    is_free: bool,
    room: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let rows = desk::rows(open.value(field));
    let marked = open.mark(field);
    let width = DESK.width.min(room - 2.0 * DESK_EDGE);
    let unit = desk::unit(&rows, monitors, Size::new(width, DESK.height));
    let last = rows.len().saturating_sub(1);
    let lines = rows.iter().enumerate().map(|(at, names)| {
        let known = names
            .iter()
            .filter_map(|name| monitors.iter().find(|monitor| monitor.name == *name));
        let line = known.map(|monitor| {
            let is_marked = marked == Some(monitor.name.as_str());
            let name = text(monitor.name.as_str())
                .size(13)
                .font(fonts::heading())
                .wrapping(text::Wrapping::None);
            let mut words = column![name].align_x(Center).spacing(2);
            if let Some(label) = &monitor.label {
                let label = small(label.as_str(), &palette).size(11);
                words = words.push(label.wrapping(text::Wrapping::None));
            }
            let side = |side: f64| (side as f32 * unit - GAP).max(24.0);
            let monitor_button = button(center(words))
                .width(side(monitor.width))
                .height(side(monitor.height))
                .padding(4)
                .clip(true)
                .style(move |_, status| style::monitor(&palette, status, is_marked))
                .on_press(Message::Mark(field.id.clone(), monitor.name.clone()));
            let own = of_field(&field.id, &format!("monitor {}", monitor.name));
            stop(own, monitor_button)
        });
        let align = if at == last {
            Alignment::Start
        } else {
            Alignment::End
        };
        Row::with_children(line).spacing(GAP).align_y(align).into()
    });
    let desk = Column::with_children(lines).spacing(GAP).align_x(Center);
    let desk = container(desk)
        .width(Fill)
        .height(DESK.height + 2.0 * DESK_EDGE)
        .align_x(Center)
        .align_y(Center)
        .padding(DESK_EDGE)
        .clip(true)
        .style(move |_| style::desk(&palette));
    let arrow = |label, towards| {
        let can = marked.is_some_and(|name| desk::can_shift(&rows, name, towards));
        let shift = (can && is_free).then(|| Message::Shift(field.id.clone(), towards));
        stop(of_shift(&field.id, towards), soft(label, shift, palette))
    };
    let what = marked.map(|name| tr!("Move {}", name));
    let what = small(what.unwrap_or_default(), &palette);
    let arrows = row![
        arrow(tr!("Left"), Towards::Left),
        arrow(tr!("Right"), Towards::Right),
        arrow(tr!("Up"), Towards::Up),
        arrow(tr!("Down"), Towards::Down),
    ];
    let arrows = column![what, arrows.spacing(8)].spacing(8);
    column![desk, arrows].spacing(10).into()
}
