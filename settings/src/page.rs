use crate::app::{
    App, LINE, LIST, List, Message, Open, Section, field_id, list_id, page_id, press, search_id,
};
use crate::bus::guest_of;
use crate::fling::fling;
use crate::fonts;
use crate::outline::{
    self, FREE, has_reset, is_apart, is_drawn, is_long, is_spread, of_button, of_field, of_item,
    of_page, of_picker, stop, ticked,
};
use crate::palette::{Palette, colour};
use crate::popup::Popup;
use crate::room::room_for;
use crate::scene::swatch;
use crate::signs::sign;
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
use zestshell_settings_protocol::{Button, Choice, Field, Free, Group, Item, Kind, Page};
use zestshell_ui::Icon;

pub const WIDTH: f32 = 780.0;
pub const AROUND: f32 = 24.0;
pub const HEAD: f32 = 50.0;
const TITLE: f32 = 24.0;
const ABOVE_TABS: f32 = 32.0;
const CONTROL: f32 = 330.0;
const NARROW: f32 = 600.0;
const TWO_COLUMNS: f32 = 420.0;
const EDGE: f32 = 4.0;
pub const DOT: f32 = 6.0;
const GUTTER: f32 = 14.0;
const BACK: f32 = 22.0;
const SOFT: f32 = 14.0;
const WORDS: f32 = 200.0;
const RESET: Size = Size::new(62.0, 30.0);
const LETTER: f32 = 7.0;
const PICTURE: Size = Size::new(96.0, 54.0);
const ARROW: char = '\u{e800}';
const CHECK: char = '\u{f00c}';
const ONE_COLUMN: usize = 6;
const FONT_SIZE: f32 = 58.0;
const SPARE: usize = 3;
const HEX: f32 = 84.0;
const NUMBER: f32 = 78.0;
const ACT: f32 = 28.0;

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

pub fn with_room<'a>(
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
    title: &'a str,
    under: Option<impl text::IntoFragment<'a>>,
    palette: &Palette,
) -> Element<'a, Message> {
    let title = text(title)
        .size(TITLE)
        .font(fonts::heading())
        .line_height(1.2);
    let title = container(title.wrapping(text::Wrapping::WordOrGlyph));
    let under = under.map(|under| small(under, palette).line_height(1.3));
    let words = column![title.width(Fill).clip(true), under].spacing(2);
    words.width(Fill).into()
}

pub fn page_view<'a>(
    app: &'a App,
    section: &'a Section,
    open: &'a Open,
    page: &'a Page,
    width: f32,
) -> Element<'a, Message> {
    let look = Look {
        app,
        section,
        open,
        page,
        item: section.item(),
        is_free: !section.saving,
        resets: false,
        frame: Frame::Flat,
        room: (width - 2.0 * AROUND).min(WIDTH),
        palette: app.palette,
    };
    match look.item {
        Some(item) if page.picker.is_some() => look.screens(item, width),
        Some(item) if page.own.is_some() => look.own(item, width),
        Some(item) => look.items(item, width),
        None => match &page.bars {
            Some(bars) => look.table(bars, width),
            None => match &page.strip {
                Some(strip) => look.strip(strip, width),
                None => look.spread_out(width),
            },
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Flat,
    Column,
}

#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub app: &'a App,
    pub section: &'a Section,
    pub open: &'a Open,
    pub page: &'a Page,
    pub item: Option<&'a Item>,
    pub is_free: bool,
    pub resets: bool,
    pub frame: Frame,
    pub room: f32,
    pub palette: Palette,
}

pub fn scrolled(parts: Element<'_, Message>, palette: Palette) -> Element<'_, Message> {
    fling(
        scrollable(parts)
            .id(page_id())
            .on_scroll(|_| Message::Rolled)
            .direction(style::slim())
            .style(style::scroll(palette))
            .width(Fill)
            .height(Fill),
    )
}

pub fn line<'a>(palette: Palette) -> Element<'a, Message> {
    let line = container(space()).width(Fill).height(1);
    line.style(move |_| style::hairline(&palette)).into()
}

impl<'a> Look<'a> {
    pub fn with(self, frame: Frame, room: f32) -> Self {
        Self {
            frame,
            room,
            ..self
        }
    }

    pub fn with_resets(self, groups: &[&Group]) -> Self {
        let mut fields = groups.iter().flat_map(|group| &group.fields);
        let resets = fields.any(|field| !self.is_apart(field) && has_reset(field));
        Self { resets, ..self }
    }

    pub fn is_apart(&self, field: &Field) -> bool {
        is_apart(self.open, self.page, self.item, field)
    }

    pub fn head(&self) -> Element<'a, Message> {
        self.head_with(self.acts_of_page())
    }

    pub fn acts_of_page(&self) -> Option<Element<'a, Message>> {
        let undo = has_undo(self.page).then(|| {
            let undo = undo_of(self.app, self.section, self.page).filter(|_| self.is_free);
            stop(UNDO, soft(tr!("Undo"), undo, self.palette))
        });
        let buttons = acts_of(self.page);
        let has_some = undo.is_some() || buttons.clone().next().is_some();
        let buttons = self.buttons(&self.page.title, buttons);
        has_some.then(|| row![buttons, undo].spacing(8).align_y(Center).into())
    }

    pub fn head_with(&self, buttons: Option<Element<'a, Message>>) -> Element<'a, Message> {
        let place = self.app.places.get(self.app.chosen);
        let program = place.map_or("", |place| place.name.as_str());
        let title = &self.page.title;
        let has_tabs = self.has_tabs();
        let note = self.page.note.as_deref().filter(|_| !self.is_listed());
        let note = said_of(self.section, self.page).or(note);
        let under = note.unwrap_or(program);
        if !has_tabs && answers(self.page) {
            let title = heading(title, None::<&str>, &self.palette);
            let is_narrow = self.room < ONE_LINE;
            let lines = if is_narrow { 2.0 } else { 1.0 };
            let under = container(small(under, &self.palette).line_height(1.3));
            let under = under.width(Fill).height(lines * TOLD).clip(true);
            if is_narrow {
                return column![column![title, under].spacing(2), buttons]
                    .spacing(8)
                    .into();
            }
            let head = row![title, buttons].spacing(16).align_y(Center);
            return column![head, under].spacing(2).into();
        }
        let head = if has_tabs {
            let name = self.page.under.as_deref().unwrap_or(program);
            heading(name, None::<&str>, &self.palette)
        } else {
            heading(title, (under != title).then_some(under), &self.palette)
        };
        let head = row![head, buttons];
        let head = head.spacing(16).align_y(Center);
        if !has_tabs {
            return head.into();
        }
        column![head.height(ABOVE_TABS), self.pages()]
            .spacing(14)
            .into()
    }

    pub fn aside(&self) -> Option<Element<'a, Message>> {
        let is_aside = self.has_tabs() && !self.is_listed() && !answers(self.page);
        let note = self.page.note.as_deref().filter(|_| is_aside);
        note.map(|note| small(note, &self.palette).into())
    }

    fn is_listed(&self) -> bool {
        self.item.is_some() && self.page.picker.is_none() && self.page.own.is_none()
    }

    pub fn has_tabs(&self) -> bool {
        self.app.tabs().len() > 1
    }

    fn pages(&self) -> Element<'a, Message> {
        let at = self.app.chosen;
        let beside = self.app.tabs();
        let pages = self.open.description.pages.iter().enumerate();
        let pages = pages.filter(move |(page, _)| beside.contains(page));
        let pages = pages.map(|(page, about)| Tab {
            id: of_page(at, page),
            title: &about.title,
            is_chosen: page == self.section.page,
            is_changed: self.section.has_changes_on(page),
            press: Message::Page(at, page),
        });
        tabs(pages, self.palette)
    }

    pub fn buttons(
        &self,
        of: &str,
        buttons: impl IntoIterator<Item = &'a Button>,
    ) -> Element<'a, Message> {
        let buttons = buttons.into_iter().map(|button| {
            let other = button.other.as_deref().unwrap_or_default();
            let shown = with_room(&button.label, other, press(button, None), self.palette);
            stop(of_button(of, button), shown)
        });
        Row::with_children(buttons).spacing(8).into()
    }

    pub fn notes(&self) -> impl Iterator<Item = Element<'a, Message>> + use<'a> {
        let palette = self.palette;
        let problems = [&self.open.description.problem, &self.page.problem];
        let problems = problems.into_iter().flatten().map(move |problem| {
            container(text(problem.as_str()).size(14))
                .width(Fill)
                .padding(14)
                .style(move |_| style::banner(&palette, palette.warning))
                .into()
        });
        let note = self.page.note.as_deref();
        let note = if self.has_tabs() && answers(self.page) {
            said_of(self.section, self.page).or(note).or(Some(" "))
        } else {
            note.filter(|_| self.is_listed())
        };
        let note = note.map(|note| small(note, &palette).into());
        problems.chain(note)
    }

    pub fn shown(&self, group: &'a Group) -> impl Iterator<Item = &'a Field> + use<'a> {
        let fields = group.fields.iter();
        let mut fields: Vec<&Field> = fields.filter(|field| !self.is_apart(field)).collect();
        fields.sort_by_key(|field| !is_drawn(field));
        fields.into_iter()
    }

    pub fn group(&self, group: &'a Group) -> Option<Element<'a, Message>> {
        let palette = self.palette;
        if self.shown(group).next().is_none() && !group.fields.is_empty() {
            return None;
        }
        let title = group.title.as_deref().map(|title| text(title).size(13));
        let note = group.note.as_deref().map(|note| small(note, &palette));
        let has_head = title.is_some() || note.is_some();
        let head = has_head.then(|| column![title, note].spacing(6));
        let mut lines = Column::new().width(Fill);
        for field in self.shown(group) {
            lines = lines.push(line(palette)).push(self.line(field));
        }
        let lines = (!group.fields.is_empty()).then_some(lines);
        Some(column![head, lines].spacing(6).width(Fill).into())
    }

    fn line(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let is_lit = self.app.is_lit(&field.id);
        let own = self.of(field);
        let is_form = matches!(field.kind, Kind::Form { .. });
        let inside = container(own.field(field))
            .width(Fill)
            .padding(if is_form { [0.0, 0.0] } else { [5.0, 0.0] })
            .style(move |_| style::lit(&palette, is_lit));
        container(inside)
            .id(field_id(&field.id))
            .width(Fill)
            .padding([EDGE, 0.0])
            .into()
    }

    pub fn of(&self, field: &Field) -> Self {
        if self.open.is_usable(field) {
            return *self;
        }
        Self {
            is_free: false,
            palette: self.palette.dim(),
            ..*self
        }
    }

    pub fn is_changed(&self, field: &Field) -> bool {
        self.open.changes.contains_key(&field.id)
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
        let is_changed = self.is_changed(field);
        let label = text(field.label.as_str()).size(14).color(self.palette.text);
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let help = help.map(|help| small(help, &self.palette));
        let dot = container(dot(is_changed, self.palette))
            .center_x(GUTTER)
            .center_y(20);
        row![dot, column![label, help].spacing(3).width(Fill)]
            .width(Fill)
            .into()
    }

    pub fn field(&self, field: &'a Field) -> Element<'a, Message> {
        let (open, is_free, room, palette) = (self.open, self.is_free, self.room, self.palette);
        let is_narrow = room < NARROW;
        let (words, reset) = (self.words(field), self.reset(field));
        match &field.kind {
            Kind::Fact => self.fact(field),
            Kind::Form { .. } => self.form(field),
            Kind::Monitors { monitors, .. } => {
                let desk = self.desk(field, monitors, room - 2.0 * GUTTER);
                let head = row![words, reset].spacing(8).align_y(Center);
                column![head, indented(desk)].spacing(12).into()
            }
            Kind::Windows { live } => {
                let shown = self.windows(field, live, room - 2.0 * GUTTER);
                column![words, indented(shown)].spacing(12).into()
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
            Kind::Several { .. } | Kind::Share { .. } => {
                let head = row![words, reset].spacing(8).align_y(Center);
                let boxes = self.control(field, room - GUTTER);
                column![head, indented(boxes)].spacing(10).into()
            }
            Kind::Action { .. } | Kind::Buttons { .. } => {
                let is_below = room - self.wide(field) < WORDS;
                let control = self.control(field, room);
                beside(words, control, Length::Shrink, None, is_below)
            }
            _ => {
                let width = match field.kind {
                    Kind::Text | Kind::Font { .. } | Kind::Number { .. } | Kind::Choice { .. } => {
                        CONTROL.into()
                    }
                    _ => Length::Shrink,
                };
                let is_below = is_narrow && !matches!(field.kind, Kind::Toggle);
                let room = if is_below { room - GUTTER } else { CONTROL };
                let control = self.control(field, room);
                beside(words, control, width, reset, is_below)
            }
        }
    }

    fn wide(&self, field: &Field) -> f32 {
        let wide = |label: &str| fonts::width(label, 14.0) + 2.0 * SOFT;
        match &field.kind {
            Kind::Action { button, .. } => wide(button),
            Kind::Buttons { buttons } => buttons
                .iter()
                .map(|button| {
                    let other = button.other.as_deref().unwrap_or_default();
                    wide(&button.label).max(wide(other)) + 8.0
                })
                .sum(),
            _ => CONTROL,
        }
    }

    pub fn stacked(&self, field: &'a Field) -> Element<'a, Message> {
        let look = self.of(field);
        let palette = look.palette;
        let is_lit = self.app.is_lit(&field.id);
        let parts = container(look.stack(field))
            .width(Fill)
            .style(move |_| style::lit(&palette, is_lit));
        container(parts).id(field_id(&field.id)).width(Fill).into()
    }

    pub fn pictured(&self, field: &'a Field, label: Option<&'a str>) -> Element<'a, Message> {
        let look = self.of(field);
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let top = look.top(label.or(help).unwrap_or_default(), Some(field));
        let help = help.filter(|_| label.is_some());
        let help = help.map(|help| small(help, &look.palette).size(12));
        let shown = column![top, help, look.control(field, look.room)];
        container(shown.spacing(8))
            .id(field_id(&field.id))
            .width(Fill)
            .into()
    }

    fn stack(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let help = help.map(|help| small(help, &palette).size(12));
        let top = self.top(&field.label, Some(field));
        match &field.kind {
            Kind::Fact => self.fact(field),
            Kind::Form { .. } => self.form(field),
            Kind::Colour => {
                let words = self.open.value(field).as_str().unwrap_or_default();
                let line = row![swatch(words, palette), top, self.hex(field, HEX)];
                let line = line.spacing(10).align_y(Center);
                column![line, help].spacing(6).into()
            }
            Kind::Toggle => {
                let words = column![top, help].spacing(3).width(Fill);
                row![words, self.control(field, self.room)]
                    .spacing(12)
                    .into()
            }
            Kind::Action { .. } | Kind::Buttons { .. } => {
                let words = column![top, help].spacing(1);
                column![words, self.control(field, self.room)]
                    .spacing(8)
                    .into()
            }
            Kind::List { options, add } => {
                let add = add.as_deref().unwrap_or(tr!("Add"));
                let face = text(add).size(14).wrapping(text::Wrapping::None);
                let face = container(face).width(Fill).clip(true).into();
                let add = picker(self.open, field, None, face, None, self.is_free, palette);
                let items = self.items_of(field, options);
                column![top, help, add, items].spacing(6).into()
            }
            _ => column![top, self.control(field, self.room), help]
                .spacing(6)
                .into(),
        }
    }

    fn items_of(&self, field: &'a Field, options: &'a [Choice]) -> Element<'a, Message> {
        let (open, is_free, palette) = (self.open, self.is_free, self.palette);
        let items = open.items(field);
        if items.is_empty() {
            let words = small(tr!("The list is empty"), &palette);
            return container(words).padding([8, 0]).into();
        }
        let last = items.len() - 1;
        let has_icons = options.iter().any(|option| option.picture.is_some());
        let id = &field.id;
        let lines = items.into_iter().enumerate().map(|(at, item)| {
            let option = options.iter().find(|option| option.value == item);
            let face = item_face(open, option, item, has_icons);
            let pick = picker(open, field, Some(at), face, None, is_free, palette);
            let act = |what, icon, can: bool, message: Message| {
                let press = (is_free && can).then_some(message);
                let colour = if press.is_some() {
                    palette.muted
                } else {
                    style::fade(palette.muted, 0.35)
                };
                let act = button(center(sign(icon, 15.0, colour)))
                    .width(ACT)
                    .height(ACT)
                    .padding(0)
                    .style(move |_, status| style::quiet(&palette, status, false))
                    .on_press_maybe(press);
                stop(of_item(id, at, what), act)
            };
            let up = Message::Swap(id.clone(), at, at.saturating_sub(1));
            let down = Message::Swap(id.clone(), at, at + 1);
            let drop = Message::Drop(id.clone(), at);
            let acts = row![
                act(" up", Icon::ArrowUp, at > 0, up),
                act(" down", Icon::ArrowDown, at < last, down),
                act(" remove", Icon::X, true, drop),
            ];
            let line = row![container(pick).width(Fill), acts];
            line.spacing(4).align_y(Center).into()
        });
        Column::with_children(lines).spacing(6).into()
    }

    pub fn top(&self, label: &'a str, field: Option<&'a Field>) -> Element<'a, Message> {
        let palette = self.palette;
        let is_changed = field.is_some_and(|field| self.is_changed(field));
        let can = field.filter(|field| has_reset(field) && !self.open.is_usual(field));
        let words = row![
            text(label).size(14).color(palette.text),
            dot(is_changed, palette)
        ];
        row![
            container(words.spacing(8).align_y(Center)).width(Fill),
            self.back(can)
        ]
        .align_y(Center)
        .into()
    }

    pub fn back(&self, field: Option<&'a Field>) -> Element<'a, Message> {
        let palette = self.palette;
        let reset = field.map(|field| {
            let reset = button(center(sign(Icon::Undo2, 14.0, palette.accent)))
                .width(BACK)
                .height(BACK)
                .padding(0)
                .style(move |_, status| style::reset(&palette, status))
                .on_press_maybe(self.is_free.then(|| Message::Reset(field.id.clone())));
            stop(of_field(&field.id, "reset"), reset)
        });
        container(reset).width(BACK).height(BACK).into()
    }
}

const ONE_LINE: f32 = 460.0;
const TOLD: f32 = 17.0;
pub const UNDO: &str = "undo";

pub fn has_undo(page: &Page) -> bool {
    let is_list = |field: &Field| matches!(field.kind, Kind::List { .. });
    answers(page) || page.buttons.iter().any(|button| button.undoes) || page.fields().any(is_list)
}

pub fn acts_of(page: &Page) -> impl Iterator<Item = &Button> + Clone {
    page.buttons.iter().filter(|button| !button.undoes)
}

fn last_act<'a>(section: &Section, page: &'a Page) -> Option<&'a Button> {
    let own = page.own.as_ref().filter(|_| !section.can_undo());
    own.and_then(|own| own.undo.as_ref())
}

pub fn undo_of(app: &App, section: &Section, page: &Page) -> Option<Message> {
    if section.can_undo() {
        return Some(Message::Undo);
    }
    let place = app.places.get(app.chosen);
    let is_last = |button: &&Button| {
        let guest = place.and_then(|place| guest_of(place, &button.id));
        guest == section.acted()
    };
    let known = page
        .buttons
        .iter()
        .filter(|one| one.undoes && !one.disabled);
    let mut last = known.clone().filter(is_last);
    let button = last.next().or_else(|| known.clone().next());
    let button = last_act(section, page).or(button);
    button.map(|undo| Message::Run(undo.id.clone()))
}

fn answers(page: &Page) -> bool {
    page.own.is_some() || page.bars.is_some() || page.strip.is_some()
}

pub fn said_of<'a>(section: &'a Section, page: &'a Page) -> Option<&'a str> {
    let last = last_act(section, page).map(|undo| undo.label.as_str());
    section.said.as_deref().or(last)
}

pub fn symbol_of(choice: &Choice) -> Icon {
    let known = choice.sign.as_deref().and_then(Icon::named);
    known.unwrap_or(Icon::Terminal)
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

impl<'a> Look<'a> {
    pub fn control(&self, field: &'a Field, room: f32) -> Element<'a, Message> {
        let Self {
            open,
            is_free,
            palette,
            ..
        } = *self;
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
            Kind::Text => {
                let is_recording = self.app.is_recording(id, None);
                let (hint, words) = if is_recording {
                    (tr!("Press the keys"), "")
                } else {
                    let hint = field.hint.as_deref().unwrap_or_default();
                    (hint, value.as_str().unwrap_or_default())
                };
                let is_open = is_free && !is_recording;
                let line = text_input(hint, words)
                    .id(own("control"))
                    .on_input_maybe(is_open.then_some(move |words: String| set(words.into())))
                    .size(14)
                    .padding([9, 12])
                    .style(move |_, status| style::input(&palette, status, false));
                let line = stop(own("control"), line);
                if !field.keys {
                    return line;
                }
                let record = self.record(id, None, is_free);
                row![container(line).width(Fill), record]
                    .spacing(8)
                    .align_y(Center)
                    .into()
            }
            Kind::Number {
                min,
                max,
                step,
                unit,
            } => {
                let number = value.as_f64().unwrap_or(*min);
                let shown = outline::figure(number, *step, unit.as_deref());
                let bar = slider(*min..=*max, number, move |number| {
                    set(outline::number(number, *step))
                })
                .step(*step)
                .style(style::rail(palette));
                let bar =
                    container(bar).style(move |_| style::plain(Color::TRANSPARENT, palette.text));
                row![
                    stop(own("control"), bar),
                    text(shown)
                        .color(palette.text)
                        .size(14)
                        .width(70)
                        .align_x(Alignment::End)
                ]
                .spacing(12)
                .align_y(Center)
                .into()
            }
            Kind::Choice { options, .. } => {
                let shown = if field.second.is_some() {
                    self.halves(field, room)
                } else if is_drawn(field) {
                    self.layouts(field, options, room)
                } else if is_spread(field) {
                    self.segments(field, room)
                } else {
                    choice(open, field, None, is_free, palette)
                };
                let Some(free) = &field.free else {
                    return shown;
                };
                column![shown, self.free(field, free)].spacing(8).into()
            }
            Kind::Share { options, .. } => self.shares(field, options, room),
            Kind::Font { sized, .. } => {
                let size = sized.then(|| size(open, field, is_free, palette));
                choice(open, field, size, is_free, palette)
            }
            Kind::Several { options } if options.iter().all(|one| one.sign.is_some()) => {
                self.tiles(field, options, room)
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
                row![sample, self.hex(field, 120.0)]
                    .spacing(8)
                    .align_y(Center)
                    .into()
            }
            Kind::File { round: true, .. } if self.frame == Frame::Column => self.portrait(field),
            Kind::File {
                chooser: Some(chooser),
                ..
            } => self.present(field, chooser, room),
            Kind::File { offers: true, .. } if self.frame == Frame::Column => {
                self.gallery(field, room)
            }
            Kind::File { .. } if self.frame == Frame::Column => {
                file_box(open, field, is_free, palette)
            }
            Kind::File { .. } => file(open, field, is_free, palette),
            Kind::Action { button, disabled } => {
                let run = (!disabled).then(|| Message::Run(id.clone()));
                stop(own("control"), soft(button, run, palette))
            }
            Kind::Buttons { buttons } => self.buttons(id, buttons),
            Kind::Monitors { .. }
            | Kind::Windows { .. }
            | Kind::List { .. }
            | Kind::Fact
            | Kind::Form { .. } => space().into(),
            Kind::Unknown => small(tr!("This needs a newer settings app"), &palette).into(),
        }
    }
}

impl<'a> Look<'a> {
    fn free(&self, field: &'a Field, free: &'a Free) -> Element<'a, Message> {
        let palette = self.palette;
        let is_wrong = self.open.is_wrong(field);
        let id = &field.id;
        let name = of_field(id, FREE);
        let input = text_input("", &self.open.written(field, free))
            .id(name.clone())
            .on_input_maybe(
                self.is_free
                    .then_some(move |words| Message::Write(id.clone(), words)),
            )
            .size(14)
            .padding([7, 10])
            .width(NUMBER)
            .style(move |_, status| style::input(&palette, status, is_wrong));
        let colour = if is_wrong {
            palette.danger
        } else {
            palette.muted
        };
        let words = column![
            text(tr!("Custom")).size(13).color(palette.text),
            text(outline::range_of(free)).size(11).color(colour)
        ];
        let words = container(words).width(Fill).clip(true);
        let unit = text(outline::unit_of(free)).size(14).color(palette.text);
        row![words, stop(name, input), unit]
            .spacing(8)
            .align_y(Center)
            .into()
    }

    fn hex(&self, field: &'a Field, width: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let is_wrong = self.open.is_wrong(field);
        let id = &field.id;
        let write = move |words: String| {
            let words = words.trim().to_lowercase();
            Message::Set(id.clone(), words.into())
        };
        let name = of_field(id, "control");
        let words = self.open.value(field).as_str().unwrap_or_default();
        let input = text_input("#rrggbb", words)
            .id(name.clone())
            .on_input_maybe(self.is_free.then_some(write))
            .size(if width < 100.0 { 13 } else { 14 })
            .padding(if width < 100.0 { [5, 8] } else { [9, 9] })
            .width(width)
            .style(move |_, status| style::input(&palette, status, is_wrong));
        stop(name, input)
    }
}

pub struct Tab<'a> {
    pub id: String,
    pub title: &'a str,
    pub is_chosen: bool,
    pub is_changed: bool,
    pub press: Message,
}

pub fn tabs<'a>(all: impl Iterator<Item = Tab<'a>>, palette: Palette) -> Element<'a, Message> {
    let all = all.map(|tab| {
        let colour = if tab.is_chosen {
            palette.text
        } else {
            palette.muted
        };
        let title = text(tab.title).size(14).color(colour);
        let title = row![title, dot(tab.is_changed, palette)]
            .spacing(5)
            .align_y(Center);
        let under = container(space()).width(Fill).height(2);
        let line = if tab.is_chosen {
            palette.accent
        } else {
            Color::TRANSPARENT
        };
        let under = under.style(move |_| style::plain(line, palette.text));
        let face = column![container(title).padding([8, 4]), under].width(Length::Shrink);
        let face = button(face)
            .padding(0)
            .style(move |_, status| style::bare(&palette, status))
            .on_press(tab.press);
        stop(tab.id, face)
    });
    let all = Row::with_children(all).spacing(14).wrap();
    column![all, line(palette)].width(Fill).into()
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

pub fn choice<'a>(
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

pub fn picker<'a>(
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

fn item_face<'a>(
    open: &'a Open,
    option: Option<&'a Choice>,
    item: &'a str,
    has_icons: bool,
) -> Element<'a, Message> {
    let label = option.map_or(item, |option| option.label.as_str());
    let picture = option.and_then(|option| option.picture.as_deref());
    let label = text(label).size(14).wrapping(text::Wrapping::None);
    let label = container(label).width(Fill).clip(true);
    row![has_icons.then(|| icon(open, picture)), label]
        .spacing(10)
        .align_y(Center)
        .into()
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
        let face = item_face(open, option, item, has_icons);
        let id = &field.id;
        let act = |what, label, can: bool, message: Message| {
            let press = (is_free && can).then_some(message);
            stop(of_item(id, at, what), soft(label, press, palette))
        };
        let up = Message::Swap(id.clone(), at, at.saturating_sub(1));
        let down = Message::Swap(id.clone(), at, at + 1);
        let pick = picker(open, field, Some(at), face, None, is_free, palette);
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
        parts = parts.push(search).push(fling(lines.height(LIST)));
    } else {
        parts = parts.push(fling(lines));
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

fn file_box<'a>(
    open: &'a Open,
    field: &'a Field,
    is_free: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let path = open.value(field).as_str();
    let name = path.map(|path| Path::new(path).file_name().unwrap_or_default());
    let name = name.map(|name| name.to_string_lossy().into_owned());
    let words = match name {
        Some(name) => text(name).size(14).color(palette.text),
        None => small(tr!("Not set"), &palette).size(14),
    };
    let words = container(words.wrapping(text::Wrapping::None))
        .width(Fill)
        .clip(true);
    let id = || field.id.clone();
    let remove = path.map(|_| {
        let remove = button(center(sign(Icon::X, 14.0, palette.muted)))
            .width(BACK)
            .height(BACK)
            .padding(0)
            .style(move |_, status| style::quiet(&palette, status, false))
            .on_press_maybe(is_free.then(|| Message::Reset(id())));
        stop(of_field(&field.id, "remove"), remove)
    });
    let choose = button(text(tr!("Choose")).size(13))
        .padding([5, 12])
        .style(move |_, status| style::soft(&palette, status))
        .on_press_maybe(is_free.then(|| Message::Browse(id())));
    let line = row![
        words,
        container(remove).width(BACK).height(BACK),
        stop(of_field(&field.id, "choose"), choose)
    ];
    container(line.spacing(6).align_y(Center))
        .width(Fill)
        .padding(Padding::new(4.0).left(12.0))
        .style(move |_| style::well(&palette))
        .into()
}
