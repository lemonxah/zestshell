mod window;

use iced::advanced::widget::Id;
use iced::{Rectangle, Size};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use window::{Window, spots};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::outline::{Part, find, of_field, of_record, stops};
use zestshell_settings::palette::Palette;
use zestshell_settings::walk::Act;
use zestshell_settings_protocol::{
    Button, Choice, Description, Field, Group, PROTOCOL, Page, Registration, Word, Words,
};

const SIZES: [Size; 3] = [
    Size::new(1500.0, 1600.0),
    Size::new(900.0, 1600.0),
    Size::new(480.0, 2000.0),
];
const NEW: &str = "new.held";
const WORD: &str = "word";
const UNDO: &str = "undo";
const HELD: Words = Words {
    id: "held",
    title: "Shortcuts that repeat",
    note: "They repeat while the keys are held.",
    sign: "repeat",
    add: "Add keys that repeat",
    about: "Super, Alt, Ctrl, Shift and a key.",
    label: "Keys",
    hint: "Super+F11",
    second: None,
    keys: true,
};

fn described(words: &[&str], can_undo: bool) -> Description {
    let words: Vec<Word> = words
        .iter()
        .map(|word| ((*word).to_owned(), String::new()))
        .collect();
    let own = |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).into()).collect() };
    let (value, usual) = (own(&["one", "two"]), own(&["one"]));
    let options = ["one", "two", "three"].map(|name| Choice::new(name, name));
    let apps = Field::list("apps", "Apps", &value, &usual, options.into(), "Add an app");
    let undo = Button::new("undo.held", "Undo").undoes().only_if(can_undo);
    let mut page = Page::new(
        "Shortcuts",
        vec![HELD.group(&words), Group::new("Apps", vec![apps])],
    );
    page.buttons = vec![undo];
    let description = Description {
        protocol: PROTOCOL,
        problem: None,
        pages: vec![page],
    };
    assert_eq!(description.mistakes(), Vec::<String>::new());
    description
}

fn open(size: Size, words: &[&str], can_undo: bool) -> Window {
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
    let narrow = Message::Act(Act::Narrow(size.width < 600.0));
    let description = Box::new(Ok(described(words, can_undo)));
    for message in [
        Message::Listed(Ok(listed)),
        Message::Described(0, 1, description),
        Message::Waited,
        narrow,
    ] {
        tell(&mut window, message);
    }
    window
}

fn tell(window: &mut Window, message: Message) {
    drop(window.app.update(message));
}

fn with<T>(window: &Window, id: &str, read: impl FnOnce(&Part) -> T) -> T {
    let parts = window.app.outline();
    let part = find(&parts, &|part: &Part| part.id == id);
    read(part.unwrap_or_else(|| panic!("{id} is not listed")))
}

fn places(window: &mut Window) -> BTreeMap<String, Rectangle> {
    let parts = window.app.outline();
    let listed: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
    let spots = spots(window);
    let shown: Vec<(String, Rectangle)> = spots
        .into_iter()
        .filter_map(|(id, place, ..)| {
            let own = listed.iter().find(|own| Id::from((*own).clone()) == id)?;
            Some((own.clone(), place))
        })
        .collect();
    let ids: Vec<&String> = shown.iter().map(|(id, _)| id).collect();
    assert_eq!(ids, listed.iter().collect::<Vec<_>>());
    shown.into_iter().collect()
}

fn word(window: &Window) -> String {
    let form = window.app.section().unwrap().form_of(NEW);
    let words = form.map(|form| format!("{form:?}"));
    words.unwrap_or_default()
}

fn failed(why: &str) -> Message {
    Message::Sent(0, NEW.into(), Err(why.into()))
}

#[test]
fn keys_are_pressed_and_nothing_moves() {
    for size in SIZES {
        let mut window = open(size, &["Super+A"], false);
        places(&mut window);
        tell(&mut window, Message::Form(NEW.into()));
        window.picture(&format!("adding-open-{}", size.width));
        let usual = places(&mut window);
        let record = Message::Record(NEW.into(), Some(WORD.into()));
        tell(&mut window, record.clone());
        window.picture(&format!("adding-record-{}", size.width));
        assert_eq!(places(&mut window), usual);
        tell(
            &mut window,
            Message::Recorded(7, Ok(Some("Super+X".into()))),
        );
        assert!(!word(&window).contains("Super+X"));
        tell(
            &mut window,
            Message::Recorded(1, Ok(Some("Super+K".into()))),
        );
        assert!(word(&window).contains("Super+K"));
        assert_eq!(places(&mut window), usual);
        tell(&mut window, record.clone());
        tell(&mut window, record);
        tell(
            &mut window,
            Message::Recorded(2, Ok(Some("Super+L".into()))),
        );
        assert!(word(&window).contains("Super+K"));
        assert_eq!(places(&mut window), usual);
    }
}

#[test]
fn a_change_of_the_page_stops_the_wait_for_keys() {
    let mut window = open(SIZES[0], &[], false);
    let id = of_record(NEW, Some(WORD));
    tell(&mut window, Message::Form(NEW.into()));
    let label = |window: &Window| with(window, &id, |part| part.name.clone());
    let usual = label(&window);
    tell(&mut window, Message::Record(NEW.into(), Some(WORD.into())));
    assert_ne!(label(&window), usual);
    tell(&mut window, Message::Type(WORD.into(), "Super+B".into()));
    assert_eq!(label(&window), usual);
    tell(
        &mut window,
        Message::Recorded(1, Ok(Some("Super+K".into()))),
    );
    assert!(word(&window).contains("Super+B"));
}

#[test]
fn a_form_stays_with_its_error_and_closes_when_it_is_added() {
    for size in SIZES {
        let mut window = open(size, &["Super+A"], false);
        tell(&mut window, Message::Form(NEW.into()));
        tell(&mut window, Message::Type(WORD.into(), "Super+A".into()));
        let usual = places(&mut window);
        tell(&mut window, Message::Send(NEW.into()));
        assert_eq!(places(&mut window), usual);
        tell(&mut window, failed("Super+A is there already"));
        window.picture(&format!("adding-failed-{}", size.width));
        window.place("Super+A is there already");
        assert_eq!(places(&mut window), usual);
        tell(&mut window, Message::Type(WORD.into(), "Super+B".into()));
        assert!(
            !window
                .texts()
                .iter()
                .any(|(text, ..)| text.contains("already"))
        );
        assert_eq!(places(&mut window), usual);
        tell(&mut window, Message::Send(NEW.into()));
        tell(&mut window, Message::Sent(0, NEW.into(), Ok(())));
        assert!(window.app.section().unwrap().form_of(NEW).is_none());
        let next = Box::new(Ok(described(&["Super+A", "Super+B"], true)));
        tell(&mut window, Message::Described(0, 2, next));
        window.picture(&format!("adding-added-{}", size.width));
        window.place("Super+B");
        places(&mut window);
    }
}

#[test]
fn one_undo_takes_back_the_last_step() {
    for size in SIZES {
        let pressed = |window: &Window| with(window, UNDO, |part| format!("{:?}", part.press));
        let mut window = open(size, &["Super+A"], false);
        assert!(with(&window, UNDO, |part| part.is_off));
        let usual = places(&mut window);
        let next = Box::new(Ok(described(&["Super+A"], true)));
        tell(&mut window, Message::Changed);
        tell(&mut window, Message::Described(0, 2, next));
        assert!(!with(&window, UNDO, |part| part.is_off));
        assert_eq!(places(&mut window), usual);
        assert!(pressed(&window).contains("undo.held"));
        tell(&mut window, Message::Swap("apps".into(), 0, 1));
        assert!(!pressed(&window).contains("undo.held"));
        assert_eq!(places(&mut window), usual);
        let shown = |window: &Window| -> Json {
            let open = window.app.section().unwrap().open().unwrap();
            open.value(open.description.field("apps").unwrap()).clone()
        };
        assert_eq!(shown(&window), json!(["two", "one"]));
        tell(&mut window, Message::Undo);
        assert_eq!(shown(&window), json!(["one", "two"]));
        assert_eq!(places(&mut window), usual);
        assert!(
            window
                .app
                .section()
                .unwrap()
                .open()
                .unwrap()
                .changes
                .is_empty()
        );
        let undos = window.texts();
        let undos = undos.iter().filter(|(text, ..)| text == "Undo").count();
        assert_eq!(undos, 1);
    }
}

#[test]
fn the_fields_of_an_entry_are_there_when_it_is_open() {
    for size in SIZES {
        let mut window = open(size, &["Super+A", "Super+B"], true);
        tell(&mut window, Message::Form("held:Super+B".into()));
        window.picture(&format!("adding-entry-{}", size.width));
        let shown = places(&mut window);
        for what in ["button held:Super+B.save", "button held:Super+B.remove"] {
            assert!(shown.contains_key(&of_field("held:Super+B", what)));
        }
    }
}
