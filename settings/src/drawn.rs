use crate::app::{App, Message, Open, State};
use crate::bus;
use crate::outline::{of_field, stop};
use crate::page::{Look, small};
use crate::style;
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Clipboard, Shell, renderer};
use iced::widget::image::Handle;
use iced::widget::{Row, column, container, row, text, toggler};
use iced::{Center, Element, Event, Fill, Length, Rectangle, Renderer, Size, Task, Theme};
use iced::{mouse, window};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use zestshell_common::tr;
use zestshell_settings_protocol::{
    Changes, Description, Draw, Drawn, Field, Kind, Live, Registration,
};

pub const HIGH: f32 = 250.0;
const EDGE: f32 = 16.0;
const TIP: f32 = 12.0;
const TWO_LINES: f32 = 32.0;
const SWITCH: f32 = 18.0;

pub type Slot = (String, Option<String>);

#[derive(Debug, Clone, PartialEq)]
struct Asked {
    size: Size,
    scale: f32,
    changes: Changes,
    turn: u64,
}

#[derive(Debug, Clone, Default)]
struct Place {
    size: Option<Size>,
    asked: Option<Asked>,
    is_busy: bool,
    path: PathBuf,
    handle: Option<Handle>,
    problem: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Base {
    values: Changes,
    usual: Changes,
}

#[derive(Debug, Clone, Default)]
pub struct Pictures {
    places: BTreeMap<Slot, Place>,
    bases: BTreeMap<String, Base>,
    turn: u64,
}

#[derive(Debug, Clone)]
pub struct Shown {
    drawn: Drawn,
    handle: Option<Handle>,
}

struct Canvas {
    slot: Slot,
    known: Option<Size>,
    handle: Option<Handle>,
    high: f32,
}

impl Widget<Message, Theme, Renderer> for Canvas {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(self.high))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(limits.max().width, self.high))
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let is_drawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if is_drawn && self.known != Some(bounds.size()) && bounds.intersects(viewport) {
            shell.publish(Message::Want(self.slot.clone(), bounds.size()));
        }
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        if let Some(handle) = &self.handle {
            let bounds = layout.bounds();
            let picture = image::Image {
                snap: true,
                ..image::Image::new(handle.clone())
            };
            renderer.draw_image(picture, bounds, bounds);
        }
    }
}

impl Pictures {
    pub fn want(&mut self, slot: Slot, size: Size) {
        self.places.entry(slot).or_default().size = Some(size);
    }

    pub fn carried(&self, is_changed: bool) -> Self {
        Self {
            turn: self.turn + 1,
            bases: if is_changed {
                self.bases.clone()
            } else {
                BTreeMap::new()
            },
            ..self.clone()
        }
    }

    pub fn put_bases(&self, description: &mut Description) {
        for base in self.bases.values() {
            base.put(description);
        }
    }

    pub fn follows<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a String> + use<'a> {
        let base = self.bases.get(id).into_iter();
        base.flat_map(|base| base.values.keys())
    }

    pub fn problem(&self, slot: &Slot) -> Option<&str> {
        self.places.get(slot)?.problem.as_deref()
    }
}

impl Base {
    fn put(&self, description: &mut Description) {
        for (id, value) in &self.values {
            if let Some(field) = description.field_mut(id) {
                field.value.clone_from(value);
            }
        }
        for (id, value) in &self.usual {
            if let Some(field) = description.field_mut(id) {
                field.usual.clone_from(value);
            }
        }
    }
}

fn read(path: &Path) -> Result<Handle, String> {
    let picture = ::image::open(path).map_err(|error| error.to_string())?;
    let picture = picture.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok(Handle::from_rgba(width, height, picture.into_raw()))
}

async fn draw(place: Registration, draw: Draw, before: PathBuf) -> Result<Shown, String> {
    let drawn = bus::draw_in_place(&place, draw).await?;
    if drawn.picture == before {
        return Ok(Shown {
            drawn,
            handle: None,
        });
    }
    let path = drawn.picture.clone();
    let read = tokio::task::spawn_blocking(move || read(&path)).await;
    Ok(Shown {
        drawn,
        handle: Some(read.map_err(|error| error.to_string())??),
    })
}

fn titles(option: Option<&String>) -> Vec<String> {
    let programs = [tr!("Files"), tr!("Terminal")];
    let windows = [tr!("Window with focus"), tr!("Window without focus")];
    let own = option.is_none().then_some(windows).into_iter().flatten();
    own.chain(programs).map(str::to_owned).collect()
}

impl Open {
    fn asks(&self, scale: f32) -> Asked {
        let mut changes = self.wanted();
        changes.retain(|id, _| {
            let field = self.description.field(id);
            field.is_some_and(|field| !self.is_wrong(field))
        });
        Asked {
            size: Size::ZERO,
            scale,
            changes,
            turn: self.pictures.turn,
        }
    }

    pub(crate) fn show(&mut self, slot: &Slot, shown: Result<Shown, String>) {
        let Some(place) = self.pictures.places.get_mut(slot) else {
            return;
        };
        place.is_busy = false;
        let shown = match shown {
            Ok(shown) => shown,
            Err(error) => {
                place.problem = Some(error);
                return;
            }
        };
        place.problem = shown.drawn.problem;
        if shown.handle.is_some() {
            place.handle = shown.handle;
            place.path = shown.drawn.picture;
        }
        let field = self.description.field(&slot.0);
        let chosen = field.and_then(|field| self.value(field).as_str());
        let has_values = !shown.drawn.values.is_empty();
        if slot.1.is_none() || has_values && slot.1.as_deref() == chosen {
            let base = Base {
                values: shown.drawn.values,
                usual: shown.drawn.usual,
            };
            base.put(&mut self.description);
            self.pictures.bases.insert(slot.0.clone(), base);
        }
    }
}

impl App {
    pub(crate) fn draw(&mut self) -> Task<Message> {
        let (at, scale) = (self.chosen, self.scale.unwrap_or(1.0));
        let (Some(place), Some(section)) = (self.places.get(at), self.sections.get_mut(&at)) else {
            return Task::none();
        };
        let page = section.page;
        let (false, State::Open(open)) = (section.saving, &mut section.state) else {
            return Task::none();
        };
        if open.pictures.places.is_empty() {
            return Task::none();
        }
        let page = open.description.pages.get(page);
        let is_here = |id: &str| page.is_some_and(|page| page.fields().any(|one| one.id == id));
        let here: Vec<Slot> = open.pictures.places.keys().cloned().collect();
        let here: Vec<Slot> = here.into_iter().filter(|(id, _)| is_here(id)).collect();
        let asks = open.asks(scale);
        let mut tasks = Vec::new();
        for slot in here {
            let Some(own) = open.pictures.places.get_mut(&slot) else {
                continue;
            };
            let Some(size) = own.size.filter(|_| !own.is_busy) else {
                continue;
            };
            let asked = Asked {
                size,
                ..asks.clone()
            };
            if own.asked.as_ref() == Some(&asked) {
                continue;
            }
            let question = Draw {
                id: slot.0.clone(),
                option: slot.1.clone(),
                width: size.width.into(),
                height: size.height.into(),
                scale: scale.into(),
                changes: asked.changes.clone(),
                titles: titles(slot.1.as_ref()),
            };
            own.asked = Some(asked);
            own.is_busy = true;
            let work = draw(place.clone(), question, own.path.clone());
            tasks.push(Task::perform(work, move |shown| {
                Message::Drawn(at, slot.clone(), Box::new(shown))
            }));
        }
        Task::batch(tasks)
    }
}

impl<'a> Look<'a> {
    pub fn canvas(&self, slot: Slot, high: f32) -> Element<'a, Message> {
        let place = self.open.pictures.places.get(&slot);
        let palette = self.palette;
        let canvas = Element::new(Canvas {
            known: place.and_then(|place| place.size),
            handle: place.and_then(|place| place.handle.clone()),
            slot,
            high,
        });
        let canvas = container(canvas).width(Fill).height(high);
        let canvas = canvas.style(move |_| style::plain(palette.background, palette.text));
        canvas.into()
    }

    fn effect_switch(&self, field: &'a Field, id: &str) -> Option<Element<'a, Message>> {
        let target = self.open.description.field(id)?;
        let is_on = self.open.value(target).as_bool().unwrap_or(false);
        let can = self.is_free && self.open.is_usable(target);
        let palette = self.palette;
        let own = target.id.clone();
        let set = move |on: bool| Message::Set(own.clone(), on.into());
        let switch = toggler(is_on)
            .on_toggle_maybe(can.then_some(set))
            .size(SWITCH)
            .style(style::switch(palette));
        let switch = stop(of_field(&field.id, &format!("switch {id}")), switch);
        let name = text(target.label.as_str()).size(13).color(palette.text);
        let name = name.wrapping(text::Wrapping::None);
        Some(row![switch, name].spacing(8).align_y(Center).into())
    }

    pub fn drawn_windows(&self, field: &'a Field, live: &'a Live) -> Element<'a, Message> {
        let palette = self.palette;
        let slot = (field.id.clone(), None);
        let problem = self.open.pictures.problem(&slot);
        let (words, colour) = match problem {
            Some(problem) => (problem, palette.danger),
            None => (live.tip.as_deref().unwrap_or_default(), palette.muted),
        };
        let words = small(words, &palette).size(TIP).color(colour);
        let words = container(words).height(TWO_LINES).width(Fill).clip(true);
        let shown = stop(of_field(&field.id, "preview"), self.canvas(slot, HIGH));
        let switches = live.switches.iter();
        let switches = switches.filter_map(|id| self.effect_switch(field, id));
        let switches = Row::with_children(switches).spacing(24).wrap();
        let switches = switches.vertical_spacing(10);
        container(column![shown, switches, words].spacing(12))
            .width(Fill)
            .padding(EDGE)
            .style(move |_| style::desk(&palette))
            .into()
    }
}

pub fn switches<'a>(open: &'a Open, field: &'a Field) -> impl Iterator<Item = &'a Field> {
    let live = match &field.kind {
        Kind::Windows { live } if field.drawn => live.switches.as_slice(),
        _ => &[],
    };
    live.iter().filter_map(|id| open.description.field(id))
}
