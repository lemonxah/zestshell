mod window;

use accesskit::Role;
use iced::advanced::widget::Id;
use iced::keyboard::key::Named;
use iced::{Rectangle, Size};
use image::RgbaImage;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::path::Path;
use window::{Window, press_id, spot, spots};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::outline::{Part, find, of_field, stops};
use zestshell_settings::palette::Palette;
use zestshell_settings::walk::Act;
use zestshell_settings_protocol::{Description, Registration};

const WIDE: Size = Size::new(1500.0, 2400.0);
const USUAL: Size = Size::new(900.0, 2800.0);
const THIN: Size = Size::new(480.0, 4600.0);
const SIZES: [Size; 3] = [WIDE, USUAL, THIN];
const LAYOUTS: [(&str, &str); 4] = [
    ("classic", "Classic"),
    ("centre", "Centre"),
    ("clock", "Big clock"),
    ("own", "Your own"),
];

fn piece(kind: &str, x: f32, y: f32, width: f32, height: f32) -> Json {
    json!({"kind": kind, "x": x, "y": y, "width": width, "height": height, "align": "centre",
           "radius": 0.02})
}

fn drawing(at: usize) -> Json {
    let x = 0.05 + 0.2 * at as f32;
    let mut pane = piece("pane", x, 0.1, 0.25, 0.8);
    pane["opacity"] = json!(0.5);
    let mut clock = piece("clock", x, 0.15, 0.25, 0.2);
    clock["lines"] = json!(1 + at % 2);
    let mut words = piece("text", x, 0.8, 0.25, 0.04);
    words["text"] = json!("Hello");
    json!([
        pane,
        clock,
        words,
        piece("date", x, 0.36, 0.25, 0.03),
        piece("face", x + 0.08, 0.42, 0.08, 0.14),
        piece("name", x, 0.57, 0.25, 0.03),
        piece("field", x + 0.02, 0.61, 0.21, 0.05),
        piece("users", x, 0.68, 0.25, 0.05),
        piece("tools", x, 0.74, 0.25, 0.04),
        piece("status", x, 0.12, 0.25, 0.03),
        piece("session", x, 0.85, 0.25, 0.04),
        piece("something new", x, 0.0, 0.25, 0.1),
    ])
}

fn page(picture: &Path) -> Json {
    let options: Vec<Json> = LAYOUTS
        .iter()
        .enumerate()
        .map(|(at, (value, label))| {
            json!({"value": value, "label": label,
                   "drawing": {"lock": drawing(at), "login": drawing(at + 1)}})
        })
        .collect();
    let screen = |name: &str, main: bool| json!({"name": name, "width": 1920.0, "height": 1080.0, "main": main});
    json!({"title": "Your look", "columns": true, "groups": [
        {"fields": [{"id": "scene", "label": "Preview", "type": "monitors", "fixed": true,
            "value": [["A", "B"]], "monitors": [screen("A", true), screen("B", false)],
            "live": {
                "fields": {"layout": "layout", "panels": "panels", "text": "text"},
                "values": {"picture": picture, "way": "repeat", "background": "#205030"},
                "card": {"clock": "9:08 PM", "date": "Wednesday, 30 December", "name": "pat",
                         "ask": "Password", "views": [
                    {"value": "lock", "label": "Lock", "signs": ["moon", "power"]},
                    {"value": "login", "label": "Login", "signs": ["power"], "words": "zestwm"}]},
            }}]},
        {"title": "Layout", "fields": [
            {"id": "layout", "label": "Layout", "help": "Where the parts are.", "type": "choice",
             "value": "classic", "usual": "classic", "options": options},
            {"id": "panels", "label": "Panels", "type": "choice", "spread": true,
             "value": "frosted", "usual": "frosted", "options": [
                {"value": "frosted", "label": "Frosted glass"},
                {"value": "solid", "label": "Solid"}]},
            {"id": "edit", "label": "Your own layout", "type": "action", "button": "Change it"},
        ]},
        {"title": "Colours", "fields": [
            {"id": "text", "label": "Text", "type": "colour", "value": "#ffffff",
             "usual": "#ffffff"},
        ]},
    ]})
}

fn open(size: Size, picture: &Path) -> Window {
    let place = Registration {
        id: "login".into(),
        name: "Login".into(),
        bus: "org.example.login".into(),
        ..Registration::default()
    };
    let listed = Listed {
        places: vec![place],
        mistakes: Vec::new(),
    };
    let mut window = Window::of(App::new(Palette::default(), None), size);
    drop(window.app.update(Message::Listed(Ok(listed))));
    let text = json!({"protocol": 1, "pages": [page(picture)]}).to_string();
    let description = Description::read(text.as_bytes());
    assert_eq!(description.as_ref().err(), None);
    let described = Message::Described(0, 1, Box::new(description));
    let task = window.app.update(described);
    window.run(task);
    drop(window.app.update(Message::Waited));
    drop(window.app.update(Message::Page(0, 0)));
    let is_narrow = size.width < 600.0;
    drop(window.app.update(Message::Act(Act::Narrow(is_narrow))));
    window
}

fn wallpaper(folder: &Path) -> std::path::PathBuf {
    let file = folder.join("wall.png");
    let colour = |x: u32, _| image::Rgb([200, (x / 4) as u8, 40]);
    image::RgbImage::from_fn(960, 540, colour)
        .save(&file)
        .unwrap();
    file
}

fn changes(window: &Window) -> Json {
    json!(window.app.section().unwrap().open().unwrap().changes)
}

fn card(value: &str) -> String {
    of_field("layout", &format!("option {value}"))
}

fn places(window: &mut Window) -> BTreeMap<String, Rectangle> {
    let parts = window.app.outline();
    let ids: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
    let spots = spots(window);
    let place = |id: String| {
        let own = Id::from(id.clone());
        let spot = spots.iter().find(|(id, ..)| *id == own)?;
        Some((id, spot.1))
    };
    ids.into_iter().filter_map(place).collect()
}

fn cut(picture: &RgbaImage, area: Rectangle) -> RgbaImage {
    let [x, y, width, height] = [area.x, area.y, area.width, area.height].map(|side| side as u32);
    image::imageops::crop_imm(picture, x, y, width, height).to_image()
}

#[test]
fn the_cards_are_listed_as_they_are_shown() {
    let folder = tempfile::tempdir().unwrap();
    let picture = wallpaper(folder.path());
    for size in SIZES {
        let mut window = open(size, &picture);
        window.picture(&format!("layout-{}", size.width));
        drop(
            window
                .app
                .update(Message::Set("layout".into(), "clock".into())),
        );
        let parts = window.app.outline();
        let listed: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
        let known: Vec<_> = listed.iter().map(|id| (id, Id::from(id.clone()))).collect();
        let shown = spots(&mut window).into_iter().map(|(id, ..)| id);
        let shown: Vec<String> = shown
            .filter_map(|id| Some(known.iter().find(|(_, own)| *own == id)?.0.clone()))
            .collect();
        assert_eq!(shown, listed, "{}", size.width);
        for (value, label) in LAYOUTS {
            let part = find(&parts, &|part: &Part| part.id == card(value)).unwrap();
            assert_eq!((part.name.as_str(), part.role), (label, Role::RadioButton));
            assert_eq!(part.is_on, Some(value == "clock"));
        }
    }
}

#[test]
fn a_layout_is_chosen_and_nothing_moves() {
    let folder = tempfile::tempdir().unwrap();
    let picture = wallpaper(folder.path());
    for size in SIZES {
        let mut window = open(size, &picture);
        let before = places(&mut window);
        for (value, _) in &LAYOUTS[1..] {
            press_id(&mut window, &card(value));
            assert_eq!(changes(&window), json!({"layout": value}));
            for (id, place) in &before {
                let after = places(&mut window);
                assert_eq!(after.get(id), Some(place), "{id} moved: {value}");
            }
        }
        press_id(&mut window, &card("classic"));
        assert_eq!(changes(&window), json!({}));
    }
}

#[test]
fn the_cards_are_in_columns() {
    let folder = tempfile::tempdir().unwrap();
    let picture = wallpaper(folder.path());
    for (size, across) in SIZES.into_iter().zip([3, 2, 2]) {
        let mut window = open(size, &picture);
        let tops: Vec<f32> = LAYOUTS
            .iter()
            .map(|(value, _)| spot(&mut window, &card(value)).y)
            .collect();
        let first = tops.iter().filter(|top| **top == tops[0]).count();
        assert_eq!(first, across, "{}", size.width);
    }
}

#[test]
fn the_pictures_follow_the_settings() {
    let folder = tempfile::tempdir().unwrap();
    let picture = wallpaper(folder.path());
    let mut window = open(WIDE, &picture);
    let shown = |window: &mut Window, value: &str, name: &str| {
        let area = spot(window, &card(value));
        let whole = window.picture(name);
        cut(&whole, area)
    };
    let usual = shown(&mut window, "own", "layout-usual");
    let middle = |picture: &RgbaImage| {
        let (width, height) = picture.dimensions();
        let at = (0.67 * f64::from(width)) as u32;
        picture.get_pixel(at, height * 7 / 10).0
    };
    drop(
        window
            .app
            .update(Message::Set("panels".into(), "solid".into())),
    );
    let solid = shown(&mut window, "own", "layout-solid");
    assert_ne!(middle(&usual), middle(&solid));
    assert_eq!(middle(&solid)[..3], [0x20, 0x50, 0x30]);
    drop(
        window
            .app
            .update(Message::View("scene".into(), "login".into())),
    );
    let login = shown(&mut window, "own", "layout-login");
    assert_ne!(middle(&login)[..3], [0x20, 0x50, 0x30]);
    drop(
        window
            .app
            .update(Message::Set("text".into(), "#ff0000".into())),
    );
    assert_ne!(shown(&mut window, "own", "layout-red"), login);
}

#[test]
fn keys_choose_a_layout() {
    let folder = tempfile::tempdir().unwrap();
    let picture = wallpaper(folder.path());
    let mut window = open(USUAL, &picture);
    drop(window.app.update(Message::Act(Act::Go(card("classic")))));
    window.key(Named::ArrowRight);
    window.key(Named::Enter);
    assert_eq!(changes(&window), json!({"layout": "centre"}));
}
