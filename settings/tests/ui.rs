use iced::Size;
use iced_test::{Error, Simulator};
use serde_json::{Value as Json, json};
use std::path::PathBuf;
use zestshell_settings::app::{App, Message, Notice, State};
use zestshell_settings::bus::Listed;
use zestshell_settings::desk::Towards;
use zestshell_settings::palette::Palette;
use zestshell_settings::view::view;
use zestshell_settings_protocol::{
    Button, Description, Field, Group, PROTOCOL, Page, Registration,
};

const SIZE: Size = Size::new(1040.0, 760.0);

fn description() -> Description {
    Description::read(include_bytes!("login.json")).unwrap()
}

fn place(id: &str, name: &str) -> Registration {
    Registration {
        id: id.into(),
        name: name.into(),
        bus: format!("org.example.{id}"),
        ..Default::default()
    }
}

fn listed() -> Message {
    Message::Listed(Ok(Listed {
        places: vec![place("bar", "Bar"), place("login", "Login screen")],
        mistakes: Vec::new(),
    }))
}

fn send(app: &mut App, message: Message) {
    drop(app.update(message));
}

fn open() -> App {
    let mut app = App::new(Palette::default(), Some("login".into()));
    send(&mut app, listed());
    let described = Box::new(Ok(description()));
    send(&mut app, Message::Described(1, 1, described));
    app
}

fn interface(app: &App) -> Simulator<'_, Message> {
    interface_of(app, SIZE)
}

fn interface_of(app: &App, size: Size) -> Simulator<'_, Message> {
    Simulator::with_size(iced::Settings::default(), size, view(app))
}

fn click(app: &mut App, label: &str) {
    let mut screen = interface(app);
    if let Err(error) = screen.click(label) {
        panic!("{label}: {error:?}");
    }
    let messages: Vec<_> = screen.into_messages().collect();
    for message in messages {
        send(app, message);
    }
}

fn shows(app: &App, label: &str) -> bool {
    match interface(app).find(label) {
        Ok(_) => true,
        Err(Error::SelectorNotFound { .. }) => false,
        Err(error) => panic!("{error:?}"),
    }
}

fn set(app: &mut App, id: &str, value: Json) {
    send(app, Message::Set(id.into(), value));
}

fn changes(app: &App) -> Json {
    json!(app.section().unwrap().open().unwrap().changes)
}

fn picture(app: &App, name: &str) {
    let Some(folder) = std::env::var_os("PICTURES") else {
        return;
    };
    let theme = app.palette.theme();
    let snapshot = interface(app).snapshot(&theme).unwrap();
    let file = PathBuf::from(folder).join(name);
    assert!(snapshot.matches_image(file).unwrap());
}

#[test]
fn the_wanted_program_is_opened_and_its_pages_are_shown() {
    let mut app = open();
    assert_eq!(app.chosen, 1);
    assert!(shows(&app, "Accent"));
    picture(&app, "look");
    click(&mut app, "Monitors");
    assert!(shows(&app, "Where the monitors are"));
    assert!(!shows(&app, "Accent"));
    picture(&app, "monitors");
    click(&mut app, "Keyboard and time");
    assert!(shows(&app, "This needs a newer settings app"));
    picture(&app, "keyboard");
}

#[test]
fn the_wanted_setting_opens_its_page() {
    let opened = |goal: &str| {
        let app = App::new(Palette::default(), Some("login".into()));
        let mut app = app.at(Some(goal.into()));
        send(&mut app, listed());
        for turn in [1, 1] {
            let described = Box::new(Ok(description()));
            send(&mut app, Message::Described(1, turn, described));
        }
        app
    };
    let last = description().pages.len() - 1;
    let id = description().pages[last].groups[0].fields[0].id.clone();
    let app = opened(&id);
    assert_eq!(app.section().unwrap().page, last);
    assert_eq!(app.mistakes, Vec::<String>::new());
    let app = opened("nothing");
    assert_eq!(app.section().unwrap().page, 0);
    assert_eq!(app.mistakes.len(), 1);
}

#[test]
fn a_program_that_is_not_there_is_told() {
    let mut app = App::new(Palette::default(), Some("clock".into()));
    send(&mut app, listed());
    assert_eq!(app.chosen, 0);
    assert!(app.mistakes[0].contains("clock"));
    send(
        &mut app,
        Message::Described(0, 1, Box::new(Err("no answer".into()))),
    );
    assert!(shows(&app, "no answer"));
    picture(&app, "broken");
    click(&mut app, "Try again");
    assert!(matches!(app.section().unwrap().state, State::Loading));
}

#[test]
fn the_system_is_opened_when_nothing_is_wanted() {
    for (names, chosen) in [(["login", "shell"], 0), (["login", "system"], 1)] {
        let mut app = App::new(Palette::default(), None);
        let listed = Listed {
            places: names.map(|name| place(name, name)).to_vec(),
            mistakes: Vec::new(),
        };
        send(&mut app, Message::Listed(Ok(listed)));
        assert_eq!(app.chosen, chosen);
    }
}

#[test]
fn an_empty_list_says_how_programs_are_added() {
    let mut app = App::new(Palette::default(), None);
    assert!(!shows(&app, "No program has settings here"));
    send(&mut app, Message::Listed(Ok(Listed::default())));
    assert!(shows(&app, "No program has settings here"));
    let mut app = App::new(Palette::default(), None);
    send(
        &mut app,
        Message::Listed(Err("D-Bus cannot be reached".into())),
    );
    assert!(shows(&app, "D-Bus cannot be reached"));
}

#[test]
fn a_change_is_kept_until_it_is_the_same_again() {
    let mut app = open();
    set(&mut app, "text", json!("#ffffff"));
    assert_eq!(changes(&app), json!({"text": "#ffffff"}));
    assert!(shows(&app, "1 change"));
    set(&mut app, "text", json!("#e8eaee"));
    assert_eq!(changes(&app), json!({}));
    set(&mut app, "accent", json!("#8cc4ff"));
    assert_eq!(changes(&app), json!({"accent": null}));
    click(&mut app, "Discard");
    assert_eq!(changes(&app), json!({}));
    send(&mut app, Message::Reset("accent".into()));
    assert_eq!(changes(&app), json!({"accent": null}));
    click(&mut app, "Monitors");
    set(&mut app, "scale", json!(1.0));
    set(&mut app, "mode", json!("1920x1080@60"));
    set(&mut app, "mode", Json::Null);
    assert_eq!(changes(&app), json!({"accent": null}));
}

#[test]
fn nothing_moves_when_a_value_is_changed_and_reset() {
    let mut app = open();
    let places = |app: &App| {
        let mut screen = interface(app);
        let labels = [
            "On several monitors",
            "Choose",
            "Colours",
            "Accent",
            "Text",
            "Show the login screen",
            "Discard",
            "Apply",
        ];
        labels.map(|label| {
            let found = screen.find(label);
            found
                .map(|found| found.bounds())
                .unwrap_or_else(|error| panic!("{label}: {error:?}"))
        })
    };
    send(&mut app, Message::Reset("accent".into()));
    let usual = places(&app);
    send(&mut app, Message::Discard);
    assert_eq!(places(&app), usual);
    set(&mut app, "accent", json!("#123456"));
    set(&mut app, "text", json!("#123456"));
    set(&mut app, "background", Json::Null);
    assert_eq!(places(&app), usual);
    set(&mut app, "background", json!("/a.png"));
    assert_eq!(places(&app)[3..], usual[3..]);
    picture(&app, "reset");
}

#[test]
fn no_kind_of_setting_changes_its_height() {
    let mut fields = Vec::new();
    for (id, value, other, kind) in [
        (
            "toggle",
            json!(false),
            json!(true),
            json!({"type": "toggle"}),
        ),
        (
            "number",
            json!(0),
            json!(1),
            json!({"type": "number", "min": 0, "max": 1, "step": 0.5}),
        ),
        ("words", json!("a"), json!("b"), json!({"type": "text"})),
        ("font", json!("a"), json!("b"), json!({"type": "font"})),
        (
            "sized",
            json!("a 1"),
            json!("b"),
            json!({"type": "font", "sized": true}),
        ),
        (
            "several",
            json!([]),
            json!(["1"]),
            json!({"type": "several", "options": [{"value": "1", "label": "One"}]}),
        ),
        (
            "choice",
            json!("1"),
            json!("2"),
            json!({"type": "choice", "options": [{"value": "1", "label": "One"}, {"value": "2", "label": "Two"}]}),
        ),
    ] {
        let mut field = kind;
        field["id"] = json!(id);
        field["label"] = json!(id);
        field["value"] = value.clone();
        field["usual"] = value;
        fields.push((field, other));
    }
    let all: Vec<Json> = fields.iter().map(|(field, _)| field.clone()).collect();
    let text = json!({"protocol": 1, "pages": [{"title": "A", "groups": [{"fields": all}]}]});
    let description = Description::read(text.to_string().as_bytes()).unwrap();
    let mut app = App::new(Palette::default(), Some("login".into()));
    send(&mut app, listed());
    send(
        &mut app,
        Message::Described(1, 1, Box::new(Ok(description))),
    );
    let heights = |app: &App, width: f32| {
        let mut screen = interface_of(app, Size::new(width, 900.0));
        [
            "toggle", "number", "words", "font", "sized", "several", "choice", "Apply",
        ]
        .map(|label| {
            let found = screen
                .find(label)
                .unwrap_or_else(|error| panic!("{label}: {error:?}"));
            found.bounds().y
        })
    };
    let widths = [SIZE.width, 760.0, 590.0, 480.0];
    let before = widths.map(|width| heights(&app, width));
    for (field, other) in fields {
        let id = field["id"].as_str().unwrap();
        set(&mut app, id, other);
        let now = widths.map(|width| heights(&app, width));
        assert_eq!(now, before, "{id}");
    }
}

#[test]
fn buttons_keep_their_place_when_their_labels_change() {
    let shown = |first: [&str; 2], second: [&str; 2]| {
        let button = |id: &str, [label, other]: [&str; 2]| Button::new(id, label).or(other);
        let buttons = vec![button("a", first), button("b", second)];
        let field = Field::buttons("row", "Home network", buttons).help("Saved");
        let groups = vec![Group::new("Networks", vec![field])];
        let known = Description {
            protocol: PROTOCOL,
            pages: vec![Page::new("Network", groups)],
            ..Description::default()
        };
        assert_eq!(known.mistakes(), Vec::<String>::new());
        let mut app = App::new(Palette::default(), Some("login".into()));
        send(&mut app, listed());
        send(&mut app, Message::Described(1, 1, Box::new(Ok(known))));
        [first[0], second[0], "Home network"].map(|label| {
            let bounds = interface(&app).find(label).unwrap().bounds();
            (bounds.center_x().round(), bounds.y, bounds.height)
        })
    };
    let (on, off) = (["Connect", "Disconnect"], ["Disconnect", "Connect"]);
    let (open, close) = (["Details", "Close"], ["Close", "Details"]);
    let usual = shown(on, open);
    assert!(usual[0].0 < usual[1].0);
    for (first, second) in [(off, open), (on, close), (off, close)] {
        assert_eq!(shown(first, second), usual);
    }
}

#[test]
fn a_half_written_colour_cannot_be_applied() {
    let mut app = open();
    set(&mut app, "text", json!("#ff"));
    assert!(shows(&app, "A colour or value is not complete"));
    click(&mut app, "Apply");
    assert!(!app.section().unwrap().saving);
}

#[test]
fn moving_a_monitor_moves_nothing_else() {
    let mut app = open();
    click(&mut app, "Monitors");
    let places = |app: &App| {
        [SIZE.width, 760.0, 590.0].map(|width| {
            let mut screen = interface_of(app, Size::new(width, 1200.0));
            ["Arrangement", "Resolution"].map(|label| {
                let found = screen.find(label);
                let found = found.unwrap_or_else(|error| panic!("{label}: {error:?}"));
                (found.bounds().x, found.bounds().y)
            })
        })
    };
    let before = places(&app);
    for rows in [
        json!([["DP-1"], ["DP-2", "HDMI-A-1"]]),
        json!([["DP-1"], ["DP-2"], ["HDMI-A-1"]]),
        json!([["HDMI-A-1", "DP-2", "DP-1"]]),
    ] {
        set(&mut app, "arrangement", rows);
        assert_eq!(places(&app), before);
    }
    click(&mut app, "HDMI-A-1");
    assert_eq!(places(&app), before);
}

#[test]
fn a_monitor_is_moved_with_the_arrow_keys() {
    let mut app = open();
    click(&mut app, "Monitors");
    let shift = |app: &mut App, name: &str, towards| {
        let field = "arrangement".to_owned();
        send(app, Message::Mark(field.clone(), name.into()));
        send(app, Message::Shift(field, towards));
    };
    shift(&mut app, "DP-1", Towards::Right);
    let first = json!({"arrangement": [["DP-2", "DP-1", "HDMI-A-1"]]});
    assert_eq!(changes(&app), first);
    shift(&mut app, "HDMI-A-1", Towards::Up);
    let second = json!({"arrangement": [["HDMI-A-1"], ["DP-2", "DP-1"]]});
    assert_eq!(changes(&app), second);
    assert!(shows(
        &app,
        "1 change. This needs the password of an administrator"
    ));
    picture(&app, "moved");
}

#[test]
fn switches_and_boxes_are_changed() {
    let mut app = open();
    click(&mut app, "Keyboard and time");
    click(&mut app, "Kim");
    assert_eq!(changes(&app), json!({"hidden": ["kim"]}));
    click(&mut app, "Sam Example");
    assert_eq!(changes(&app), json!({"hidden": ["sam", "kim"]}));
    set(&mut app, "date", json!(false));
    set(&mut app, "greeting", json!("Hello"));
    assert!(shows(
        &app,
        "3 changes. This needs the password of an administrator"
    ));
    picture(&app, "changed");
}

#[test]
fn changes_are_saved_and_a_failure_keeps_them() {
    let mut app = open();
    set(&mut app, "text", json!("#ffffff"));
    click(&mut app, "Apply");
    assert!(app.section().unwrap().saving);
    set(&mut app, "text", json!("#000000"));
    assert_eq!(changes(&app), json!({"text": "#ffffff"}));
    send(
        &mut app,
        Message::Applied(1, Err("the password was not right".into())),
    );
    assert_eq!(changes(&app), json!({"text": "#ffffff"}));
    assert!(shows(&app, "the password was not right"));
    picture(&app, "failed");
    click(&mut app, "Close");
    assert!(!shows(&app, "the password was not right"));
    click(&mut app, "Apply");
    send(&mut app, Message::Applied(1, Ok(())));
    assert_eq!(changes(&app), json!({}));
    assert_eq!(app.section().unwrap().notice, Some(Notice::Saved));
    assert!(shows(&app, "Saved"));
    send(&mut app, Message::Fade(1));
    assert!(!shows(&app, "Saved"));
}

#[test]
fn a_new_description_does_not_replace_changes() {
    let mut app = open();
    set(&mut app, "text", json!("#ffffff"));
    send(&mut app, Message::Changed);
    send(
        &mut app,
        Message::Described(1, 1, Box::new(Err("late".into()))),
    );
    assert_eq!(changes(&app), json!({"text": "#ffffff"}));
    send(&mut app, Message::Waited);
    click(&mut app, "Bar");
    click(&mut app, "Login screen");
    assert_eq!(changes(&app), json!({"text": "#ffffff"}));
}

#[test]
fn an_old_answer_is_ignored() {
    let mut app = open();
    send(&mut app, Message::Changed);
    send(
        &mut app,
        Message::Described(1, 1, Box::new(Err("old".into()))),
    );
    assert!(app.section().unwrap().open().is_some());
    send(
        &mut app,
        Message::Described(1, 2, Box::new(Err("new".into()))),
    );
    assert!(shows(&app, "new"));
}

#[test]
fn an_answer_from_before_a_change_is_not_shown() {
    let mut app = open();
    let broken = |turn: u64, why: &str| Message::Described(1, turn, Box::new(Err(why.into())));
    let is_open = |app: &App| app.section().unwrap().open().is_some();
    send(&mut app, Message::Changed);
    send(&mut app, Message::Run("anything".into()));
    send(&mut app, Message::Changed);
    send(&mut app, broken(2, "before"));
    assert!(is_open(&app));
    send(&mut app, Message::Changed);
    send(&mut app, broken(3, "after"));
    assert!(shows(&app, "after"));
    send(&mut app, broken(4, "the last"));
    assert!(shows(&app, "the last"));
    send(&mut app, broken(5, "nobody asked"));
    assert!(shows(&app, "the last"));
}

#[test]
fn a_new_theme_changes_the_colours_and_moves_nothing() {
    let mut app = open();
    let light = Palette {
        background: iced::Color::WHITE,
        surface: iced::Color::from_rgb8(0xf0, 0xf0, 0xf0),
        text: iced::Color::BLACK,
        ..Palette::default()
    };
    set(&mut app, "accent", json!("#112233"));
    let kept = changes(&app);
    let place = |app: &App| interface(app).find("Accent").unwrap().bounds();
    let before = place(&app);
    send(&mut app, Message::Painted(light));
    assert_eq!(app.palette, light);
    assert_eq!(changes(&app), kept);
    assert_eq!(place(&app), before);
    assert_eq!(app.palette.theme().palette().text, iced::Color::BLACK);
    picture(&app, "light");
}
