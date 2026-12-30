mod window;

use iced::advanced::widget::Id;
use iced::keyboard::key::Named;
use iced::{Rectangle, Size};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use window::{Window, press_id, spots};
use zestshell_common::command::Printed;
use zestshell_settings::app::{App, Message, Open};
use zestshell_settings::bus::Listed;
use zestshell_settings::outline::{Part, find, of_field, stops};
use zestshell_settings::own::{self, Act as Own, Slot, Way};
use zestshell_settings::palette::Palette;
use zestshell_settings::walk::Act;
use zestshell_settings_protocol::{Description, Registration};

const WIDE: Size = Size::new(1700.0, 2400.0);
const USUAL: Size = Size::new(1040.0, 2800.0);
const THIN: Size = Size::new(480.0, 4200.0);
const SIZES: [Size; 3] = [WIDE, USUAL, THIN];
const LINE: &str =
    r#"{"text": "80%", "percentage": 80, "class": "discharging", "tooltip": "Pad, 80%"}"#;

fn part(name: &str, keys: &Json) -> Json {
    let id = |role: &str| format!("own.{name}.{role}");
    let word = |role: &str| keys[role].as_str().unwrap_or_default().to_owned();
    let text = |role: &str, label: &str| json!({"id": id(role), "label": label, "type": "text", "value": word(role), "usual": ""});
    let choice = |role: &str, label: &str, value: &str, usual: &str, options: Json| {
        json!({"id": id(role), "label": label, "type": "choice", "spread": true, "value": value,
               "usual": usual, "options": options})
    };
    let place = choice(
        "place",
        "Place",
        keys["place"].as_str().unwrap_or("none"),
        "none",
        json!([{"value": "none", "label": "Not in the bar", "note": "Only a preview."},
               {"value": "left", "label": "Left", "note": "Last."},
               {"value": "middle", "label": "Middle", "note": "Last."},
               {"value": "right", "label": "Right", "note": "Last."}]),
    );
    let when = choice(
        "when",
        "When",
        keys["when"].as_str().unwrap_or("stays"),
        "stays",
        json!([{"value": "stays", "label": "Keeps running", "note": "It stays open."},
               {"value": "timed", "label": "Timed", "note": "It also runs after a click."},
               {"value": "once", "label": "Once", "note": "When the shell starts."}]),
    );
    let act = |role: &str, label: &str| {
        json!({"id": id(role), "label": format!("{label} this part"), "type": "action",
               "button": label})
    };
    json!({"id": format!("own.{name}"), "title": name, "named": true, "sign": "gamepad-2",
    "state": "Not in the bar", "tabs": [{"title": "", "groups": [
        {"title": "", "fields": [place]},
        {"title": "What it runs", "fields": [
            text("run", "Command"), when,
            {"id": id("every"), "label": "Time", "type": "choice", "value": "30",
             "usual": "30", "when": {"id": id("when"), "values": ["timed"]},
             "options": [{"value": "30", "label": "Every 30 seconds"},
                         {"value": "60", "label": "Every minute"}]}]},
        {"title": "This part", "fields": [
            {"id": id("name"), "label": "Name", "type": "text", "value": name, "usual": name},
            text("battery", "Show as a battery"), act("copy", "Duplicate"),
            act("remove", "Remove")]},
        {"title": "How it looks", "fields": [
            text("icon", "Icon"), text("icons", "Icons for its states"),
            text("text", "Text"), text("tip", "Text under the pointer"),
            text("longest", "When there is nothing to show")]},
        {"title": "What the mouse does", "fields": [
            text("click", "Click"), text("right-click", "Right click"),
            text("middle-click", "Middle click"), text("wheel-up", "Wheel up"),
            text("wheel-down", "Wheel down")]},
    ]}]})
}

fn adds() -> Json {
    let form = |id: &str, label: &str, button: &str, inputs: Json| {
        json!({"id": id, "label": label, "type": "form", "icon": "plus", "inputs": inputs,
               "buttons": [{"id": id, "label": button, "sends": true}]})
    };
    json!({"id": "new", "title": "New part", "adds": true, "sign": "plus", "tabs": [
    {"title": "", "groups": [{"title": "", "fields": [
        form("new-part", "Start from scratch", "Add part", json!([
            {"id": "name", "label": "Name", "type": "text", "min": 1},
            {"id": "run", "label": "Command", "type": "text"}])),
        form("new-waybar", "Paste a waybar module", "Add", json!([
            {"id": "module", "label": "A module", "type": "text", "min": 1, "tall": true}])),
    ]}]}]})
}

fn pages() -> Json {
    let pad = json!({"run": "pad show", "icon": "gamepad-2", "longest": "100%",
                     "click": "pad open", "battery": "Pad"});
    let button = json!({"icon": "power", "place": "left"});
    let steps = json!({"run": "load", "icons": "cpu, gauge, zap", "place": "right"});
    json!([{"title": "Your own parts", "note": "Commands and buttons of yours.",
            "own": {"undo": {"id": "own.undo", "label": "Undo"}},
            "items": [part("pad", &pad), part("button", &button), part("load", &steps), adds()]}])
}

fn open(size: Size, item: &str) -> Window {
    let place = Registration {
        id: "shell".into(),
        name: "Shell".into(),
        bus: "org.example.shell".into(),
        ..Registration::default()
    };
    let listed = Listed {
        places: vec![place],
        mistakes: Vec::new(),
    };
    let mut window = Window::of(App::new(Palette::default(), None), size);
    drop(window.app.update(Message::Listed(Ok(listed))));
    let text = json!({"protocol": 1, "pages": pages()}).to_string();
    let description = Description::read(text.as_bytes());
    assert_eq!(description.as_ref().err(), None);
    drop(
        window
            .app
            .update(Message::Described(0, 1, Box::new(description))),
    );
    drop(window.app.update(Message::Waited));
    drop(window.app.update(Message::Page(0, 0)));
    drop(window.app.update(Message::Item(item.into())));
    let is_narrow = size.width < 600.0;
    drop(window.app.update(Message::Act(Act::Narrow(is_narrow))));
    if item != "new" {
        let line = printed(LINE, None);
        drop(
            window
                .app
                .update(Message::Own(Own::Said(item.into(), Some(line)))),
        );
    }
    window.picture(&format!("own-{item}-{}", size.width));
    window
}

fn printed(raw: &str, failed: Option<i32>) -> Printed {
    Printed {
        raw: raw.into(),
        code: failed,
        failed: failed.is_some(),
    }
}

fn send(window: &mut Window, act: Own) {
    drop(window.app.update(Message::Own(act)));
}

fn opened(app: &App) -> &Open {
    app.section().unwrap().open().unwrap()
}

fn changes(window: &Window) -> Json {
    json!(opened(&window.app).changes)
}

fn said(window: &Window) -> Option<&str> {
    window.app.section().unwrap().said.as_deref()
}

fn of(role: &str) -> String {
    format!("own.pad.{role}")
}

fn control(role: &str) -> String {
    of_field(&of(role), "control")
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

fn is_same(before: &BTreeMap<String, Rectangle>, after: &BTreeMap<String, Rectangle>, why: &str) {
    for (id, place) in before {
        let now = after.get(id);
        assert_eq!(Some(place), now, "{id} moved: {why}");
    }
}

fn is_the_screen(window: &mut Window, why: &str) {
    let parts = window.app.outline();
    let listed: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
    let known: Vec<_> = listed.iter().map(|id| (id, Id::from(id.clone()))).collect();
    let shown = spots(window).into_iter().map(|(id, ..)| id);
    let shown: Vec<String> = shown
        .filter_map(|id| Some(known.iter().find(|(_, own)| *own == id)?.0.clone()))
        .collect();
    assert_eq!(shown, listed, "{why}");
}

fn with<T>(window: &Window, id: &str, read: impl FnOnce(&Part) -> T) -> T {
    let parts = window.app.outline();
    let part = find(&parts, &|part: &Part| part.id == id);
    read(part.unwrap_or_else(|| panic!("{id} is not listed")))
}

fn is_off(window: &Window, id: &str) -> bool {
    with(window, id, |part| part.is_off)
}

#[test]
fn the_controls_are_listed_as_they_are_shown() {
    for size in SIZES {
        for item in ["own.pad", "own.button", "own.load", "new"] {
            let mut window = open(size, item);
            is_the_screen(&mut window, &format!("{item} {}", size.width));
        }
        let mut window = open(size, "own.pad");
        for act in [
            Own::Way(Way::Steps),
            Own::Slot(Slot::At(1)),
            Own::Sign("zap"),
            Own::More,
            Own::Way(Way::States),
            Own::AddState,
            Own::Slot(Slot::At(1)),
            Own::Hold("wheel-up", true),
            Own::Hold("battery", false),
            Own::Hold("longest", false),
            Own::Write("run", String::new()),
            Own::Way(Way::One),
            Own::Slot(Slot::One),
        ] {
            let why = format!("{act:?} {}", size.width);
            send(&mut window, act);
            window.picture("own-acts");
            is_the_screen(&mut window, &why);
        }
    }
}

#[test]
fn nothing_moves_when_values_change() {
    for size in SIZES {
        let mut window = open(size, "own.pad");
        let before = places(&mut window);
        let failed = printed("pad: no such command\nTry pad help\nor pad list\n", Some(2));
        for act in [
            Own::Test(100),
            Own::Test(3),
            Own::Live,
            Own::Press("click"),
            Own::Press("wheel-down"),
            Own::Said("own.pad".into(), Some(printed(&"long ".repeat(200), None))),
            Own::Said("own.pad".into(), Some(printed(LINE, None))),
            Own::Write("run", "pad shows".into()),
            Own::Tried("own.pad".into(), "pad shows".into(), Ok(failed)),
            Own::Write("run", "pad ".repeat(80)),
            Own::Write("text", "CPU {} of {percentage}".into()),
            Own::Write("tip", "words ".repeat(60)),
            Own::Write("longest", "100 % of it all".into()),
            Own::Hold("longest", false),
            Own::Hold("longest", true),
            Own::Hold("battery", false),
            Own::Hold("battery", true),
            Own::Write("name", "a name that is as long as they can be here".into()),
            Own::Write("name", String::new()),
            Own::Write("run", String::new()),
        ] {
            let why = format!("{act:?} {}", size.width);
            let is_button = matches!(&act, Own::Write("run", words) if words.is_empty());
            let prints_more = matches!(
                &act,
                Own::Said(_, Some(_)) | Own::Write("text" | "longest", _) | Own::Hold("longest", _)
            );
            send(&mut window, act);
            let mut after = places(&mut window);
            if prints_more || is_button {
                after.insert("own part".into(), before["own part"]);
            }
            is_same(&before, &after, &why);
            if prints_more {
                send(&mut window, Own::Back("text"));
                send(&mut window, Own::Back("longest"));
            }
        }
        for (role, value) in [
            ("place", "left"),
            ("place", "right"),
            ("when", "timed"),
            ("when", "once"),
        ] {
            drop(window.app.update(Message::Set(of(role), value.into())));
            let mut after = places(&mut window);
            after.insert("own part".into(), before["own part"]);
            is_same(&before, &after, value);
        }
        window.picture(&format!("own-changed-{}", size.width));
    }
}

#[test]
fn a_test_value_is_shown_and_not_saved() {
    let mut window = open(USUAL, "own.pad");
    let fact = |window: &Window, at: usize| {
        with(window, &format!("own fact {at}"), |part| part.name.clone())
    };
    assert_eq!(fact(&window, 1), "Percentage: 80");
    assert!(is_off(&window, "own live"));
    drop(
        window
            .app
            .update(Message::Set(own::TEST.into(), json!(15.0))),
    );
    assert_eq!(fact(&window, 0), "Text: 15%");
    assert_eq!(fact(&window, 1), "Percentage: 15");
    assert_eq!(changes(&window), json!({}));
    press_id(&mut window, "own live");
    assert_eq!(fact(&window, 1), "Percentage: 80");
}

#[test]
fn an_icon_is_chosen_for_each_step() {
    let mut window = open(USUAL, "own.load");
    let icons = |window: &Window| changes(window)["own.load.icons"].clone();
    press_id(&mut window, "own icon 0");
    press_id(&mut window, "own sign moon");
    assert_eq!(icons(&window), "moon, gauge, zap");
    press_id(&mut window, "own more");
    assert_eq!(icons(&window), "moon, gauge, zap, zap");
    press_id(&mut window, "own more");
    assert!(is_off(&window, "own more"));
    for _ in 0..3 {
        press_id(&mut window, "own less");
    }
    assert!(is_off(&window, "own less"));
    assert_eq!(icons(&window), "moon, gauge");
    press_id(&mut window, "own way One");
    let one = json!({"own.load.icon": "moon", "own.load.icons": null});
    assert_eq!(changes(&window), one);
    press_id(&mut window, "own way Steps");
    assert_eq!(icons(&window), "moon, gauge");
    send(&mut window, Own::Back("icon"));
    assert_eq!(changes(&window), json!({}));
}

#[test]
fn a_state_needs_a_name_of_its_own() {
    let mut window = open(USUAL, "own.pad");
    let is_ready = |window: &Window| opened(&window.app).can_apply();
    press_id(&mut window, "own way States");
    assert_eq!(
        changes(&window),
        json!({"own.pad.icons": "discharging=gamepad-2"})
    );
    assert!(is_ready(&window) && is_off(&window, "own drop 0"));
    press_id(&mut window, "own add state");
    assert!(!is_ready(&window));
    press_id(&mut window, "own state 1");
    window.write("dis,charg=ing");
    assert_eq!(
        changes(&window)["own.pad.icons"],
        "discharging=gamepad-2, discharging=gamepad-2"
    );
    assert!(!is_ready(&window));
    window.write("2");
    assert!(is_ready(&window));
    press_id(&mut window, "own drop 0");
    assert_eq!(changes(&window)["own.pad.icons"], "discharging2=gamepad-2");
}

#[test]
fn a_name_is_not_used_twice() {
    let mut window = open(USUAL, "own.pad");
    let is_ready = |window: &Window| opened(&window.app).can_apply();
    for (name, is_good) in [
        ("button", false),
        ("", false),
        ("  ", false),
        ("pad 2", true),
    ] {
        send(&mut window, Own::Write("name", name.into()));
        assert_eq!(is_ready(&window), is_good, "{name:?}");
    }
}

#[test]
fn the_mouse_gets_a_command() {
    let mut window = open(USUAL, "own.pad");
    press_id(&mut window, "own hold wheel-up true");
    assert_eq!(changes(&window), json!({}));
    press_id(&mut window, &control("wheel-up"));
    window.write("louder");
    assert_eq!(changes(&window), json!({"own.pad.wheel-up": "louder"}));
    send(&mut window, Own::Press("wheel-up"));
    assert_eq!(said(&window), Some("Wheel up runs louder."));
    send(&mut window, Own::Press("wheel-down"));
    assert_eq!(said(&window), Some("Wheel down does nothing yet."));
    press_id(&mut window, "own part");
    assert_eq!(said(&window), Some("Click runs pad open."));
    press_id(&mut window, "own hold wheel-up false");
    assert_eq!(changes(&window), json!({}));
    assert!(!is_off(&window, "own hold wheel-up true"));
}

#[test]
fn a_command_that_fails_keeps_the_old_one() {
    let mut window = open(USUAL, "own.pad");
    let fact = |window: &Window| with(window, "own fact 0", |part| part.name.clone());
    assert!(is_off(&window, "own try") && !is_off(&window, "own again"));
    send(&mut window, Own::Write("run", "pad shows".into()));
    assert!(!is_off(&window, "own try"));
    let failed = printed("pad: no such command: shows", Some(2));
    send(
        &mut window,
        Own::Tried("own.pad".into(), "pad shows".into(), Ok(failed)),
    );
    assert_eq!(
        said(&window),
        Some("That command failed. The bar still uses the old one.")
    );
    let shown = with(&window, "own printed", |part| part.name.clone());
    assert_eq!(shown, "What went wrong: pad: no such command: shows");
    assert_eq!(fact(&window), "Text: 80%");
    assert!(is_off(&window, "own try"));
    send(&mut window, Own::Write("run", "pad now".into()));
    assert!(!is_off(&window, "own try"));
    let good = printed("55%", None);
    send(
        &mut window,
        Own::Tried("own.pad".into(), "pad now".into(), Ok(good)),
    );
    assert_eq!(fact(&window), "Text: 55%");
    send(&mut window, Own::Back("run"));
    assert_eq!(changes(&window), json!({}));
    assert_eq!(fact(&window), "Text: 80%");
}

#[test]
fn a_waybar_module_is_read_before_it_is_added() {
    for size in SIZES {
        let mut window = open(size, "new");
        let before = places(&mut window);
        let add = of_field("new-waybar", "button new-waybar");
        assert!(is_off(&window, &add));
        press_id(&mut window, &of_field("new-waybar", "input module"));
        window.write(r#""custom/sky": {"exec": "sky""#);
        assert!(is_off(&window, &add));
        is_same(&before, &places(&mut window), "half a module");
        window.write(r#", "interval": 60, "max-length": 9}"#);
        assert!(!is_off(&window, &add));
        assert_eq!(
            with(&window, &add, |part| part.name.clone()),
            "Add sky".to_owned()
        );
        is_same(&before, &places(&mut window), "a whole module");
        is_the_screen(&mut window, "a whole module");
        window.picture(&format!("own-sky-{}", size.width));
    }
}

#[test]
fn undo_takes_back_one_edit() {
    let mut window = open(USUAL, "own.pad");
    send(&mut window, Own::Write("text", "{} left".into()));
    send(&mut window, Own::Way(Way::Steps));
    drop(window.app.update(Message::Undo));
    assert_eq!(changes(&window), json!({"own.pad.text": "{} left"}));
    assert_eq!(said(&window), Some("Undone."));
}

#[test]
fn keys_reach_the_controls() {
    let mut window = open(USUAL, "own.pad");
    let go = Message::Act(Act::Go("own way One".into()));
    drop(window.app.update(go));
    window.key(Named::ArrowRight);
    window.key(Named::Enter);
    assert!(
        changes(&window)["own.pad.icons"]
            .as_str()
            .is_some_and(|icons| { icons.starts_with("battery-low") })
    );
    let go = Message::Act(Act::Go(of_field(own::TEST, "control")));
    drop(window.app.update(go));
    window.key(Named::ArrowLeft);
    let name = with(&window, "own fact 1", |part| part.name.clone());
    assert_eq!(name, "Percentage: 79");
}
