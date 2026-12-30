mod window;

use accesskit::{
    Action, ActionData, ActionRequest, Live, NodeId, Role, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use iced::advanced::widget::{Id, Operation, operation};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};
use iced::mouse::Interaction;
use iced::{Event, Point, Rectangle, Size, mouse};
use iced_test::core::clipboard;
use iced_test::runtime::user_interface::State;
use iced_test::selector::{Candidate, Selector};
use serde_json::{Value as Json, json};
use std::process::Command;
use std::time::Duration;
use window::Window;
use zestshell_settings::app::{App, Message, field_id};
use zestshell_settings::bus::Listed;
use zestshell_settings::outline::{FIND, Part, find, stops};
use zestshell_settings::palette::Palette;
use zestshell_settings::reader::{self, Ask, id_of};
use zestshell_settings::walk::Act;
use zestshell_settings_protocol::{Description, Registration};

const WIDE: Size = Size::new(1040.0, 760.0);
const HIGH: Size = Size::new(1040.0, 2400.0);
const THIN: Size = Size::new(480.0, 2400.0);
const STEP: f32 = 9.0;
const INSIDE: &str = "ZESTSHELL_ACCESS_TEST";

fn alone(name: &str, test: fn()) {
    if std::env::var_os(INSIDE).is_some() {
        return test();
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(INSIDE, "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/none")
        .status();
    assert!(status.unwrap().success());
}

fn every_kind() -> Json {
    let options = json!([
        {"value": "a", "label": "One"}, {"value": "b", "label": "Two"}, {"value": "c", "label": "Three"}
    ]);
    let monitors = json!([
        {"name": "DP-1", "label": "Left one", "width": 1920, "height": 1080},
        {"name": "DP-2", "width": 1920, "height": 1080},
    ]);
    let all = json!([
        {"id": "name", "label": "Name", "help": "Shown at the top.", "type": "text", "value": "words", "usual": ""},
        {"id": "font", "label": "Font", "type": "font", "sized": true, "value": "Sans 10", "usual": "Sans 11"},
        {"id": "speed", "label": "Speed", "type": "number", "min": 0, "max": 2, "step": 0.1, "value": 1, "usual": 0.5, "unit": "s"},
        {"id": "layout", "label": "Layout", "type": "choice", "value": "a", "usual": "b", "options": options},
        {"id": "colour", "label": "Colour", "type": "colour", "value": "#ffffff", "usual": "#000000"},
        {"id": "picture", "label": "Picture", "type": "file", "value": "/a.png"},
        {"id": "test", "label": "Test", "type": "action", "button": "Try the setting"},
        {"id": "off", "label": "Nothing", "type": "action", "button": "Not now", "disabled": true},
        {"id": "phones", "label": "Phones", "help": "Connected", "type": "buttons", "buttons": [
            {"id": "phones.leave", "label": "Disconnect"}, {"id": "phones.open", "label": "Settings", "disabled": true},
        ]},
        {"id": "switch", "label": "Switch", "type": "toggle", "value": true, "usual": false},
        {"id": "several", "label": "Several", "type": "several", "value": ["a"], "usual": [], "options": options},
        {"id": "apps", "label": "Apps", "type": "list", "value": ["a", "b"], "usual": [], "options": options},
        {"id": "desk", "label": "Desk", "type": "monitors", "value": [["DP-1", "DP-2"]], "usual": [["DP-2", "DP-1"]], "monitors": monitors},
        {"id": "new", "label": "New", "type": "hologram", "value": 5},
    ]);
    json!({"protocol": 1, "problem": "Something is missing", "pages": [
        {"title": "All", "note": "One of each", "groups": [{"title": "Kinds", "note": "All of them", "fields": all}]},
        {"title": "Second", "groups": [{"fields": [
            {"id": "other", "label": "Other", "type": "toggle", "value": false, "usual": false},
        ]}]},
    ]})
}

fn place(id: &str, name: &str) -> Registration {
    Registration {
        id: id.into(),
        name: name.into(),
        bus: format!("org.example.{id}"),
        ..Registration::default()
    }
}

fn app_of(descriptions: &[Json]) -> App {
    let names = ["shell", "login", "wallpaper", "term"];
    let places = names.iter().take(descriptions.len());
    let places = places.map(|name| place(name, name)).collect();
    let mut app = App::new(Palette::default(), None);
    let mistakes = Vec::new();
    drop(app.update(Message::Listed(Ok(Listed { places, mistakes }))));
    for (at, description) in descriptions.iter().enumerate() {
        let description = Description::read(description.to_string().as_bytes()).unwrap();
        drop(app.update(Message::Described(at, 1, Box::new(Ok(description)))));
    }
    app
}

fn login() -> Json {
    serde_json::from_str(include_str!("login.json")).unwrap()
}

fn open(size: Size) -> Window {
    let mut window = Window::of(app_of(&[every_kind(), login()]), size);
    window.patience = Duration::from_millis(30);
    window.send([Event::Mouse(mouse::Event::CursorLeft)]);
    window
}

fn tell(window: &mut Window, message: Message) {
    let task = window.app.update(message);
    window.run(task);
}

fn strike(window: &mut Window, key: Named, modifiers: Modifiers, repeat: bool) {
    window.send([Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key),
        modified_key: Key::Named(key),
        physical_key: Physical::Code(Code::F24),
        location: Location::Standard,
        modifiers,
        text: (key == Named::Space).then(|| " ".into()),
        repeat,
    })]);
}

fn tab(window: &mut Window) {
    strike(window, Named::Tab, Modifiers::empty(), false);
}

fn back(window: &mut Window) {
    strike(window, Named::Tab, Modifiers::SHIFT, false);
}

fn key(window: &mut Window, key: Named) {
    strike(window, key, Modifiers::empty(), false);
}

fn ring(window: &Window) -> &str {
    window.app.ring().unwrap_or("nowhere")
}

fn go(window: &mut Window, id: &str) {
    let is_listed = |id: &str| id.starts_with("place ") || id.starts_with("page ");
    let place = |window: &Window, id: &str| {
        let controls = controls(&window.app);
        controls.iter().position(|(known, _)| known == id)
    };
    for _ in 0..200 {
        if window.app.ring() == Some(id) {
            return;
        }
        if !is_listed(id) || !is_listed(ring(window)) {
            tab(window);
        } else if place(window, id) < place(window, ring(window)) {
            key(window, Named::ArrowUp);
        } else {
            key(window, Named::ArrowDown);
        }
    }
    panic!("{id} is not reached with the keyboard");
}

fn controls(app: &App) -> Vec<(String, bool)> {
    let parts = app.outline();
    let stops = stops(&parts).into_iter();
    stops.map(|part| (part.id.clone(), part.is_off)).collect()
}

fn part(app: &App, id: &str) -> Part {
    let parts = app.outline();
    let part = find(&parts, &|part| part.id == id);
    part.unwrap_or_else(|| panic!("there is no {id}")).clone()
}

fn is_there(app: &App, id: &str) -> bool {
    find(&app.outline(), &|part| part.id == id).is_some()
}

fn spots(window: &mut Window) -> Vec<(Id, Rectangle, Option<Rectangle>)> {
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

fn spot(window: &mut Window, id: &str) -> Rectangle {
    let wanted = Id::from(id.to_owned());
    let spots = spots(window);
    let spot = spots.iter().find(|(id, ..)| *id == wanted);
    let spot = spot.and_then(|(.., seen)| *seen);
    spot.unwrap_or_else(|| panic!("{id} is not on the screen"))
}

fn is_a_line(app: &App, id: &Id) -> bool {
    app.sections.values().any(|section| {
        let fields = section.open().map(|open| open.description.fields());
        let mut fields = fields.into_iter().flatten();
        fields.any(|(_, field)| field_id(&field.id) == *id)
    })
}

fn hands(window: &mut Window, points: &[Point]) -> Vec<Interaction> {
    window.interface(|interface, renderer| {
        let hand = |point: &Point| {
            let moved = Event::Mouse(mouse::Event::CursorMoved { position: *point });
            let cursor = mouse::Cursor::Available(*point);
            let mut messages = Vec::new();
            let clipboard = &mut clipboard::Null;
            let (state, _) = interface.update(&[moved], cursor, renderer, clipboard, &mut messages);
            match state {
                State::Updated {
                    mouse_interaction, ..
                } => mouse_interaction,
                State::Outdated => Interaction::None,
            }
        };
        points.iter().map(hand).collect()
    })
}

fn pages(size: Size) -> Vec<Window> {
    let mut windows = Vec::new();
    let mut add = |chosen: usize, page: usize, with_changes: bool| {
        let mut window = open(size);
        let app = &mut window.app;
        drop(app.update(Message::Choose(chosen)));
        drop(app.update(Message::Page(0, page)));
        if with_changes {
            drop(app.update(Message::Set("switch".into(), false.into())));
            drop(app.update(Message::Set("colour".into(), "#12".into())));
        }
        windows.push(window);
    };
    let count = login()["pages"].as_array().unwrap().len();
    (0..count).for_each(|page| add(1, page, false));
    add(0, 0, false);
    add(0, 0, true);
    add(0, 1, false);
    let mut ready = open(size);
    drop(
        ready
            .app
            .update(Message::Set("switch".into(), false.into())),
    );
    let is_ready = controls(&ready.app).contains(&("apply".into(), false));
    assert!(is_ready, "Apply can be pressed");
    windows.push(ready);
    let mut menu = open(size);
    drop(menu.app.update(Message::Menu));
    windows.push(menu);
    let mut failed = open(size);
    drop(
        failed
            .app
            .update(Message::Ran(0, Err("It did not work".into()))),
    );
    windows.push(failed);
    let mut broken = open(size);
    drop(broken.app.update(Message::Reload));
    let answer = Box::new(Err("no answer".into()));
    drop(broken.app.update(Message::Described(0, 1, answer)));
    windows.push(broken);
    windows
}

#[test]
fn everything_that_can_be_clicked_is_reached_with_the_keyboard() {
    alone(
        "everything_that_can_be_clicked_is_reached_with_the_keyboard",
        || {
            let mut seen = 0;
            for size in [HIGH, THIN] {
                for mut window in pages(size) {
                    let ids: Vec<Id> = controls(&window.app)
                        .into_iter()
                        .map(|(id, _)| id.into())
                        .collect();
                    let spots = spots(&mut window);
                    let known: Vec<Rectangle> = spots
                        .iter()
                        .filter(|(id, ..)| ids.contains(id))
                        .map(|(_, bounds, _)| *bounds)
                        .collect();
                    let steps =
                        |long: f32| (0..(long / STEP) as usize).map(|at| at as f32 * STEP + 3.0);
                    let points: Vec<Point> = steps(size.height)
                        .flat_map(|y| steps(size.width).map(move |x| Point::new(x, y)))
                        .collect();
                    for (point, hand) in points.iter().zip(hands(&mut window, &points)) {
                        let is_control = matches!(
                            hand,
                            Interaction::Pointer
                                | Interaction::Text
                                | Interaction::Grab
                                | Interaction::Grabbing
                        );
                        if is_control {
                            seen += 1;
                            let is_known = known.iter().any(|bounds| bounds.contains(*point));
                            assert!(is_known, "{hand:?} at {point:?} in {size:?} is no stop");
                        }
                    }
                }
            }
            assert!(seen > 1000, "{seen}");
        },
    );
}

#[test]
fn the_list_of_controls_is_that_of_the_screen() {
    alone("the_list_of_controls_is_that_of_the_screen", || {
        for size in [HIGH, THIN] {
            let uncovered = |window: &Window| !window.app.shows_menu;
            for mut window in pages(size).into_iter().filter(uncovered) {
                let shown: Vec<Id> = spots(&mut window)
                    .into_iter()
                    .map(|(id, ..)| id)
                    .filter(|id| !is_a_line(&window.app, id))
                    .collect();
                let listed: Vec<Id> = controls(&window.app)
                    .into_iter()
                    .map(|(id, _)| id.into())
                    .collect();
                assert_eq!(shown, listed);
            }
        }
    });
}

fn traces(window: &Window) -> Json {
    let app = &window.app;
    let open = app.section().and_then(|section| section.open());
    json!({
        "chosen": app.chosen,
        "page": app.section().map(|section| section.page),
        "menu": app.shows_menu,
        "words": app.search.words,
        "changes": open.map(|open| &open.changes),
        "marked": open.map(|open| &open.marked),
        "list": open.and_then(|open| open.list.as_ref()).map(|list| (&list.field, list.slot)),
        "notice": app.section().map(|section| format!("{:?}", section.notice)),
    })
}

#[test]
fn enter_and_space_do_what_a_click_does() {
    alone("enter_and_space_do_what_a_click_does", || {
        let changed = |size| {
            let mut window = open(size);
            tell(&mut window, Message::Set("switch".into(), false.into()));
            tell(&mut window, Message::Ran(0, Err("It did not work".into())));
            window
        };
        let mut tried = 0;
        for size in [HIGH, THIN] {
            for (id, is_off) in controls(&changed(size).app) {
                let own = part(&changed(size).app, &id);
                let opens_a_dialog = id.ends_with("/choose");
                if is_off || own.press.is_none() || opens_a_dialog {
                    continue;
                }
                let mut by_mouse = changed(size);
                let before = traces(&by_mouse);
                let place = spot(&mut by_mouse, &id);
                by_mouse.press_at(Point::new(place.x + 12.0, place.center_y()));
                let after = traces(&by_mouse);
                for press in [Named::Enter, Named::Space] {
                    let mut by_key = changed(size);
                    go(&mut by_key, &id);
                    assert_eq!(traces(&by_key), before, "{id}");
                    key(&mut by_key, press);
                    assert_eq!(traces(&by_key), after, "{id} with {press:?}");
                }
                tried += 1;
            }
        }
        assert!(tried > 40, "{tried}");
    });
}

#[test]
fn tab_walks_over_the_controls_and_passes_the_list_of_pages_in_one_step() {
    alone(
        "tab_walks_over_the_controls_and_passes_the_list_of_pages_in_one_step",
        || {
            let mut window = open(HIGH);
            assert_eq!(window.app.ring(), None);
            let mut walked = Vec::new();
            loop {
                tab(&mut window);
                if walked.first().is_some_and(|first| first == ring(&window)) {
                    break;
                }
                walked.push(ring(&window).to_owned());
            }
            assert_eq!(walked[..3], [FIND, "page 0 0", "field name/reset"]);
            assert_eq!(walked.last().unwrap(), "field desk/monitor DP-2");
            let usable = controls(&window.app).into_iter();
            let usable = usable.filter(|(id, is_off)| {
                let is_other = id.starts_with("place ") || *id == "page 0 1";
                !is_off && !is_other
            });
            assert_eq!(walked, usable.map(|(id, _)| id).collect::<Vec<_>>());
            back(&mut window);
            assert_eq!(ring(&window), "field desk/monitor DP-2");
            go(&mut window, "page 0 0");
            key(&mut window, Named::ArrowDown);
            assert_eq!(ring(&window), "page 0 1");
            key(&mut window, Named::ArrowDown);
            assert_eq!(ring(&window), "place 1");
            key(&mut window, Named::ArrowUp);
            key(&mut window, Named::ArrowUp);
            assert_eq!(ring(&window), "page 0 0");
            back(&mut window);
            assert_eq!(ring(&window), FIND);
        },
    );
}

fn value(window: &Window, id: &str) -> Json {
    let open = window.app.section().unwrap().open().unwrap();
    open.value(open.description.field(id).unwrap()).clone()
}

#[test]
fn a_text_is_typed_where_the_keyboard_is() {
    alone("a_text_is_typed_where_the_keyboard_is", || {
        let mut window = open(HIGH);
        go(&mut window, "field name/control");
        window.key(Named::End);
        key(&mut window, Named::Space);
        window.write("and");
        assert_eq!(value(&window, "name"), "words and");
        go(&mut window, "field font/size");
        window.key(Named::End);
        window.key(Named::Backspace);
        window.write("2");
        assert_eq!(value(&window, "font"), "Sans 12");
        go(&mut window, "field switch/control");
        window.write("nothing");
        assert_eq!(value(&window, "font"), "Sans 12");
        assert_eq!(value(&window, "name"), "words and");
    });
}

#[test]
fn arrows_change_a_slider() {
    alone("arrows_change_a_slider", || {
        let mut window = open(HIGH);
        go(&mut window, "field speed/control");
        key(&mut window, Named::ArrowRight);
        assert_eq!(value(&window, "speed"), 1.1);
        strike(&mut window, Named::ArrowRight, Modifiers::empty(), true);
        assert_eq!(value(&window, "speed"), 1.2);
        strike(&mut window, Named::ArrowLeft, Modifiers::SHIFT, false);
        assert_eq!(value(&window, "speed"), 0.2);
        strike(&mut window, Named::ArrowLeft, Modifiers::SHIFT, false);
        assert_eq!(value(&window, "speed"), 0);
        assert_eq!(ring(&window), "field speed/control");
        key(&mut window, Named::ArrowDown);
        assert_ne!(ring(&window), "field speed/control");
        assert_eq!(value(&window, "speed"), 0);
    });
}

#[test]
fn a_choice_is_made_with_the_keyboard() {
    alone("a_choice_is_made_with_the_keyboard", || {
        let has_list = |window: &Window| {
            let open = window.app.section().unwrap().open().unwrap();
            open.list.is_some()
        };
        let mut window = open(HIGH);
        for take in [Named::Enter, Named::Space] {
            tell(&mut window, Message::Discard);
            go(&mut window, "field layout/control");
            key(&mut window, Named::Enter);
            assert!(has_list(&window));
            key(&mut window, Named::ArrowDown);
            key(&mut window, Named::ArrowDown);
            key(&mut window, take);
            assert!(!has_list(&window));
            assert_eq!(value(&window, "layout"), "c");
            assert_eq!(ring(&window), "field layout/control");
        }
        key(&mut window, Named::Enter);
        key(&mut window, Named::Escape);
        assert!(!has_list(&window));
        key(&mut window, Named::Enter);
        key(&mut window, Named::ArrowUp);
        tab(&mut window);
        assert!(!has_list(&window));
        assert_eq!(value(&window, "layout"), "c");
        assert_eq!(ring(&window), "field colour/reset");
    });
}

#[test]
fn a_list_is_changed_with_the_keyboard() {
    alone("a_list_is_changed_with_the_keyboard", || {
        let mut window = open(HIGH);
        go(&mut window, "field apps/add");
        key(&mut window, Named::Enter);
        window.write("three");
        key(&mut window, Named::Enter);
        assert_eq!(value(&window, "apps"), json!(["a", "b", "c"]));
        go(&mut window, "field apps/item 2 up");
        key(&mut window, Named::Enter);
        assert_eq!(value(&window, "apps"), json!(["a", "c", "b"]));
        assert_eq!(ring(&window), "field apps/item 1 up");
        key(&mut window, Named::Enter);
        assert_eq!(value(&window, "apps"), json!(["c", "a", "b"]));
        assert_eq!(ring(&window), "field apps/item 0");
        go(&mut window, "field apps/item 0 remove");
        key(&mut window, Named::Enter);
        assert_eq!(value(&window, "apps"), json!(["a", "b"]));
        assert_eq!(ring(&window), "field apps/item 0 remove");
    });
}

#[test]
fn the_ring_stays_near_when_its_control_goes_away() {
    alone("the_ring_stays_near_when_its_control_goes_away", || {
        let mut window = open(HIGH);
        go(&mut window, "field switch/reset");
        key(&mut window, Named::Enter);
        assert_eq!(value(&window, "switch"), false);
        assert_eq!(ring(&window), "field switch/control");
        go(&mut window, "discard");
        key(&mut window, Named::Enter);
        assert_eq!(ring(&window), "field desk/monitor DP-2");
        go(&mut window, "field switch/control");
        key(&mut window, Named::Space);
        go(&mut window, "apply");
        drop(window.app.update(Message::Apply));
        assert_eq!(ring(&window), "apply");
        assert!(part(&window.app, "apply").is_off);
        drop(window.app.update(Message::Applied(0, Ok(()))));
        assert_eq!(ring(&window), "field desk/monitor DP-2");
        assert_eq!(part(&window.app, "status").name, "Saved");
    });
}

#[test]
fn a_held_key_presses_once() {
    alone("a_held_key_presses_once", || {
        let mut window = open(HIGH);
        go(&mut window, "field switch/control");
        key(&mut window, Named::Space);
        strike(&mut window, Named::Space, Modifiers::empty(), true);
        assert_eq!(value(&window, "switch"), false);
    });
}

#[test]
fn a_ring_is_drawn_on_top_and_nothing_moves() {
    alone("a_ring_is_drawn_on_top_and_nothing_moves", || {
        for size in [HIGH, THIN] {
            let mut window = open(size);
            let texts = window.texts();
            let places = spots(&mut window);
            let before = window.picture("ring-none");
            let ids = controls(&window.app);
            for (id, _) in ids.into_iter().filter(|(_, is_off)| !is_off) {
                go(&mut window, &id);
                assert_eq!(window.texts(), texts, "{id}");
                assert_eq!(spots(&mut window), places, "{id}");
                let own = spot(&mut window, &id).expand(6.0);
                let after = window.picture(&format!("ring-{}", id.replace(['/', ' '], "-")));
                let mut changed = 0;
                for (x, y, pixel) in after.enumerate_pixels() {
                    if pixel != before.get_pixel(x, y) {
                        let point = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                        assert!(own.contains(point), "{id} changes {point:?}");
                        changed += 1;
                    }
                }
                assert!(changed > 100, "the ring of {id} is not seen");
            }
        }
    });
}

#[test]
fn a_reader_gets_the_place_of_a_control_only_while_it_reads() {
    alone(
        "a_reader_gets_the_place_of_a_control_only_while_it_reads",
        || {
            let mut window = open(HIGH);
            let place = spot(&mut window, "field switch/control");
            let (sender, _asks) = tokio::sync::mpsc::unbounded_channel();
            tell(&mut window, Message::Act(Act::Ask(Ask::Here(sender))));
            window.picture("not-read");
            assert!(window.app.spots().is_empty());
            tell(&mut window, Message::Act(Act::Ask(Ask::Start)));
            window.send([Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))]);
            let app = &window.app;
            let parts = app.outline();
            let tree = reader::tree(&parts, None, app.spots());
            let switch = id_of("field switch/control");
            let switch = tree.nodes.iter().find(|(id, _)| *id == switch);
            let bounds = switch.unwrap().1.bounds().unwrap();
            assert_eq!((bounds.x0 as f32, bounds.y0 as f32), (place.x, place.y));
            assert_eq!(bounds.width() as f32, place.width);
            tell(&mut window, Message::Act(Act::Ask(Ask::Stop)));
            assert!(window.app.spots().is_empty());
        },
    );
}

#[test]
fn the_control_with_the_keyboard_is_scrolled_into_view() {
    alone(
        "the_control_with_the_keyboard_is_scrolled_into_view",
        || {
            let mut window = open(Size::new(1040.0, 420.0));
            let before = window.picture("low");
            for _ in 0..60 {
                tab(&mut window);
                let on = ring(&window).to_owned();
                let seen = spot(&mut window, &on);
                assert!(seen.height > 5.0, "{on} is {seen:?}");
                assert_ne!(window.picture("low-ring"), before, "{on}");
            }
        },
    );
}

#[test]
fn page_down_and_page_up_scroll_the_page_or_a_long_error() {
    alone(
        "page_down_and_page_up_scroll_the_page_or_a_long_error",
        || {
            let mut window = open(Size::new(1040.0, 420.0));
            let wanted = Id::from("field several/option a");
            let is_seen = |window: &mut Window| {
                let spots = spots(window);
                spots
                    .iter()
                    .any(|(id, _, seen)| *id == wanted && seen.is_some())
            };
            assert!(!is_seen(&mut window));
            key(&mut window, Named::PageDown);
            key(&mut window, Named::PageDown);
            assert!(is_seen(&mut window));
            key(&mut window, Named::PageUp);
            key(&mut window, Named::PageUp);
            assert!(!is_seen(&mut window));
            let error = (0..40).map(|line| format!("Mistake {line}\n")).collect();
            tell(&mut window, Message::Ran(0, Err(error)));
            go(&mut window, "close");
            let top = window.picture("error-top");
            key(&mut window, Named::PageDown);
            assert_ne!(window.picture("error-next"), top);
            key(&mut window, Named::PageUp);
            assert_eq!(window.picture("error-back"), top);
        },
    );
}

#[test]
fn a_click_takes_the_ring_away_and_the_walk_goes_on_there() {
    alone(
        "a_click_takes_the_ring_away_and_the_walk_goes_on_there",
        || {
            let mut window = open(HIGH);
            tab(&mut window);
            let place = spot(&mut window, "field switch/control");
            window.press_at(place.center());
            assert_eq!(window.app.ring(), None);
            assert_eq!(value(&window, "switch"), false);
            key(&mut window, Named::Enter);
            assert_eq!(value(&window, "switch"), false);
            tab(&mut window);
            assert_eq!(ring(&window), "field several/reset");
            window.press_at(Point::new(700.0, 2380.0));
            assert_eq!(window.app.ring(), None);
        },
    );
}

#[test]
fn a_covered_page_is_not_read_and_not_reached() {
    alone("a_covered_page_is_not_read_and_not_reached", || {
        let has_fields = |window: &Window| {
            let is_field = |part: &Part| part.id.starts_with("field ") || part.id == "group 0";
            find(&window.app.outline(), &is_field).is_some()
        };
        for size in [HIGH, THIN] {
            let mut window = open(size);
            assert!(has_fields(&window));
            tell(&mut window, Message::Find);
            window.write("sw");
            assert!(!has_fields(&window));
            assert!(is_there(&window.app, "hit 0 switch"));
            let hidden = Point::new(size.width - 60.0, 700.0);
            window.press_at(hidden);
            assert_ne!(
                window.app.touched().map(|on| on.starts_with("field ")),
                Some(true)
            );
            for _ in 0..8 {
                tab(&mut window);
                assert!(!ring(&window).starts_with("field "), "{}", ring(&window));
            }
        }
        let mut window = open(THIN);
        assert!(!is_there(&window.app, "places"));
        go(&mut window, "menu");
        key(&mut window, Named::Enter);
        assert!(window.app.shows_menu && !has_fields(&window));
        assert_eq!(part(&window.app, "menu").is_open, Some(true));
        go(&mut window, "page 0 1");
        key(&mut window, Named::Enter);
        assert!(!window.app.shows_menu);
        assert_eq!(ring(&window), "field other/control");
    });
}

#[test]
fn a_result_leads_to_its_control() {
    alone("a_result_leads_to_its_control", || {
        let mut window = open(HIGH);
        tell(&mut window, Message::Find);
        window.write("switch");
        assert_eq!(window.app.touched(), Some(FIND));
        key(&mut window, Named::Enter);
        assert!(!window.app.search.is_on());
        assert_eq!(ring(&window), "field switch/control");
        key(&mut window, Named::Space);
        assert_eq!(value(&window, "switch"), false);
        tell(&mut window, Message::Find);
        window.write("switch");
        tab(&mut window);
        assert_eq!(ring(&window), "clear");
        key(&mut window, Named::Enter);
        assert!(!window.app.search.is_on());
        assert_eq!(ring(&window), FIND);
        window.write("colour");
        assert_eq!(window.app.search.words, "colour");
        key(&mut window, Named::Escape);
        assert!(!window.app.search.is_on());
    });
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef<'_>) {}
    fn node_updated(&mut self, _: &NodeRef<'_>, _: &NodeRef<'_>) {}
    fn focus_moved(&mut self, _: Option<&NodeRef<'_>>, _: Option<&NodeRef<'_>>) {}
    fn node_removed(&mut self, _: &NodeRef<'_>) {}
}

fn update(app: &App) -> TreeUpdate {
    let parts = app.outline();
    let tree = reader::tree(&parts, app.reads(&parts).as_deref(), &[]);
    TreeUpdate {
        nodes: tree.nodes,
        tree: Some(TreeInfo::new(NodeId(0))),
        tree_id: TreeId::ROOT,
        focus: tree.focus,
    }
}

fn focus(app: &App) -> String {
    let update = update(app);
    let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
    focused.unwrap().1.label().unwrap_or_default().to_owned()
}

#[test]
fn a_reader_accepts_every_tree_and_every_control_has_a_name() {
    alone(
        "a_reader_accepts_every_tree_and_every_control_has_a_name",
        || {
            let mut tree = Tree::new(update(&open(WIDE).app), true);
            for size in [HIGH, THIN] {
                let mut windows = pages(size);
                for list in ["font", "layout", "apps"] {
                    let mut window = open(size);
                    tell(&mut window, Message::Unfold(list.into(), None));
                    windows.push(window);
                }
                let mut found = open(size);
                tell(&mut found, Message::Find);
                found.write("a");
                windows.push(found);
                windows.push(Window::of(App::new(Palette::default(), None), size));
                for window in &windows {
                    let parts = window.app.outline();
                    for stop in stops(&parts) {
                        assert!(!stop.name.trim().is_empty(), "{}", stop.id);
                        assert!(!stop.name.contains("{}"), "{}", stop.name);
                    }
                    tree.update_and_process_changes(update(&window.app), &mut Quiet);
                }
            }
        },
    );
}

#[test]
fn a_program_that_names_two_things_alike_does_no_harm() {
    let same = json!([{"value": "a", "label": "One"}, {"value": "a", "label": "Two"}]);
    let fields = json!([
        {"id": "several", "label": "Several", "type": "several", "value": [], "options": same},
        {"id": "layout", "label": "Layout", "type": "choice", "value": "a", "options": same},
    ]);
    let pages = json!([{"title": "All", "groups": [{"fields": fields}]}]);
    let mut app = app_of(&[json!({"protocol": 1, "pages": pages})]);
    drop(app.update(Message::Unfold("layout".into(), None)));
    let update = update(&app);
    let named = |name| {
        update
            .nodes
            .iter()
            .filter(|(_, node)| node.label() == Some(name))
            .count()
    };
    assert_eq!((named("One"), named("Two")), (2, 2));
    drop(Tree::new(update, true));
    drop(app.update(Message::Fold));
    let mut last = String::new();
    for _ in 0..20 {
        drop(app.update(Message::Act(Act::Tab(1))));
        last = app.ring().unwrap().to_owned();
        if last == "field layout/control" {
            break;
        }
    }
    assert_eq!(last, "field layout/control");
}

#[test]
fn a_reader_gets_roles_values_states_and_descriptions() {
    let mut app = app_of(&[every_kind(), login()]);
    let told = |app: &App, id: &str| {
        let update = update(app);
        let node = update
            .nodes
            .into_iter()
            .find(|(known, _)| *known == id_of(id));
        node.unwrap_or_else(|| panic!("{id} is not told")).1
    };
    let name = told(&app, "field name/control");
    assert_eq!(
        (name.role(), name.label(), name.value()),
        (Role::TextInput, Some("Name"), Some("words"))
    );
    assert_eq!(name.description(), Some("Shown at the top."));
    let speed = told(&app, "field speed/control");
    assert_eq!(
        (speed.role(), speed.label()),
        (Role::Slider, Some("Speed (s)"))
    );
    assert_eq!(
        (speed.numeric_value(), speed.max_numeric_value()),
        (Some(1.0), Some(2.0))
    );
    let layout = told(&app, "field layout/control");
    assert_eq!(
        (layout.role(), layout.label(), layout.is_expanded()),
        (Role::ComboBox, Some("Layout, One"), Some(false))
    );
    assert_eq!(
        told(&app, "field switch/control").toggled(),
        Some(true.into())
    );
    assert_eq!(
        told(&app, "field several/option b").toggled(),
        Some(false.into())
    );
    assert_eq!(told(&app, "field font/size").label(), Some("Size of Font"));
    assert!(told(&app, "field off/control").is_disabled());
    let leave = told(&app, "field phones/button phones.leave");
    assert_eq!(leave.label(), Some("Phones, Disconnect"));
    assert_eq!(leave.description(), Some("Connected"));
    assert!(!leave.is_disabled());
    assert!(told(&app, "field phones/button phones.open").is_disabled());
    assert!(told(&app, "apply").is_disabled());
    assert_eq!(
        told(&app, "field desk/monitor DP-1").description(),
        Some("Left one. The arrow keys move it")
    );
    assert_eq!(
        told(&app, "field picture/choose").description(),
        Some("Set")
    );
    assert_eq!(told(&app, "page 0 0").is_selected(), Some(true));
    drop(app.update(Message::Set("colour".into(), "#12".into())));
    let colour = told(&app, "field colour/control");
    assert!(colour.invalid().is_some());
    assert_eq!(
        colour.description(),
        Some("Changed, not applied. Not complete")
    );
    assert_eq!(told(&app, "page 0 0").description(), Some("Has changes"));
}

#[test]
fn the_reader_hears_what_happens() {
    let mut app = app_of(&[every_kind(), login()]);
    let live = |app: &App, id: &str| {
        let part = part(app, id);
        (part.name, part.live)
    };
    let polite = |words: &str| (words.to_owned(), Some(Live::Polite));
    assert_eq!(live(&app, "status"), polite("No changes"));
    drop(app.update(Message::Set("switch".into(), false.into())));
    assert_eq!(live(&app, "status"), polite("1 change"));
    drop(app.update(Message::Apply));
    assert_eq!(live(&app, "status"), polite("Saving"));
    drop(app.update(Message::Applied(0, Err("It did not work".into()))));
    assert_eq!(
        live(&app, "failure"),
        ("It did not work".into(), Some(Live::Assertive))
    );
    let close = update(&app)
        .nodes
        .into_iter()
        .find(|(id, _)| *id == id_of("close"));
    assert_eq!(close.unwrap().1.live(), Some(Live::Off));
    drop(app.update(Message::Apply));
    drop(app.update(Message::Applied(0, Ok(()))));
    assert_eq!(live(&app, "status"), polite("Saved"));
    drop(app.update(Message::Seek("switch".into())));
    assert_eq!(live(&app, "count"), polite("1 result"));
    drop(app.update(Message::Seek("no such thing".into())));
    assert_eq!(live(&app, "count"), polite("0 results"));
}

#[test]
fn the_reader_follows_the_marked_line() {
    let mut app = app_of(&[every_kind(), login()]);
    assert_eq!(focus(&app), "Settings");
    drop(app.update(Message::Find));
    assert_eq!(focus(&app), "Search all settings");
    drop(app.update(Message::Seek("s".into())));
    let first = app.search.hits[0].label.clone();
    assert_eq!(focus(&app), first);
    drop(app.update(Message::Move(1)));
    assert_eq!(focus(&app), app.search.hits[1].label);
    let before = update(&app).focus;
    drop(app.update(Message::Seek("speed".into())));
    assert_eq!(focus(&app), "Speed");
    assert_ne!(update(&app).focus, before);
    drop(app.update(Message::Leave));
    drop(app.update(Message::Unfold("layout".into(), None)));
    assert_eq!(focus(&app), "One");
    drop(app.update(Message::Step(1)));
    assert_eq!(focus(&app), "Two");
    drop(app.update(Message::Take));
    assert_eq!(part(&app, "field layout/control").name, "Layout, Two");
}

fn ask(app: &mut App, id: &str, action: Action, data: Option<ActionData>) {
    let request = ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: id_of(id),
        data,
    };
    drop(app.update(Message::Act(Act::Ask(Ask::Do(request)))));
}

#[test]
fn a_reader_uses_the_controls() {
    let mut app = app_of(&[every_kind(), login()]);
    let value = |app: &App, id: &str| {
        let open = app.section().unwrap().open().unwrap();
        open.value(open.description.field(id).unwrap()).clone()
    };
    ask(&mut app, "field switch/control", Action::Click, None);
    assert_eq!(value(&app, "switch"), false);
    let half = Some(ActionData::NumericValue(1.52));
    ask(&mut app, "field speed/control", Action::SetValue, half);
    assert_eq!(value(&app, "speed"), 1.5);
    ask(&mut app, "field speed/control", Action::Increment, None);
    assert_eq!(value(&app, "speed"), 1.6);
    let much = Some(ActionData::NumericValue(99.0));
    ask(&mut app, "field speed/control", Action::SetValue, much);
    assert_eq!(value(&app, "speed"), 2);
    ask(&mut app, "field layout/control", Action::Expand, None);
    ask(&mut app, "pick c", Action::Click, None);
    assert_eq!(value(&app, "layout"), "c");
    ask(&mut app, "field name/control", Action::Focus, None);
    assert_eq!(app.ring(), Some("field name/control"));
    ask(&mut app, "page 0 1", Action::Click, None);
    assert_eq!(app.section().unwrap().page, 1);
    ask(&mut app, "field name/control", Action::Focus, None);
    ask(&mut app, "field off/control", Action::Click, None);
    assert_ne!(app.ring(), Some("field name/control"));
    drop(app.update(Message::Seek("switch".into())));
    ask(&mut app, "hit 0 switch", Action::Click, None);
    assert_eq!(app.touched(), Some("field switch/control"));
}
