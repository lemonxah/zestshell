const FAR: i32 = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn between(one: (i32, i32), other: (i32, i32)) -> Self {
        Self::new(
            one.0.min(other.0),
            one.1.min(other.1),
            (one.0 - other.0).abs(),
            (one.1 - other.1).abs(),
        )
    }

    pub fn read(text: &str) -> Option<Self> {
        let parts: Vec<i32> = text
            .split(',')
            .map(|part| part.trim().parse().ok())
            .collect::<Option<_>>()?;
        match parts[..] {
            [x, y, width, height] if x >= 0 && y >= 0 && width > 0 && height > 0 => {
                Some(Self::new(x, y, width, height))
            }
            _ => None,
        }
    }

    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn holds(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inside(&self, room: (i32, i32)) -> Option<Self> {
        let (left, top) = (self.x.max(0), self.y.max(0));
        let (right, bottom) = (self.right().min(room.0), self.bottom().min(room.1));
        (right > left && bottom > top).then(|| Self::new(left, top, right - left, bottom - top))
    }

    pub fn meets(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    pub fn grown(&self, by: i32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.width + 2 * by,
            self.height + 2 * by,
        )
    }

    pub fn with(&self, other: &Self) -> Self {
        let (left, top) = (self.x.min(other.x), self.y.min(other.y));
        Self::new(
            left,
            top,
            self.right().max(other.right()) - left,
            self.bottom().max(other.bottom()) - top,
        )
    }

    fn moved(&self, by: (i32, i32), room: (i32, i32)) -> Self {
        Self {
            x: (self.x + by.0).clamp(0, (room.0 - self.width).max(0)),
            y: (self.y + by.1).clamp(0, (room.1 - self.height).max(0)),
            ..*self
        }
    }
}

impl std::fmt::Display for Area {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{},{},{},{}",
            self.x, self.y, self.width, self.height
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Whole,
    Side(i32, i32),
}

pub const SIDES: [(i32, i32); 8] = [
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
];

pub fn handle(area: &Area, side: (i32, i32)) -> (i32, i32) {
    let along = |from: i32, length: i32, side: i32| from + length * (side + 1) / 2;
    (
        along(area.x, area.width, side.0),
        along(area.y, area.height, side.1),
    )
}

pub fn handles(area: &Area, reach: i32) -> impl Iterator<Item = (i32, i32)> {
    let has_room = |length: i32| length >= 6 * reach;
    let (wide, high) = (has_room(area.width), has_room(area.height));
    SIDES.into_iter().filter(move |side| match side {
        (0, _) => wide,
        (_, 0) => high,
        _ => true,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    New((i32, i32), bool),
    Hold(Grip, (i32, i32), Area),
}

#[derive(Debug, Clone, Default)]
pub struct Choice {
    pub area: Option<Area>,
    room: (i32, i32),
    reach: i32,
    windows: Vec<Area>,
    pointer: Option<(i32, i32)>,
    drag: Option<Drag>,
}

impl Choice {
    pub fn new(room: (i32, i32), windows: Vec<Area>, reach: i32) -> Self {
        Self {
            room,
            windows,
            reach: reach.max(1),
            ..Self::default()
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn is_new(&self) -> bool {
        matches!(self.drag, Some(Drag::New(..)))
    }

    fn whole(&self) -> Area {
        Area::new(0, 0, self.room.0, self.room.1)
    }

    fn under_pointer(&self) -> Option<Area> {
        let pointer = self.pointer?;
        let mut windows = self.windows.iter();
        let window = windows.find(|window| window.holds(pointer));
        Some(window.copied().unwrap_or_else(|| self.whole()))
    }

    pub fn shown(&self) -> Option<Area> {
        self.area.or_else(|| self.under_pointer())
    }

    pub fn grip(&self) -> Option<Grip> {
        if let Some(Drag::Hold(grip, ..)) = self.drag {
            return Some(grip);
        }
        let (area, (x, y)) = (self.area?, self.pointer?);
        let is_near = |side: &(i32, i32)| {
            let at = handle(&area, *side);
            (at.0 - x).abs() <= self.reach && (at.1 - y).abs() <= self.reach
        };
        handles(&area, self.reach)
            .find(is_near)
            .map(|side| Grip::Side(side.0, side.1))
            .or_else(|| area.holds((x, y)).then_some(Grip::Whole))
    }

    pub fn leave(&mut self) {
        self.pointer = None;
        self.drag = None;
    }

    pub fn clear(&mut self) {
        self.area = None;
        self.drag = None;
    }

    pub fn press(&mut self) {
        let Some(pointer) = self.pointer else {
            return;
        };
        self.drag = Some(match (self.grip(), self.area) {
            (Some(grip), Some(area)) => Drag::Hold(grip, pointer, area),
            _ => Drag::New(pointer, false),
        });
    }

    pub fn point(&mut self, x: i32, y: i32) {
        let pointer = (x.clamp(0, self.room.0), y.clamp(0, self.room.1));
        self.pointer = Some(pointer);
        match &mut self.drag {
            Some(Drag::New(from, is_far)) => {
                let new = Area::between(*from, pointer);
                *is_far |= new.width.max(new.height) >= FAR;
                if *is_far && new.width > 0 && new.height > 0 {
                    self.area = Some(new);
                }
            }
            Some(Drag::Hold(grip, from, start)) => {
                let by = (pointer.0 - from.0, pointer.1 - from.1);
                self.area = Some(match *grip {
                    Grip::Whole => start.moved(by, self.room),
                    Grip::Side(across, up) => stretched(start, (across, up), by, self.room),
                });
            }
            None => {}
        }
    }

    pub fn release(&mut self) {
        if let Some(Drag::New(_, false)) = self.drag.take() {
            self.area = self.under_pointer();
        }
    }

    pub fn accept(&mut self) -> Option<Area> {
        self.area = self.shown();
        self.area
    }

    pub fn nudge(&mut self, across: i32, up: i32) {
        self.area = self.shown().map(|area| area.moved((across, up), self.room));
    }

    pub fn grow(&mut self, across: i32, up: i32) {
        self.area = self.shown().map(|area| Area {
            width: (area.width + across).clamp(1, self.room.0 - area.x),
            height: (area.height + up).clamp(1, self.room.1 - area.y),
            ..area
        });
    }
}

fn stretched(start: &Area, side: (i32, i32), by: (i32, i32), room: (i32, i32)) -> Area {
    let along = |from: i32, length: i32, side: i32, by: i32, room: i32| {
        let (fixed, moving) = match side {
            0 => return (from, length),
            1 => (from, from + length),
            _ => (from + length, from),
        };
        let mut moving = (moving + by).clamp(0, room);
        if moving == fixed {
            moving += if fixed == room || (side < 0 && fixed > 0) {
                -1
            } else {
                1
            };
        }
        (fixed.min(moving), (fixed - moving).abs())
    };
    let (x, width) = along(start.x, start.width, side.0, by.0, room.0);
    let (y, height) = along(start.y, start.height, side.1, by.1, room.1);
    Area::new(x, y, width, height)
}

pub fn beside(size: (i32, i32), area: &Area, room: (i32, i32), gap: i32) -> Area {
    let (width, height) = size;
    let x = (area.x + (area.width - width) / 2).min(room.0 - width - gap);
    let below = area.bottom() + gap;
    let above = area.y - gap - height;
    let y = if below + height + gap <= room.1 {
        below
    } else if above >= gap {
        above
    } else {
        (area.bottom() - gap - height).min(room.1 - height - gap)
    };
    Area::new(x.max(gap), y.max(0), width, height)
}

pub fn label(size: (i32, i32), area: &Area, bar: Option<Area>, room: (i32, i32), gap: i32) -> Area {
    let (width, height) = size;
    let x = area.x.min(room.0 - width).max(0);
    let above = Area::new(x, area.y - gap - height, width, height);
    let is_free = |place: &Area| place.y >= 0 && !bar.is_some_and(|bar| bar.meets(place));
    if is_free(&above) {
        return above;
    }
    let inside = Area::new(
        (area.x + gap).min(room.0 - width).max(0),
        (area.y + gap).min(room.1 - height),
        width,
        height,
    );
    if is_free(&inside) {
        return inside;
    }
    let past = |bar: Area| Area {
        y: if bar.y - gap - height >= 0 {
            bar.y - gap - height
        } else {
            bar.bottom() + gap
        },
        ..inside
    };
    bar.map_or(inside, past)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: (i32, i32) = (1000, 600);

    fn choice() -> Choice {
        let windows = vec![Area::new(50, 50, 100, 80), Area::new(0, 0, 500, 600)];
        Choice::new(ROOM, windows, 6)
    }

    fn drag(choice: &mut Choice, from: (i32, i32), to: (i32, i32)) {
        choice.point(from.0, from.1);
        choice.press();
        choice.point(to.0, to.1);
        choice.release();
    }

    #[test]
    fn a_click_takes_the_window_under_the_pointer() {
        let mut choice = choice();
        assert_eq!(choice.shown(), None);
        choice.point(60, 60);
        assert_eq!(choice.shown(), Some(Area::new(50, 50, 100, 80)));
        assert_eq!(choice.area, None);
        choice.point(300, 300);
        assert_eq!(choice.shown(), Some(Area::new(0, 0, 500, 600)));
        drag(&mut choice, (300, 300), (302, 301));
        assert_eq!(choice.area, Some(Area::new(0, 0, 500, 600)));
        choice.clear();
        choice.point(900, 10);
        assert_eq!(choice.accept(), Some(Area::new(0, 0, 1000, 600)));
    }

    #[test]
    fn a_drag_in_any_direction_makes_a_new_area() {
        let mut choice = choice();
        drag(&mut choice, (400, 300), (100, 200));
        assert_eq!(choice.area, Some(Area::new(100, 200, 300, 100)));
        drag(&mut choice, (600, 500), (5000, -20));
        assert_eq!(choice.area, Some(Area::new(600, 0, 400, 500)));
    }

    #[test]
    fn an_area_is_moved_and_stays_on_the_monitor() {
        let mut choice = choice();
        drag(&mut choice, (100, 100), (300, 200));
        drag(&mut choice, (200, 150), (210, 170));
        assert_eq!(choice.area, Some(Area::new(110, 120, 200, 100)));
        drag(&mut choice, (200, 150), (-900, 9000));
        assert_eq!(choice.area, Some(Area::new(0, 500, 200, 100)));
        choice.nudge(1, -10);
        assert_eq!(choice.area, Some(Area::new(1, 490, 200, 100)));
        choice.grow(5, 9000);
        assert_eq!(choice.area, Some(Area::new(1, 490, 205, 110)));
        choice.grow(-9000, -1);
        assert_eq!(choice.area, Some(Area::new(1, 490, 1, 109)));
    }

    #[test]
    fn a_handle_changes_only_its_sides() {
        let mut choice = choice();
        drag(&mut choice, (100, 100), (300, 200));
        drag(&mut choice, (301, 199), (350, 260));
        assert_eq!(choice.area, Some(Area::new(100, 100, 249, 161)));
        choice.area = Some(Area::new(100, 100, 200, 100));
        drag(&mut choice, (200, 100), (500, 50));
        assert_eq!(choice.area, Some(Area::new(100, 50, 200, 150)));
        drag(&mut choice, (100, 50), (400, 300));
        assert_eq!(choice.area, Some(Area::new(300, 200, 100, 100)));
        drag(&mut choice, (400, 300), (300, 200));
        assert_eq!(choice.area, Some(Area::new(300, 200, 1, 1)));
    }

    #[test]
    fn a_small_area_has_handles_only_at_its_corners() {
        assert_eq!(handles(&Area::new(0, 0, 200, 200), 6).count(), 8);
        assert_eq!(handles(&Area::new(0, 0, 200, 20), 6).count(), 6);
        assert_eq!(handles(&Area::new(0, 0, 20, 20), 6).count(), 4);
        let area = Area::new(10, 20, 100, 50);
        assert_eq!(handle(&area, (1, 0)), (110, 45));
        assert_eq!(handle(&area, (-1, -1)), (10, 20));
    }

    #[test]
    fn the_tools_do_not_cover_the_area_when_there_is_room() {
        let size = (300, 40);
        let tools = |area: Area| beside(size, &area, ROOM, 8);
        assert_eq!(tools(Area::new(400, 100, 200, 100)).y, 208);
        let low = Area::new(400, 400, 200, 180);
        assert_eq!(tools(low).y, 352);
        let whole = Area::new(0, 0, 1000, 600);
        assert_eq!(tools(whole), Area::new(350, 552, 300, 40));
        for area in [
            Area::new(0, 0, 10, 10),
            Area::new(990, 590, 10, 10),
            Area::new(0, 30, 1000, 540),
            whole,
            low,
        ] {
            let place = tools(area);
            assert_eq!(place.inside(ROOM), Some(place), "{area:?}");
            let has_room = area.y >= 56 || ROOM.1 - area.bottom() >= 56;
            assert_eq!(place.meets(&area), !has_room, "{area:?}");
        }
    }

    #[test]
    fn the_size_is_never_on_the_tools() {
        let (size, tools) = ((90, 24), (300, 40));
        for area in [
            Area::new(400, 100, 200, 100),
            Area::new(400, 500, 200, 90),
            Area::new(500, 595, 5, 5),
            Area::new(0, 0, 1000, 600),
            Area::new(0, 0, 40, 600),
            Area::new(990, 0, 10, 10),
        ] {
            let bar = beside(tools, &area, ROOM, 8);
            let place = label(size, &area, Some(bar), ROOM, 8);
            assert!(!place.meets(&bar), "{area:?}: {place:?} {bar:?}");
            assert_eq!(place.inside(ROOM), Some(place), "{area:?}");
        }
    }

    #[test]
    fn an_area_is_written_and_read() {
        let area = Area::new(1, 2, 30, 40);
        assert_eq!(Area::read(&area.to_string()), Some(area));
        for wrong in ["", "1,2,3", "1,2,3,0", "-1,2,3,4", "1,2,3,4,5", "a,2,3,4"] {
            assert_eq!(Area::read(wrong), None, "{wrong}");
        }
    }
}
