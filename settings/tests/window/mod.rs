#![allow(dead_code)]

use futures_util::{FutureExt, StreamExt};
use iced::advanced::widget::{Id, Operation, operation};
use iced::keyboard::key::Named;
use iced::mouse::{self, Button, ScrollDelta};
use iced::{Color, Event, Point, Rectangle, Size, Task, window};
use iced_test::core::renderer::{Headless, Style};
use iced_test::core::{Font, Pixels, clipboard};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use iced_test::runtime::{Action, task};
use iced_test::selector::{Candidate, Selector};
use iced_test::simulator::{tap_key, typewrite};
use image::RgbaImage;
use serde_json::Value as Json;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use zestshell_settings::app::{App, Message};
use zestshell_settings::view::view;

const PATIENCE: Duration = Duration::from_secs(20);

pub struct Window {
    pub app: App,
    cache: Option<Cache>,
    renderer: iced::Renderer,
    cursor: mouse::Cursor,
    pub size: Size,
    pub patience: Duration,
}

impl Window {
    pub fn of(app: App, size: Size) -> Self {
        let renderer = <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), None)
            .now_or_never()
            .flatten()
            .expect("a software renderer");
        Self {
            app,
            cache: None,
            renderer,
            cursor: mouse::Cursor::Unavailable,
            size,
            patience: PATIENCE,
        }
    }

    pub fn interface<T>(
        &mut self,
        work: impl FnOnce(
            &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
            &mut iced::Renderer,
        ) -> T,
    ) -> T {
        let cache = self.cache.take().unwrap_or_default();
        let mut interface =
            UserInterface::build(view(&self.app), self.size, cache, &mut self.renderer);
        let result = work(&mut interface, &mut self.renderer);
        self.cache = Some(interface.into_cache());
        result
    }

    pub fn run(&mut self, task: Task<Message>) {
        let Some(mut actions) = task::into_stream(task) else {
            return;
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let patience = self.patience;
        let mut next =
            || runtime.block_on(async { tokio::time::timeout(patience, actions.next()).await });
        while let Ok(Some(action)) = next() {
            match action {
                Action::Output(Message::Described(..)) => {}
                Action::Output(Message::Used(at, turn, ids, _)) => {
                    drop(self.app.update(Message::Used(at, turn, ids, Ok(()))));
                }
                Action::Widget(operation) => self.interface(|interface, renderer| {
                    let mut next = Some(operation);
                    while let Some(mut operation) = next.take() {
                        interface.operate(renderer, operation.as_mut());
                        if let operation::Outcome::Chain(chained) = operation.finish() {
                            next = Some(chained);
                        }
                    }
                }),
                Action::Output(message) => {
                    let task = self.app.update(message);
                    self.run(task);
                }
                _ => {}
            }
        }
    }

    pub fn send(&mut self, events: impl IntoIterator<Item = Event>) {
        for event in events {
            if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let cursor = self.cursor;
            let mut messages = Vec::new();
            self.interface(|interface, renderer| {
                let _ = interface.update(
                    &[event],
                    cursor,
                    renderer,
                    &mut clipboard::Null,
                    &mut messages,
                );
            });
            for message in messages {
                let task = self.app.update(message);
                self.run(task);
            }
        }
    }

    pub fn press_at(&mut self, position: Point) {
        self.send([
            Event::Mouse(mouse::Event::CursorMoved { position }),
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
        ]);
    }

    pub fn scroll(&mut self, pixels: f32) {
        let delta = ScrollDelta::Pixels { x: 0.0, y: -pixels };
        self.send([Event::Mouse(mouse::Event::WheelScrolled { delta })]);
    }

    pub fn key(&mut self, key: Named) {
        self.send(tap_key(key, None).collect::<Vec<_>>());
    }

    pub fn write(&mut self, words: &str) {
        self.send(typewrite(words).collect::<Vec<_>>());
    }

    pub fn texts(&mut self) -> Vec<(String, Rectangle, bool)> {
        let mut operation = Selector::find_all(|candidate: Candidate<'_>| match candidate {
            Candidate::Text {
                content,
                bounds,
                visible_bounds,
                ..
            } => Some((content.to_owned(), bounds, visible_bounds.is_some())),
            _ => None,
        });
        self.interface(|interface, renderer| {
            interface.operate(renderer, &mut operation::black_box(&mut operation));
        });
        match Operation::finish(&operation) {
            operation::Outcome::Some(found) => found,
            _ => Vec::new(),
        }
    }

    pub fn place(&mut self, label: &str) -> Rectangle {
        let texts = self.texts();
        let found = texts.iter().find(|(content, ..)| content == label);
        found.unwrap_or_else(|| panic!("{label} is not there")).1
    }

    pub fn field(&mut self, label: &str) -> Point {
        let label = self.place(label);
        Point::new(label.x + 120.0, label.y + label.height + 24.0)
    }

    pub fn picture(&mut self, name: &str) -> RgbaImage {
        let (size, cursor) = (self.size, self.cursor);
        let theme = self.app.palette.theme();
        let pixels = self.interface(|interface, renderer| {
            let redraw = Event::Window(window::Event::RedrawRequested(Instant::now()));
            let _ = interface.update(
                &[redraw],
                cursor,
                renderer,
                &mut clipboard::Null,
                &mut Vec::new(),
            );
            let style = Style {
                text_color: Color::WHITE,
            };
            interface.draw(renderer, &theme, &style, cursor);
            let mut quads = renderer.layers().iter().flat_map(|layer| &layer.quads);
            assert!(
                quads.all(|(quad, _)| quad.shadow.color.a == 0.0),
                "{name}: the shadow of a quad is not cleared when it moves, use shadow::cast"
            );
            let whole = Size::new(size.width as u32, size.height as u32);
            renderer.screenshot(whole, 1.0, Color::BLACK)
        });
        let picture = RgbaImage::from_raw(size.width as u32, size.height as u32, pixels).unwrap();
        if let Some(folder) = std::env::var_os("PICTURES") {
            let file = PathBuf::from(folder).join(format!("{name}.png"));
            picture.save(file).unwrap();
        }
        picture
    }
}

pub fn seen(window: &mut Window, label: &str) -> Vec<Rectangle> {
    let mut operation = Selector::find_all(|candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content,
            visible_bounds,
            ..
        } => Some((content.to_owned(), visible_bounds?)),
        Candidate::TextInput {
            state,
            visible_bounds,
            ..
        } => Some((state.text().to_owned(), visible_bounds?)),
        _ => None,
    });
    window.interface(|interface, renderer| {
        interface.operate(renderer, &mut operation::black_box(&mut operation));
    });
    let operation::Outcome::Some(found) = Operation::finish(&operation) else {
        return Vec::new();
    };
    let found = found.into_iter().filter(|(words, _)| words == label);
    found.map(|(_, bounds)| bounds).collect()
}

pub fn press_last(window: &mut Window, label: &str) {
    let last = seen(window, label).len() - 1;
    press(window, label, last);
}

pub fn press(window: &mut Window, label: &str, at: usize) {
    let place = seen(window, label);
    let place = place.get(at).unwrap_or_else(|| panic!("no {label} {at}"));
    window.press_at(place.center());
}

pub fn spots(window: &mut Window) -> Vec<(Id, Rectangle, Option<Rectangle>)> {
    let mut operation = Selector::find_all(|candidate: Candidate<'_>| match candidate {
        Candidate::Container {
            id: Some(id),
            bounds,
            visible_bounds,
        } => Some((id.clone(), bounds, visible_bounds)),
        _ => None,
    });
    window.interface(|interface, renderer| {
        interface.operate(renderer, &mut operation::black_box(&mut operation));
    });
    match Operation::finish(&operation) {
        operation::Outcome::Some(found) => found,
        _ => Vec::new(),
    }
}

pub fn spot(window: &mut Window, id: &str) -> Rectangle {
    let wanted = Id::from(id.to_owned());
    let spots = spots(window);
    let spot = spots.iter().find(|(id, ..)| *id == wanted);
    let spot = spot.and_then(|(.., seen)| *seen);
    spot.unwrap_or_else(|| panic!("{id} is not on the screen"))
}

pub fn differences(app: &App) -> Json {
    let open = app.section().unwrap().open().unwrap();
    let fields = open.description.fields().map(|(_, field)| field);
    let shown = fields.map(|field| (&field.id, open.value(field), &field.value));
    let others = shown.filter(|(_, now, before)| now != before);
    others
        .map(|(id, now, _)| (id.clone(), now.clone()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

pub fn press_id(window: &mut Window, id: &str) {
    let place = spot(window, id);
    window.press_at(place.center());
}
