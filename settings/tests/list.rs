mod window;

use iced::advanced::widget::{Operation, operation};
use iced::keyboard::key::Named;
use iced::mouse;
use iced::{Event, Point, Rectangle, Size};
use iced_test::selector::{Candidate, Selector};
use image::RgbaImage;
use serde_json::{Value as Json, json};
use std::sync::Arc;
use window::{Window, differences, press, press_id, seen};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::fonts::Fonts;
use zestshell_settings::palette::Palette;
use zestshell_settings_protocol::{Description, Registration};

const SIZE: Size = Size::new(1040.0, 700.0);
const LAYOUTS: usize = 400;
const ICON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/app.svg");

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

fn open() -> Window {
    with(description())
}

fn with_fonts(fonts_there: Fonts) -> Window {
    let mut window = with(fonts());
    drop(window.app.update(Message::Fonts(Arc::new(fonts_there))));
    window
}

fn with(description: Description) -> Window {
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
    let mut window = Window::of(app, SIZE);
    window.run(shown);
    window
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
    let mut window = open();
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
    differences(&window.app)
}

fn waiting(window: &Window) -> Json {
    json!(window.app.section().unwrap().open().unwrap().changes)
}

fn is_open(window: &Window) -> bool {
    window.app.section().unwrap().open().unwrap().list.is_some()
}

#[test]
fn a_long_list_is_searched_and_chosen_with_the_keys() {
    let mut window = open();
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
    let mut window = open();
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
    let mut window = open();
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
    let mut window = open();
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
    let mut window = open();
    window.size = Size::new(1040.0, 260.0);
    let field = window.field("Clock");
    let closed = window.picture("list-low-closed");
    window.press_at(field);
    assert!(is_open(&window));
    let edges = changed(&closed, &window.picture("list-low-open"));
    assert!(edges.height > 60, "{edges:?}");
    assert!(edges.y + edges.height <= window.size.height as u32);
    assert!((edges.y as f32) < field.y - 30.0, "{edges:?}");
}

#[test]
fn a_font_is_searched_and_chosen() {
    let mut window = with_fonts(installed());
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
    assert_eq!(waiting(&window), json!({"bar": null}));
}

#[test]
fn the_size_of_a_font_is_kept_and_changed() {
    let mut window = with_fonts(installed());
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
    let mut window = with_fonts(installed());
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
    let mut window = with(description);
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
    let mut window = with_fonts(installed());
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
    let mut window = with_fonts(installed());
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
    let mut window = with_fonts(problem);
    let field = window.field("Bar");
    window.press_at(field);
    window.place("fc-list: not there");
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({}));
}

#[test]
fn apps_are_added_swapped_moved_and_removed() {
    let mut window = with(apps(&json!(["app1", "app2"])));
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
    press_id(&mut window, "field pinned/item 2 up");
    assert_eq!(
        changes(&window),
        json!({"pinned": ["app1", "firefox", "app5"]})
    );
    press_id(&mut window, "field pinned/item 0 down");
    assert_eq!(
        changes(&window),
        json!({"pinned": ["firefox", "app1", "app5"]})
    );
    press_id(&mut window, "field pinned/item 0 up");
    press_id(&mut window, "field pinned/item 2 down");
    assert_eq!(
        changes(&window),
        json!({"pinned": ["firefox", "app1", "app5"]})
    );
    press_id(&mut window, "field pinned/item 1 remove");
    window.picture("apps-changed");
    assert_eq!(changes(&window), json!({"pinned": ["firefox", "app5"]}));
    press_id(&mut window, "field pinned/item 0 remove");
    press_id(&mut window, "field pinned/item 0 remove");
    assert_eq!(changes(&window), json!({"pinned": []}));
    window.place("The list is empty");
    let open = window.app.section().unwrap().open().unwrap();
    assert!(open.changes.is_empty());
    press_id(&mut window, "undo");
    assert_eq!(changes(&window), json!({"pinned": ["app5"]}));
}

#[test]
fn a_refused_list_is_as_it_was() {
    let mut window = with(apps(&json!(["app1", "app2"])));
    let labels = ["Seconds", "Apps", "App 01", "Add an app", "Undo"];
    let usual = labels.map(|label| window.place(label));
    let drop_it =
        |app: &mut App, slot: usize| drop(app.update(Message::Drop("pinned".into(), slot)));
    drop_it(&mut window.app, 1);
    drop_it(&mut window.app, 0);
    assert_eq!(changes(&window), json!({"pinned": []}));
    let answer =
        |turn: u64, done: Result<(), String>| Message::Used(0, turn, vec!["pinned".into()], done);
    drop(window.app.update(answer(1, Err("too late".into()))));
    assert_eq!(changes(&window), json!({"pinned": []}));
    drop(window.app.update(answer(2, Err("the disk is full".into()))));
    assert_eq!(changes(&window), json!({}));
    window.place("the disk is full");
    assert!(!window.app.section().unwrap().can_undo());
    assert_eq!(labels.map(|label| window.place(label)), usual);
}

#[test]
fn an_open_app_line_closes_without_a_change() {
    let mut window = with(apps(&json!(["app1", "app2"])));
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
    let mut window = with(apps(&json!(["app1"])));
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
    let mut window = with(apps(&json!(["app6"])));
    press_id(&mut window, "field pinned/reset");
    assert_eq!(changes(&window), json!({"pinned": ["app9"]}));
    let place = seen(&mut window, "App 09")[0];
    let picture = window.picture("apps-reset");
    let pixel = picture.get_pixel(place.x as u32 - 28, place.center_y() as u32);
    assert_eq!(pixel.0[..3], [0xe0, 0x6a, 0x2c]);
}

#[test]
fn an_icon_is_drawn_and_a_missing_icon_keeps_its_room() {
    let mut window = with(apps(&json!(["app1", "app6"])));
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
