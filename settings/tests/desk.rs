mod window;

use iced::keyboard::key::Named;
use iced::mouse::{self, Button, Cursor};
use iced::window::RedrawRequest;
use iced::{Event, Point, Rectangle, Size, Vector};
use iced_test::core::clipboard;
use iced_test::core::widget::Id;
use iced_test::runtime::user_interface::State;
use image::{Rgb, RgbImage, RgbaImage};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::Path;
use window::{Window, press};
use zestshell_settings::app::{App, Message, Open};
use zestshell_settings::bus::Listed;
use zestshell_settings::desk::Towards;
use zestshell_settings::outline::{Part, find, of_page};
use zestshell_settings::palette::Palette;
use zestshell_settings::spots::Spots;
use zestshell_settings_protocol::{Description, Registration};

const SIZE: Size = Size::new(1040.0, 1500.0);
const SCALES: [(&str, &str); 9] = [
    ("0.75", "75%"),
    ("1", "100%"),
    ("1.25", "125%"),
    ("1.5", "150%"),
    ("1.75", "175%"),
    ("2", "200%"),
    ("2.5", "250%"),
    ("3", "300%"),
    ("4", "400%"),
];
const RED: [u8; 3] = [220, 20, 20];
const GREEN: [u8; 3] = [20, 200, 20];
const BLUE: [u8; 3] = [20, 20, 220];

fn painted(folder: &Path, name: &str, colour: [u8; 3]) -> String {
    let file = folder.join(name);
    RgbImage::from_pixel(64, 36, Rgb(colour))
        .save(&file)
        .unwrap();
    file.display().to_string()
}

fn displays(folder: &Path) -> Json {
    let monitor = |name: &str, is_main: bool| {
        json!({
            "name": name, "width": 1920.0, "height": 1080.0, "main": is_main,
            "opens": format!("displays.{name}"),
        })
    };
    let mut second = monitor("B-1", true);
    second["picture"] = painted(folder, "second.png", BLUE).into();
    let item = |name: &str, title: &str| {
        json!({
            "id": format!("displays.{name}"), "title": title, "named": true, "about": name,
            "buttons": [{
                "id": format!("displays.{name}.main"), "label": "Make this the main screen",
                "other": "Main screen", "sets": {"id": "main", "value": name},
            }],
            "tabs": [{"title": "", "groups": [{"title": "Picture", "fields": [
                {"id": format!("displays.{name}.bright"), "label": format!("Light of {name}"),
                 "type": "number", "min": 0, "max": 9, "step": 1, "value": 5},
                {"id": format!("displays.{name}.scale"), "label": format!("Scale of {name}"),
                 "type": "choice", "spread": true, "value": "1", "usual": "1",
                 "free": {"min": 0.5, "max": 4, "times": 100, "unit": "%"},
                 "options": SCALES.map(|(value, label)| json!({"value": value, "label": label}))},
                {"id": format!("displays.{name}.vrr"), "label": format!("Rate of {name}"),
                 "type": "toggle", "value": false, "usual": false},
            ]}]}],
        })
    };
    json!({
        "title": "Displays", "picker": "order",
        "items": [item("A-1", "First"), item("B-1", "Second")],
        "groups": [{"fields": [
            {"id": "order", "label": "Arrangement", "type": "monitors", "main": "main",
             "value": [["A-1", "B-1"]], "monitors": [monitor("A-1", false), second],
             "live": {"values": {"way": "repeat", "picture": painted(folder, "all.png", RED)}}},
            {"id": "main", "label": "Main screen", "type": "choice", "value": "B-1",
             "options": [{"value": "A-1", "label": "First"}, {"value": "B-1", "label": "Second"}]},
        ]}],
    })
}

fn look(folder: &Path) -> Json {
    let monitor = |name: &str, is_main: bool| {
        json!({
            "name": name, "width": 1920.0, "height": 1080.0, "main": is_main,
            "opens": format!("own.{name}"),
        })
    };
    let picture = |id: &str, label: &str, file: &str, ways: Json| {
        json!({
            "id": id, "label": label, "type": "file", "offers": true, "endings": ["png"],
            "value": file, "picture": file,
            "when": {"id": "way", "values": ways, "hides": true},
        })
    };
    let red = painted(folder, "red.png", RED);
    let green = painted(folder, "green.png", GREEN);
    let blue = painted(folder, "blue.png", BLUE);
    json!({
        "title": "Your look", "columns": true,
        "groups": [
            {"fields": [{
                "id": "scene", "label": "Preview", "type": "monitors", "fixed": true,
                "help": "Only yours.", "value": [["A-1", "B-1"]],
                "monitors": [monitor("A-1", false), monitor("B-1", true)],
                "live": {
                    "fields": {
                        "way": "way", "picture": "all", "pointer": "trail", "text": "ink",
                    },
                    "card": {
                        "clock": "21:45", "date": "Wednesday", "name": "sam", "ask": "Password",
                        "views": [
                            {"value": "lock", "label": "Lock", "signs": ["moon", "power"]},
                            {"value": "login", "label": "Login", "words": "zestwm"},
                        ],
                        "button": {"id": "try", "label": "Try it"},
                    },
                },
            }]},
            {"title": "Layout", "fields": [
                {"id": "panels", "label": "Panels", "type": "choice", "spread": true,
                 "value": "solid", "options": [
                    {"value": "frosted", "label": "Frosted glass"},
                    {"value": "solid", "label": "Solid"},
                 ]},
            ]},
            {"title": "Background", "fields": [
                {"id": "way", "label": "Screens", "type": "choice", "spread": true, "value": "each",
                 "options": [
                    {"value": "each", "label": "Each", "note": "Every screen has its own."},
                    {"value": "repeat", "label": "Same", "note": "One on every screen."},
                 ]},
                picture("all", "Picture", &green, json!(["repeat"])),
                picture("own.A-1", "Picture on A-1", &red, json!(["each"])),
                picture("own.B-1", "Picture on B-1", &blue, json!(["each"])),
            ]},
            {"title": "Effects", "fields": [
                {"id": "trail", "label": "Pointer", "type": "several", "value": [], "options": [
                    {"value": "ripples", "label": "Waves", "sign": "waves"},
                    {"value": "gas", "label": "Gas", "sign": "cloud"},
                ]},
            ]},
            {"title": "Colours", "fields": [
                {"id": "ink", "label": "Text", "type": "colour", "value": "#ffffff", "usual": "#ffffff"},
            ]},
        ],
    })
}

fn more() -> Json {
    let field = json!({"id": "more", "label": "Something", "type": "toggle", "value": true});
    json!({"title": "More", "groups": [{"title": "Group", "fields": [field]}]})
}

fn open(programs: &[(&str, &str, Vec<Json>)]) -> Window {
    open_at(SIZE, programs)
}

fn open_at(size: Size, programs: &[(&str, &str, Vec<Json>)]) -> Window {
    let place = |(id, name, _): &(&str, &str, Vec<Json>)| Registration {
        id: (*id).into(),
        name: (*name).into(),
        bus: format!("org.example.{id}"),
        ..Registration::default()
    };
    let listed = Listed {
        places: programs.iter().map(place).collect(),
        mistakes: Vec::new(),
    };
    let mut window = Window::of(App::new(Palette::default(), None), size);
    drop(window.app.update(Message::Listed(Ok(listed))));
    for (at, (.., pages)) in programs.iter().enumerate() {
        let text = json!({"protocol": 1, "pages": pages}).to_string();
        let description = Description::read(text.as_bytes());
        assert_eq!(description.as_ref().err(), None);
        let described = Message::Described(at, 1, Box::new(description));
        let task = window.app.update(described);
        window.run(task);
    }
    drop(window.app.update(Message::Waited));
    window
}

fn on_displays(folder: &Path) -> Window {
    let mut window = open(&[("system", "System", vec![displays(folder)])]);
    window.picture("desk-start");
    window
}

fn on_look(folder: &Path) -> Window {
    let pages = vec![look(folder), more()];
    let mut window = open(&[("login", "Login", pages)]);
    window.picture("look-start");
    window
}

fn spots(window: &mut Window) -> BTreeMap<String, Rectangle> {
    let ids = ids(&window.app);
    let mut spots = Spots::default();
    window.interface(|interface, renderer| interface.operate(renderer, &mut spots));
    let mut found = BTreeMap::new();
    for id in ids {
        let own = Id::from(id.clone());
        if let Some(spot) = spots.found.iter().find(|spot| spot.id == own) {
            found.insert(id, spot.bounds);
        }
    }
    assert!(found.len() > 5, "{found:?}");
    found
}

fn ids(app: &App) -> Vec<String> {
    fn gather(parts: &[Part], ids: &mut Vec<String>) {
        for part in parts {
            ids.push(part.id.clone());
            gather(&part.parts, ids);
        }
    }
    let mut ids = Vec::new();
    gather(&app.outline(), &mut ids);
    ids
}

fn spot(window: &mut Window, id: &str) -> Rectangle {
    let spots = spots(window);
    *spots.get(id).unwrap_or_else(|| panic!("{id}: {spots:?}"))
}

fn is_there(app: &App, id: &str) -> bool {
    let is_it = |part: &Part| part.id == id;
    find(&app.outline(), &is_it).is_some()
}

fn send(window: &mut Window, message: Message) {
    let task = window.app.update(message);
    window.run(task);
}

fn set(window: &mut Window, id: &str, value: Json) {
    send(window, Message::Set(id.into(), value));
}

fn opened(app: &App) -> &Open {
    app.section().unwrap().open().unwrap()
}

fn at(picture: &RgbaImage, area: Rectangle) -> [u8; 3] {
    let place = area.position() + iced::Vector::new(area.width / 2.0, 14.0);
    let [red, green, blue, _] = picture.get_pixel(place.x as u32, place.y as u32).0;
    [red, green, blue]
}

fn is_like(one: [u8; 3], other: [u8; 3]) -> bool {
    one.iter()
        .zip(other)
        .all(|(one, other)| one.abs_diff(other) < 12)
}

#[track_caller]
fn assert_shows(window: &mut Window, field: &str, wanted: [[u8; 3]; 2]) {
    let areas = ["A-1", "B-1"].map(|name| spot(window, &format!("field {field}/monitor {name}")));
    let picture = window.picture("desk-colours");
    for (area, wanted) in areas.into_iter().zip(wanted) {
        let found = at(&picture, area);
        assert!(is_like(found, wanted), "{found:?} is not {wanted:?}");
    }
}

fn all_but(spots: BTreeMap<String, Rectangle>, hidden: &[&str]) -> BTreeMap<String, Rectangle> {
    let is_hidden = |id: &str| hidden.iter().any(|part| id.contains(part));
    let mut spots = spots;
    spots.retain(|id, _| !is_hidden(id));
    spots
}

#[test]
fn the_main_display_is_chosen_first_and_the_settings_follow() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_displays(folder.path());
    assert_eq!(
        window
            .texts()
            .iter()
            .filter(|one| one.0 == "Light of B-1")
            .count(),
        1
    );
    assert!(!is_there(&window.app, "field displays.A-1.bright/control"));
    let own = |spots| all_but(spots, &["displays."]);
    let before = own(spots(&mut window));
    let below = ["Picture", "Light of B-1"].map(|words| window.place(words).y);
    let area = spot(&mut window, "field order/monitor A-1");
    window.press_at(Point::new(area.center_x(), area.y + 8.0));
    window.place("Light of A-1");
    assert!(!is_there(&window.app, "field displays.B-1.bright/control"));
    assert_eq!(own(spots(&mut window)), before);
    let now = ["Picture", "Light of A-1"].map(|words| window.place(words).y);
    assert_eq!(now, below);
    assert_eq!(opened(&window.app).changes.len(), 0);
}

fn typed(window: &mut Window, id: &str) -> String {
    let area = spot(window, id);
    let is_it = |part: &Part| part.id == id;
    let parts = window.app.outline();
    let words = find(&parts, &is_it).unwrap().value.clone().unwrap();
    let places = window::seen(window, &words);
    assert!(
        places.iter().any(|place| area.contains(place.center())),
        "{words} is not in {id}"
    );
    words
}

#[test]
fn a_custom_scale_is_typed_and_moves_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_displays(folder.path());
    let (id, free) = ("displays.B-1.scale", "field displays.B-1.scale/free");
    let own = |spots| all_but(spots, &["/reset"]);
    for size in [SIZE, Size::new(720.0, 1500.0), Size::new(480.0, 1500.0)] {
        window.size = size;
        assert_eq!(typed(&mut window, free), "100");
        let area = spot(&mut window, free);
        for _ in 0..3 {
            window.press_at(Point::new(area.x + area.width - 4.0, area.center_y()));
        }
        let before = own(spots(&mut window));
        window.key(Named::End);
        for (words, can) in [("10", false), ("1", false), ("", false)] {
            window.key(Named::Backspace);
            assert_eq!(typed(&mut window, free), words);
            assert_eq!(opened(&window.app).can_apply(), can, "{words}");
            assert_eq!(own(spots(&mut window)), before, "{words} {size:?}");
        }
        window.picture(&format!("scale-empty-{}", size.width));
        for (letter, words, value) in [
            ("1", "1", None),
            ("3", "13", None),
            ("x", "13", None),
            ("3", "133", Some("1.33")),
            (",", "133.", Some("1.33")),
            ("3", "133.3", Some("1.333")),
        ] {
            window.write(letter);
            assert_eq!(typed(&mut window, free), words);
            let open = opened(&window.app);
            assert_eq!(open.can_apply(), value.is_some(), "{words}");
            if let Some(value) = value {
                assert_eq!(open.changes[id], value);
            }
            assert_eq!(own(spots(&mut window)), before, "{words} {size:?}");
        }
        window.picture(&format!("scale-typed-{}", size.width));
        press(&mut window, "150%", 0);
        assert_eq!(opened(&window.app).changes[id], "1.5");
        assert_eq!(typed(&mut window, free), "150");
        assert_eq!(own(spots(&mut window)), before);
        send(&mut window, Message::Write(id.into(), "100".into()));
        assert_eq!(opened(&window.app).changes.len(), 0);
        send(&mut window, Message::Write(id.into(), "900".into()));
        assert!(!opened(&window.app).can_apply());
        send(&mut window, Message::Discard);
        assert_eq!(typed(&mut window, free), "100");
    }
}

#[test]
fn a_custom_scale_that_is_used_adds_no_option() {
    let folder = tempfile::tempdir().unwrap();
    let of = |scale: &str| {
        let mut page = displays(folder.path());
        let field = &mut page["items"][1]["tabs"][0]["groups"][0]["fields"][1];
        field["value"] = scale.into();
        if scale == "1.3" {
            let own = json!({"value": "1.3", "label": "130%", "hidden": true});
            field["options"].as_array_mut().unwrap().push(own);
        }
        let mut window = open(&[("system", "System", vec![page])]);
        let words = typed(&mut window, "field displays.B-1.scale/free");
        (words, all_but(spots(&mut window), &["/reset"]))
    };
    let ((usual, before), (own, after)) = (of("1"), of("1.3"));
    assert_eq!((usual.as_str(), own.as_str()), ("100", "130"));
    assert_eq!(after, before);
}

#[test]
fn making_another_screen_the_main_one_moves_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_displays(folder.path());
    send(&mut window, Message::Mark("order".into(), "A-1".into()));
    let own = |spots| all_but(spots, &[".main", "/reset"]);
    let before = own(spots(&mut window));
    press(&mut window, "Make this the main screen", 0);
    assert_eq!(opened(&window.app).changes["main"], "A-1");
    window.place("A-1 · Main screen");
    assert_eq!(own(spots(&mut window)), before);
}

#[test]
fn displays_show_their_wallpapers() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_displays(folder.path());
    assert_shows(&mut window, "order", [RED, BLUE]);
    send(&mut window, Message::Mark("order".into(), "A-1".into()));
    let before = spot(&mut window, "field order/monitor A-1");
    send(&mut window, Message::Shift("order".into(), Towards::Right));
    assert!(spot(&mut window, "field order/monitor A-1").x > before.x);
    assert_shows(&mut window, "order", [RED, BLUE]);
}

fn moved(window: &mut Window, position: Point) -> (bool, bool) {
    let event = Event::Mouse(mouse::Event::CursorMoved { position });
    let state = window.interface(|interface, renderer| {
        let cursor = Cursor::Available(position);
        let mut messages = Vec::new();
        let clipboard = &mut clipboard::Null;
        let (state, _) = interface.update(&[event], cursor, renderer, clipboard, &mut messages);
        assert!(messages.is_empty(), "{messages:?}");
        state
    });
    match state {
        State::Updated {
            redraw_request,
            has_layout_changed,
            ..
        } => (has_layout_changed, redraw_request != RedrawRequest::Wait),
        State::Outdated => panic!("the window has to be made again"),
    }
}

#[test]
fn a_screen_is_dragged_without_a_new_layout_for_each_step() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_displays(folder.path());
    send(&mut window, Message::Mark("order".into(), "A-1".into()));
    let before = spots(&mut window);
    let (first, second) = (
        before["field order/monitor A-1"],
        before["field order/monitor B-1"],
    );
    let from = first.position() + Vector::new(20.0, 20.0);
    window.send([
        Event::Mouse(mouse::Event::CursorMoved { position: from }),
        Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
    ]);
    assert_eq!(
        moved(&mut window, from + Vector::new(8.0, 0.0)),
        (true, true)
    );
    for step in 9..30 {
        let to = from + Vector::new(step as f32, 0.0);
        assert_eq!(moved(&mut window, to), (false, true), "{step}");
    }
    let picture = window.picture("desk-dragged");
    let seen = |area: Rectangle| {
        let [red, green, blue, _] = picture.get_pixel(area.x as u32 + 6, area.y as u32 + 20).0;
        [red, green, blue]
    };
    assert!(is_like(seen(first + Vector::new(29.0, 0.0)), RED));
    assert!(!is_like(seen(first), RED));

    let far = from + Vector::new(second.x - first.x, 0.0);
    assert_eq!(moved(&mut window, far), (true, true));
    let own = |spots| all_but(spots, &["field order/monitor"]);
    assert_eq!(own(spots(&mut window)), own(before));
    let place = spot(&mut window, "field order/monitor B-1");
    assert_eq!(place.position(), first.position());
    assert_eq!(opened(&window.app).changes.len(), 0);
    window.send([
        Event::Mouse(mouse::Event::CursorMoved { position: far }),
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
    ]);
    assert_eq!(
        opened(&window.app).changes["order"],
        json!([["B-1", "A-1"]])
    );
    assert_shows(&mut window, "order", [RED, BLUE]);
}

#[test]
fn the_displays_are_drawn_again_only_when_the_pointer_enters_another() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_displays(folder.path());
    let [first, second] =
        ["A-1", "B-1"].map(|name| spot(&mut window, &format!("field order/monitor {name}")));
    assert_eq!(moved(&mut window, first.center()), (false, true));
    let beside = first.center() + Vector::new(5.0, 5.0);
    assert_eq!(moved(&mut window, beside), (false, false));
    assert_eq!(moved(&mut window, second.center()), (false, true));
}

#[test]
fn a_click_on_a_screen_shows_its_picture_to_change() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_look(folder.path());
    assert_shows(&mut window, "scene", [RED, BLUE]);
    window.place("Picture on B-1");
    assert!(!is_there(&window.app, "field own.A-1/choose"));
    let own = |spots| all_but(spots, &["own."]);
    let before = own(spots(&mut window));
    let area = spot(&mut window, "field scene/monitor A-1");
    window.press_at(area.center());
    window.place("Picture on A-1");
    assert!(!is_there(&window.app, "field own.B-1/choose"));
    assert_eq!(own(spots(&mut window)), before);

    let green = folder.path().join("green.png").display().to_string();
    set(&mut window, "own.A-1", json!(green));
    assert_shows(&mut window, "scene", [GREEN, BLUE]);
    let now = all_but(spots(&mut window), &["own."]);
    assert_eq!(now, before);
}

#[test]
fn the_pictures_are_directly_below_the_screens() {
    let folder = tempfile::tempdir().unwrap();
    for (width, height) in [(1500.0, 860.0), (1040.0, 860.0), (700.0, 900.0)] {
        let pages = vec![look(folder.path()), more()];
        let size = Size::new(width, height);
        let mut window = open_at(size, &[("login", "Login", pages)]);
        window.picture("look-near");
        let order = ids(&window.app);
        let place = |id: &str| order.iter().position(|one| one == id).unwrap();
        let screen = "field scene/monitor A-1";
        let choose = "field own.B-1/choose";
        assert!(place(screen) < place(choose));
        assert!(place(screen) < place("field own.B-1/offer 0"));
        assert!(place("field own.B-1/offer 0") < place(choose));
        assert!(place(choose) < place("field panels/option solid"));
        let [screen, choose, panels] =
            [screen, choose, "field panels/option solid"].map(|id| spot(&mut window, id));
        assert!(screen.y + screen.height < choose.y, "{width}");
        assert!(choose.y + choose.height < panels.y, "{width}");
        assert!(
            choose.y + choose.height < height - 60.0,
            "{width}: {choose:?}"
        );
    }
}

#[test]
fn a_tall_picture_stays_in_its_slot() {
    let folder = tempfile::tempdir().unwrap();
    let mut page = look(folder.path());
    let tall = folder.path().join("tall.png");
    RgbImage::from_pixel(90, 640, Rgb(GREEN))
        .save(&tall)
        .unwrap();
    for field in page["groups"][2]["fields"].as_array_mut().unwrap() {
        if field["id"] == "own.A-1" {
            field["value"] = json!(tall);
            field["picture"] = json!(tall);
        }
    }
    let mut window = open(&[("login", "Login", vec![page])]);
    window.picture("look-tall");
    let offers = opened(&window.app).description.field("own.B-1").unwrap();
    let offers = opened(&window.app).offers(offers);
    let tall = offers.iter().position(|path| *path == tall).unwrap();
    let slot = spot(&mut window, &format!("field own.B-1/offer {tall}"));
    let picture = window.picture("look-tall");
    let colour = |x: f32, y: f32| {
        let [red, green, blue, _] = picture.get_pixel(x as u32, y as u32).0;
        [red, green, blue]
    };
    let part = find(&window.app.outline(), &|part| part.name == "tall.png").cloned();
    assert_eq!(part.map(|part| part.is_on), Some(Some(false)));
    let middle = slot.center();
    assert!(is_like(colour(middle.x, middle.y), GREEN));
    let (right, bottom) = (slot.x + slot.width, slot.y + slot.height);
    for (x, y) in [
        (middle.x, slot.y - 2.0),
        (middle.x, bottom + 2.0),
        (slot.x - 2.0, middle.y),
        (right + 2.0, middle.y),
    ] {
        assert!(!is_like(colour(x, y), GREEN), "{x} {y} {slot:?}");
    }
}

#[test]
fn a_picture_with_a_chooser_is_the_one_on_the_screen() {
    let folder = tempfile::tempdir().unwrap();
    let mut page = look(folder.path());
    for field in page["groups"][2]["fields"].as_array_mut().unwrap() {
        if field["type"] == "file" {
            field["offers"] = json!(false);
            field["chooser"] = json!(format!("{}.choose", field["id"].as_str().unwrap()));
        }
        if field["id"] == "own.A-1" {
            field["value"] = Json::Null;
            field["picture"] = Json::Null;
        }
    }
    let mut window = open(&[("login", "Login", vec![page])]);
    window.picture("look-chooser");
    let shown = |window: &mut Window, id: &str| {
        let choose = spot(window, &format!("field {id}/choose"));
        let picture = window.picture("look-chooser");
        let place = Point::new(choose.x + 60.0, choose.y - 60.0);
        let [red, green, blue, _] = picture.get_pixel(place.x as u32, place.y as u32).0;
        ([red, green, blue], place)
    };
    let (colour, _) = shown(&mut window, "own.B-1");
    assert!(is_like(colour, BLUE), "{colour:?}");
    let own = |spots| all_but(spots, &["own.", "field all"]);
    let before = own(spots(&mut window));
    send(&mut window, Message::Mark("scene".into(), "A-1".into()));
    let (colour, place) = shown(&mut window, "own.A-1");
    assert!(is_like(colour, GREEN), "{colour:?}");
    assert_eq!(own(spots(&mut window)), before);
    let part = find(&window.app.outline(), &|part| {
        part.id == "field own.A-1/choose"
    })
    .cloned();
    let part = part.unwrap();
    assert_eq!(part.about, "green.png");
    let run = part.press.unwrap();
    assert!(matches!(&run, Message::Run(id) if id == "own.A-1.choose"));
    let red = folder.path().join("red.png").display().to_string();
    set(&mut window, "own.A-1", json!(red));
    set(&mut window, "own.B-1", json!(red));
    let (colour, _) = shown(&mut window, "own.A-1");
    assert!(is_like(colour, RED), "{colour:?}");
    window.press_at(place);
    let changes = &opened(&window.app).changes;
    assert!(changes.contains_key("own.B-1") && !changes.contains_key("own.A-1"));
    set(&mut window, "way", json!("repeat"));
    let (colour, _) = shown(&mut window, "all");
    assert!(is_like(colour, GREEN), "{colour:?}");
    assert_eq!(own(spots(&mut window)), before);
}

fn shares(count: u32, order: &[&str]) -> Json {
    let monitor = |name: &str| json!({"name": name, "width": 1920.0, "height": 1080.0});
    let names = ["A-1", "B-1", "C-1"];
    let options = names.map(|name| json!({"value": name, "label": name}));
    json!({
        "title": "Displays",
        "groups": [{"title": "Shares", "fields": [
            {"id": "split", "label": "Preview", "type": "monitors", "fixed": true, "value": [names],
             "monitors": names.map(monitor), "live": {
                "values": {"own": {"C-1": [2, 5]}}, "fields": {"count": "count", "order": "names"},
             }},
            {"id": "count", "label": "Workspaces", "type": "number", "min": 0, "max": 20,
             "step": 1, "value": count, "usual": 0},
            {"id": "names", "label": "Order", "type": "list", "value": order, "options": options},
        ]}],
    })
}

#[test]
fn the_screens_show_the_workspaces_they_get() {
    let mut window = open(&[("system", "System", vec![shares(9, &["C-1", "B-1", "A-1"])])]);
    let told = |app: &App| {
        let parts = app.outline();
        let of = |name: &str| {
            let id = format!("field split/monitor {name}");
            let part = find(&parts, &|part: &Part| part.id == id);
            part.map(|part| part.about.clone()).unwrap()
        };
        ["A-1", "B-1", "C-1"].map(of)
    };
    let nine = ["Workspaces 7 8 9", "Workspaces 4 5 6", "Workspaces 1 2 3"];
    assert_eq!(told(&window.app), nine);
    let before = spots(&mut window);
    set(&mut window, "count", json!(10));
    let ten = [
        "Workspaces 8 9 10",
        "Workspaces 5 6 7",
        "Workspaces 1 2 3 4",
    ];
    assert_eq!(told(&window.app), ten);
    set(&mut window, "count", json!(2));
    let two = ["The next free workspace", "Workspaces 2", "Workspaces 1"];
    assert_eq!(told(&window.app), two);
    set(&mut window, "count", json!(0));
    let none = "The next free workspace";
    assert_eq!(told(&window.app), [none, none, "Workspaces 2 5"]);
    let resets = ["count/reset"];
    assert_eq!(
        all_but(spots(&mut window), &resets),
        all_but(before, &resets)
    );
}

#[test]
fn one_picture_for_all_hides_the_pictures_of_each() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_look(folder.path());
    let red = folder.path().join("red.png").display().to_string();
    set(&mut window, "own.B-1", json!(red));
    assert_shows(&mut window, "scene", [RED, RED]);
    let own = |spots| all_but(spots, &["own.", "field all"]);
    let before = own(spots(&mut window));
    set(&mut window, "way", json!("repeat"));
    assert_shows(&mut window, "scene", [GREEN, GREEN]);
    window.place("Picture");
    window.place("One on every screen.");
    assert_eq!(own(spots(&mut window)), before);
    let wanted = opened(&window.app).wanted();
    assert_eq!(json!(wanted), json!({"way": "repeat"}));
    set(&mut window, "way", json!("each"));
    let wanted = opened(&window.app).wanted();
    assert_eq!(json!(wanted), json!({"own.B-1": red}));
    assert_shows(&mut window, "scene", [RED, RED]);
}

#[test]
fn views_and_effects_move_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_look(folder.path());
    let own = |spots| all_but(spots, &["/reset"]);
    let before = own(spots(&mut window));
    press(&mut window, "Login", 2);
    window.place("zestwm");
    assert_eq!(own(spots(&mut window)), before);
    press(&mut window, "Waves", 0);
    assert_eq!(opened(&window.app).changes["trail"], json!(["ripples"]));
    assert_eq!(own(spots(&mut window)), before);
    set(&mut window, "ink", json!("#00ff00"));
    assert_eq!(own(spots(&mut window)), before);
}

#[test]
fn small_programs_are_one_line_with_tabs() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open(&[
        ("system", "System", vec![displays(folder.path()), more()]),
        ("login", "Login", vec![look(folder.path()), more()]),
    ]);
    for id in ["page 0 0", "page 0 1", "place 1"] {
        spot(&mut window, id);
    }
    assert!(!is_there(&window.app, "page 1 0"));
    assert!(!is_there(&window.app, "place 0"));
    send(&mut window, Message::Choose(1));
    let tabs = |window: &mut Window| ["page 1 0", "page 1 1"].map(|id| spot(window, id));
    let before = tabs(&mut window);
    press(&mut window, "More", 1);
    assert_eq!(window.app.section().unwrap().page, 1);
    assert_eq!(tabs(&mut window), before);
    window.place("Something");
}

#[test]
fn the_tabs_and_the_top_of_each_page_stay_in_place() {
    let folder = tempfile::tempdir().unwrap();
    let note = "A long note about this page. ".repeat(12);
    let noted = |mut page: Json, title: &str| {
        page["title"] = json!(title);
        page["note"] = json!(note);
        page
    };
    let mut buttons = noted(more(), "Buttons");
    buttons["buttons"] = json!([{"id": "go", "label": "Go"}]);
    buttons["groups"][0]["fields"][0]["id"] = json!("other");
    let mut plain = noted(more(), "Noted");
    plain["groups"][0]["fields"][0]["id"] = json!("another");
    let pages = vec![
        look(folder.path()),
        more(),
        noted(displays(folder.path()), "Monitors"),
        plain,
        buttons,
    ];
    let mut window = open(&[("login", "Login", pages)]);
    let mut seen = Vec::new();
    for page in 0..5 {
        drop(window.app.update(Message::Page(0, page)));
        let tabs: Vec<Rectangle> = (0..5)
            .map(|page| spot(&mut window, &of_page(0, page)))
            .collect();
        let first = ["scene", "more", "order", "another", "other"][page];
        let first = Id::from(format!("field {first}"));
        let mut spots = Spots::default();
        window.interface(|interface, renderer| interface.operate(renderer, &mut spots));
        let first = spots.found.iter().find(|spot| spot.id == first);
        seen.push((tabs, first.unwrap().bounds.y));
    }
    let (tabs, _) = &seen[0];
    assert!(seen.iter().all(|(other, _)| other == tabs), "{seen:?}");
    assert!(seen[0].1 == seen[2].1, "{seen:?}");
    assert!(seen[1].1 == seen[3].1 && seen[1].1 == seen[4].1, "{seen:?}");
}

#[test]
fn a_result_opens_the_tab_and_the_screen_it_belongs_to() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = on_look(folder.path());
    send(&mut window, Message::Page(0, 1));
    send(&mut window, Message::Seek("Picture on A-1".into()));
    let hits = &window.app.search.hits;
    let hit = hits.iter().position(|hit| hit.id == "own.A-1").unwrap();
    assert_eq!(hit, 0);
    send(&mut window, Message::Jump(hit));
    assert_eq!(window.app.section().unwrap().page, 0);
    window.place("Picture on A-1");
    assert!(is_there(&window.app, "field own.A-1/choose"));
}

fn effects(folder: &Path) -> Json {
    let toggle = |id: &str, label: &str| json!({"id": id, "label": label, "type": "toggle", "value": false, "usual": false});
    let number = |id: &str, label: &str, value: f64, most: f64| {
        json!({
            "id": id, "label": label, "type": "number", "min": 1, "max": most, "step": 1,
            "value": value, "usual": value, "unit": "px",
        })
    };
    let ids = [
        "glow.enabled",
        "glow.range",
        "glow.colour",
        "blur.panels",
        "blur.size",
    ];
    let fields: BTreeMap<&str, &str> = ids.into_iter().zip(ids).collect();
    json!({
        "title": "Effects", "columns": true,
        "groups": [
            {"fields": [{
                "id": "preview", "label": "Preview", "type": "windows", "value": null,
                "live": {
                    "values": {"picture": painted(folder, "all.png", RED), "windows.border": 0},
                    "fields": fields, "tip": "Sizes are as on the screen.",
                },
            }]},
            {"title": "Glow", "fields": [
                toggle("glow.enabled", "Glow"),
                number("glow.range", "Size", 20.0, 100.0),
                {"id": "glow.colour", "label": "Colour", "type": "colour", "value": "#14c814"},
            ]},
            {"title": "Blur", "fields": [
                toggle("blur.panels", "Blur behind panels"),
                number("blur.size", "Reach", 5.0, 20.0),
            ]},
        ],
    })
}

#[test]
fn the_preview_of_windows_follows_the_settings_and_moves_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let pages = vec![effects(folder.path()), more()];
    let mut window = open(&[("system", "System", pages)]);
    let area = spot(&mut window, "field preview/preview");
    let places = zestshell_settings::sight::places(area.size());
    let below = |window: &mut Window, name: &str| {
        let picture = window.picture(name);
        let place = places.focused + Vector::new(area.x, area.y);
        let row = (place.y + place.height + 3.0) as u32;
        let [red, green, blue, _] = picture.get_pixel(place.center_x() as u32, row).0;
        [red, green, blue]
    };
    let own = |spots| all_but(spots, &["/reset"]);
    for size in [SIZE, Size::new(720.0, 1500.0), Size::new(480.0, 1500.0)] {
        window.size = size;
        let before = own(spots(&mut window));
        for (id, value) in [
            ("glow.enabled", json!(true)),
            ("glow.range", json!(100)),
            ("blur.panels", json!(true)),
            ("blur.size", json!(20)),
        ] {
            set(&mut window, id, value);
            assert_eq!(own(spots(&mut window)), before, "{id} {size:?}");
        }
        send(&mut window, Message::Discard);
    }
    window.size = SIZE;
    assert!(is_like(below(&mut window, "effects-start"), RED));
    set(&mut window, "glow.enabled", json!(true));
    let [red, green, _] = below(&mut window, "effects-glow");
    assert!(red < 160 && green > 80, "{red} {green}");
    set(&mut window, "glow.colour", json!("#1414dc"));
    let [_, _, blue] = below(&mut window, "effects-colour");
    assert!(blue > 80, "{blue}");
}
