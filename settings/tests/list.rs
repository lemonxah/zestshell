use futures_util::{FutureExt, StreamExt};
use iced::advanced::widget::{Operation, operation};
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
use serde_json::{Value as Json, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::fonts::Fonts;
use zestshell_settings::palette::Palette;
use zestshell_settings::view::view;
use zestshell_settings_protocol::{Description, Registration};

const SIZE: Size = Size::new(1040.0, 700.0);
const LAYOUTS: usize = 400;
const ICON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app.svg");

struct Window {
    app: App,
    cache: Option<Cache>,
    renderer: iced::Renderer,
    cursor: mouse::Cursor,
    size: Size,
}

fn description() -> Description {
    let layouts: Vec<Json> = (0..LAYOUTS)
        .map(|at| json!({"value": format!("l{at}"), "label": format!("Layout {at}")}))
        .chain([
            json!({"value": "ru", "label": "Russian"}),
            json!({"value": "us", "label": "English (US)"}),
        ])
        .collect();
    let clocks = json!([{"value": "24", "label": "17:04"}, {"value": "12", "label": "5:04 PM"}]);
    let text = json!({"protocol": 1, "pages": [{"title": "Keyboard and time", "groups": [
        {"title": "Keyboard", "fields": [
            {"id": "keyboard", "label": "Layout", "type": "choice", "value": "l200",
             "unset": "Chosen by the system", "options": layouts},
        ]},
        {"title": "Time", "fields": [
            {"id": "clock", "label": "Clock", "type": "choice", "value": "24", "options": clocks},
            {"id": "seconds", "label": "Seconds", "type": "toggle", "value": false},
        ]},
    ]}]});
    Description::read(text.to_string().as_bytes()).unwrap()
}

fn fonts() -> Description {
    let text = json!({"protocol": 1, "pages": [{"title": "Text", "groups": [{"title": "Fonts", "fields": [
        {"id": "bar", "label": "Bar", "type": "font", "value": "Missing,DejaVu Sans,sans-serif", "usual": "Family 07"},
        {"id": "apps", "label": "Apps", "type": "font", "sized": true, "value": "DejaVu Serif  10", "usual": "Family 07 12"},
        {"id": "code", "label": "Code", "type": "font", "fixed": true, "sized": true, "value": "DejaVu Sans Mono", "usual": ""},
        {"id": "seconds", "label": "Seconds", "type": "toggle", "value": false},
    ]}]}]});
    Description::read(text.to_string().as_bytes()).unwrap()
}

fn apps(pinned: &Json) -> Description {
    let options: Vec<Json> = (0..60)
        .map(|at| json!({"value": format!("app{at}"), "label": format!("App {at:02}"), "picture": if at % 7 == 6 { "/none.svg" } else { ICON }}))
        .chain([json!({"value": "firefox", "label": "Firefox"})])
        .collect();
    let text = json!({"protocol": 1, "pages": [{"title": "Bar", "groups": [
        {"title": "Size", "fields": [{"id": "seconds", "label": "Seconds", "type": "toggle", "value": false}]},
        {"title": "Pinned apps", "fields": [
            {"id": "pinned", "label": "Apps", "help": "In this order", "type": "list", "add": "Add an app",
             "value": pinned, "usual": ["app9"], "options": options},
        ]},
    ]}]});
    Description::read(text.to_string().as_bytes()).unwrap()
}

fn installed() -> Fonts {
    let many = (0..90).map(|at| format!("Family {at:02}\t\n"));
    let real = "DejaVu Sans\t\nDejaVu Serif\t\nDejaVu Sans Mono\t100\nFira Code\t100\n";
    Fonts::read(&many.chain([real.to_owned()]).collect::<String>())
}

impl Window {
    fn open() -> Self {
        Self::with(description())
    }

    fn with_fonts(fonts_there: Fonts) -> Self {
        let mut window = Self::with(fonts());
        drop(window.app.update(Message::Fonts(Arc::new(fonts_there))));
        window
    }

    fn with(description: Description) -> Self {
        let mut app = App::new(Palette::default(), None);
        let place = Registration {
            id: "login".into(),
            name: "Login screen".into(),
            bus: "org.example.login".into(),
            ..Default::default()
        };
        let listed = Listed {
            places: vec![place],
            mistakes: Vec::new(),
        };
        drop(app.update(Message::Listed(Ok(listed))));
        let described = Box::new(Ok(description));
        let shown = app.update(Message::Described(0, 1, described));
        let renderer = <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), None)
            .now_or_never()
            .flatten()
            .expect("a software renderer");
        let mut window = Self {
            app,
            cache: None,
            renderer,
            cursor: mouse::Cursor::Unavailable,
            size: SIZE,
        };
        window.run(shown);
        window
    }

    fn interface<T>(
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

    fn run(&mut self, task: Task<Message>) {
        let Some(mut actions) = task::into_stream(task) else {
            return;
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        while let Some(action) = runtime.block_on(actions.next()) {
            match action {
                Action::Widget(mut operation) => self.interface(|interface, renderer| {
                    interface.operate(renderer, operation.as_mut());
                }),
                Action::Output(message) => {
                    let task = self.app.update(message);
                    self.run(task);
                }
                _ => {}
            }
        }
    }

    fn send(&mut self, events: impl IntoIterator<Item = Event>) {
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

    fn press_at(&mut self, position: Point) {
        self.send([
            Event::Mouse(mouse::Event::CursorMoved { position }),
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
        ]);
    }

    fn scroll(&mut self, pixels: f32) {
        let delta = ScrollDelta::Pixels { x: 0.0, y: -pixels };
        self.send([Event::Mouse(mouse::Event::WheelScrolled { delta })]);
    }

    fn key(&mut self, key: Named) {
        self.send(tap_key(key, None).collect::<Vec<_>>());
    }

    fn write(&mut self, words: &str) {
        self.send(typewrite(words).collect::<Vec<_>>());
    }

    fn texts(&mut self) -> Vec<(String, Rectangle, bool)> {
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

    fn place(&mut self, label: &str) -> Rectangle {
        let texts = self.texts();
        let found = texts.iter().find(|(content, ..)| content == label);
        found.unwrap_or_else(|| panic!("{label} is not there")).1
    }

    fn field(&mut self, label: &str) -> Point {
        Point::new(840.0, self.place(label).center_y())
    }

    fn picture(&mut self, name: &str) -> RgbaImage {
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

fn changed(one: &RgbaImage, other: &RgbaImage) -> Rectangle<u32> {
    let places: Vec<_> = one
        .enumerate_pixels()
        .filter(|(x, y, pixel)| other.get_pixel(*x, *y) != *pixel)
        .map(|(x, y, _)| (x, y))
        .collect();
    let least = |part: fn(&(u32, u32)) -> u32| places.iter().map(part).min().unwrap_or(0);
    let most = |part: fn(&(u32, u32)) -> u32| places.iter().map(part).max().unwrap_or(0);
    let (left, top) = (least(|at| at.0), least(|at| at.1));
    Rectangle {
        x: left,
        y: top,
        width: most(|at| at.0) - left,
        height: most(|at| at.1) - top,
    }
}

#[test]
fn a_scrolled_list_is_drawn_inside_its_edges() {
    let mut window = Window::open();
    let closed = window.picture("list-closed");
    let field = window.field("Layout");
    window.press_at(field);
    let below = Point::new(field.x, field.y + 180.0);
    window.send([Event::Mouse(mouse::Event::CursorMoved { position: below })]);
    let edges = changed(&closed, &window.picture("list-open"));
    assert!(edges.height > 200, "{edges:?}");
    for pixels in [10.0, 13.0, 18.0, 25.0] {
        window.scroll(pixels);
        let now = changed(&closed, &window.picture(&format!("list-scrolled-{pixels}")));
        assert!(
            now.y >= edges.y && now.y + now.height <= edges.y + edges.height,
            "{now:?} is not inside {edges:?}"
        );
    }
}

fn changes(window: &Window) -> Json {
    json!(window.app.section().unwrap().open().unwrap().changes)
}

fn is_open(window: &Window) -> bool {
    window.app.section().unwrap().open().unwrap().list.is_some()
}

#[test]
fn a_long_list_is_searched_and_chosen_with_the_keys() {
    let mut window = Window::open();
    let field = window.field("Layout");
    window.press_at(field);
    window.write("russ");
    assert!(
        !window
            .texts()
            .iter()
            .any(|(words, ..)| words == "Layout 196")
    );
    window.picture("list-searched");
    window.key(Named::Enter);
    assert!(!is_open(&window));
    assert_eq!(changes(&window), json!({"keyboard": "ru"}));
    window.press_at(field);
    window.write("nothing like this");
    window.picture("list-nothing");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"keyboard": "ru"}));
    window.press_at(field);
    window.key(Named::ArrowDown);
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"keyboard": "us"}));
}

#[test]
fn the_chosen_line_is_in_view_and_a_line_is_chosen_with_the_mouse() {
    let mut window = Window::open();
    let field = window.field("Layout");
    window.press_at(field);
    let texts = window.texts();
    let seen = |label: &str| {
        let found = texts.iter().find(|(words, ..)| words == label);
        found.is_some_and(|(_, _, seen)| *seen)
    };
    assert!(seen("Layout 199") && seen("Layout 201"));
    assert!(!seen("Layout 150") && !seen("Layout 250"));
    let mut operation = Selector::find_all(|candidate: Candidate<'_>| match candidate {
        Candidate::Text {
            content: "Layout 202",
            visible_bounds,
            ..
        } => visible_bounds,
        _ => None,
    });
    window.interface(|interface, renderer| {
        interface.operate(renderer, &mut operation::black_box(&mut operation));
    });
    let operation::Outcome::Some(found) = Operation::finish(&operation) else {
        panic!("Layout 202 is not there");
    };
    window.press_at(found[0].center());
    assert!(!is_open(&window));
    assert_eq!(changes(&window), json!({"keyboard": "l202"}));
}

#[test]
fn a_list_closes_without_a_change() {
    let mut window = Window::open();
    let field = window.field("Layout");
    let seconds = window.field("Seconds");
    window.press_at(field);
    window.key(Named::Escape);
    assert!(!is_open(&window));
    window.press_at(field);
    assert!(is_open(&window));
    window.press_at(Point::new(seconds.x - 400.0, seconds.y));
    assert!(!is_open(&window));
    window.press_at(field);
    window.press_at(field);
    assert!(!is_open(&window));
    assert_eq!(changes(&window), json!({}));
}

#[test]
fn nothing_moves_when_a_list_opens() {
    let mut window = Window::open();
    let labels = [
        "Keyboard", "Layout", "Time", "Seconds", "Discard", "Apply", "17:04",
    ];
    let usual = labels.map(|label| window.place(label));
    for label in ["Layout", "Clock"] {
        let field = window.field(label);
        window.press_at(field);
        assert!(is_open(&window));
        assert_eq!(labels.map(|label| window.place(label)), usual, "{label}");
        window.key(Named::Escape);
    }
}

#[test]
fn a_list_without_room_below_opens_above() {
    let mut window = Window::open();
    window.size = Size::new(1040.0, 330.0);
    let field = window.field("Clock");
    let closed = window.picture("list-low-closed");
    window.press_at(field);
    assert!(is_open(&window));
    let edges = changed(&closed, &window.picture("list-low-open"));
    assert!(edges.height > 60, "{edges:?}");
    assert!(edges.y + edges.height <= window.size.height as u32);
    assert!((edges.y as f32) < field.y - 30.0, "{edges:?}");
}

fn seen(window: &mut Window, label: &str) -> Vec<Rectangle> {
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

fn press(window: &mut Window, label: &str, at: usize) {
    let place = seen(window, label);
    let place = place.get(at).unwrap_or_else(|| panic!("no {label} {at}"));
    window.press_at(place.center());
}

#[test]
fn a_font_is_searched_and_chosen() {
    let mut window = Window::with_fonts(installed());
    assert_eq!(seen(&mut window, "DejaVu Sans").len(), 1);
    let field = window.field("Bar");
    window.press_at(field);
    window.picture("fonts-open");
    assert_eq!(seen(&mut window, "DejaVu Sans").len(), 2);
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({}));
    window.press_at(field);
    window.write("fira");
    window.picture("fonts-searched");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"bar": "Fira Code"}));
    window.press_at(field);
    window.write("family 07");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"bar": null}));
}

#[test]
fn the_size_of_a_font_is_kept_and_changed() {
    let mut window = Window::with_fonts(installed());
    let field = window.field("Apps");
    window.press_at(field);
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({}));
    window.press_at(field);
    window.write("fira");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"apps": "Fira Code 10"}));
    let size = seen(&mut window, "10")[0].center();
    window.press_at(size);
    window.key(Named::End);
    window.key(Named::Backspace);
    window.key(Named::Backspace);
    let open = window.app.section().unwrap().open().unwrap();
    assert!(!open.can_apply());
    window.write("1x3");
    assert_eq!(changes(&window), json!({"apps": "Fira Code 13"}));
    let open = window.app.section().unwrap().open().unwrap();
    assert!(open.can_apply());
    window.picture("fonts-size");
}

#[test]
fn only_fonts_with_a_fixed_width_are_offered() {
    let mut window = Window::with_fonts(installed());
    let field = window.field("Code");
    window.press_at(field);
    assert_eq!(seen(&mut window, "Fira Code").len(), 1);
    assert_eq!(seen(&mut window, "Family 00").len(), 0);
    window.key(Named::ArrowDown);
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"code": "Fira Code 11"}));
}

#[test]
fn a_font_can_be_left_to_the_program() {
    let field = json!({"id": "code", "label": "Code", "type": "font", "fixed": true,
        "unset": "Chosen by each program", "value": null, "usual": null});
    let text =
        json!({"protocol": 1, "pages": [{"title": "Text", "groups": [{"fields": [field]}]}]});
    let description = Description::read(text.to_string().as_bytes()).unwrap();
    let mut window = Window::with(description);
    assert_eq!(seen(&mut window, "Chosen by each program").len(), 1);
    drop(window.app.update(Message::Fonts(Arc::new(installed()))));
    let field = window.field("Code");
    window.press_at(field);
    assert_eq!(seen(&mut window, "Chosen by each program").len(), 2);
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({}));
    window.press_at(field);
    window.write("fira");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"code": "Fira Code"}));
    window.press_at(field);
    window.write("chosen");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({}));
}

#[test]
fn only_the_lines_in_view_are_built() {
    let mut window = Window::with_fonts(installed());
    let field = window.field("Bar");
    window.press_at(field);
    let built = |window: &mut Window| {
        let texts = window.texts();
        let families = texts.iter().filter(|(words, ..)| words.starts_with("Fa"));
        families
            .map(|(words, ..)| words.clone())
            .collect::<Vec<_>>()
    };
    assert!(built(&mut window).len() < 20);
    window.send([Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(field.x, field.y + 180.0),
    })]);
    for _ in 0..30 {
        window.scroll(200.0);
    }
    window.picture("fonts-scrolled");
    let last = built(&mut window);
    assert!(
        last.len() < 20 && last.contains(&"Family 89".to_owned()),
        "{last:?}"
    );
    let label = seen(&mut window, "Family 88")[0].center();
    window.press_at(label);
    assert_eq!(changes(&window), json!({"bar": "Family 88"}));
}

#[test]
fn nothing_moves_when_a_font_is_chosen() {
    let mut window = Window::with_fonts(installed());
    let labels = ["Bar", "Apps", "Code", "Seconds", "Discard", "Apply"];
    let usual = labels.map(|label| window.place(label));
    for label in ["Bar", "Apps", "Code"] {
        let field = window.field(label);
        window.press_at(field);
        assert_eq!(labels.map(|label| window.place(label)), usual, "{label}");
        window.write("fira");
        window.key(Named::Enter);
        assert_eq!(labels.map(|label| window.place(label)), usual, "{label}");
    }
}

#[test]
fn a_missing_list_of_fonts_is_told() {
    let problem = Fonts {
        problem: Some("fc-list: not there".into()),
        ..Fonts::default()
    };
    let mut window = Window::with_fonts(problem);
    let field = window.field("Bar");
    window.press_at(field);
    window.place("fc-list: not there");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({}));
}

#[test]
fn apps_are_added_swapped_moved_and_removed() {
    let mut window = Window::with(apps(&json!(["app1", "app2"])));
    window.picture("apps-closed");
    press(&mut window, "Add an app", 0);
    assert!(seen(&mut window, "App 03").len() == 1 && seen(&mut window, "App 01").len() == 1);
    window.write("fire");
    window.picture("apps-add");
    window.key(Named::Enter);
    assert_eq!(
        changes(&window),
        json!({"pinned": ["app1", "app2", "firefox"]})
    );
    press(&mut window, "App 02", 0);
    window.picture("apps-swap");
    window.write("app 05");
    window.key(Named::Enter);
    assert_eq!(
        changes(&window),
        json!({"pinned": ["app1", "app5", "firefox"]})
    );
    press(&mut window, "Up", 2);
    assert_eq!(
        changes(&window),
        json!({"pinned": ["app1", "firefox", "app5"]})
    );
    press(&mut window, "Down", 0);
    assert_eq!(
        changes(&window),
        json!({"pinned": ["firefox", "app1", "app5"]})
    );
    press(&mut window, "Up", 0);
    press(&mut window, "Down", 2);
    assert_eq!(
        changes(&window),
        json!({"pinned": ["firefox", "app1", "app5"]})
    );
    press(&mut window, "Remove", 1);
    window.picture("apps-changed");
    assert_eq!(changes(&window), json!({"pinned": ["firefox", "app5"]}));
    press(&mut window, "Remove", 0);
    press(&mut window, "Remove", 0);
    assert_eq!(changes(&window), json!({"pinned": []}));
    window.place("The list is empty");
}

#[test]
fn an_open_app_line_closes_without_a_change() {
    let mut window = Window::with(apps(&json!(["app1", "app2"])));
    press(&mut window, "App 01", 0);
    assert!(is_open(&window));
    window.key(Named::Enter);
    assert!(!is_open(&window));
    press(&mut window, "App 01", 0);
    window.key(Named::Escape);
    assert_eq!(changes(&window), json!({}));
}

#[test]
fn a_longer_list_moves_nothing_above_it() {
    let mut window = Window::with(apps(&json!(["app1"])));
    let labels = [
        "Seconds",
        "Apps",
        "Add an app",
        "App 01",
        "Discard",
        "Apply",
    ];
    let usual = labels.map(|label| window.place(label));
    press(&mut window, "Add an app", 0);
    assert_eq!(labels.map(|label| window.place(label)), usual);
    window.write("firefox");
    window.key(Named::Enter);
    assert_eq!(labels.map(|label| window.place(label)), usual);
}

#[test]
fn the_icon_of_the_usual_app_is_drawn_after_a_reset() {
    let mut window = Window::with(apps(&json!(["app6"])));
    press(&mut window, "Reset", 0);
    assert_eq!(changes(&window), json!({"pinned": null}));
    let place = seen(&mut window, "App 09")[0];
    let picture = window.picture("apps-reset");
    let pixel = picture.get_pixel(place.x as u32 - 28, place.center_y() as u32);
    assert_eq!(pixel.0[..3], [0xe0, 0x6a, 0x2c]);
}

#[test]
fn an_icon_is_drawn_and_a_missing_icon_keeps_its_room() {
    let mut window = Window::with(apps(&json!(["app1", "app6"])));
    let places = ["App 01", "App 06"].map(|label| seen(&mut window, label)[0]);
    assert!(places.iter().all(|place| place.x == places[0].x));
    let picture = window.picture("apps-icons");
    let colour = |place: Rectangle| {
        let at = (place.x as u32 - 28, place.center_y() as u32);
        picture.get_pixel(at.0, at.1).0[..3].to_owned()
    };
    assert_eq!(colour(places[0]), [0xe0, 0x6a, 0x2c]);
    assert_ne!(colour(places[1]), [0xe0, 0x6a, 0x2c]);
}
