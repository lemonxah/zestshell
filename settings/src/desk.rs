use iced::Size;
use serde_json::Value as Json;
use zestshell_settings_protocol::Monitor;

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

pub fn unit(rows: &Rows, monitors: &[Monitor], room: Size) -> f32 {
    let sizes = |row: &Vec<String>| -> Vec<(f64, f64)> {
        row.iter()
            .filter_map(|name| monitors.iter().find(|monitor| monitor.name == *name))
            .map(|monitor| (monitor.width, monitor.height))
            .collect()
    };
    let width = rows
        .iter()
        .map(|row| sizes(row).iter().map(|size| size.0).sum::<f64>())
        .fold(1.0, f64::max);
    let height: f64 = rows
        .iter()
        .map(|row| sizes(row).iter().map(|size| size.1).fold(0.0, f64::max))
        .sum();
    (room.width / width as f32).min(room.height / height.max(1.0) as f32)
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

    #[test]
    fn the_desk_fits_into_its_room() {
        let monitor = |name: &str, width, height| Monitor {
            name: name.into(),
            label: None,
            width,
            height,
        };
        let monitors = [monitor("1", 1000.0, 500.0), monitor("2", 1000.0, 500.0)];
        let beside: Rows = vec![vec!["1".into(), "2".into()]];
        let above: Rows = vec![vec!["1".into()], vec!["2".into()]];
        let room = Size::new(200.0, 200.0);
        assert_eq!(unit(&beside, &monitors, room), 0.1);
        assert_eq!(unit(&above, &monitors, room), 0.2);
    }
}
