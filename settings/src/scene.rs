use crate::app::{Message, OFFERS, press};
use crate::fonts;
use crate::layouts::Scene;
use crate::outline::{of_button, of_field, of_view, stop};
use crate::page::{Look, small, soft};
use crate::palette::{Palette, colour};
use crate::signs::sign;
use crate::spread::{Cell, cells};
use crate::stage::Show;
use crate::style;
use iced::widget::{Row, button, center, column, container, image, row, space, stack, text};
use iced::{Alignment, Center, Color, ContentFit, Element, Fill, Shrink, Size};
use serde_json::Value as Json;
use zestshell_common::tr;
use zestshell_settings_protocol::{Card, Field, Kind, Live, Monitor};
use zestshell_ui::Icon;
use zestwall_engine::tints;

const WHOLE: f32 = 170.0;
const LARGEST: f32 = 1.4;
const LEAST: f32 = 0.55;
const APART: f32 = 8.0;
const SEGMENT: f32 = 34.0;
const SHAPE: f32 = 0.6;
const FACE: f32 = 56.0;
const PRESENT: f32 = 352.0;

fn parts(colour: Color) -> [f32; 3] {
    [colour.r, colour.g, colour.b]
}

impl<'a> Look<'a> {
    fn ink(&self, live: &Live, role: &str) -> Option<Color> {
        colour(self.open.role(live, role)?.as_str()?)
    }

    pub fn show(&self, live: &Live, monitors: &[Monitor]) -> Show {
        let pictures = monitors.iter().filter_map(|monitor| {
            let (path, fit) = self.open.backdrop(live, monitor)?;
            let picture = self.open.small(&path)?;
            Some((monitor.name.clone(), (picture.clone(), fit)))
        });
        let ink = |role: &str, usual: Color| parts(self.ink(live, role).unwrap_or(usual));
        let palette = self.palette;
        Show {
            pictures: pictures.collect(),
            settings: self.open.effects(live),
            tints: Some(tints(
                ink("accent", palette.accent),
                self.ink(live, "second").map(parts),
                ink("danger", palette.danger),
                ink("text", palette.text),
            )),
        }
    }

    pub fn plate(&self, words: Element<'a, Message>) -> Element<'a, Message> {
        let palette = self.palette;
        let words = container(words).padding([5, 12]);
        center(words.style(move |_| style::plate(&palette))).into()
    }

    pub fn card(
        &self,
        field: &'a Field,
        live: &'a Live,
        card: &'a Card,
        area: Size,
    ) -> Element<'a, Message> {
        if let Kind::Monitors { monitors, .. } = &field.kind {
            let scene = Scene {
                field,
                monitors,
                live,
                card,
            };
            if let Some(sketch) = self.arranged(&scene) {
                return sketch.into();
            }
        }
        let unit = (area.height / WHOLE).clamp(LEAST, LARGEST);
        let palette = self.palette;
        let ink = |role: &str, usual: Color| self.ink(live, role).unwrap_or(usual);
        let words = ink("text", palette.text);
        let muted = ink("muted", palette.muted);
        let (raised, edge) = (ink("raised", palette.raised), ink("border", palette.border));
        let accent = ink("accent", palette.accent);
        let line = |words: &'a str, size: f32, colour: Color| {
            let words = text(words).size(size * unit).color(colour);
            words.line_height(1.1).wrapping(text::Wrapping::None)
        };
        let side = 34.0 * unit;
        let face = self.open.face(live).map(|face| {
            let face = image(face.clone()).width(side).height(side);
            Element::from(face.content_fit(ContentFit::Cover))
        });
        let initial = card.name.chars().next().map(|one| one.to_uppercase());
        let initial = initial.map(|one| one.to_string()).unwrap_or_default();
        let face = face.unwrap_or_else(|| {
            let initial = text(initial).size(14.0 * unit).color(words);
            container(initial)
                .center(side)
                .style(move |_| style::pill(raised, edge, side / 2.0))
                .into()
        });
        let high = 17.0 * unit;
        let ask = container(line(&card.ask, 9.0, muted))
            .width(124.0 * unit)
            .height(high)
            .padding([0.0, 8.0 * unit])
            .align_y(Center)
            .style(move |_| style::pill(raised, accent, high / 2.0));
        let person = column![face, line(&card.name, 10.0, words), ask];
        let middle = column![
            line(&card.clock, 34.0, words).font(fonts::heading()),
            line(&card.date, 9.5, muted),
            space().height(5.0 * unit),
            person.spacing(4.0 * unit).align_x(Center)
        ];
        let middle = center(middle.spacing(1.0 * unit).align_x(Center));
        let view = self.open.view(field, card);
        let foot = view.map(|view| {
            let signs = view.signs.iter().filter_map(|name| Icon::named(name));
            let signs = signs.map(|icon| sign(icon, 11.0 * unit, words).into());
            let name = view.words.as_deref().unwrap_or_default();
            let foot = row![
                container(line(name, 9.0, words)).width(Fill),
                Row::with_children(signs).spacing(7.0 * unit)
            ];
            container(foot.align_y(Center))
                .width(Fill)
                .height(Fill)
                .align_y(Alignment::End)
                .padding([5.0 * unit, 9.0 * unit])
        });
        stack![middle, foot].width(Fill).height(Fill).into()
    }

    pub fn views(&self, field: &'a Field, card: &'a Card, room: f32) -> Element<'a, Message> {
        let chosen = self.open.view(field, card).map(|view| &view.value);
        let views = card.views.iter().map(|view| Cell {
            id: of_view(&field.id, &view.value),
            label: &view.label,
            sign: None,
            is_chosen: chosen == Some(&view.value),
            press: Some(Message::View(field.id.clone(), view.value.clone())),
        });
        let views: Vec<_> = views.collect();
        let widest = card
            .views
            .iter()
            .map(|view| fonts::width(&view.label, 13.0));
        let wide = (widest.fold(0.0, f32::max) + SEGMENT) * views.len() as f32 + 6.0;
        let count = views.len();
        let views = (count > 1).then(|| {
            let views = cells(views, count, wide, self.palette);
            container(views).width(wide.min(room))
        });
        let help = field.help.as_deref().unwrap_or_default();
        let button = card.button.as_ref().map(|button| {
            let shown = soft(&button.label, press(button, None), self.palette);
            stop(of_button(&field.id, button), shown)
        });
        let help = small(help, &self.palette).width(Fill);
        row![views, help, button].spacing(14).align_y(Center).into()
    }

    pub fn gallery(&self, field: &'a Field, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let chosen = self.open.value(field).as_str();
        let wide = ((room - APART * (OFFERS as f32 - 1.0)) / OFFERS as f32).max(20.0);
        let high = (wide * SHAPE).round();
        let offers = self.open.offers(field);
        let count = offers.len();
        let slots = offers.into_iter().enumerate().map(|(at, path)| {
            let name = path.to_string_lossy();
            let is_chosen = chosen == Some(&*name);
            let picture = self.open.slot(path).map(|picture| {
                image(picture.clone())
                    .width(Fill)
                    .height(Fill)
                    .content_fit(ContentFit::Fill)
            });
            let picture = container(picture).width(Fill).height(Fill);
            let press = Message::Set(field.id.clone(), Json::from(&*name));
            let slot = button(picture)
                .width(Fill)
                .height(high)
                .padding(2)
                .style(move |_, status| style::frame(&palette, status, is_chosen))
                .on_press_maybe(self.is_free.then_some(press));
            let id = of_field(&field.id, &format!("offer {at}"));
            container(stop(id, slot)).width(Fill).into()
        });
        let empty = (count..OFFERS).map(|_| space().width(Fill).height(high).into());
        let slots = Row::with_children(slots.chain(empty)).spacing(APART);
        let browse = self.browse(field);
        column![slots, self.choose(field, tr!("Browse files"), browse)]
            .spacing(10)
            .into()
    }

    pub fn present(&self, field: &'a Field, chooser: &str, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let path = self.open.present(field);
        let shown = path.and_then(|path| self.open.wide(&path));
        let shown = match shown {
            Some(picture) => Element::from(
                image(picture.clone())
                    .width(Fill)
                    .height(Fill)
                    .content_fit(ContentFit::Fill),
            ),
            None => center(sign(Icon::Image, 28.0, palette.muted)).into(),
        };
        let choose = || self.is_free.then(|| Message::Run(chooser.to_owned()));
        let wide = room.min(PRESENT);
        let picture = button(container(shown).width(Fill).height(Fill))
            .width(wide)
            .height((wide * 9.0 / 16.0).round())
            .padding(2)
            .style(move |_, status| style::frame(&palette, status, false))
            .on_press_maybe(choose());
        column![picture, self.choose(field, tr!("Choose"), choose())]
            .spacing(10)
            .into()
    }

    pub fn portrait(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let picture = self.open.thumbnail(field).map(|picture| {
            let picture = image(picture.clone()).width(FACE).height(FACE);
            Element::from(picture.content_fit(ContentFit::Cover))
        });
        let picture = picture.unwrap_or_else(|| sign(Icon::User, 24.0, palette.muted).into());
        let picture = container(picture)
            .center(FACE)
            .style(move |_| style::pill(palette.raised, palette.border, FACE / 2.0));
        let browse = self.browse(field);
        row![picture, self.choose(field, tr!("Choose"), browse)]
            .spacing(14)
            .align_y(Center)
            .into()
    }

    fn browse(&self, field: &Field) -> Option<Message> {
        self.is_free.then(|| Message::Browse(field.id.clone()))
    }

    fn choose(
        &self,
        field: &'a Field,
        words: &'a str,
        choose: Option<Message>,
    ) -> Element<'a, Message> {
        let has_file = self.open.value(field).as_str().is_some();
        let remove = (self.is_free && has_file).then(|| Message::Reset(field.id.clone()));
        row![
            stop(
                of_field(&field.id, "choose"),
                soft(words, choose, self.palette)
            ),
            stop(
                of_field(&field.id, "remove"),
                soft(tr!("Remove"), remove, self.palette)
            )
        ]
        .spacing(APART)
        .width(Shrink)
        .into()
    }
}

pub fn swatch<'a>(words: &'a str, palette: Palette) -> Element<'a, Message> {
    container(space())
        .width(26)
        .height(26)
        .style(move |_| style::sample(&palette, colour(words).unwrap_or(palette.background)))
        .into()
}
