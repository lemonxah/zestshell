use iced::advanced::widget::operation::scrollable::scroll_to;
use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{Id, operate};
use iced::widget::operation::AbsoluteOffset;
use iced::{Rectangle, Task, Vector};

struct Reveal {
    page: Id,
    field: Id,
    seen: Option<(Rectangle, f32)>,
    wanted: Option<Rectangle>,
}

impl<T: 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: Vector,
        _: &mut dyn Scrollable,
    ) {
        if id == Some(&self.page) {
            self.seen = Some((bounds, content.height));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.field) {
            self.wanted = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<T> {
        let (Some((page, height)), Some(field)) = (self.seen, self.wanted) else {
            return Outcome::None;
        };
        let last = (height - page.height).max(0.0);
        let above = ((page.height - field.height) / 2.0).max(0.0);
        let top = (field.y - page.y - above).clamp(0.0, last);
        let offset = AbsoluteOffset {
            x: None,
            y: Some(top),
        };
        Outcome::Chain(Box::new(scroll_to(self.page.clone(), offset)))
    }
}

pub fn reveal<T: Send + 'static>(page: Id, field: Id) -> Task<T> {
    operate(Reveal {
        page,
        field,
        seen: None,
        wanted: None,
    })
}

struct Keep {
    list: Id,
    line: (f32, f32),
    top: Option<f32>,
}

impl Operation<f32> for Keep {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&self.list) {
            return;
        }
        let (top, height) = self.line;
        let first = (top + height - bounds.height).max(0.0).min(top);
        let top = translation.y.clamp(first, top);
        state.scroll_to(AbsoluteOffset {
            x: None,
            y: Some(top),
        });
        self.top = Some(top);
    }

    fn finish(&self) -> Outcome<f32> {
        self.top.map_or(Outcome::None, Outcome::Some)
    }
}

pub fn keep_in_view(list: Id, top: f32, height: f32) -> Task<f32> {
    operate(Keep {
        list,
        line: (top, height),
        top: None,
    })
}
