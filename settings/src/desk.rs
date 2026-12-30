use iced::{Point, Rectangle, Size};
use serde_json::Value as Json;
use std::cmp::Ordering;
use zestshell_settings_protocol::Monitor;

const NEAR: f32 = 0.5;
const LINE: f32 = 2.0;

pub type Rows = Vec<Vec<String>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Towards {
    Left,
    Right,
    Up,
    Down,
}

pub fn rows(value: &Json) -> Rows {
    serde_json::from_value(value.clone()).unwrap_or_default()
}

fn place(rows: &Rows, name: &str) -> Option<(usize, usize)> {
    rows.iter()
        .enumerate()
        .find_map(|(row, names)| Some((row, names.iter().position(|known| known == name)?)))
}

pub fn can_shift(rows: &Rows, name: &str, towards: Towards) -> bool {
    let Some((row, column)) = place(rows, name) else {
        return false;
    };
    let is_alone = rows[row].len() == 1;
    match towards {
        Towards::Left => column > 0,
        Towards::Right => column + 1 < rows[row].len(),
        Towards::Up => row > 0 || !is_alone,
        Towards::Down => row + 1 < rows.len() || !is_alone,
    }
}

pub fn shift(rows: &mut Rows, name: &str, towards: Towards) {
    let Some((row, column)) = place(rows, name).filter(|_| can_shift(rows, name, towards)) else {
        return;
    };
    match towards {
        Towards::Left => rows[row].swap(column, column - 1),
        Towards::Right => rows[row].swap(column, column + 1),
        Towards::Up | Towards::Down => {
            let moved = rows[row].remove(column);
            let target = if towards == Towards::Up {
                row.checked_sub(1)
            } else {
                Some(row + 1).filter(|target| *target < rows.len())
            };
            match target {
                Some(target) => {
                    let at = column.min(rows[target].len());
                    rows[target].insert(at, moved);
                }
                None if towards == Towards::Up => rows.insert(0, vec![moved]),
                None => rows.push(vec![moved]),
            }
            rows.retain(|names| !names.is_empty());
        }
    }
}

fn sizes(rows: &Rows, monitors: &[Monitor]) -> Vec<Vec<(String, Size)>> {
    let size = |name: &String| {
        let monitor = monitors.iter().find(|monitor| monitor.name == *name)?;
        let size = Size::new(monitor.width as f32, monitor.height as f32);
        Some((name.clone(), size))
    };
    rows.iter()
        .map(|row| row.iter().filter_map(size).collect())
        .collect()
}

pub fn areas(rows: &Rows, monitors: &[Monitor], room: Size) -> Vec<(String, Rectangle)> {
    let rows = sizes(rows, monitors);
    let wide = |row: &Vec<(String, Size)>| row.iter().map(|(_, size)| size.width).sum::<f32>();
    let high = |row: &Vec<(String, Size)>| {
        let heights = row.iter().map(|(_, size)| size.height);
        heights.fold(0.0, f32::max)
    };
    let width = rows.iter().map(wide).fold(1.0, f32::max);
    let height = rows.iter().map(high).sum::<f32>().max(1.0);
    let unit = (room.width / width).min(room.height / height);
    let mut top = (room.height - height * unit) / 2.0;
    let mut areas = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        let is_last = at + 1 == rows.len();
        let mut left = (room.width - wide(row) * unit) / 2.0;
        for (name, size) in row {
            let gap = if is_last {
                0.0
            } else {
                high(row) - size.height
            };
            let place = Point::new(left, top + gap * unit);
            areas.push((name.clone(), Rectangle::new(place, *size * unit)));
            left += size.width * unit;
        }
        top += high(row) * unit;
    }
    areas
}

pub fn edges(areas: &[(String, Rectangle)]) -> Vec<Rectangle> {
    let mut edges = Vec::new();
    let is_near = |one: f32, other: f32| (one - other).abs() < NEAR;
    for (_, one) in areas {
        for (_, other) in areas {
            let top = one.y.max(other.y);
            let high = (one.y + one.height).min(other.y + other.height) - top;
            if is_near(one.x + one.width, other.x) && high > NEAR {
                let place = Point::new(other.x - LINE / 2.0, top);
                edges.push(Rectangle::new(place, Size::new(LINE, high)));
            }
            let left = one.x.max(other.x);
            let wide = (one.x + one.width).min(other.x + other.width) - left;
            if is_near(one.y + one.height, other.y) && wide > NEAR {
                let place = Point::new(left, other.y - LINE / 2.0);
                edges.push(Rectangle::new(place, Size::new(wide, LINE)));
            }
        }
    }
    edges
}

fn others(rows: &Rows, name: &str) -> Rows {
    let left = rows.iter().map(|row| {
        let row = row.iter().filter(|known| *known != name);
        row.cloned().collect::<Vec<_>>()
    });
    left.filter(|row| !row.is_empty()).collect()
}

fn choices(rows: &Rows, name: &str) -> Vec<Rows> {
    let rest = others(rows, name);
    let mut choices = Vec::new();
    for row in 0..=rest.len() {
        let mut alone = rest.clone();
        alone.insert(row, vec![name.to_owned()]);
        choices.push(alone);
        for column in 0..=rest.get(row).map_or(0, Vec::len) {
            let mut beside = rest.clone();
            if let Some(row) = beside.get_mut(row) {
                row.insert(column, name.to_owned());
                choices.push(beside);
            }
        }
    }
    choices
}

pub fn nearest(rows: &Rows, name: &str, monitors: &[Monitor], room: Size, at: Point) -> Rows {
    let far = |rows: &Rows| {
        let areas = areas(rows, monitors, room);
        let own = areas.iter().find(|(known, _)| known == name);
        own.map_or(f32::MAX, |(_, area)| area.center().distance(at))
    };
    let choices = std::iter::once(rows.clone()).chain(choices(rows, name));
    choices
        .min_by(|one, other| far(one).total_cmp(&far(other)))
        .unwrap_or_else(|| rows.clone())
}

pub fn side(rows: &Rows, name: &str, twins: &[&str]) -> Option<Towards> {
    let [one, other] = twins else {
        return None;
    };
    let twin = if *one == name { other } else { one };
    let (own, twin) = (place(rows, name)?, place(rows, twin)?);
    Some(match (own.0.cmp(&twin.0), own.1.cmp(&twin.1)) {
        (Ordering::Less, _) => Towards::Up,
        (Ordering::Greater, _) => Towards::Down,
        (_, Ordering::Less) => Towards::Left,
        _ => Towards::Right,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(rows: &Rows) -> String {
        let rows: Vec<_> = rows.iter().map(|row| row.join(" ")).collect();
        rows.join("/")
    }

    #[test]
    fn a_monitor_is_moved() {
        let mut rows: Rows = vec![vec!["1".into(), "2".into(), "3".into()]];
        for (towards, wanted) in [
            (Towards::Left, "1 2 3"),
            (Towards::Right, "2 1 3"),
            (Towards::Right, "2 3 1"),
            (Towards::Right, "2 3 1"),
            (Towards::Up, "1/2 3"),
            (Towards::Up, "1/2 3"),
            (Towards::Down, "1 2 3"),
            (Towards::Down, "2 3/1"),
            (Towards::Down, "2 3/1"),
            (Towards::Up, "1 2 3"),
        ] {
            shift(&mut rows, "1", towards);
            assert_eq!(text(&rows), wanted, "{towards:?}");
        }
        shift(&mut rows, "9", Towards::Left);
        assert_eq!(text(&rows), "1 2 3");
    }

    fn monitors() -> Vec<Monitor> {
        let monitor = |name: &str, width, height| Monitor {
            name: name.into(),
            width,
            height,
            ..Monitor::default()
        };
        vec![
            monitor("1", 1000.0, 500.0),
            monitor("2", 1000.0, 500.0),
            monitor("3", 2000.0, 1000.0),
        ]
    }

    fn rows(text: &str) -> Rows {
        let rows = text.split('/');
        rows.map(|row| row.split(' ').map(Into::into).collect())
            .collect()
    }

    #[test]
    fn the_desk_fits_into_its_room() {
        let room = Size::new(200.0, 200.0);
        let beside = areas(&rows("1 2"), &monitors(), room);
        assert_eq!(beside[0].1.size(), Size::new(100.0, 50.0));
        assert_eq!(beside[1].1.position(), Point::new(100.0, 75.0));
        let above = areas(&rows("1/2"), &monitors(), room);
        assert_eq!(above[0].1.size(), Size::new(200.0, 100.0));
        assert_eq!(above[1].1.position(), Point::new(0.0, 100.0));
    }

    #[test]
    fn the_pointer_crosses_where_monitors_touch() {
        let room = Size::new(400.0, 100.0);
        let areas = areas(&rows("1 3 2"), &monitors(), room);
        let edges = edges(&areas);
        let wanted = [(99.0, 0.0, 50.0), (299.0, 0.0, 50.0)];
        let found: Vec<_> = edges
            .iter()
            .map(|edge| (edge.x, edge.y, edge.height))
            .collect();
        assert_eq!(found, wanted);
    }

    #[test]
    fn a_dragged_monitor_goes_to_the_nearest_place() {
        let room = Size::new(400.0, 200.0);
        let now = rows("1 3 2");
        for (at, wanted) in [
            (Point::new(50.0, 100.0), "1 3 2"),
            (Point::new(240.0, 100.0), "3 1 2"),
            (Point::new(350.0, 100.0), "3 2 1"),
            (Point::new(200.0, 10.0), "1/3 2"),
            (Point::new(200.0, 195.0), "3 2/1"),
        ] {
            let found = nearest(&now, "1", &monitors(), room, at);
            assert_eq!(text(&found), wanted, "{at:?}");
        }
    }

    #[test]
    fn twins_are_told_apart_by_their_side() {
        let rows = rows("1 3 2");
        assert_eq!(side(&rows, "1", &["1", "2"]), Some(Towards::Left));
        assert_eq!(side(&rows, "2", &["1", "2"]), Some(Towards::Right));
        assert_eq!(side(&rows, "3", &["3"]), None);
    }
}
