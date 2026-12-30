use crate::app::{Message, Open};
use crate::columns::{GAP, fitting, wide};
use crate::desk;
use crate::outline::{of_field, stop};
use crate::page::Look;
use crate::palette::{Palette, colour};
use crate::signs::sign;
use crate::sketch::Sketch;
use crate::stage::{area, cut};
use crate::style;
use crate::wall::Wall;
use iced::widget::image::Handle;
use iced::widget::{Column, Row, button, column, container, row, space, text};
use iced::{Center, Color, Element, Fill, Size};
use serde_json::Value as Json;
use zestshell_settings_protocol::{Card, Choice, Field, Kind, Live, Monitor, Page, Piece};
use zestshell_ui::Icon;
use zestwall_engine::desk_size;

const LAYOUT: &str = "layout";
const PANELS: &str = "panels";
const SOLID: &str = "solid";
const CARD: f32 = 200.0;
const RING: f32 = 5.0;
const NAME: f32 = 24.0;
const BETWEEN: f32 = 18.0;
const BELOW: f32 = 8.0;
const SHAPES: (f32, f32) = (0.4, 0.8);
const CHECK: f32 = 16.0;
const DESK: f32 = 1000.0;
const ABOUT: f32 = 34.0;
const DRAWN: f32 = 0.5;
const DRAWN_CARD: f32 = 230.0;
const MOST_DRAWN: usize = 4;

pub struct Scene<'a> {
    pub field: &'a Field,
    pub monitors: &'a [Monitor],
    pub live: &'a Live,
    pub card: &'a Card,
}

pub fn scene_of<'a>(page: &'a Page, field: &Field) -> Option<Scene<'a>> {
    page.fields().find_map(|scene| match &scene.kind {
        Kind::Monitors {
            monitors,
            live: Some(live),
            ..
        } if live.fields.get(LAYOUT) == Some(&field.id) => Some(Scene {
            field: scene,
            monitors,
            live,
            card: live.card.as_ref()?,
        }),
        _ => None,
    })
}

fn pieces_of<'a>(option: &'a Choice, view: Option<&str>) -> &'a [Piece] {
    let own = view.and_then(|view| option.drawing.get(view));
    let pieces = own.or_else(|| option.drawing.values().next());
    pieces.map(Vec::as_slice).unwrap_or_default()
}

fn part(open: &Open, scene: &Scene<'_>, main: &Monitor) -> Option<(Handle, [f32; 4])> {
    let (path, fit) = open.backdrop(scene.live, main)?;
    let picture = open.small(&path)?;
    let Handle::Rgba { width, height, .. } = picture else {
        return None;
    };
    let whole = zestwall_engine::Size::new(*width as f32, *height as f32);
    let rows = desk::rows(open.value(scene.field));
    let areas = desk::areas(&rows, scene.monitors, Size::new(DESK, f32::MAX));
    let all = desk_size(areas.iter().map(|(_, one)| area(*one)));
    let own = areas.iter().find(|(name, _)| *name == main.name)?;
    let part = cut(fit, whole, area(own.1), all);
    Some((picture.clone(), [part.x, part.y, part.width, part.height]))
}

impl<'a> Look<'a> {
    fn dressed(&self, live: &Live) -> Palette {
        let ink = |role: &str, usual: Color| {
            let words = self.open.role(live, role).and_then(Json::as_str);
            words.and_then(colour).unwrap_or(usual)
        };
        let usual = self.app.palette;
        Palette {
            background: ink("background", usual.background),
            raised: ink("raised", usual.raised),
            text: ink("text", usual.text),
            muted: ink("muted", usual.muted),
            accent: ink("accent", usual.accent),
            border: ink("border", usual.border),
            danger: ink("danger", usual.danger),
            ..usual
        }
    }

    pub fn sketch(
        &self,
        scene: &Scene<'a>,
        option: &'a Choice,
        wall: Wall,
        is_card: bool,
    ) -> Option<Sketch<'a>> {
        let view = self.open.view(scene.field, scene.card);
        let pieces = pieces_of(option, view.map(|view| view.value.as_str()));
        let panels = self.open.role(scene.live, PANELS).and_then(Json::as_str);
        (!pieces.is_empty()).then(|| Sketch {
            pieces,
            card: scene.card,
            view,
            face: self.open.face(scene.live).cloned(),
            palette: self.dressed(scene.live),
            is_solid: panels == Some(SOLID),
            is_card,
            wall,
        })
    }

    fn chief(&self, scene: &Scene<'a>) -> Option<&'a Monitor> {
        let name = self.open.main(scene.field);
        let mut monitors = scene.monitors.iter();
        let main = monitors.find(|one| Some(one.name.as_str()) == name);
        main.or(scene.monitors.first())
    }

    fn behind(&self, scene: &Scene<'a>, main: Option<&Monitor>, high: f32) -> Wall {
        Wall {
            picture: main.and_then(|main| part(self.open, scene, main)),
            back: self.dressed(scene.live).background,
            high,
        }
    }

    pub fn arranged(&self, scene: &Scene<'a>) -> Option<Sketch<'a>> {
        let field = scene.live.fields.get(LAYOUT)?;
        let field = self.open.description.field(field)?;
        let Kind::Choice { options, .. } = &field.kind else {
            return None;
        };
        let value = self.open.value(field).as_str();
        let chosen = value.or(field.usual.as_str())?;
        let option = options.iter().find(|option| option.value == chosen)?;
        let wall = self.behind(scene, self.chief(scene), 0.0);
        self.sketch(scene, option, wall, false)
    }

    pub fn layouts(
        &self,
        field: &'a Field,
        options: &'a [Choice],
        room: f32,
    ) -> Element<'a, Message> {
        if field.drawn {
            return self.drawn_cards(field, options, room);
        }
        let across = fitting(room, CARD);
        let own = wide(room, across);
        let scene = scene_of(self.page, field);
        let main = scene.as_ref().and_then(|scene| self.chief(scene));
        let shape = main.map_or(0.5625, |main| (main.height / main.width) as f32);
        let high = ((own - 2.0 * RING) * shape.clamp(SHAPES.0, SHAPES.1)).round();
        let wall = scene.as_ref().map(|scene| self.behind(scene, main, high));
        let value = self.open.value(field).as_str();
        let chosen = value.or(field.usual.as_str());
        let cards = options.iter().map(|option| {
            let is_chosen = chosen == Some(option.value.as_str());
            let sketch = scene.as_ref().zip(wall.clone());
            let sketch = sketch.and_then(|(scene, wall)| self.sketch(scene, option, wall, true));
            let sketch = sketch.map_or_else(|| space().height(high).into(), Element::from);
            self.option_card(field, option, is_chosen, sketch, None)
        });
        rows(cards.collect(), across).into()
    }

    fn option_card(
        &self,
        field: &'a Field,
        option: &'a Choice,
        is_chosen: bool,
        picture: Element<'a, Message>,
        about: Option<text::Text<'a>>,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let ring = container(picture).width(Fill).padding(RING);
        let ring = ring.style(move |_| style::chosen(&palette, is_chosen));
        let colour = if is_chosen {
            palette.accent
        } else {
            Color::TRANSPARENT
        };
        let name = text(option.label.as_str()).size(14).color(palette.text);
        let name = name.wrapping(text::Wrapping::None);
        let name = row![name, sign(Icon::Check, CHECK, colour)];
        let name = container(name.spacing(8).align_y(Center));
        let name = name.height(NAME).padding([0.0, RING + 2.0]).clip(true);
        let about = about.map(|about| {
            let about = container(about.size(12))
                .height(ABOUT)
                .width(Fill)
                .clip(true);
            about.padding([0.0, RING + 2.0])
        });
        let press = Message::Set(field.id.clone(), option.value.as_str().into());
        let card = button(column![ring, name, about].spacing(4))
            .width(Fill)
            .padding(0)
            .style(move |_, status| style::card_button(&palette, status))
            .on_press_maybe(self.is_free.then_some(press));
        let id = of_field(&field.id, &format!("option {}", option.value));
        container(stop(id, card)).width(Fill).into()
    }

    fn drawn_cards(
        &self,
        field: &'a Field,
        options: &'a [Choice],
        room: f32,
    ) -> Element<'a, Message> {
        let across = many(room);
        let high = ((wide(room, across) - 2.0 * RING) * DRAWN).round();
        let value = self.open.value(field).as_str();
        let chosen = value.or(field.usual.as_str());
        let mut groups: Vec<(Option<&str>, Vec<Element<'a, Message>>)> = Vec::new();
        for option in options {
            let slot = (field.id.clone(), Some(option.value.clone()));
            let picture = self.canvas(slot, high);
            let is_chosen = chosen == Some(option.value.as_str());
            let slot = (field.id.clone(), Some(option.value.clone()));
            let problem = self.open.pictures.problem(&slot).map(short);
            let about = match problem {
                Some(problem) => text(problem).color(self.palette.danger),
                None => text(option.note.as_deref().unwrap_or_default()).color(self.palette.muted),
            };
            let card = self.option_card(field, option, is_chosen, picture, Some(about));
            let name = option.group.as_deref();
            match groups.iter_mut().find(|(known, _)| *known == name) {
                Some((_, cards)) => cards.push(card),
                None => groups.push((name, vec![card])),
            }
        }
        let groups = groups.into_iter().map(|(name, cards)| {
            let name = name.filter(|name| Some(*name) != leading(self.page, field));
            let name = name.map(|name| text(name).size(14).color(self.palette.text));
            column![name, rows(cards, across)].spacing(10).into()
        });
        Column::with_children(groups).spacing(BETWEEN).into()
    }
}

pub fn leading<'a>(page: &Page, field: &'a Field) -> Option<&'a str> {
    let Kind::Choice { options, .. } = &field.kind else {
        return None;
    };
    let mut groups = page.groups.iter();
    let own = groups.find(|group| group.fields.iter().any(|one| one.id == field.id))?;
    let is_named = own.title.as_ref() == Some(&field.label);
    let first = options.first().filter(|_| field.drawn && is_named)?;
    first.group.as_deref()
}

fn short(problem: &str) -> &str {
    let first = problem.lines().next().unwrap_or_default();
    let path = first.split(':').next().unwrap_or_default();
    let name = path.rfind('/').map_or(0, |at| at + 1);
    &first[name..]
}

fn many(room: f32) -> usize {
    (((room + GAP) / (DRAWN_CARD + GAP)) as usize).clamp(1, MOST_DRAWN)
}

fn rows(mut cards: Vec<Element<'_, Message>>, across: usize) -> Column<'_, Message> {
    let mut rows = Column::new().spacing(BETWEEN);
    while !cards.is_empty() {
        let rest = cards.split_off(across.min(cards.len()));
        let empty = (cards.len()..across).map(|_| space().width(Fill).into());
        let line = Row::with_children(cards).extend(empty);
        rows = rows.push(line.spacing(GAP));
        cards = rest;
    }
    rows
}

pub fn height(options: usize, room: f32) -> f32 {
    let across = fitting(room, CARD);
    let card = wide(room, across) * SHAPES.1 + NAME + BELOW;
    options.div_ceil(across) as f32 * (card + BETWEEN)
}
