use crate::app::{Message, Open};
use crate::outline::{of_field, stop};
use crate::page::{Look, small};
use crate::palette::colour;
use crate::sight::{Cast, Drawing, Haze, Sight, places};
use crate::style;
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::widget::image::Handle;
use iced::widget::{column, container, pin, stack, text};
use iced::{Color, Element, Fill, Length, Rectangle, Renderer, Size, Theme, mouse};
use serde_json::Value as Json;
use zestshell_common::tr;
use zestshell_settings_protocol::{Field, Live};

const HIGH: f32 = 250.0;
const EDGE: f32 = 16.0;
const TITLE: f32 = 12.0;

struct Pane {
    sight: Sight,
}

#[derive(Default)]
struct State {
    drawing: Drawing,
    shown: Option<(Sight, Size, Handle)>,
}

impl Widget<Message, Theme, Renderer> for Pane {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(HIGH))
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = Size::new(limits.max().width, HIGH);
        let state = tree.state.downcast_mut::<State>();
        let is_known =
            |(sight, known, _): &(Sight, Size, Handle)| *known == size && *sight == self.sight;
        if !state.shown.as_ref().is_some_and(is_known) {
            let picture = self.sight.draw(size, &mut state.drawing);
            let (width, height) = picture.dimensions();
            let handle = Handle::from_rgba(width, height, picture.into_raw());
            state.shown = Some((self.sight.clone(), size, handle));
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

struct Roles<'a> {
    open: &'a Open,
    live: &'a Live,
}

impl Roles<'_> {
    fn number(&self, role: &str, usual: f32) -> f32 {
        let number = self.open.role(self.live, role).and_then(Json::as_f64);
        number.map_or(usual, |number| number as f32)
    }

    fn part(&self, role: &str, usual: f32) -> f32 {
        self.number(role, usual) / 100.0
    }

    fn is_on(&self, role: &str) -> bool {
        let value = self.open.role(self.live, role);
        value.and_then(Json::as_bool).unwrap_or(false)
    }

    fn colour(&self, role: &str, usual: Color) -> Color {
        let value = self.open.role(self.live, role).and_then(Json::as_str);
        value.and_then(colour).unwrap_or(usual)
    }

    fn cast(&self, name: &str, usual: Color) -> Option<Cast> {
        let role = |part: &str| format!("{name}.{part}");
        self.is_on(&role("enabled")).then(|| Cast {
            range: self.number(&role("range"), 18.0).max(1.0),
            power: self.number(&role("falloff"), 3.0),
            strength: self.part(&role("opacity"), 73.0),
            colour: self.colour(&role("colour"), usual),
        })
    }
}

impl<'a> Look<'a> {
    fn sight(&self, live: &Live) -> Sight {
        let palette = self.palette;
        let roles = Roles {
            open: self.open,
            live,
        };
        let active = roles.colour("windows.active", palette.accent);
        let ring = if roles.is_on("gradient.enabled") {
            [
                active,
                roles.colour("gradient.middle", active),
                roles.colour("gradient.end", active),
            ]
        } else {
            [active; 3]
        };
        let picture = self.open.role_picture(live, "picture");
        Sight {
            picture: picture.and_then(|path| self.open.small(&path)).cloned(),
            rounding: roles.number("windows.rounding", 10.0),
            border: roles.number("windows.border", 2.0),
            ring,
            angle: roles.number("gradient.angle", 0.0).to_radians(),
            inactive: roles.colour("windows.inactive", palette.border),
            opacity: ["windows.opacity", "windows.inactive-opacity"]
                .map(|role| roles.part(role, 100.0)),
            shadow: roles.cast("shadow", Color::BLACK),
            glow: roles.cast("glow", active),
            haze: Haze {
                size: roles.number("blur.size", 5.0),
                passes: roles.number("blur.passes", 2.0).clamp(1.0, 6.0) as usize,
                vibrancy: roles.part("blur.vibrancy", 0.0),
                noise: roles.part("blur.noise", 0.0),
            },
            is_behind_windows: roles.is_on("blur.windows"),
            is_behind_panels: roles.is_on("blur.panels"),
            background: palette.background,
            surface: palette.surface,
            text: palette.text,
        }
    }

    pub fn windows(&self, field: &'a Field, live: &'a Live, room: f32) -> Element<'a, Message> {
        if field.drawn {
            return self.drawn_windows(field, live);
        }
        let palette = self.palette;
        let wide = (room - 2.0 * EDGE).max(1.0);
        let places = places(Size::new(wide, HIGH));
        let names = [
            (places.focused, tr!("Window with focus")),
            (places.other, tr!("Window without focus")),
            (places.panel, tr!("Panel")),
        ];
        let pane = Element::new(Pane {
            sight: self.sight(live),
        });
        let names = names.into_iter().map(|(place, name)| {
            let name = text(name).size(TITLE).color(palette.text);
            let name = container(name.wrapping(text::Wrapping::None))
                .width((place.width - 28.0).max(0.0))
                .clip(true);
            let left = if place == places.other {
                places.focused.x + places.focused.width
            } else {
                place.x
            };
            pin(name).x(left + 14.0).y(place.y + 12.0).into()
        });
        let shown = stack(std::iter::once(pane).chain(names))
            .width(Fill)
            .height(HIGH);
        let tip = live.tip.as_deref();
        let tip = tip.map(|tip| small(tip, &palette).size(TITLE));
        let shown = stop(of_field(&field.id, "preview"), shown);
        container(column![shown, tip].spacing(10))
            .width(Fill)
            .padding(EDGE)
            .style(move |_| style::desk(&palette))
            .into()
    }
}
