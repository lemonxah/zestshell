use crate::app::Message;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

const GAP: f32 = 4.0;
const EDGE: f32 = 8.0;

pub struct Popup<'a> {
    field: Element<'a, Message>,
    list: Option<Element<'a, Message>>,
}

impl<'a> Popup<'a> {
    pub fn new(field: impl Into<Element<'a, Message>>, list: Option<Element<'a, Message>>) -> Self {
        Self {
            field: field.into(),
            list,
        }
    }

    fn parts(&self) -> Vec<&Element<'a, Message>> {
        std::iter::once(&self.field).chain(&self.list).collect()
    }
}

impl Widget<Message, Theme, Renderer> for Popup<'_> {
    fn children(&self) -> Vec<Tree> {
        self.parts().into_iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts());
    }

    fn size(&self) -> Size<Length> {
        self.field.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let field = self.field.as_widget_mut();
        field.layout(&mut tree.children[0], renderer, limits)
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
        let field = self.field.as_widget();
        let tree = &tree.children[0];
        field.draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let field = self.field.as_widget_mut();
        field.operate(&mut tree.children[0], layout, renderer, operation);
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
        let tree = &mut tree.children[0];
        self.field.as_widget_mut().update(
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
        let field = self.field.as_widget();
        field.mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _: &Renderer,
        _: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let opened = Opened {
            list: self.list.as_mut()?,
            tree: tree.children.get_mut(1)?,
            field: layout.bounds() + translation,
        };
        Some(overlay::Element::new(Box::new(opened)))
    }
}

impl<'a> From<Popup<'a>> for Element<'a, Message> {
    fn from(popup: Popup<'a>) -> Self {
        Self::new(popup)
    }
}

struct Opened<'a, 'b> {
    list: &'b mut Element<'a, Message>,
    tree: &'b mut Tree,
    field: Rectangle,
}

fn meaning(event: &Event) -> Option<Message> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key),
        ..
    }) = event
    else {
        return None;
    };
    match key {
        Named::Escape => Some(Message::Fold),
        Named::Enter => Some(Message::Take),
        Named::ArrowUp => Some(Message::Step(-1)),
        Named::ArrowDown => Some(Message::Step(1)),
        Named::PageUp => Some(Message::Step(-8)),
        Named::PageDown => Some(Message::Step(8)),
        _ => None,
    }
}

impl overlay::Overlay<Message, Theme, Renderer> for Opened<'_, '_> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let field = self.field;
        let above = field.y - GAP - EDGE;
        let below = bounds.height - field.y - field.height - GAP - EDGE;
        let most = Size::new(field.width, above.max(below).max(0.0));
        let limits = layout::Limits::new(Size::ZERO, most).width(field.width);
        let list = self.list.as_widget_mut();
        let node = list.layout(self.tree, renderer, &limits);
        let height = node.size().height;
        let y = if height <= below || below >= above {
            field.y + field.height + GAP
        } else {
            field.y - GAP - height
        };
        node.move_to(Point::new(field.x, y))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let list = self.list.as_widget();
        let bounds = layout.bounds();
        list.draw(self.tree, renderer, theme, style, layout, cursor, &bounds);
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        let list = self.list.as_widget_mut();
        list.operate(self.tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        if let Some(message) = meaning(event) {
            shell.publish(message);
            shell.capture_event();
            return;
        }
        if !cursor.is_over(bounds) {
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                    shell.publish(Message::Fold);
                    shell.capture_event();
                    return;
                }
                Event::Mouse(mouse::Event::WheelScrolled { .. }) => {
                    shell.publish(Message::Fold);
                    return;
                }
                _ => {}
            }
        }
        self.list.as_widget_mut().update(
            self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds,
        );
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        let list = self.list.as_widget();
        match list.mouse_interaction(self.tree, layout, cursor, &bounds, renderer) {
            mouse::Interaction::None if cursor.is_over(bounds) => mouse::Interaction::Idle,
            interaction => interaction,
        }
    }
}
