use crate::app::{Message, details_id};
use crate::fling::fling;
use crate::fonts;
use crate::outline::{of_entry, of_field, of_tab, stop};
use crate::page::{AROUND, Frame, Look, Tab, WIDTH, dot, line, scrolled, small, tabs};
use crate::signs::{of_page, sign};
use crate::style::{self, CIRCLE};
use iced::widget::{
    Column, Row, button, center, column, container, row, scrollable, space, text, toggler,
};
use iced::{Center, Element, Fill, Padding};
use zestshell_settings_protocol::{Group, Health, Item, Step};
use zestshell_ui::Icon;

const APART: f32 = 700.0;
const LIST: f32 = 250.0;
const ROW: f32 = 50.0;
const SIDE: f32 = 12.0;
const SIGN: f32 = 18.0;
const TITLE: f32 = 20.0;
const HEAD: f32 = 48.0;

impl<'a> Look<'a> {
    pub fn listed(&self) -> impl Iterator<Item = &'a Item> + use<'a> {
        let items = self.page.items.iter();
        items.filter(|item| item.within.is_none())
    }

    pub fn items(self, item: &'a Item, width: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let has_list = self.listed().count() > 1;
        if has_list && width >= APART && !self.has_tabs() {
            let head = container(self.head_with(None)).padding(Padding::from(AROUND).bottom(16));
            let list = container(self.list(item)).padding([0.0, SIDE]);
            let list = fling(
                scrollable(list)
                    .on_scroll(|_| Message::Rolled)
                    .direction(style::slim())
                    .style(style::scroll(palette))
                    .width(Fill)
                    .height(Fill),
            );
            let edge = container(space()).width(1).height(Fill);
            let edge = edge.style(move |_| style::hairline(&palette));
            let details = width - LIST - 1.0 - 2.0 * AROUND;
            let details = self.details(item, details, self.acts_of_page());
            let details = container(details).width(Fill).padding(AROUND);
            return row![
                column![head, list].width(LIST),
                edge,
                scrolled(details.into(), palette)
            ]
            .into();
        }
        let list = has_list.then(|| column![self.list(item), line(palette)].spacing(20));
        let details = self.details(item, width - 2.0 * AROUND, None);
        let parts = column![self.head(), list, details].spacing(20);
        let parts = container(parts.max_width(WIDTH))
            .width(Fill)
            .align_x(Center)
            .padding(AROUND);
        scrolled(parts.into(), palette)
    }

    fn list(&self, chosen: &'a Item) -> Element<'a, Message> {
        let lines = self.listed().map(|item| self.entry(item, chosen));
        Column::with_children(lines).spacing(4).into()
    }

    fn entry(&self, item: &'a Item, chosen: &'a Item) -> Element<'a, Message> {
        let palette = self.palette;
        let is_chosen = item.id == chosen.id || chosen.within.as_ref() == Some(&item.id);
        let colour = if item.on {
            palette.success
        } else {
            palette.muted
        };
        let icon = item.sign.as_deref().and_then(Icon::named);
        let icon = icon.unwrap_or_else(|| of_page(&item.title));
        let clipped = |words: text::Text<'a>| {
            let words = words.wrapping(text::Wrapping::None);
            container(words).width(Fill).clip(true)
        };
        let title = clipped(text(item.title.as_str()).size(14).color(palette.text));
        let state = item.state.as_deref();
        let state = state.map(|state| clipped(small(state, &palette).size(12)));
        let line = row![
            sign(icon, SIGN, colour),
            column![title, state].spacing(1).width(Fill),
            dot(self.open.has_changes_in(self.page, item), palette)
        ];
        let adds = item.adds;
        let line = button(line.spacing(SIDE).height(Fill).align_y(Center))
            .width(Fill)
            .height(if adds { ROW - 8.0 } else { ROW })
            .padding([0.0, SIDE])
            .style(move |_, status| {
                if adds {
                    style::outlined(&palette, status, is_chosen)
                } else {
                    style::quiet(&palette, status, is_chosen)
                }
            })
            .on_press(Message::Item(item.id.clone()));
        let line = stop(of_entry(&item.id), line);
        let above = if adds { 8.0 } else { 0.0 };
        container(line).padding(Padding::ZERO.top(above)).into()
    }

    fn details(
        &self,
        item: &'a Item,
        width: f32,
        acts: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let room = width.min(WIDTH);
        let title = row![self.title(item), acts];
        let title = container(title.spacing(8).align_y(Center)).width(room);
        let mut parts = Column::new().push(title).spacing(22);
        parts = parts.extend(self.notes());
        if !item.steps.is_empty() {
            parts = parts.push(self.steps(&item.steps));
        }
        let tab = self.section.tab(item);
        let mut groups: Vec<&'a Group> = self.page.groups.iter().collect();
        groups.extend(tab.into_iter().flat_map(|tab| &tab.groups));
        if item.tabs.len() > 1 {
            parts = parts.push(self.tabs(item));
        }
        let look = self.with(Frame::Flat, room).with_resets(&groups);
        for group in groups {
            parts = parts.push(look.group(group));
        }
        container(parts.width(Fill).max_width(WIDTH))
            .id(details_id())
            .width(Fill)
            .into()
    }

    pub fn title(&self, item: &'a Item) -> Element<'a, Message> {
        let palette = self.palette;
        let back = item.within.as_ref().map(|outer| {
            let back = button(center(sign(Icon::ChevronLeft, 18.0, palette.text)))
                .width(34)
                .height(34)
                .padding(0)
                .style(move |_, status| style::soft(&palette, status))
                .on_press(Message::Item(outer.clone()));
            stop("back", back)
        });
        let title = text(item.title.as_str())
            .size(TITLE)
            .font(fonts::heading())
            .wrapping(text::Wrapping::None);
        let about = item.about.as_deref().unwrap_or_default();
        let about = small(about, &palette).wrapping(text::Wrapping::None);
        let words = column![title, about].spacing(2);
        let words = container(words).width(Fill).height(HEAD).clip(true);
        let acts = self.buttons(&item.id, &item.buttons);
        let line = row![back, words, acts, self.switch(item)];
        line.spacing(12).align_y(Center).width(Fill).into()
    }

    pub fn switch(&self, item: &'a Item) -> Option<Element<'a, Message>> {
        let field = self.open.description.field(item.switch.as_deref()?)?;
        let look = self.of(field);
        let palette = look.palette;
        let is_on = self.open.value(field).as_bool().unwrap_or(false);
        let set = |on: bool| Message::Set(field.id.clone(), on.into());
        let switch = toggler(is_on)
            .on_toggle_maybe(look.is_free.then_some(set))
            .size(22)
            .style(style::switch(palette));
        let label = (field.label != item.title).then(|| text(field.label.as_str()).size(14));
        let dot = dot(self.is_changed(field), palette);
        let line = row![dot, label, stop(of_field(&field.id, "control"), switch)];
        Some(line.spacing(8).align_y(Center).into())
    }

    fn steps(&self, steps: &'a [Step]) -> Element<'a, Message> {
        let palette = self.palette;
        let last = steps.len().saturating_sub(1);
        let steps = steps.iter().enumerate().map(|(at, step)| {
            let (icon, colour) = match step.state {
                Health::Good => (Some(Icon::Check), palette.success),
                Health::Bad => (Some(Icon::X), palette.danger),
                Health::Unknown => (None, palette.muted),
            };
            let icon = icon.map(|icon| sign(icon, 14.0, colour));
            let is_full = icon.is_some();
            let circle = container(icon)
                .center(CIRCLE)
                .style(move |_| style::circle(&palette, colour, is_full));
            let way = (at < last).then(|| container(line(palette)).padding([0, 6]));
            let words = |words: text::Text<'a>| {
                let words = words.wrapping(text::Wrapping::None);
                container(words).width(Fill).clip(true)
            };
            let label = words(text(step.label.as_str()).size(13));
            let value = words(small(step.value.as_str(), &palette).size(12));
            let line = row![circle, way].height(CIRCLE).align_y(Center);
            column![line, column![label, value].spacing(1)]
                .spacing(6)
                .width(Fill)
                .into()
        });
        Row::with_children(steps).width(Fill).into()
    }

    fn tabs(&self, item: &'a Item) -> Element<'a, Message> {
        let chosen = self.section.tab(item).map(|tab| &tab.title);
        let all = item.tabs.iter().map(|tab| {
            let mut fields = tab.groups.iter().flat_map(|group| &group.fields);
            Tab {
                id: of_tab(&item.id, &tab.title),
                title: &tab.title,
                is_chosen: chosen == Some(&tab.title),
                is_changed: fields.any(|field| self.is_changed(field)),
                press: Message::Tab(item.id.clone(), tab.title.clone()),
            }
        });
        tabs(all, self.palette)
    }
}
