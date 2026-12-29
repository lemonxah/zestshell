use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme, mouse};

struct Room<'a, Message> {
    parts: [Element<'a, Message>; 2],
}

pub fn room_for<'a, Message: 'a>(
    shown: impl Into<Element<'a, Message>>,
    other: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Room {
        parts: [shown.into(), other.into()],
    })
}

impl<Message> Widget<Message, Theme, Renderer> for Room<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let limits = limits.loose();
        let mut parts = self.parts.iter_mut().zip(&mut tree.children);
        let mut node = || {
            let (part, tree) = parts.next()?;
            Some(part.as_widget_mut().layout(tree, renderer, &limits))
        };
        let shown = node().unwrap_or_default();
        let other = node().unwrap_or_default().size();
        let size = Size::new(shown.size().width.max(other.width), shown.size().height);
        let left = (size.width - shown.size().width) / 2.0;
        layout::Node::with_children(size, vec![shown.move_to((left, 0.0))])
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
        if let Some(layout) = layout.children().next() {
            let shown = self.parts[0].as_widget();
            let tree = &tree.children[0];
            shown.draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(layout) = layout.children().next() {
            let shown = self.parts[0].as_widget_mut();
            shown.operate(&mut tree.children[0], layout, renderer, operation);
        }
    }
}
