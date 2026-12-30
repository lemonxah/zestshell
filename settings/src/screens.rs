use crate::app::{Message, Open, details_id, field_id, press};
use crate::desk::{self, Towards};
use crate::fonts;
use crate::moving::{Desk, Face};
use crate::outline::{is_apart, of_button, of_entry, of_field, screen_title, stop};
use crate::page::{AROUND, Frame, Look, scrolled, small, with_room};
use crate::signs::sign;
use crate::style;
use iced::widget::{Column, Row, button, center, column, container, row, space, text};
use iced::{Center, Element, Fill, Shrink, Size};
use zestshell_common::tr;
use zestshell_settings_protocol::{Field, Group, Item, Kind, Monitor, Page};
use zestshell_ui::Icon;

pub const WIDE: f32 = 1100.0;
const EDGE: f32 = 16.0;
const HIGH: f32 = 190.0;
const SCENE: f32 = 250.0;
const LOW: f32 = 110.0;
const PART: f32 = 0.3;
const THREE_LINES: f32 = 80.0;
const TWO_LINES: f32 = 56.0;
const GAP: f32 = 28.0;
const COLUMN: f32 = 212.0;
const ONE_LINE: f32 = 520.0;
const TITLE: f32 = 20.0;
const HEAD: f32 = 48.0;

pub fn item_of<'a>(page: &'a Page, monitor: &Monitor) -> Option<&'a Item> {
    page.item(monitor.opens.as_deref()?)
}

pub fn is_off(open: &Open, item: Option<&Item>) -> bool {
    let switch = item.and_then(|item| item.switch.as_deref());
    let switch = switch.and_then(|id| open.description.field(id));
    switch.is_some_and(|switch| open.value(switch) == false)
}

fn fields(item: &Item) -> impl Iterator<Item = (&Group, &Field)> {
    let groups = item.groups();
    groups.flat_map(|group| group.fields.iter().map(move |field| (group, field)))
}

pub fn about<'a>(open: &'a Open, item: Option<&'a Item>, monitor: &Monitor) -> [String; 2] {
    let size = || format!("{} × {}", monitor.width, monitor.height);
    let mode = item.and_then(|item| {
        let (_, field) = fields(item).find(|(_, field)| field.second.is_some())?;
        let whole = open.parts(field).first()?.group.as_deref()?;
        Some(whole.split(" (").next().unwrap_or(whole).to_owned())
    });
    let shares = item.and_then(|item| {
        let mut fields = fields(item);
        let (group, field) = fields.find(|(_, field)| matches!(field.kind, Kind::Share { .. }))?;
        let own = open.items(field);
        let title = group.title.as_deref().unwrap_or_default();
        (!own.is_empty()).then(|| format!("{title} {}", own.join(" ")))
    });
    [
        format!("{} · {}", monitor.name, mode.unwrap_or_else(size)),
        shares.unwrap_or_default(),
    ]
}

pub fn unplaced<'a>(page: &'a Page, monitors: &[Monitor]) -> Vec<&'a Item> {
    let is_placed = |item: &&Item| {
        let mut monitors = monitors.iter();
        monitors.any(|monitor| monitor.opens.as_ref() == Some(&item.id))
    };
    let items = page.items.iter();
    items.filter(|item| !is_placed(item)).collect()
}

fn weight(group: &Group) -> usize {
    let one = |field: &Field| match field.kind {
        Kind::Toggle => 2,
        Kind::Share { .. } => 5,
        Kind::Choice { .. } if field.second.is_some() => 5,
        _ => 3,
    };
    1 + group.fields.iter().map(one).sum::<usize>()
}

impl<'a> Look<'a> {
    fn face(&self, monitor: &'a Monitor, field: &'a Field, area: Size) -> Face<'a> {
        let palette = self.palette;
        let item = item_of(self.page, monitor);
        let is_main = self.open.main(field) == Some(monitor.name.as_str());
        let is_off = is_off(self.open, item);
        let line = |words: text::Text<'a>| words.wrapping(text::Wrapping::None);
        let label = match item {
            Some(item) => item.title.as_str(),
            None => monitor.label.as_deref().unwrap_or(&monitor.name),
        };
        let star = is_main.then(|| sign(Icon::Star, 12.0, palette.accent));
        let title = line(text(label).size(13).font(fonts::heading()));
        let mut words = Column::new().push(row![star, title].spacing(6).align_y(Center));
        let [size, shares] = about(self.open, item, monitor);
        let live = match &field.kind {
            Kind::Monitors { live, .. } => live.as_deref(),
            _ => None,
        };
        if area.height >= TWO_LINES {
            words = words.push(line(text(size).size(11)));
        }
        if area.height >= THREE_LINES && !shares.is_empty() {
            words = words.push(line(small(shares, &palette).size(11)));
        }
        let name = of_field(&field.id, &format!("monitor {}", monitor.name));
        let words = words.spacing(3).align_x(Center);
        let backdrop = live.and_then(|live| self.open.backdrop(live, monitor));
        let has_picture = backdrop.is_some_and(|(path, _)| self.open.small(&path).is_some());
        let card = live.and_then(|live| Some((live, live.card.as_ref()?)));
        let inside = match card {
            Some((live, card)) if is_main => self.card(field, live, card, area),
            Some(_) => space().width(Fill).height(Fill).into(),
            None if has_picture => self.plate(words.into()),
            None => center(words).into(),
        };
        Face {
            name: monitor.name.clone(),
            words: stop(name, inside),
            is_marked: self.open.mark(field) == Some(monitor.name.as_str()),
            is_off,
        }
    }

    pub fn desk(
        &self,
        field: &'a Field,
        monitors: &'a [Monitor],
        room: f32,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let rows = desk::rows(self.open.value(field));
        let wide = room - 2.0 * EDGE;
        let is_fixed = matches!(field.kind, Kind::Monitors { fixed: true, .. });
        let height = if is_fixed {
            let areas = desk::areas(&rows, monitors, Size::new(wide, f32::MAX));
            let highest = areas.iter().map(|(_, area)| area.height);
            let tops = areas.iter().map(|(_, area)| area.y);
            let bottoms = areas.iter().map(|(_, area)| area.y + area.height);
            let whole = bottoms.fold(f32::MIN, f32::max) - tops.fold(f32::MAX, f32::min);
            whole.max(highest.fold(LOW, f32::max)).min(SCENE)
        } else {
            (wide * PART).clamp(LOW, HIGH)
        };
        let areas = desk::areas(&rows, monitors, Size::new(wide, height));
        let faces = areas.iter().filter_map(|(name, area)| {
            let monitor = monitors.iter().find(|monitor| monitor.name == *name)?;
            Some(self.face(monitor, field, area.size()))
        });
        let faces = faces.collect();
        let rest = tr!(
            "Drag a screen to move it, or use the arrow keys. The pointer crosses at the white edges."
        );
        let live = match &field.kind {
            Kind::Monitors { live, .. } => live.as_deref(),
            _ => None,
        };
        let tip = live.and_then(|live| live.tip.as_deref());
        let rest = tip.unwrap_or(rest);
        let moving = tr!("Let go to place it at the dashed outline.");
        let hints = [rest, moving].map(|hint| small(hint, &palette).size(12).into());
        let desk = Desk::new(&field.id, rows, monitors, faces, hints, palette);
        let show = live.map(|live| self.show(live, monitors));
        let desk = desk.height(height).free(self.is_free).fixed(is_fixed);
        let desk = desk.show(show.unwrap_or_default());
        let card = live.and_then(|live| live.card.as_ref());
        let views = card.map(|card| self.views(field, card, wide));
        let off = unplaced(self.page, monitors);
        let off = (self.page.picker.as_ref() == Some(&field.id) && !off.is_empty()).then(|| {
            let chosen = self.item.map(|item| &item.id);
            let chips = off.into_iter().map(|item| {
                let is_chosen = chosen == Some(&item.id);
                let words = item.about.as_deref().unwrap_or(&item.title);
                let press = Message::Item(item.id.clone());
                let chip = button(text(words).size(13))
                    .padding([5, 12])
                    .style(move |_, status| style::outlined(&palette, status, is_chosen))
                    .on_press(press);
                stop(of_entry(&item.id), chip)
            });
            let words = small(tr!("Not in use"), &palette).size(12);
            let words = words.width(Shrink);
            row![words].extend(chips).spacing(10).align_y(Center)
        });
        container(column![views, desk, off].spacing(8))
            .width(Fill)
            .padding(EDGE)
            .style(move |_| style::desk(&palette))
            .into()
    }

    fn screen(&self, item: &'a Item, desk: &'a Field, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let (title, about, is_main) = screen_title(self.open, self.page, item, desk);
        let line = |words: text::Text<'a>| words.wrapping(text::Wrapping::None);
        let words = column![
            line(text(title).size(TITLE).font(fonts::heading())),
            line(small(about, &palette))
        ];
        let words = container(words.spacing(2))
            .width(Fill)
            .height(HEAD)
            .clip(true);
        let acts = item.buttons.iter().map(|button| {
            if is_main && button.sets.is_some() {
                let wide = fonts::width(&button.label, 14.0) + 30.0;
                return space().width(wide).into();
            }
            let other = button.label.as_str();
            let press = press(button, None).filter(|_| self.is_free);
            let shown = with_room(&button.label, other, press, palette);
            stop(of_button(&item.id, button), shown)
        });
        let acts = Row::with_children(acts).spacing(8);
        let switch = self.switch(item);
        if room < ONE_LINE {
            let second = row![acts, space().width(Fill), switch];
            let second = second.spacing(12).align_y(Center);
            return column![words, second].spacing(8).into();
        }
        row![words, acts, switch].spacing(18).align_y(Center).into()
    }

    fn columns(&self, groups: impl Iterator<Item = &'a Group>, room: f32) -> Element<'a, Message> {
        let count = (((room + GAP) / (COLUMN + GAP)) as usize).clamp(1, 3);
        let wide = (room - GAP * (count as f32 - 1.0)) / count as f32;
        let look = self.with(Frame::Column, wide);
        let mut columns: Vec<(usize, Vec<Element<'a, Message>>)> = Vec::new();
        columns.resize_with(count, Default::default);
        for group in groups {
            let shortest = (0..count).min_by_key(|at| columns[*at].0).unwrap_or(0);
            if let Some(shown) = look.group(group) {
                columns[shortest].0 += weight(group);
                columns[shortest].1.push(shown);
            }
        }
        let columns = columns.into_iter().map(|(_, groups)| {
            let groups = Column::with_children(groups).spacing(GAP);
            groups.width(Fill).into()
        });
        Row::with_children(columns).spacing(GAP).into()
    }

    pub fn spread_out(self, width: f32) -> Element<'a, Message> {
        let room = (width - 2.0 * AROUND).min(WIDE);
        let mut parts = column![self.head()].extend(self.notes());
        let fields = self.page.groups.iter().flat_map(|group| &group.fields);
        for field in fields {
            if let Kind::Monitors {
                monitors,
                fixed: true,
                ..
            } = &field.kind
            {
                let desk = container(self.desk(field, monitors, room));
                parts = parts.push(desk.id(field_id(&field.id)));
            }
        }
        parts = parts.push(self.columns(self.page.groups.iter(), room));
        let parts = container(parts.spacing(20).width(Fill).max_width(WIDE))
            .width(Fill)
            .align_x(Center)
            .padding(AROUND);
        scrolled(parts.into(), self.palette)
    }

    pub fn screens(self, item: &'a Item, width: f32) -> Element<'a, Message> {
        let room = (width - 2.0 * AROUND).min(WIDE);
        let desk = self.page.groups.iter().flat_map(|group| &group.fields);
        let desk = desk.filter_map(|field| match &field.kind {
            Kind::Monitors { monitors, .. } => Some((field, monitors)),
            _ => None,
        });
        let mut desk = desk.filter(|(field, _)| self.page.picker.as_ref() == Some(&field.id));
        let Some((field, monitors)) = desk.next() else {
            return self.items(item, width);
        };
        let mut parts = column![self.head()].extend(self.notes());
        let picture = container(self.desk(field, monitors, room));
        parts = parts.push(picture.id(field_id(&field.id)));
        let title = self.screen(item, field, room);
        parts = parts.push(container(title).id(details_id()));
        parts = parts.push(self.columns(item.groups(), room));
        let rest: Vec<&Group> = self.page.groups.iter().collect();
        let look = self.with(Frame::Card, room - 36.0).with_resets(&rest);
        for group in &self.page.groups {
            let has_own = |field: &Field| !is_apart(self.open, self.page, self.item, field);
            if group.fields.iter().any(has_own) {
                parts = parts.push(look.group(group));
            }
        }
        let parts = container(parts.spacing(20).width(Fill).max_width(WIDE))
            .width(Fill)
            .align_x(Center)
            .padding(AROUND);
        scrolled(parts.into(), self.palette)
    }
}

pub fn side_name(title: &str, side: Option<Towards>) -> String {
    match side {
        Some(Towards::Left) => tr!("{}, left", title),
        Some(Towards::Right) => tr!("{}, right", title),
        Some(Towards::Up) => tr!("{}, above", title),
        Some(Towards::Down) => tr!("{}, below", title),
        None => title.to_owned(),
    }
}
