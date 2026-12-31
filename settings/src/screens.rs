use crate::app::{Message, Open, details_id, field_id, press};
use crate::desk::{self, Towards};
use crate::fonts;
use crate::moving::{Desk, Face};
use crate::outline::{of_button, of_entry, of_field, screen_title, stop};
use crate::page::{AROUND, Look, small, with_room};
use crate::signs::sign;
use crate::style;
use iced::widget::{Column, Row, button, center, column, container, row, space, text};
use iced::{Center, Element, Fill, Shrink, Size};
use zestshell_common::tr;
use zestshell_settings_protocol::{Field, Group, Item, Kind, Live, Monitor, Page, split};
use zestshell_ui::Icon;

pub const WIDE: f32 = 1100.0;
const EDGE: f32 = 16.0;
const HIGH: f32 = 190.0;
const SCENE: f32 = 250.0;
const LOW: f32 = 110.0;
const PART: f32 = 0.3;
const THREE_LINES: f32 = 80.0;
const TWO_LINES: f32 = 56.0;
const ONE_LINE: f32 = 520.0;
const TITLE: f32 = 20.0;
const HEAD: f32 = 48.0;
const NUMBER: f32 = 38.0;
const NUMBER_GAP: f32 = 6.0;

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

pub fn numbers(open: &Open, live: &Live, monitor: &str) -> Option<Vec<u32>> {
    let count = open.role(live, "count")?.as_f64()? as u32;
    let order = open.role(live, "order")?.as_array()?;
    if count == 0 {
        let own = live.values.get("own").and_then(|own| own.get(monitor));
        let own = own.and_then(|own| serde_json::from_value(own.clone()).ok());
        return Some(own.unwrap_or_default());
    }
    let at = order.iter().position(|name| name == monitor);
    let mut parts = split(count, order.len());
    Some(at.map_or_else(Vec::new, |at| parts.swap_remove(at).collect()))
}

pub fn told(numbers: &[u32]) -> String {
    let numbers: Vec<String> = numbers.iter().map(u32::to_string).collect();
    if numbers.is_empty() {
        tr!("The next free workspace").to_owned()
    } else {
        tr!("Workspaces {}", numbers.join(" "))
    }
}

pub fn about<'a>(open: &'a Open, item: Option<&'a Item>, monitor: &Monitor) -> [String; 2] {
    let size = || format!("{} × {}", monitor.width, monitor.height);
    let mode = item.and_then(|item| {
        let (_, field) = fields(item).find(|(_, field)| field.second.is_some())?;
        let whole = open.parts(field).first()?.group.as_deref()?;
        Some(whole.split(" (").next().unwrap_or(whole).to_owned())
    });
    let shares = item.and_then(|item| {
        let is_fixed =
            |field: &Field| matches!(field.kind, Kind::Fact) && field.id.ends_with(".workspaces");
        if let Some((_, field)) = fields(item).find(|(_, field)| is_fixed(field)) {
            let numbers = open.value(field).as_str().unwrap_or_default();
            let words = || format!("{} {}", field.label, numbers.replace(',', ""));
            return (!numbers.is_empty()).then(words);
        }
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

pub fn is_split(live: Option<&Live>) -> bool {
    live.is_some_and(|live| live.fields.contains_key("order"))
}

impl<'a> Look<'a> {
    fn numbers(&self, numbers: &[u32], area: Size) -> Element<'a, Message> {
        let palette = self.palette;
        if numbers.is_empty() {
            let words = small(tr!("The next free workspace"), &palette).size(12);
            return words.width(Shrink).into();
        }
        let count = numbers.len() as f32;
        let columns = count.min(5.0);
        let room = (area.width - 24.0) / columns - NUMBER_GAP;
        let rows = (count / columns).ceil();
        let high = (area.height - 44.0) / rows - NUMBER_GAP;
        let side = room.min(high).clamp(14.0, NUMBER);
        let numbers: Vec<Element<'a, Message>> = numbers
            .iter()
            .map(|number| {
                let words = text(number.to_string()).size((side * 0.5).max(10.0));
                let words = words.font(fonts::heading()).color(palette.text);
                container(words)
                    .center(side)
                    .style(move |_| style::number(&palette, side * 0.3))
                    .into()
            })
            .collect();
        let mut numbers = numbers.into_iter();
        let mut lines = Column::new().spacing(NUMBER_GAP).align_x(Center);
        loop {
            let line: Vec<_> = numbers.by_ref().take(columns as usize).collect();
            if line.is_empty() {
                break lines.into();
            }
            lines = lines.push(Row::with_children(line).spacing(NUMBER_GAP));
        }
    }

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
        let numbers = live.and_then(|live| numbers(self.open, live, &monitor.name));
        if let Some(numbers) = numbers {
            words = words.push(self.numbers(&numbers, area));
        } else if area.height >= TWO_LINES {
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
            is_marked: !is_split(live) && self.open.mark(field) == Some(monitor.name.as_str()),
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
        parts = parts.push(self.aside());
        let title = self.screen(item, field, room);
        parts = parts.push(container(title).id(details_id()));
        let own: Vec<&Group> = item.groups().collect();
        parts = parts.push(self.columns(&own, room));
        let has_own = |group: &&Group| self.shown(group).next().is_some();
        if self.page.groups.iter().any(|group| has_own(&group)) {
            let rest = self.page.groups.iter().filter(has_own);
            parts = parts.push(self.sections(rest, room));
        }
        Self::framed(parts.spacing(20), WIDE, self.palette)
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
