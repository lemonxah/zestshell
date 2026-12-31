use crate::app::{Message, field_id};
use crate::layouts;
use crate::outline::{
    has_reset, is_claimed, is_drawn, is_picture_of, is_scene, is_spread, pictures,
};
use crate::page::{AROUND, Frame, Look, line, scrolled, small};
use crate::palette::Palette;
use crate::screens::WIDE;
use iced::widget::{Column, Row, column, container, row, text};
use iced::{Center, Element, Fill};
use zestshell_settings_protocol::{Field, Group, Kind};

pub const GAP: f32 = 28.0;
pub const BROAD: f32 = 1400.0;
pub const COLUMN: f32 = 212.0;
const LIST: f32 = 270.0;
const MOST: usize = 3;
const LONG: f32 = 620.0;
const BETWEEN: f32 = 18.0;
const HEAD: f32 = 52.0;
const LETTERS: f32 = 6.4;
const LINE: f32 = 16.0;
const NOTE: f32 = 720.0;
const TITLE: f32 = 13.0;
const FREE: f32 = 44.0;

fn lines(words: Option<&str>, room: f32) -> f32 {
    let letters = words.map_or(0, |words| words.chars().count());
    (letters as f32 * LETTERS / room).ceil() * LINE
}

pub fn height(field: &Field, room: f32) -> f32 {
    let help = lines(field.help.as_deref(), room);
    let control = match &field.kind {
        Kind::Toggle => return 22.0 + lines(field.help.as_deref(), room - 60.0),
        Kind::Colour => return 34.0,
        Kind::Number { .. } => 28.0,
        Kind::Several { options } if options.iter().all(|one| one.sign.is_some()) => {
            58.0 * options.len().div_ceil(MOST) as f32
        }
        Kind::Several { options } => 27.0 * options.len() as f32,
        Kind::Share { options, .. } => 48.0 * options.len().div_ceil(5) as f32,
        Kind::List { .. } => 220.0,
        Kind::Choice { .. } if field.second.is_some() => 110.0,
        Kind::Choice { options, .. } if is_drawn(field) => layouts::height(options.len(), room),
        Kind::Choice { .. } if is_spread(field) => 44.0,
        Kind::Fact => 22.0,
        _ => 40.0,
    };
    let control = control + if field.free.is_some() { FREE } else { 0.0 };
    28.0 + control + if help > 0.0 { help + 6.0 } else { 0.0 }
}

fn slots(fields: &[Field]) -> Vec<usize> {
    let hiding = |field: &Field| field.when.clone().filter(|when| when.hides);
    let mut slots: Vec<usize> = Vec::with_capacity(fields.len());
    let (mut start, mut from) = (0, 0);
    for (at, field) in fields.iter().enumerate() {
        let own = hiding(field);
        let last = at.checked_sub(1).and_then(|last| hiding(&fields[last]));
        let goes_on =
            own.is_some() && own.as_ref().map(|it| &it.id) == last.as_ref().map(|it| &it.id);
        if !goes_on {
            start = slots.iter().max().map_or(0, |most| most + 1);
            from = at;
        }
        let shares = |before: usize| {
            let (own, other) = (own.as_ref()?, hiding(&fields[before])?);
            let is_with = own.values.iter().any(|value| other.values.contains(value));
            is_with.then_some(slots[before] + 1)
        };
        let slot = (from..at).filter_map(shares).max().unwrap_or(start);
        slots.push(slot);
    }
    slots
}

fn slot_heights(fields: &[Field], slots: &[usize], room: f32) -> Vec<f32> {
    let mut heights = vec![0.0; slots.iter().max().map_or(0, |most| most + 1)];
    for (field, slot) in fields.iter().zip(slots) {
        heights[*slot] = f32::max(heights[*slot], height(field, room) + BETWEEN);
    }
    heights
}

fn high(group: &Group, room: f32) -> f32 {
    let fields = slot_heights(&group.fields, &slots(&group.fields), room);
    HEAD + lines(group.note.as_deref(), room) + fields.iter().sum::<f32>()
}

fn filled(heights: &[f32], most: f32) -> Vec<usize> {
    let (mut place, mut above) = (0, 0.0);
    let places = heights.iter().map(|height| {
        if above > 0.0 && above + height > most {
            place += 1;
            above = 0.0;
        }
        above += height;
        place
    });
    places.collect()
}

pub fn flow(heights: &[f32], count: usize) -> Vec<usize> {
    let ends = (0..heights.len()).flat_map(|from| {
        let mut sum = 0.0;
        heights[from..].iter().map(move |height| {
            sum += height;
            sum
        })
    });
    let highest = heights.iter().copied().fold(0.0, f32::max);
    let mut ends: Vec<f32> = ends.filter(|end| *end >= highest).collect();
    ends.sort_by(f32::total_cmp);
    let fits = |most: &f32| {
        filled(heights, *most)
            .last()
            .is_none_or(|last| *last < count)
    };
    let at = ends.partition_point(|most| !fits(most));
    filled(heights, ends.get(at).copied().unwrap_or(f32::MAX))
}

pub fn fitting(room: f32, least: f32) -> usize {
    (((room + GAP) / (least + GAP)) as usize).clamp(1, MOST)
}

pub fn wide(room: f32, count: usize) -> f32 {
    (room - GAP * (count as f32 - 1.0)) / count as f32
}

pub fn beside<'a>(columns: Vec<Vec<Element<'a, Message>>>, between: f32) -> Element<'a, Message> {
    let columns = columns.into_iter().map(|parts| {
        let parts = Column::with_children(parts).spacing(between);
        parts.width(Fill).into()
    });
    Row::with_children(columns).spacing(GAP).into()
}

fn is_in(groups: &[&Group], group: &Group) -> bool {
    groups.iter().any(|one| std::ptr::eq(*one, group))
}

impl<'a> Look<'a> {
    fn is_long(&self, group: &Group, room: f32) -> bool {
        let fields = group.fields.iter();
        let lists = fields.filter(|field| matches!(field.kind, Kind::List { .. }));
        let lists = lists.count();
        group.fields.len() > 1 && (lists > 1 || high(group, room) > LONG)
    }

    pub fn top_of(&self, group: &'a Group, has_title: bool) -> Column<'a, Message> {
        let title = group.title.as_deref().unwrap_or_default();
        let title = has_title.then(|| text(title).size(TITLE));
        let note = group.note.as_deref().filter(|note| !note.is_empty());
        let note = note.map(|note| {
            let note = small(note, &self.palette).size(12.5);
            container(note).max_width(NOTE).padding([2, 0])
        });
        column![title, line(self.palette), note].spacing(8)
    }

    pub fn section(&self, group: &'a Group, has_title: bool) -> Option<Element<'a, Message>> {
        let fields: Vec<&Field> = self.shown(group).collect();
        if fields.is_empty() && !group.fields.is_empty() {
            return None;
        }
        let head = self.top_of(group, has_title || group.title.is_some());
        let fields = fields.into_iter().map(|field| self.stacked(field));
        let fields = Column::with_children(fields).spacing(BETWEEN);
        Some(column![head, fields].spacing(14).width(Fill).into())
    }

    fn whole(&self, group: &'a Group, room: f32) -> Option<Element<'a, Message>> {
        self.shown(group).next()?;
        let is_list = |field: &Field| matches!(field.kind, Kind::List { .. });
        let has_list = group.fields.iter().any(is_list);
        let count = fitting(room, if has_list { LIST } else { COLUMN });
        let own = wide(room, count);
        let look = self.with(Frame::Column, own);
        let slots = slots(&group.fields);
        let places = flow(&slot_heights(&group.fields, &slots, own), count);
        let mut columns: Vec<Vec<Element<'a, Message>>> = Vec::new();
        columns.resize_with(count, Vec::new);
        for (field, slot) in group.fields.iter().zip(slots) {
            if !self.is_apart(field) {
                columns[places[slot]].push(look.stacked(field));
            }
        }
        let head = self.top_of(group, group.title.is_some());
        let fields = beside(columns, BETWEEN);
        Some(column![head, fields].spacing(14).width(Fill).into())
    }

    fn drawn(&self, group: &'a Group, room: f32) -> Element<'a, Message> {
        let look = self.with(Frame::Column, room);
        let (above, below): (Vec<&Field>, Vec<&Field>) =
            self.shown(group).partition(|field| is_drawn(field));
        let title = group.title.as_deref();
        let above = above.into_iter().map(|field| {
            let label = Some(field.label.as_str()).filter(|label| Some(*label) != title);
            look.pictured(field, label.or(layouts::leading(self.page, field)))
        });
        let above = Column::with_children(above).spacing(BETWEEN);
        let count = fitting(room, COLUMN);
        let own = self.with(Frame::Column, wide(room, count));
        let heights = below.iter().map(|field| height(field, own.room) + BETWEEN);
        let places = flow(&heights.collect::<Vec<_>>(), count);
        let mut columns: Vec<Vec<Element<'a, Message>>> = Vec::new();
        columns.resize_with(count, Vec::new);
        for (field, place) in below.into_iter().zip(places) {
            columns[place].push(own.stacked(field));
        }
        let head = self.top_of(group, group.title.is_some());
        column![head, above, beside(columns, BETWEEN)]
            .spacing(14)
            .width(Fill)
            .into()
    }

    pub fn columns(&self, groups: &[&'a Group], room: f32) -> Element<'a, Message> {
        let count = fitting(room, COLUMN);
        let own = wide(room, count);
        let look = self.with(Frame::Column, own);
        let has_title = groups.iter().any(|group| group.title.is_some());
        let mut heights = vec![0.0; count];
        let mut columns: Vec<Vec<Element<'a, Message>>> = Vec::new();
        columns.resize_with(count, Vec::new);
        for group in groups {
            let shortest = (0..count).min_by(|one, other| {
                let (one, other): (f32, f32) = (heights[*one], heights[*other]);
                one.total_cmp(&other)
            });
            let shortest = shortest.unwrap_or(0);
            if let Some(shown) = look.section(group, has_title && heights[shortest] == 0.0) {
                heights[shortest] += high(group, own) + GAP;
                columns[shortest].push(shown);
            }
        }
        beside(columns, GAP)
    }

    pub fn sections(
        &self,
        groups: impl Iterator<Item = &'a Group>,
        room: f32,
    ) -> Element<'a, Message> {
        let has_any = |group: &&Group| {
            let is_here = |field: &Field| !(self.is_scene(field) || self.is_claimed(field));
            group.fields.is_empty() || group.fields.iter().any(is_here)
        };
        let groups: Vec<&Group> = groups.filter(has_any).collect();
        let own = wide(room, fitting(room, COLUMN));
        let is_only = groups.len() == 1;
        let mut bands = Column::new().spacing(GAP);
        let mut short: Vec<&Group> = Vec::new();
        for group in groups {
            let is_whole = is_only && !group.fields.is_empty();
            let has_drawings = self.shown(group).any(is_drawn);
            if !(is_whole || has_drawings || self.is_long(group, own)) {
                short.push(group);
                continue;
            }
            if !short.is_empty() {
                bands = bands.push(self.columns(&std::mem::take(&mut short), room));
            }
            bands = if has_drawings {
                bands.push(self.drawn(group, room))
            } else {
                bands.push(self.whole(group, room))
            };
        }
        if !short.is_empty() {
            bands = bands.push(self.columns(&short, room));
        }
        bands.width(Fill).into()
    }

    fn is_claimed(&self, field: &Field) -> bool {
        self.item.is_none() && is_claimed(self.page, field)
    }

    pub fn is_scene(&self, field: &Field) -> bool {
        self.item.is_none() && is_scene(field)
    }

    fn scene(&self, field: &'a Field, room: f32) -> Element<'a, Message> {
        let shown = match &field.kind {
            Kind::Monitors {
                monitors,
                fixed: true,
                ..
            } => self.desk(field, monitors, room),
            Kind::Windows { live } => self.windows(field, live, room),
            _ => {
                let resets = has_reset(field);
                let look = self.with(Frame::Flat, room);
                Self { resets, ..look }.field(field)
            }
        };
        container(shown).id(field_id(&field.id)).into()
    }

    fn pictures(&self, scene: &Field, group: &'a Group, room: f32) -> Element<'a, Message> {
        let count = fitting(room, COLUMN);
        let own = wide(room, count);
        let rest = if count > 1 { room - own - GAP } else { room };
        let (mut shown, mut others): (Vec<&Field>, Vec<&Field>) = self
            .shown(group)
            .partition(|field| is_picture_of(scene, field));
        others.extend(shown.split_off(shown.len().min(1)));
        let stacked = |fields: Vec<&'a Field>, room: f32| {
            let look = self.with(Frame::Column, room);
            let fields = fields.into_iter().map(move |field| look.stacked(field));
            Column::with_children(fields).spacing(BETWEEN).width(room)
        };
        let shown = stacked(shown, rest);
        let fields: Element<'a, Message> = if others.is_empty() {
            shown.into()
        } else if count > 1 {
            row![stacked(others, own), shown].spacing(GAP).into()
        } else {
            column![stacked(others, own), shown].spacing(BETWEEN).into()
        };
        column![self.top_of(group, group.title.is_some()), fields]
            .spacing(14)
            .width(Fill)
            .into()
    }

    pub fn framed(parts: Column<'a, Message>, most: f32, palette: Palette) -> Element<'a, Message> {
        let parts = container(parts.width(Fill).max_width(most))
            .width(Fill)
            .align_x(Center)
            .padding(AROUND);
        scrolled(parts.into(), palette)
    }

    pub fn spread_out(self, width: f32) -> Element<'a, Message> {
        let room = (width - 2.0 * AROUND).min(WIDE);
        let mut parts = column![self.head()].extend(self.notes());
        let mut aside = self.aside();
        let mut placed: Vec<&Group> = Vec::new();
        for group in &self.page.groups {
            let is_whole = group.fields.iter().all(|field| self.is_scene(field));
            let has_title = is_whole && group.title.is_some();
            let scenes = group.fields.iter().filter(|field| self.is_scene(field));
            let mut shown = Vec::new();
            for field in scenes {
                let head = (has_title && shown.is_empty()).then(|| self.top_of(group, true));
                shown.push(column![head, self.scene(field, room)].spacing(14).into());
                let own = pictures(self.page, field);
                if let Some(own) = own.filter(|own| !is_in(&placed, own)) {
                    placed.push(own);
                    shown.push(self.pictures(field, own, room));
                }
            }
            let below = (!shown.is_empty()).then(|| aside.take()).flatten();
            parts = parts.extend(shown).push(below);
        }
        let others = self.page.groups.iter();
        let others = others.filter(|group| !is_in(&placed, group));
        parts = parts.push(self.sections(others, room));
        parts = parts.push(aside);
        Self::framed(parts.spacing(20), WIDE, self.palette)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_flow_from_column_to_column() {
        for (heights, count, wanted) in [
            (vec![60.0], 3, vec![0]),
            (vec![60.0; 2], 3, vec![0, 1]),
            (vec![60.0; 3], 3, vec![0, 1, 2]),
            (vec![60.0; 7], 3, vec![0, 0, 0, 1, 1, 1, 2]),
            (vec![20.0, 20.0, 200.0, 20.0], 2, vec![0, 0, 1, 1]),
            (vec![200.0, 20.0, 20.0, 20.0], 3, vec![0, 1, 1, 1]),
            (vec![60.0; 4], 1, vec![0; 4]),
            (Vec::new(), 3, Vec::new()),
        ] {
            assert_eq!(flow(&heights, count), wanted, "{heights:?}");
        }
    }

    #[test]
    fn fields_that_replace_each_other_share_a_place() {
        let own = |id: &str, values: &[&str]| {
            let mut field = Field::toggle(id, id, false, false).when("device", values);
            field.when.as_mut().unwrap().hides = true;
            field
        };
        let plain = |id: &str| Field::toggle(id, id, false, false);
        let fields = [
            plain("device"),
            own("a.volume", &["a"]),
            own("a.muted", &["a"]),
            own("a.balance", &["a"]),
            own("b.volume", &["b"]),
            own("b.muted", &["b"]),
            own("both", &["a", "b"]),
            plain("last"),
            plain("greyed").when("device", &["a"]),
        ];
        assert_eq!(slots(&fields), [0, 1, 2, 3, 1, 2, 4, 5, 6]);
        assert_eq!(slots(&[]), [0_usize; 0]);
        let one = height(&fields[0], 300.0) + BETWEEN;
        assert_eq!(slot_heights(&fields, &slots(&fields), 300.0), [one; 7]);
    }

    #[test]
    fn a_narrow_page_has_fewer_columns() {
        let counts = [300.0, 460.0, 692.0, 1100.0, 1400.0].map(|room| fitting(room, COLUMN));
        assert_eq!(counts, [1, 2, 3, 3, 3]);
        assert_eq!(fitting(692.0, LIST), 2);
        assert_eq!(wide(1096.0, 3), 1040.0 / 3.0);
    }
}
