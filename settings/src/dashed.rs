use crate::app::Message;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{Clipboard, Renderer as _, Shell, overlay, renderer};
use iced::{Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

use std::f32::consts::FRAC_PI_8;

const DASH: f32 = 4.0;

pub fn dashes(area: Rectangle, round: f32) -> Vec<Rectangle> {
    let mut dashes = Vec::new();
    let steps = |long: f32| {
        let count = ((long - 2.0 * round) / (2.0 * DASH)).max(0.0) as usize;
        let spare = (long - 2.0 * round - count as f32 * 2.0 * DASH + DASH) / 2.0;
        (0..count).map(move |at| round + spare + at as f32 * 2.0 * DASH)
    };
    for far in steps(area.width) {
        for y in [area.y, area.y + area.height - 1.0] {
            let place = Point::new(area.x + far, y);
            dashes.push(Rectangle::new(place, Size::new(DASH, 1.0)));
        }
    }
    for far in steps(area.height) {
        for x in [area.x, area.x + area.width - 1.0] {
            let place = Point::new(x, area.y + far);
            dashes.push(Rectangle::new(place, Size::new(1.0, DASH)));
        }
    }
    if round > 0.0 {
        let middles = [
            (area.x + round, area.y + round, -1.0, -1.0),
            (area.x + area.width - round, area.y + round, 1.0, -1.0),
            (area.x + round, area.y + area.height - round, -1.0, 1.0),
            (
                area.x + area.width - round,
                area.y + area.height - round,
                1.0,
                1.0,
            ),
        ];
        let step = 1.0 / round;
        for (x, y, across, down) in middles {
            for middle in [FRAC_PI_8, 3.0 * FRAC_PI_8] {
                for dot in -2..=2 {
                    let turn = middle + dot as f32 * step;
                    let far = round - 0.5;
                    let at = Point::new(
                        x + across * far * turn.cos() - 0.5,
                        y + down * far * turn.sin() - 0.5,
                    );
                    dashes.push(Rectangle::new(at, Size::new(1.0, 1.0)));
                }
            }
        }
    }
    dashes
}

pub fn fill(renderer: &mut Renderer, bounds: Rectangle, colour: Color) {
    let quad = renderer::Quad {
        bounds,
        ..renderer::Quad::default()
    };
    renderer.fill_quad(quad, colour);
}

struct Dashed<'a> {
    content: Element<'a, Message>,
    colour: Color,
    round: f32,
}

pub fn dashed<'a>(
    content: impl Into<Element<'a, Message>>,
    colour: Color,
    round: f32,
) -> Element<'a, Message> {
    Element::new(Dashed {
        content: content.into(),
        colour,
        round,
    })
}

impl Widget<Message, Theme, Renderer> for Dashed<'_> {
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
        if layout.bounds().intersects(viewport) {
            for dash in dashes(layout.bounds(), self.round) {
                fill(renderer, dash, self.colour);
            }
        }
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
        let inside = &mut tree.children[0];
        let content = self.content.as_widget_mut();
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
