use crate::app::{App, Message};
use crate::spots::{Spot, Spots};
use crate::style;
use crate::walk::Act;
use iced::advanced::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Id, Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse, window,
};

const AROUND: f32 = 4.0;

#[derive(Default)]
struct State {
    ring: Option<Spot>,
}

pub struct Keys<'a> {
    content: Element<'a, Message>,
    app: &'a App,
    narrow: f32,
}

impl<'a> Keys<'a> {
    pub fn new(content: impl Into<Element<'a, Message>>, app: &'a App, narrow: f32) -> Self {
        Self {
            content: content.into(),
            app,
            narrow,
        }
    }

    fn spots(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> Vec<Spot> {
        let mut spots = Spots::default();
        let content = self.content.as_widget_mut();
        let tree = &mut tree.children[0];
        let operation: &mut dyn Operation = &mut spots;
        content.operate(tree, layout, renderer, operation);
        spots.found
    }

    fn touched(&self, spots: &[Spot], cursor: mouse::Cursor) -> Option<Message> {
        let point = cursor.position()?;
        let is_there = |spot: &&Spot| spot.bounds.contains(point) && spot.seen.contains(point);
        let ids: Vec<&Id> = spots.iter().filter(is_there).map(|spot| &spot.id).collect();
        let control = self.app.control_of(&ids);
        let is_new = control.as_deref() != self.app.touched();
        let has_ring = self.app.ring().is_some();
        let act = match control {
            Some(control) if is_new || has_ring => Act::Touch(control),
            None if has_ring => Act::Hide,
            _ => return None,
        };
        Some(Message::Act(act))
    }
}

impl Widget<Message, Theme, Renderer> for Keys<'_> {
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
        let content = self.content.as_widget();
        let inside = &tree.children[0];
        content.draw(inside, renderer, theme, style, layout, cursor, viewport);
        let State { ring } = tree.state.downcast_ref();
        let Some(ring) = ring else {
            return;
        };
        let seen = ring.seen.expand(AROUND).intersection(viewport);
        let bounds = ring.bounds.expand(AROUND);
        if let Some(seen) = seen.filter(|_| ring.seen.intersects(&ring.bounds)) {
            let border = style::ring(&self.app.palette);
            renderer.with_layer(seen, |renderer| {
                let quad = renderer::Quad {
                    bounds,
                    border,
                    ..renderer::Quad::default()
                };
                renderer.fill_quad(quad, Color::TRANSPARENT);
            });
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
        let is_narrow = layout.bounds().width < self.narrow;
        if is_narrow != self.app.is_narrow() {
            shell.publish(Message::Act(Act::Narrow(is_narrow)));
        }
        if let Some(message) = self.app.key(event) {
            shell.publish(message);
            shell.capture_event();
            return;
        }
        match event {
            Event::Window(window::Event::RedrawRequested(_)) => {
                let ring = self.app.ring().map(|on| Id::from(on.to_owned()));
                let spots = if ring.is_some() || self.app.is_read() {
                    self.spots(tree, layout, renderer)
                } else {
                    Vec::new()
                };
                let ring = ring.and_then(|on| spots.iter().find(|spot| spot.id == on));
                tree.state.downcast_mut::<State>().ring = ring.cloned();
                if self.app.is_read() && self.app.spots() != spots {
                    shell.publish(Message::Act(Act::Placed(spots)));
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                let spots = self.spots(tree, layout, renderer);
                if let Some(message) = self.touched(&spots, cursor) {
                    shell.publish(message);
                }
            }
            _ => {}
        }
        let tree = &mut tree.children[0];
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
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

impl<'a> From<Keys<'a>> for Element<'a, Message> {
    fn from(keys: Keys<'a>) -> Self {
        Self::new(keys)
    }
}
