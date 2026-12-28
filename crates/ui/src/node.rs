use crate::colour::{Colour, Fill};
use crate::icon::Icon;
use crate::picture::Picture;
use crate::text::{Fonts, Text};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Length {
    #[default]
    Fit,
    Fill(f32),
    Px(f32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Align {
    Start,
    #[default]
    Middle,
    End,
}

impl Align {
    fn offset(self, room: f32) -> f32 {
        let room = room.max(0.0);
        match self {
            Self::Start => 0.0,
            Self::Middle => room / 2.0,
            Self::End => room,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum What<M> {
    Space,
    Row(Vec<Node<M>>, f32),
    Column(Vec<Node<M>>, f32),
    Stack(Vec<Node<M>>),
    Thirds(Box<[Node<M>; 3]>, f32),
    Text(Text),
    Icon(Icon, Colour, f32),
    Picture(Picture, bool),
    Slider {
        part: f32,
        fill: Fill,
        back: Colour,
    },
    Ring {
        part: f32,
        colour: Colour,
        back: Colour,
        width: f32,
    },
    Scroll(&'static str, Box<Node<M>>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Actions<M> {
    pub left: Option<M>,
    pub right: Option<M>,
    pub middle: Option<M>,
    pub wheel: Option<(M, M)>,
    pub slide: Option<M>,
    pub tip: Option<String>,
}

impl<M> Actions<M> {
    const NONE: Self = Self {
        left: None,
        right: None,
        middle: None,
        wheel: None,
        slide: None,
        tip: None,
    };

    pub fn is_none(&self) -> bool {
        self.left.is_none()
            && self.right.is_none()
            && self.middle.is_none()
            && self.wheel.is_none()
            && self.slide.is_none()
            && self.tip.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node<M> {
    pub(crate) what: What<M>,
    pub(crate) width: Length,
    pub(crate) height: Length,
    pub(crate) most: Option<f32>,
    pub(crate) edges: Edges,
    pub(crate) fill: Option<Fill>,
    pub(crate) hover: Option<Fill>,
    pub(crate) border: Option<(Colour, f32)>,
    pub(crate) radius: f32,
    pub(crate) place: (Align, Align),
    pub(crate) actions: Actions<M>,
    pub(crate) wanted: bool,
    pub(crate) glass: bool,
}

fn node<M>(what: What<M>) -> Node<M> {
    Node {
        what,
        width: Length::Fit,
        height: Length::Fit,
        most: None,
        edges: Edges::default(),
        fill: None,
        hover: None,
        border: None,
        radius: 0.0,
        place: (Align::Start, Align::Middle),
        actions: Actions::NONE,
        wanted: false,
        glass: false,
    }
}

pub fn row<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    node(What::Row(children.into_iter().collect(), 0.0))
}

pub fn column<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    node(What::Column(children.into_iter().collect(), 0.0))
}

pub fn stack<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    node(What::Stack(children.into_iter().collect()))
}

pub fn thirds<M>(left: Node<M>, middle: Node<M>, right: Node<M>) -> Node<M> {
    let right = right.place(Align::End, Align::Middle);
    node(What::Thirds(Box::new([left, middle, right]), 0.0))
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
}

pub fn centred<M>(child: Node<M>) -> Node<M> {
    stack([child.place(Align::Middle, Align::Middle)])
}

pub fn text<M>(text: impl Into<String>, size: f32, colour: Colour) -> Node<M> {
    node(What::Text(Text {
        text: text.into(),
        size,
        weight: 400,
        colour,
        lines: 1,
        align: Align::Start,
        room: Vec::new(),
    }))
}

pub fn icon<M>(icon: Icon, size: f32, colour: Colour) -> Node<M> {
    node(What::Icon(icon, colour, 2.0))
        .width(Length::Px(size))
        .height(Length::Px(size))
}

pub fn picture<M>(picture: Picture, width: f32, height: f32) -> Node<M> {
    node(What::Picture(picture, true))
        .width(Length::Px(width))
        .height(Length::Px(height))
}

pub fn slider<M>(part: f32, fill: impl Into<Fill>, back: Colour) -> Node<M> {
    node(What::Slider {
        part: part.clamp(0.0, 1.0),
        fill: fill.into(),
        back,
    })
    .width(Length::Fill(1.0))
    .height(Length::Px(18.0))
}

pub fn space<M>() -> Node<M> {
    node(What::Space)
}

pub fn scroll<M>(name: &'static str, child: Node<M>) -> Node<M> {
    node(What::Scroll(name, Box::new(child))).width(Length::Fill(1.0))
}

impl<M> Node<M> {
    pub fn ring(part: f32, size: f32, width: f32, colour: Colour, back: Colour) -> Self {
        node(What::Ring {
            part,
            colour,
            back,
            width,
        })
        .width(Length::Px(size))
        .height(Length::Px(size))
    }

    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }

    pub fn height(mut self, height: Length) -> Self {
        self.height = height;
        self
    }

    pub fn wide(self) -> Self {
        self.width(Length::Fill(1.0))
    }

    pub fn at_most(mut self, width: f32) -> Self {
        self.most = Some(width);
        self
    }

    pub fn pad(mut self, up: f32, across: f32) -> Self {
        self.edges = Edges {
            top: up,
            right: across,
            bottom: up,
            left: across,
        };
        self
    }

    pub fn edges(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        self.edges = Edges {
            top,
            right,
            bottom,
            left,
        };
        self
    }

    pub fn gap(mut self, by: f32) -> Self {
        if let What::Row(_, gap) | What::Column(_, gap) | What::Thirds(_, gap) = &mut self.what {
            *gap = by;
        }
        self
    }

    pub fn fill(mut self, fill: impl Into<Fill>) -> Self {
        self.fill = Some(fill.into());
        self
    }

    pub fn hover(mut self, fill: impl Into<Fill>) -> Self {
        self.hover = Some(fill.into());
        self
    }

    pub fn border(mut self, colour: Colour, width: f32) -> Self {
        self.border = Some((colour, width));
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn place(mut self, across: Align, up: Align) -> Self {
        self.place = (across, up);
        self
    }

    pub fn on(mut self, message: M) -> Self {
        self.actions.left = Some(message);
        self
    }

    pub fn on_right(mut self, message: M) -> Self {
        self.actions.right = Some(message);
        self
    }

    pub fn on_middle(mut self, message: M) -> Self {
        self.actions.middle = Some(message);
        self
    }

    pub fn on_wheel(mut self, up: M, down: M) -> Self {
        self.actions.wheel = Some((up, down));
        self
    }

    pub fn on_slide(mut self, message: M) -> Self {
        self.actions.slide = Some(message);
        self
    }

    pub fn tip(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.actions.tip = Some(text).filter(|text| !text.is_empty());
        self
    }

    pub fn wanted(mut self, wanted: bool) -> Self {
        self.wanted = wanted;
        self
    }

    pub fn glass(mut self) -> Self {
        self.glass = true;
        self
    }

    pub fn weight(mut self, weight: u16) -> Self {
        if let What::Text(text) = &mut self.what {
            text.weight = weight;
        }
        self
    }

    pub fn lines(mut self, lines: u16) -> Self {
        if let What::Text(text) = &mut self.what {
            text.lines = lines.max(1);
        }
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        if let What::Text(text) = &mut self.what {
            text.align = align;
        }
        self
    }

    pub fn room_for<T: Into<String>>(mut self, others: impl IntoIterator<Item = T>) -> Self {
        if let What::Text(text) = &mut self.what {
            text.room = others.into_iter().map(Into::into).collect();
        }
        self
    }

    pub fn whole(mut self) -> Self {
        if let What::Picture(_, covers) = &mut self.what {
            *covers = false;
        }
        self
    }

    pub fn stroke(mut self, stroke: f32) -> Self {
        if let What::Icon(_, _, width) = &mut self.what {
            *width = stroke;
        }
        self
    }

    fn across(&self) -> f32 {
        self.edges.left + self.edges.right
    }

    fn up(&self) -> f32 {
        self.edges.top + self.edges.bottom
    }

    pub(crate) fn measure(&self, room: Size, fonts: &mut Fonts, scale: f32) -> Size {
        let mut room = room;
        if let Some(most) = self.most {
            room.width = room.width.min(most);
        }
        if let Length::Px(width) = self.width {
            room.width = width;
        }
        if let Length::Px(height) = self.height {
            room.height = height;
        }
        if let (Length::Px(width), Length::Px(height)) = (self.width, self.height) {
            return Size::new(width, height);
        }
        let inner = Size::new(
            (room.width - self.across()).max(0.0),
            (room.height - self.up()).max(0.0),
        );
        let content = self.content(inner, fonts, scale);
        let size = Size::new(content.width + self.across(), content.height + self.up());
        Size::new(
            if let Length::Px(width) = self.width {
                width
            } else {
                size.width.min(room.width)
            },
            if let Length::Px(height) = self.height {
                height
            } else {
                size.height
            },
        )
    }

    fn content(&self, room: Size, fonts: &mut Fonts, scale: f32) -> Size {
        match &self.what {
            What::Space | What::Icon(..) | What::Ring { .. } | What::Picture(..) => Size::default(),
            What::Slider { .. } => Size::new(40.0_f32.min(room.width), 0.0),
            What::Text(text) => fonts.room(text, room.width, scale),
            What::Row(children, gap) => {
                let widths = row_widths(children, *gap, room, fonts, scale);
                let mut size = Size::new(gaps(children.len(), *gap), 0.0);
                for (child, width) in children.iter().zip(widths) {
                    let used = child.measure(Size::new(width, room.height), fonts, scale);
                    size.width += used.width;
                    size.height = size.height.max(used.height);
                }
                size
            }
            What::Column(children, gap) => {
                let mut size = Size::new(0.0, gaps(children.len(), *gap));
                for child in children {
                    let used = child.measure(room, fonts, scale);
                    size.width = size.width.max(used.width);
                    size.height += used.height;
                }
                size
            }
            What::Stack(children) => children.iter().fold(Size::default(), |size, child| {
                let used = child.measure(room, fonts, scale);
                Size::new(size.width.max(used.width), size.height.max(used.height))
            }),
            What::Thirds(children, _) => children.iter().fold(Size::default(), |size, child| {
                let used = child.measure(room, fonts, scale);
                Size::new(size.width + used.width, size.height.max(used.height))
            }),
            What::Scroll(_, child) => {
                let used = child.measure(Size::new(room.width, f32::MAX), fonts, scale);
                Size::new(used.width, used.height.min(room.height))
            }
        }
    }
}

fn gaps(count: usize, gap: f32) -> f32 {
    gap * count.saturating_sub(1) as f32
}

fn row_widths<M>(
    children: &[Node<M>],
    gap: f32,
    room: Size,
    fonts: &mut Fonts,
    scale: f32,
) -> Vec<f32> {
    let mut left = (room.width - gaps(children.len(), gap)).max(0.0);
    let mut parts = 0.0;
    let mut widths = vec![0.0; children.len()];
    for (child, width) in children.iter().zip(&mut widths) {
        if let Length::Fill(part) = child.width {
            parts += part;
        } else {
            *width = child
                .measure(Size::new(left, room.height), fonts, scale)
                .width;
            left = (left - *width).max(0.0);
        }
    }
    for (child, width) in children.iter().zip(&mut widths) {
        if let Length::Fill(part) = child.width {
            *width = left * part / parts;
        }
    }
    widths
}

pub(crate) struct Placed<'a, M> {
    pub node: &'a Node<M>,
    pub rect: Rect,
    pub inner: Rect,
    pub band: Option<(f32, f32)>,
}

pub(crate) struct Scrolled {
    pub name: &'static str,
    pub rect: Rect,
    pub height: f32,
    pub offset: f32,
    pub wanted: Option<(f32, f32)>,
}

pub(crate) struct Arrangement<'a, 'f, M> {
    pub fonts: &'f mut Fonts,
    pub scale: f32,
    pub offsets: &'f std::collections::HashMap<&'static str, f32>,
    pub placed: Vec<Placed<'a, M>>,
    pub scrolled: Vec<Scrolled>,
    pub band: Option<(f32, f32)>,
}

impl<'a, M> Arrangement<'a, '_, M> {
    fn one(&mut self, child: &'a Node<M>, room: Rect) {
        let size = child.measure(Size::new(room.width, room.height), self.fonts, self.scale);
        let width = match child.width {
            Length::Fill(_) => room.width.min(child.most.unwrap_or(f32::MAX)),
            _ => size.width,
        };
        let height = match child.height {
            Length::Fill(_) => room.height,
            _ => size.height,
        };
        let rect = Rect {
            x: room.x + child.place.0.offset(room.width - width),
            y: room.y + child.place.1.offset(room.height - height),
            width,
            height,
        };
        self.arrange(child, rect);
    }

    pub fn arrange(&mut self, node: &'a Node<M>, rect: Rect) {
        if self
            .band
            .is_some_and(|(from, to)| rect.y >= to || rect.y + rect.height <= from)
        {
            if node.wanted {
                self.want(rect);
            }
            return;
        }
        let inner = Rect {
            x: rect.x + node.edges.left,
            y: rect.y + node.edges.top,
            width: (rect.width - node.across()).max(0.0),
            height: (rect.height - node.up()).max(0.0),
        };
        if node.wanted {
            self.want(rect);
        }
        self.placed.push(Placed {
            node,
            rect,
            inner,
            band: self.band,
        });
        match &node.what {
            What::Row(children, gap) => {
                let room = Size::new(inner.width, inner.height);
                let widths = row_widths(children, *gap, room, self.fonts, self.scale);
                let mut x = inner.x;
                for (child, width) in children.iter().zip(widths) {
                    self.one(child, Rect { x, width, ..inner });
                    x += width + gap;
                }
            }
            What::Column(children, gap) => self.column(children, *gap, inner),
            What::Stack(children) => {
                for child in children {
                    self.one(child, inner);
                }
            }
            What::Thirds(children, gap) => {
                let room = Size::new(inner.width, inner.height);
                let [left, middle, right] = &**children;
                let width = middle.measure(room, self.fonts, self.scale).width;
                let needed = right.measure(room, self.fonts, self.scale).width;
                let last = inner.width - needed - gap - width;
                let start = inner.x + ((inner.width - width) / 2.0).min(last).max(0.0).round();
                self.one(
                    middle,
                    Rect {
                        x: start,
                        width,
                        ..inner
                    },
                );
                self.one(
                    left,
                    Rect {
                        width: (start - inner.x - gap).max(0.0),
                        ..inner
                    },
                );
                let from = start + width + gap;
                self.one(
                    right,
                    Rect {
                        x: from,
                        width: (inner.x + inner.width - from).max(0.0),
                        ..inner
                    },
                );
            }
            What::Scroll(name, child) => {
                let whole = child.measure(Size::new(inner.width, f32::MAX), self.fonts, self.scale);
                let most = (whole.height - inner.height).max(0.0);
                let offset = self
                    .offsets
                    .get(name)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, most);
                self.scrolled.push(Scrolled {
                    name,
                    rect: inner,
                    height: whole.height,
                    offset,
                    wanted: None,
                });
                let before = self.band;
                let from = before.map_or(inner.y, |(from, _)| from.max(inner.y));
                let to = before.map_or(inner.y + inner.height, |(_, to)| {
                    to.min(inner.y + inner.height)
                });
                self.band = Some((from, to));
                self.arrange(
                    child,
                    Rect {
                        x: inner.x,
                        y: inner.y - offset,
                        width: inner.width,
                        height: whole.height,
                    },
                );
                self.band = before;
            }
            _ => {}
        }
    }

    fn want(&mut self, rect: Rect) {
        if let Some(scrolled) = self.scrolled.last_mut() {
            let top = rect.y - scrolled.rect.y + scrolled.offset;
            scrolled.wanted = Some((top, top + rect.height));
        }
    }

    fn column(&mut self, children: &'a [Node<M>], gap: f32, inner: Rect) {
        let room = Size::new(inner.width, inner.height);
        let mut left = (inner.height - gaps(children.len(), gap)).max(0.0);
        let mut parts = 0.0;
        let heights: Vec<Option<f32>> = children
            .iter()
            .map(|child| {
                if let Length::Fill(part) = child.height {
                    parts += part;
                    return None;
                }
                let height = child.measure(room, self.fonts, self.scale).height;
                left -= height;
                Some(height)
            })
            .collect();
        let mut y = inner.y;
        for (child, height) in children.iter().zip(heights) {
            let height = height.unwrap_or_else(|| match child.height {
                Length::Fill(part) => left.max(0.0) * part / parts,
                _ => 0.0,
            });
            self.one(child, Rect { y, height, ..inner });
            y += height + gap;
        }
    }
}
