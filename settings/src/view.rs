use crate::app::{
    App, LINE, LIST, LONG_LIST, List, Message, Notice, Open, Section, State, list_id, search_id,
};
use crate::desk::{self, Towards};
use crate::fonts;
use crate::palette::{Palette, colour};
use crate::popup::Popup;
use crate::style;
use crate::thumbnail::ICON;
use iced::widget::{
    Column, Row, button, center, checkbox, column, container, image, responsive, row, scrollable,
    slider, space, text, text_input, toggler,
};
use iced::{Alignment, Center, Color, Element, Fill, Font, Length, Padding, Size};
use serde_json::Value as Json;
use std::path::Path;
use zestshell_settings_protocol::{Choice, Field, Group, Kind, Monitor, Page};

const WIDTH: f32 = 780.0;
const CONTROL: f32 = 330.0;
const NARROW: f32 = 600.0;
const TWO_COLUMNS: f32 = 420.0;
const AROUND: f32 = 24.0;
const INSIDE: f32 = 18.0;
const DESK_EDGE: f32 = 16.0;
const TWO_LINES: f32 = 37.0;
const RESET: Size = Size::new(62.0, 30.0);
const PICTURE: Size = Size::new(96.0, 54.0);
const ARROW: char = '\u{e800}';
const CHECK: char = '\u{f00c}';
const DESK: Size = Size::new(680.0, 190.0);
const GAP: f32 = 6.0;
const ONE_COLUMN: usize = 6;
const FONT_SIZE: f32 = 58.0;
const SPARE: usize = 3;

fn small<'a>(words: impl text::IntoFragment<'a>, palette: &Palette) -> text::Text<'a> {
    text(words).size(13).color(palette.muted)
}

fn soft<'a>(label: &'a str, message: Option<Message>, palette: Palette) -> Element<'a, Message> {
    button(text(label).size(14))
        .padding([7, 14])
        .style(move |_, status| style::soft(&palette, status))
        .on_press_maybe(message)
        .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let body = match app.section() {
        Some(section) => section_view(app, section),
        None => nothing(app),
    };
    let body = container(body)
        .width(Fill)
        .height(Fill)
        .style(move |_| style::plain(palette.background, palette.text));
    row![sidebar(app), body].into()
}

fn nothing(app: &App) -> Element<'_, Message> {
    let palette = &app.palette;
    let (title, words) = match &app.problem {
        Some(problem) => ("The settings cannot be shown", problem.as_str()),
        None if app.listed => (
            "No program has settings here",
            "Programs add theirs with a file in /usr/share/zestshell/settings.",
        ),
        None => ("", ""),
    };
    let mut lines = column![text(title).size(18), small(words, palette)]
        .spacing(8)
        .align_x(Center);
    for mistake in &app.mistakes {
        lines = lines.push(small(mistake.as_str(), palette));
    }
    center(lines).padding(40).into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let places = app.places.iter().enumerate().map(|(at, place)| {
        let is_changed = app.sections.get(&at).is_some_and(Section::has_changes);
        let mut line = row![text(&place.name).size(15).width(Fill)].align_y(Center);
        if is_changed {
            line = line.push(text("•").size(15).color(palette.accent));
        }
        button(line)
            .width(Fill)
            .padding([9, 12])
            .style(move |_, status| style::quiet(&palette, status, at == app.chosen))
            .on_press(Message::Choose(at))
            .into()
    });
    let places = scrollable(Column::with_children(places).spacing(4)).height(Fill);
    let title = container(text("Settings").size(20).font(fonts::heading())).padding([6, 12]);
    let mut lines = column![title, places].spacing(12);
    if app.section().is_some() {
        for mistake in &app.mistakes {
            lines = lines.push(small(mistake.as_str(), &palette));
        }
    }
    container(lines)
        .width(210)
        .height(Fill)
        .padding(12)
        .style(move |_| style::plain(palette.surface, palette.text))
        .into()
}

fn section_view<'a>(app: &'a App, section: &'a Section) -> Element<'a, Message> {
    let palette = app.palette;
    match &section.state {
        State::Loading => center(small("Loading", &palette)).into(),
        State::Broken(error) => {
            let lines = column![
                text("These settings cannot be shown").size(18),
                small(error.as_str(), &palette),
                soft("Try again", Some(Message::Reload), palette),
            ];
            center(lines.spacing(12).align_x(Center)).padding(40).into()
        }
        State::Open(open) => {
            let Some(page) = open.description.pages.get(section.page) else {
                return center(small("There are no settings", &palette)).into();
            };
            let mut parts = column![tabs(section, open, palette)];
            parts = parts.push(responsive(move |size| {
                let room = (size.width - 2.0 * AROUND).min(WIDTH) - 2.0 * INSIDE;
                scrollable(
                    container(page_view(open, page, section.saving, room, palette))
                        .width(Fill)
                        .align_x(Center)
                        .padding([16.0, AROUND]),
                )
                .on_scroll(|_| Message::Rolled)
                .style(style::scroll(palette))
                .height(Fill)
                .into()
            }));
            parts.push(bottom(section, open, palette)).into()
        }
    }
}

fn tabs<'a>(section: &'a Section, open: &'a Open, palette: Palette) -> Element<'a, Message> {
    let pages = open.description.pages.iter().enumerate().map(|(at, page)| {
        button(text(&page.title).size(14))
            .padding([8, 14])
            .style(move |_, status| style::quiet(&palette, status, at == section.page))
            .on_press(Message::Page(at))
            .into()
    });
    container(Row::with_children(pages).spacing(4).wrap())
        .width(Fill)
        .padding([12, 24])
        .style(move |_| {
            style::plain(
                style::mix(palette.background, palette.surface, 0.5),
                palette.text,
            )
        })
        .into()
}

fn page_view<'a>(
    open: &'a Open,
    page: &'a Page,
    saving: bool,
    room: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let mut parts = Column::new().spacing(14).max_width(WIDTH).width(Fill);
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
    for group in &page.groups {
        parts = parts.push(group_view(open, group, saving, resets, room, palette));
    }
    parts.into()
}

fn group_view<'a>(
    open: &'a Open,
    group: &'a Group,
    saving: bool,
    resets: bool,
    room: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let mut lines = Column::new().spacing(16).width(Fill);
    let mut head = Column::new().spacing(3);
    if let Some(title) = &group.title {
        head = head.push(text(title.as_str()).size(16).font(fonts::heading()));
    }
    if let Some(note) = &group.note {
        head = head.push(small(note.as_str(), &palette));
    }
    if group.title.is_some() || group.note.is_some() {
        lines = lines.push(head);
    }
    for field in &group.fields {
        lines = lines.push(field_view(open, field, saving, resets, room, palette));
    }
    container(lines)
        .width(Fill)
        .padding(INSIDE)
        .style(move |_| style::card(&palette))
        .into()
}

fn has_reset(field: &Field) -> bool {
    let has_own = matches!(field.kind, Kind::File { .. } | Kind::Action { .. });
    !has_own && (field.can_be_empty() || !field.usual.is_null())
}

fn field_view<'a>(
    open: &'a Open,
    field: &'a Field,
    saving: bool,
    resets: bool,
    room: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let mut label = row![text(field.label.as_str()).size(15)].spacing(8);
    if open.changes.contains_key(&field.id) {
        label = label.push(text("•").size(15).color(palette.accent));
    }
    let mut words = column![label].spacing(3).width(Fill);
    if let Some(help) = field.help.as_deref().filter(|help| !help.is_empty()) {
        words = words.push(small(help, &palette));
    }
    let is_free = !saving;
    let is_narrow = room < NARROW;
    let reset = resets.then(|| {
        let can = has_reset(field) && !open.is_usual(field);
        let reset = can.then(|| {
            button(text("Reset").size(13))
                .padding([6, 10])
                .style(move |_, status| style::reset(&palette, status))
                .on_press_maybe(is_free.then(|| Message::Reset(field.id.clone())))
        });
        container(reset)
            .width(RESET.width)
            .height(RESET.height)
            .align_x(Alignment::End)
            .align_y(Center)
    });
    match &field.kind {
        Kind::Monitors { monitors } => {
            let desk = desk_view(open, field, monitors, is_free, room, palette);
            let head = row![words, reset].spacing(8).align_y(Center);
            column![head, desk].spacing(12).into()
        }
        Kind::List { options, add } => {
            let add = add.as_deref().unwrap_or("Add");
            let face = text(add).size(14).wrapping(text::Wrapping::None);
            let face = container(face).width(Fill).clip(true).into();
            let add = picker(open, field, None, face, None, is_free, palette);
            let head = beside(words, add, CONTROL.into(), reset, is_narrow);
            column![
                head,
                items(open, field, options, is_free, is_narrow, palette)
            ]
            .spacing(10)
            .into()
        }
        Kind::Several { .. } => {
            let head = row![words, reset].spacing(8).align_y(Center);
            column![head, control(open, field, is_free, room, palette)]
                .spacing(10)
                .into()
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

fn beside<'a>(
    words: Column<'a, Message>,
    control: Element<'a, Message>,
    width: Length,
    reset: Option<container::Container<'a, Message>>,
    is_below: bool,
) -> Element<'a, Message> {
    if is_below {
        let head = row![words, reset].spacing(8).align_y(Center);
        return column![head, container(control).width(Fill)]
            .spacing(8)
            .into();
    }
    let control = container(control).width(width).align_x(Alignment::End);
    let control = row![control, reset].spacing(8).align_y(Center);
    row![words, control].spacing(20).align_y(Center).into()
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
    match &field.kind {
        Kind::Toggle => toggler(value.as_bool().unwrap_or(false))
            .on_toggle_maybe(is_free.then_some(move |on: bool| set(on.into())))
            .size(22)
            .style(style::switch(palette))
            .into(),
        Kind::Text => text_input("", value.as_str().unwrap_or_default())
            .on_input_maybe(is_free.then_some(move |words: String| set(words.into())))
            .size(14)
            .padding([9, 12])
            .style(move |_, status| style::input(&palette, status, false))
            .into(),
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
                let places = (1.0 / step).max(1.0).log10().ceil().min(6.0);
                let factor = 10f64.powf(places);
                let number = (number * factor).round() / factor;
                set(if number.fract() == 0.0 {
                    (number as i64).into()
                } else {
                    number.into()
                })
            })
            .step(*step)
            .style(style::rail(palette));
            row![bar, text(shown).size(14).width(70).align_x(Alignment::End)]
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
                let toggle = move |on: bool| {
                    let is_on = |value: &str| {
                        if value == option.value {
                            on
                        } else {
                            others.contains(&value)
                        }
                    };
                    let all = options.iter().map(|option| option.value.as_str());
                    set(all.filter(|value| is_on(value)).collect::<Vec<_>>().into())
                };
                checkbox(chosen.contains(&option.value.as_str()))
                    .label(option.label.as_str())
                    .on_toggle_maybe(is_free.then_some(toggle))
                    .size(18)
                    .text_size(14)
                    .style(move |_, status| style::check(&palette, status))
                    .into()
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
                .on_input_maybe(
                    is_free.then_some(move |words: String| set(words.trim().to_lowercase().into())),
                )
                .size(14)
                .padding(9)
                .width(120)
                .style(move |_, status| style::input(&palette, status, is_wrong));
            row![sample, input].spacing(8).align_y(Center).into()
        }
        Kind::File { .. } => file(open, field, is_free, palette),
        Kind::Action { button, disabled } => soft(
            button,
            (!disabled).then(|| Message::Run(id.clone())),
            palette,
        ),
        Kind::Monitors { .. } | Kind::List { .. } => space().into(),
        Kind::Unknown => small("This needs a newer settings app", &palette).into(),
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
    text_input("", open.size(field))
        .on_input_maybe(is_free.then_some(write))
        .size(14)
        .padding([9, 12])
        .width(FONT_SIZE)
        .style(move |_, status| style::input(&palette, status, is_wrong))
        .into()
}

fn choice<'a>(
    open: &'a Open,
    field: &'a Field,
    beside: Option<Element<'a, Message>>,
    is_free: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let value = open.picked(field, None);
    let label = open
        .picks(&field.id, None, "")
        .into_iter()
        .find(|pick| pick.value == value)
        .map_or(value.unwrap_or_default(), |pick| pick.label);
    let mut words = text(label).size(14).wrapping(text::Wrapping::None);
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
        return small("The list is empty", &palette).into();
    }
    let last = items.len() - 1;
    let lines = items.into_iter().enumerate().map(|(at, item)| {
        let option = options.iter().find(|option| option.value == item);
        let label = option.map_or(item, |option| option.label.as_str());
        let picture = option.and_then(|option| option.picture.as_deref());
        let label = text(label).size(14).wrapping(text::Wrapping::None);
        let label = container(label).width(Fill).clip(true);
        let face = row![icon(open, picture), label].spacing(10).align_y(Center);
        let id = &field.id;
        let act = |label, can: bool, message: Message| {
            soft(label, (is_free && can).then_some(message), palette)
        };
        let up = Message::Swap(id.clone(), at, at.saturating_sub(1));
        let down = Message::Swap(id.clone(), at, at + 1);
        let pick = picker(open, field, Some(at), face.into(), None, is_free, palette);
        let acts = row![
            act("Up", at > 0, up),
            act("Down", at < last, down),
            act("Remove", true, Message::Drop(id.clone(), at)),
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
    let is_long = has_fonts || matches!(field.kind, Kind::List { .. }) || all.len() > LONG_LIST;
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
        _ => "Nothing has this name",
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
            .style(style::scroll(palette));
    let mut parts = Column::new().spacing(4);
    if is_long {
        let search = text_input("Type to search", &list.words)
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
            "Set".to_owned()
        };
        let words = small(words, &palette).width(Length::Shrink);
        parts = parts.push(container(words).max_width(130).clip(true));
    }
    let id = || field.id.clone();
    parts = parts.push(soft(
        "Choose",
        is_free.then(|| Message::Browse(id())),
        palette,
    ));
    let can_remove = is_free && value.is_some();
    parts = parts.push(soft(
        "Remove",
        can_remove.then(|| Message::Reset(id())),
        palette,
    ));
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
            button(center(words))
                .width(side(monitor.width))
                .height(side(monitor.height))
                .padding(4)
                .clip(true)
                .style(move |_, status| style::monitor(&palette, status, is_marked))
                .on_press(Message::Mark(field.id.clone(), monitor.name.clone()))
                .into()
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
        .style(move |_| style::plain(palette.background, palette.text));
    let arrow = |label, towards| {
        let can = marked.is_some_and(|name| desk::can_shift(&rows, name, towards));
        soft(
            label,
            (can && is_free).then(|| Message::Shift(field.id.clone(), towards)),
            palette,
        )
    };
    let what = marked.map(|name| format!("Move {name}"));
    let what = small(what.unwrap_or_default(), &palette);
    let arrows = row![
        arrow("Left", Towards::Left),
        arrow("Right", Towards::Right),
        arrow("Up", Towards::Up),
        arrow("Down", Towards::Down),
    ];
    let arrows = column![what, arrows.spacing(8)].spacing(8);
    column![desk, arrows].spacing(10).into()
}

fn bottom<'a>(section: &'a Section, open: &'a Open, palette: Palette) -> Element<'a, Message> {
    responsive(move |size| {
        let is_narrow = size.width - 2.0 * AROUND < NARROW;
        bottom_line(section, open, is_narrow, palette)
    })
    .height(Length::Shrink)
    .into()
}

fn bottom_line<'a>(
    section: &'a Section,
    open: &'a Open,
    is_narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let count = open.changes.len();
    let words = match (&section.notice, section.saving) {
        (_, true) if open.needs_admin() => text("Waiting for the password"),
        (_, true) => text("Saving"),
        (Some(Notice::Failed(error)), _) => text(error.as_str()).color(palette.danger),
        (Some(Notice::Saved), _) if count == 0 => text("Saved").color(palette.success),
        _ if count == 0 => text("No changes").color(palette.muted),
        _ if !open.can_apply() => text("A colour or value is not complete").color(palette.warning),
        _ => {
            let what = if count == 1 { "change" } else { "changes" };
            let admin = if open.needs_admin() {
                ". This needs the password of an administrator"
            } else {
                ""
            };
            text(format!("{count} {what}{admin}"))
        }
    };
    let is_free = !section.saving;
    let words = container(words.size(14)).width(Fill);
    let mut line = Row::new().spacing(10).align_y(Center);
    if count > 0 || section.notice.is_none() {
        line = line.push(soft(
            "Discard",
            (is_free && count > 0).then_some(Message::Discard),
            palette,
        ));
        let apply = button(text("Apply").size(14))
            .padding([7, 18])
            .style(move |_, status| style::strong(&palette, status))
            .on_press_maybe((is_free && open.can_apply()).then_some(Message::Apply));
        line = line.push(apply);
    } else {
        line = line.push(soft("Close", Some(Message::Dismiss), palette));
    }
    let line: Element<'a, Message> = if is_narrow {
        let words = words.height(TWO_LINES).align_y(Center);
        let line = container(line).width(Fill).align_x(Alignment::End);
        column![words, line].spacing(8).into()
    } else {
        row![words, line].spacing(10).align_y(Center).into()
    };
    container(line)
        .width(Fill)
        .padding([12, 24])
        .style(move |_| style::plain(palette.surface, palette.text))
        .into()
}
