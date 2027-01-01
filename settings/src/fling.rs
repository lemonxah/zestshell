use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::mouse::ScrollDelta;
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse, window,
};
use std::time::Instant;
use zestshell_ui::Fling;

#[derive(Default)]
struct State {
    fling: Fling,
    at: Option<Point>,
}

struct Flung<'a, Message> {
    content: Element<'a, Message>,
}

pub fn fling<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(Flung {
        content: content.into(),
    })
}

fn wheel(x: f32, y: f32) -> Event {
    let delta = ScrollDelta::Pixels { x, y };
    Event::Mouse(mouse::Event::WheelScrolled { delta })
}

impl State {
    fn hear(&mut self, event: &Event, over: Option<Point>, now: Instant) -> bool {
        match event {
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: ScrollDelta::Pixels { x, y },
            }) => match over {
                Some(at) if *x == 0.0 && *y == 0.0 => {
                    self.at = Some(at);
                    return self.fling.let_go(now);
                }
                Some(_) => self.fling.moved(*x, *y, now),
                None => self.fling.stop(),
            },
            Event::Mouse(mouse::Event::WheelScrolled { .. } | mouse::Event::ButtonPressed(_))
            | Event::Touch(_) => self.fling.stop(),
            _ => {}
        }
        false
    }

    fn glide(&mut self, now: Instant) -> Option<(Event, mouse::Cursor)> {
        let (x, y) = self.fling.step(now)?;
        Some((wheel(x, y), mouse::Cursor::Available(self.at?)))
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Flung<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        content.layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let inside = &tree.children[0];
        let content = self.content.as_widget();
        content.draw(inside, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let content = self.content.as_widget_mut();
        content.operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let inside = &mut tree.children[0];
        let content = self.content.as_widget_mut();
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && let Some((glide, at)) = state.glide(*now)
        {
            let mut told = Vec::new();
            let mut own = Shell::new(&mut told);
            content.update(
                inside, &glide, layout, at, renderer, clipboard, &mut own, viewport,
            );
            if own.is_layout_invalid() {
                shell.invalidate_layout();
            }
            if own.are_widgets_invalid() {
                shell.invalidate_widgets();
            }
            told.into_iter().for_each(|told| shell.publish(told));
            shell.request_redraw();
        }
        let over = cursor.position_over(layout.bounds());
        if state.hear(event, over, Instant::now()) {
            shell.request_redraw();
        }
        content.update(
            inside, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let content = self.content.as_widget();
        content.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let content = self.content.as_widget_mut();
        content.overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_millis(8);
    const OVER: Option<Point> = Some(Point::new(10.0, 10.0));

    fn scrolled(state: &mut State, mut now: Instant) -> Instant {
        for _ in 0..8 {
            now += FRAME;
            assert!(!state.hear(&wheel(0.0, -12.0), OVER, now));
        }
        now
    }

    #[test]
    fn a_list_goes_on_where_the_fingers_left_it() {
        let mut state = State::default();
        let now = scrolled(&mut state, Instant::now());
        assert!(state.hear(&wheel(0.0, 0.0), OVER, now));
        let (glide, at) = state.glide(now + FRAME).unwrap();
        assert_eq!(at, mouse::Cursor::Available(OVER.unwrap()));
        let Event::Mouse(mouse::Event::WheelScrolled {
            delta: ScrollDelta::Pixels { x, y },
        }) = glide
        else {
            panic!("{glide:?}");
        };
        assert!(x == 0.0 && y < -5.0 && y > -20.0, "{y}");
    }

    #[test]
    fn a_press_a_wheel_or_another_place_ends_it() {
        let lines = ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let press = mouse::Event::ButtonPressed(mouse::Button::Left);
        let wheel_step = mouse::Event::WheelScrolled { delta: lines };
        for end in [Event::Mouse(press), Event::Mouse(wheel_step)] {
            let mut state = State::default();
            let now = scrolled(&mut state, Instant::now());
            assert!(state.hear(&wheel(0.0, 0.0), OVER, now));
            state.hear(&end, OVER, now);
            assert!(state.glide(now + FRAME).is_none());
        }
        let mut state = State::default();
        let now = scrolled(&mut state, Instant::now());
        assert!(!state.hear(&wheel(0.0, -12.0), None, now + FRAME));
        assert!(!state.hear(&wheel(0.0, 0.0), OVER, now + FRAME));
        let mut state = State::default();
        let now = scrolled(&mut state, Instant::now());
        assert!(!state.hear(&wheel(0.0, 0.0), None, now));
    }
}
