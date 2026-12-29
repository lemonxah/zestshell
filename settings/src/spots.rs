use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{Id, operate};
use iced::widget::operation::AbsoluteOffset;
use iced::{Rectangle, Task, Vector};

const AROUND: f32 = 64.0;

#[derive(Debug, Clone, Copy)]
struct Area {
    at: usize,
    bounds: Rectangle,
    last: f32,
    top: f32,
    seen: Rectangle,
    moved: Vector,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub id: Id,
    pub bounds: Rectangle,
    pub seen: Rectangle,
    area: Option<usize>,
}

#[derive(Default)]
pub struct Spots {
    areas: Vec<Area>,
    next: Option<Area>,
    now: Option<Area>,
    pub found: Vec<Spot>,
}

impl<T> Operation<T> for Spots {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let outer = self.now;
        self.now = self.next.take().or(outer);
        operate(self);
        self.now = outer;
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        let Some(id) = id else {
            return;
        };
        let everywhere = Rectangle::with_size(iced::Size::INFINITE);
        self.found.push(Spot {
            id: id.clone(),
            bounds: self.now.map_or(bounds, |area| bounds - area.moved),
            seen: self.now.map_or(everywhere, |area| area.seen),
            area: self.now.map(|area| area.at),
        });
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _: &mut dyn Scrollable,
    ) {
        let outer = self.now;
        let bounds = outer.map_or(bounds, |area| bounds - area.moved);
        let seen = outer.map_or(Some(bounds), |area| area.seen.intersection(&bounds));
        let area = Area {
            at: self.areas.len(),
            bounds,
            last: (content.height - bounds.height).max(0.0),
            top: translation.y,
            seen: seen.unwrap_or_default(),
            moved: outer.map_or(Vector::ZERO, |area| area.moved) + translation,
        };
        self.areas.push(area);
        self.next = Some(area);
    }
}

struct Show {
    wanted: Id,
    spots: Spots,
}

struct Scroll {
    area: usize,
    next: usize,
    top: f32,
}

impl<T: Send + 'static> Operation<T> for Show {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let outer = self.spots.now;
        self.spots.now = self.spots.next.take().or(outer);
        operate(self);
        self.spots.now = outer;
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        Operation::<T>::container(&mut self.spots, id, bounds);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        let spots = &mut self.spots;
        Operation::<T>::scrollable(spots, id, bounds, content, translation, state);
    }

    fn finish(&self) -> Outcome<T> {
        let spots = &self.spots;
        let spot = spots.found.iter().find(|spot| spot.id == self.wanted);
        let area = spot.and_then(|spot| Some((spot, spots.areas.get(spot.area?)?)));
        let Some((spot, area)) = area else {
            return Outcome::None;
        };
        let above = spot.bounds.y - area.bounds.y - AROUND;
        let below = above + spot.bounds.height + 2.0 * AROUND - area.bounds.height;
        let by = if above < 0.0 { above } else { below.max(0.0) };
        let top = (area.top + by).clamp(0.0, area.last);
        if top == area.top {
            return Outcome::None;
        }
        Outcome::Chain(Box::new(Scroll {
            area: area.at,
            next: 0,
            top,
        }))
    }
}

impl<T> Operation<T> for Scroll {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        _: Rectangle,
        _: Rectangle,
        _: Vector,
        state: &mut dyn Scrollable,
    ) {
        if self.next == self.area {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(self.top),
            });
        }
        self.next += 1;
    }
}

pub fn show<T: Send + 'static>(wanted: Id) -> Task<T> {
    operate(Show {
        wanted,
        spots: Spots::default(),
    })
}
