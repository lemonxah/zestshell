use crate::app::{Message, Open};
use crate::stage::{cut, pixels, round};
use crate::style::RADIUS;
use ::image::{Rgba, RgbaImage, imageops};
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::widget::image::Handle;
use iced::{Color, Element, Fill, Length, Rectangle, Renderer, Size, Theme, mouse};
use zestshell_settings_protocol::{BarScreen, Bars};
use zestwall_engine::{Area, desk_size};

#[derive(Debug, Clone, PartialEq)]
pub struct Wall {
    pub picture: Option<(Handle, [f32; 4])>,
    pub back: Color,
    pub high: f32,
}

#[derive(Default)]
struct State {
    shown: Option<(Wall, Size, Handle)>,
}

fn area(screen: &BarScreen) -> Area {
    let one = &screen.monitor;
    let sides = [screen.x, screen.y, one.width, one.height].map(|side| side as f32);
    Area::new(sides[0], sides[1], sides[2], sides[3])
}

pub fn part(
    open: &Open,
    bars: &Bars,
    screen: &BarScreen,
    is_broad: bool,
) -> Option<(Handle, [f32; 4])> {
    let (path, fit) = open.backdrop(&bars.live, &screen.monitor)?;
    let picture = open.broad(&path).filter(|_| is_broad);
    let picture = picture.or_else(|| open.small(&path))?;
    let Handle::Rgba { width, height, .. } = picture else {
        return None;
    };
    let whole = zestwall_engine::Size::new(*width as f32, *height as f32);
    let there = bars.screens.iter().filter(|screen| !screen.away);
    let desk = desk_size(there.map(area));
    let own = area(screen);
    let part = cut(fit, whole, own, desk);
    Some((picture.clone(), [part.x, part.y, part.width, part.height]))
}

impl Wall {
    pub fn paint(&self, room: Size) -> RgbaImage {
        let side = |side: f32| side.round().max(1.0) as u32;
        let (wide, high) = (side(room.width), side(room.height));
        let shown = self.picture.as_ref().and_then(|(picture, part)| {
            let all = pixels(picture)?;
            let [x, y, across, down] = *part;
            let scale = (across / room.width).min(down / room.height);
            let (cut_wide, cut_high) = (room.width * scale, room.height * scale);
            let left = x + (across - cut_wide) / 2.0;
            let top = y + (down - cut_high) / 2.0;
            let cut = imageops::crop_imm(
                &all,
                left.max(0.0) as u32,
                top.max(0.0) as u32,
                side(cut_wide),
                side(cut_high),
            );
            let filter = imageops::FilterType::Triangle;
            Some(imageops::resize(&cut.to_image(), wide, high, filter))
        });
        shown.unwrap_or_else(|| {
            let [red, green, blue, _] = self.back.into_rgba8();
            RgbaImage::from_pixel(wide, high, Rgba([red, green, blue, 255]))
        })
    }

    fn draw(&self, room: Size) -> Handle {
        let mut shown = self.paint(room);
        round(&mut shown, RADIUS);
        Handle::from_rgba(shown.width(), shown.height(), shown.into_raw())
    }
}

impl Widget<Message, Theme, Renderer> for Wall {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(self.high))
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = Size::new(limits.max().width, self.high);
        let state = tree.state.downcast_mut::<State>();
        let is_known = |(wall, known, _): &(Self, Size, Handle)| *known == size && wall == self;
        if !state.shown.as_ref().is_some_and(is_known) {
            state.shown = Some((self.clone(), size, self.draw(size)));
        }
        layout::Node::new(size)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        if let Some((.., handle)) = &state.shown {
            let bounds = layout.bounds();
            renderer.draw_image(image::Image::new(handle.clone()), bounds, bounds);
        }
    }
}

impl From<Wall> for Element<'_, Message> {
    fn from(wall: Wall) -> Self {
        Self::new(wall)
    }
}
