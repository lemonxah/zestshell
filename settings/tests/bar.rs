mod window;

use iced::advanced::widget::Id;
use iced::keyboard::key::Named;
use iced::mouse::{self, Button};
use iced::{Event, Point, Rectangle, Size};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use window::{Window, differences, press_id, spots};
use zestshell_settings::app::{App, Message, Open};
use zestshell_settings::bars;
use zestshell_settings::bus::Listed;
use zestshell_settings::desk::Towards;
use zestshell_settings::outline::{Part, find, stops};
use zestshell_settings::palette::Palette;
use zestshell_settings::strip;
use zestshell_settings::walk::Act;
use zestshell_settings_protocol::{Description, Registration};

const WIDE: Size = Size::new(1700.0, 2400.0);
const USUAL: Size = Size::new(1040.0, 2400.0);
const THIN: Size = Size::new(480.0, 3400.0);

const PARTS: [(&str, &str); 6] = [
    ("launcher", "Launcher button"),
    ("apps", "Pinned apps"),
    ("spaces", "Workspaces"),
    ("load", "Disk, memory, heat and load"),
    ("clock", "Clock"),
    ("pad", "controller"),
];

fn options(count: usize) -> Json {
    let parts = PARTS
        .iter()
        .take(count)
        .map(|(value, label)| json!({"value": value, "label": label, "sign": "clock"}));
    parts.collect()
}

fn bar() -> Json {
    let list = |id: &str, label: &str, value: Json| {
        json!({"id": id, "label": label, "type": "list", "value": value, "usual": value,
               "options": options(6)})
    };
    let number = |id: &str, label: &str, value: f64, max: f64| {
        json!({"id": id, "label": label, "type": "number", "min": 0, "max": max, "step": 0.5,
               "value": value, "usual": value})
    };
    let choice = |id: &str, label: &str, value: &str, words: &[&str]| {
        let options: Json = words
            .iter()
            .map(|word| json!({"value": word.to_lowercase(), "label": word}))
            .collect();
        json!({"id": id, "label": label, "type": "choice", "spread": true, "value": value,
               "usual": value, "options": options})
    };
    json!({
        "title": "Bar", "note": "Shown at its real size.",
        "buttons": [{"id": "screens", "label": "Choose per screen", "opens": "on"}],
        "strip": {
            "edge": "edge", "style": "style", "high": "high", "wide": "wide",
            "text": "letters", "opacity": "opacity", "lists": ["left", "middle", "right"],
            "samples": {
                "spaces": {"dots": 3},
                "clock": {"text": "Wed 21:45", "short": "21:45", "alone": true},
                "load": {"signs": ["cpu", "hard-drive"], "text": "34%"},
            },
            "makes": {"id": "make", "label": "Make your own part", "opens": "other"},
        },
        "groups": [
            {"title": "Place", "fields": [
                choice("edge", "Edge", "top", &["Top", "Bottom", "Left", "Right"]),
                choice("style", "Style", "islands", &["Solid", "Groups", "Islands", "Parts"]),
            ]},
            {"title": "Size", "fields": [
                number("high", "Height", 42.0, 90.0), number("wide", "Width", 52.0, 120.0),
                number("letters", "Text size", 13.0, 32.0), number("opacity", "Opacity", 0.5, 1.0),
            ]},
            {"title": "Parts", "fields": [
                list("left", "Left", json!(["launcher", "apps"])),
                list("middle", "Middle", json!(["spaces"])),
                list("right", "Right", json!(["load", "clock"])),
            ]},
            {"title": "More", "fields": [
                {"id": "other", "label": "Something else", "type": "toggle", "value": true},
            ]},
        ],
    })
}

fn monitors() -> Json {
    let names = ["A", "B", "C"];
    let screens = names.map(|name| json!({"value": name, "label": name}));
    let own = |name: &str| {
        let others: Json = names
            .iter()
            .filter(|other| **other != name)
            .map(|other| json!({"value": other, "label": format!("Same as {other}")}))
            .collect();
        json!({"title": name, "fields": [
            {"id": format!("shown.{name}"), "label": format!("Parts on {name}"), "type": "several",
             "value": ["launcher", "apps", "spaces", "load", "clock"],
             "usual": ["launcher", "apps", "spaces", "load", "clock"], "options": options(5)},
            {"id": format!("same.{name}"), "label": format!("Parts of {name}"), "type": "choice",
             "help": "Its own, or a copy of another.", "value": null, "usual": null,
             "unset": "Its own", "options": others},
        ]})
    };
    let screen = |at: usize| {
        let name = names[at];
        json!({"name": name, "label": format!("Model {name}"), "width": 1920.0, "height": 1080.0,
               "x": 1920.0 * at as f64, "y": 0.0, "main": at == 1, "place": "left",
               "parts": format!("shown.{name}"), "same": format!("same.{name}")})
    };
    json!({
        "title": "Monitors", "note": "What the bar shows on each screen.",
        "bars": {"on": "on", "main": "main", "edge": "edge",
                 "lists": ["left", "middle", "right"], "screens": [screen(0), screen(1), screen(2)]},
        "groups": [
            {"fields": [
                {"id": "on", "label": "Bar", "type": "several", "value": [], "usual": [],
                 "options": screens},
                {"id": "main", "label": "Main screen", "type": "choice", "value": null,
                 "usual": null, "unset": "The largest", "options": screens},
            ]},
            own("A"), own("B"), own("C"),
        ],
    })
}

fn open(size: Size, page: usize) -> Window {
    open_with(size, page, bar())
}

fn open_with(size: Size, page: usize, bar: Json) -> Window {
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
    let text = json!({"protocol": 1, "pages": [bar, monitors()]}).to_string();
    let description = Description::read(text.as_bytes());
    assert_eq!(description.as_ref().err(), None);
    let described = Message::Described(0, 1, Box::new(description));
    let task = window.app.update(described);
    window.run(task);
    drop(window.app.update(Message::Waited));
    drop(window.app.update(Message::Page(0, page)));
    let is_narrow = size.width < 600.0;
    drop(window.app.update(Message::Act(Act::Narrow(is_narrow))));
    window.picture(&format!("bar-{page}-{}", size.width));
    window
}

fn send(window: &mut Window, message: Message) {
    let task = window.app.update(message);
    window.run(task);
}

fn opened(app: &App) -> &Open {
    app.section().unwrap().open().unwrap()
}

fn changes(window: &Window) -> Json {
    differences(&window.app)
}

fn waiting(window: &Window) -> Json {
    json!(opened(&window.app).changes)
}

fn said(window: &Window) -> Option<&str> {
    window.app.section().unwrap().said.as_deref()
}

fn places(window: &mut Window) -> BTreeMap<String, Rectangle> {
    let parts = window.app.outline();
    let ids: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
    let spots = spots(window);
    let place = |id: String| {
        let own = id.clone().into();
        let spot = spots.iter().find(|(id, ..)| *id == own)?;
        Some((id, spot.1))
    };
    ids.into_iter().filter_map(place).collect()
}

fn is_same(before: &BTreeMap<String, Rectangle>, after: &BTreeMap<String, Rectangle>) {
    for (id, place) in before {
        if let Some(now) = after.get(id) {
            assert_eq!(place, now, "{id} moved");
        }
    }
}

fn is_drawn_only(id: &str) -> bool {
    ["strip spot ", "strip side ", "strip zone ", "line "]
        .iter()
        .any(|start| id.starts_with(start))
}

fn is_the_screen(window: &mut Window) {
    let parts = window.app.outline();
    let listed: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
    let shown = spots(window).into_iter().map(|(id, ..)| id);
    let known: Vec<_> = listed.iter().map(|id| (id, Id::from(id.clone()))).collect();
    let shown: Vec<String> = shown
        .filter_map(|id| Some(known.iter().find(|(_, own)| *own == id)?.0.clone()))
        .collect();
    assert_eq!(shown, listed);
    assert!(!listed.iter().any(|id| is_drawn_only(id)));
}

#[test]
fn the_controls_are_listed_as_they_are_shown() {
    for size in [WIDE, USUAL, THIN] {
        for page in [0, 1] {
            let mut window = open(size, page);
            is_the_screen(&mut window);
            if page == 0 {
                send(
                    &mut window,
                    Message::Strip(strip::Act::Mark("clock".into())),
                );
                send(&mut window, Message::Strip(strip::Act::Add("pad".into())));
                send(&mut window, Message::Set("edge".into(), "left".into()));
            } else {
                let one = bars::Act::On("A".into(), false);
                send(&mut window, Message::Bars(one));
                send(&mut window, Message::Bars(bars::Act::Main("C".into())));
            }
            is_the_screen(&mut window);
        }
    }
}

#[test]
fn choices_with_long_names_are_listed_as_they_are_shown() {
    for size in [WIDE, USUAL, THIN] {
        let mut page = bar();
        page["groups"][0]["fields"][1]["options"] = json!([
            {"value": "solid", "label": "One surface over the whole width"},
            {"value": "groups", "label": "Three groups of parts"},
            {"value": "islands", "label": "Islands of related parts"},
            {"value": "parts", "label": "Each part by itself"},
        ]);
        let mut window = open_with(size, 0, page);
        is_the_screen(&mut window);
    }
}

#[test]
fn a_bar_is_turned_off_and_one_stays() {
    let mut window = open(WIDE, 1);
    let before = places(&mut window);
    let turn = |name: &str, is_on: bool| Message::Bars(bars::Act::On(name.into(), is_on));
    press_id(&mut window, &bars::of_cell("on", "A"));
    assert_eq!(changes(&window), json!({"on": ["B", "C"]}));
    assert_eq!(said(&window), Some("The bar is hidden on A."));
    is_same(&before, &places(&mut window));
    send(&mut window, turn("B", false));
    assert_eq!(changes(&window), json!({"on": ["C"]}));
    send(&mut window, turn("C", false));
    assert_eq!(changes(&window), json!({"on": ["C"]}));
    let parts = window.app.outline();
    let last = bars::of_cell("on", "C");
    assert!(find(&parts, &|part: &Part| part.id == last).unwrap().is_off);
    send(&mut window, Message::Undo);
    assert_eq!(changes(&window), json!({"on": ["B", "C"]}));
    assert_eq!(said(&window), Some("Undone."));
    send(&mut window, turn("A", true));
    assert_eq!(changes(&window), json!({}));
    is_same(&before, &places(&mut window));
    assert_eq!(waiting(&window), json!({}));
}

#[test]
fn a_part_is_shown_on_one_screen_or_all() {
    let mut window = open(WIDE, 1);
    let before = places(&mut window);
    let cell = bars::of_cell(&bars::of_every("clock"), "B");
    press_id(&mut window, &cell);
    let less = json!(["launcher", "apps", "spaces", "load"]);
    assert_eq!(changes(&window), json!({"shown.B": less}));
    assert_eq!(said(&window), Some("Clock is hidden on B."));
    is_same(&before, &places(&mut window));
    press_id(&mut window, &bars::of_every("clock"));
    assert_eq!(changes(&window), json!({}));
    assert_eq!(said(&window), Some("Clock is shown on every screen."));
    press_id(&mut window, &bars::of_every("clock"));
    let hidden = json!({"shown.A": less, "shown.B": less, "shown.C": less});
    assert_eq!(changes(&window), hidden);
    press_id(&mut window, bars::EVERYTHING);
    assert_eq!(changes(&window), json!({}));
    is_same(&before, &places(&mut window));
}

#[test]
fn a_screen_copies_another() {
    let mut window = open(WIDE, 1);
    let copy =
        |name: &str, of: Option<&str>| Message::Pick(format!("same.{name}"), of.map(str::to_owned));
    send(&mut window, copy("A", Some("B")));
    assert_eq!(changes(&window), json!({"same.A": "B"}));
    assert_eq!(said(&window), Some("A copies B now."));
    let part = |name: &str| Message::Bars(bars::Act::Part("clock".into(), name.into()));
    send(&mut window, part("A"));
    let less = json!(["launcher", "apps", "spaces", "load"]);
    assert_eq!(changes(&window), json!({"same.A": "B", "shown.B": less}));
    assert_eq!(said(&window), Some("Clock is hidden on A and B."));
    let picks = opened(&window.app).picks("same.C", None, "");
    let picks: Vec<_> = picks.into_iter().map(|pick| pick.value).collect();
    assert_eq!(picks, [None, Some("B")]);
    send(&mut window, copy("B", Some("C")));
    let both = json!({"same.A": "C", "same.B": "C", "shown.B": less});
    assert_eq!(changes(&window), both);
    send(&mut window, part("B"));
    send(&mut window, copy("A", None));
    let own = json!({"same.B": "C", "shown.A": less, "shown.B": less, "shown.C": less});
    assert_eq!(changes(&window), own);
    assert_eq!(said(&window), Some("A has its own parts now."));
}

#[test]
fn the_main_screen_is_the_largest_until_one_is_chosen() {
    let mut window = open(WIDE, 1);
    let is_main = |window: &Window, name: &str| {
        let id = bars::of_cell("main", name);
        let parts = window.app.outline();
        find(&parts, &|part: &Part| part.id == id).unwrap().is_on == Some(true)
    };
    assert!(is_main(&window, "B") && !is_main(&window, "C"));
    let before = places(&mut window);
    press_id(&mut window, &bars::of_cell("main", "C"));
    assert_eq!(changes(&window), json!({"main": "C"}));
    assert!(is_main(&window, "C") && !is_main(&window, "B"));
    is_same(&before, &places(&mut window));
}

fn zones(window: &Window) -> [Vec<String>; 3] {
    let open = opened(&window.app);
    ["left", "middle", "right"].map(|id| {
        let field = open.description.field(id).unwrap();
        let items = open.items(field).into_iter();
        items.map(str::to_owned).collect()
    })
}

fn at(window: &mut Window, id: &str) -> Rectangle {
    let own = id.to_owned().into();
    let spots = spots(window);
    let spot = spots.iter().find(|(id, ..)| *id == own);
    spot.unwrap_or_else(|| panic!("{id} is not there")).1
}

fn drag(window: &mut Window, from: Point, to: Point) {
    let moved = |position: Point| Event::Mouse(mouse::Event::CursorMoved { position });
    let half = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    window.send([
        moved(from),
        Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
        moved(half),
        moved(to),
    ]);
    window.picture("bar-drag");
}

fn drop_it(window: &mut Window) {
    window.send([Event::Mouse(mouse::Event::ButtonReleased(Button::Left))]);
}

#[test]
fn a_part_is_dragged_between_the_lists_and_the_bar() {
    for size in [WIDE, USUAL, THIN] {
        let mut window = open(size, 0);
        let start = at(&mut window, &strip::of_part("apps")).center();
        let clock = at(&mut window, &strip::of_part("clock"));
        drag(
            &mut window,
            start,
            Point::new(clock.center_x(), clock.y + 3.0),
        );
        assert_eq!(changes(&window), json!({}));
        drop_it(&mut window);
        let wanted = [
            vec!["launcher"],
            vec!["spaces"],
            vec!["load", "apps", "clock"],
        ];
        assert_eq!(zones(&window), wanted);
        assert_eq!(said(&window), Some("Pinned apps is on the right now."));
        let start = at(&mut window, &strip::of_spot("spaces")).center();
        let first = at(&mut window, &strip::of_spot("launcher"));
        drag(
            &mut window,
            start,
            Point::new(first.x + 2.0, first.center_y()),
        );
        drop_it(&mut window);
        let wanted = [
            vec!["spaces", "launcher"],
            vec![],
            vec!["load", "apps", "clock"],
        ];
        assert_eq!(zones(&window), wanted);
        let start = at(&mut window, &strip::of_spot("load")).center();
        let off = at(&mut window, &strip::of_zone("off"));
        drag(&mut window, start, off.center());
        window.key(Named::Escape);
        drop_it(&mut window);
        assert_eq!(zones(&window), wanted);
        drag(&mut window, start, off.center());
        drop_it(&mut window);
        let wanted = [vec!["spaces", "launcher"], vec![], vec!["apps", "clock"]];
        assert_eq!(zones(&window), wanted);
        assert_eq!(
            said(&window),
            Some("Disk, memory, heat and load is not in the bar now.")
        );
        send(&mut window, Message::Undo);
        send(&mut window, Message::Strip(strip::Act::Usual));
        assert_eq!(changes(&window), json!({}));
        assert_eq!(waiting(&window), json!({}));
    }
}

#[test]
fn a_failure_is_shown_above_the_page_and_moves_nothing() {
    for size in [WIDE, USUAL, THIN] {
        let mut window = open(size, 0);
        let before = places(&mut window);
        send(&mut window, Message::Applied(0, Err("it is full".into())));
        window.picture(&format!("bar-failure-{}", size.width));
        let error = window.place("it is full");
        assert!(Rectangle::with_size(size).contains(error.center()));
        is_same(&before, &places(&mut window));
    }
}

#[test]
fn keys_move_a_part_and_take_it_out() {
    let mut window = open(USUAL, 0);
    let id = strip::of_part("spaces");
    send(&mut window, Message::Act(Act::Go(id.clone())));
    for (key, wanted) in [
        (
            Named::ArrowDown,
            [
                vec!["launcher", "apps"],
                vec![],
                vec!["spaces", "load", "clock"],
            ],
        ),
        (
            Named::ArrowDown,
            [
                vec!["launcher", "apps"],
                vec![],
                vec!["load", "spaces", "clock"],
            ],
        ),
        (
            Named::ArrowLeft,
            [
                vec!["launcher", "apps"],
                vec!["spaces"],
                vec!["load", "clock"],
            ],
        ),
        (
            Named::ArrowUp,
            [
                vec!["launcher", "apps", "spaces"],
                vec![],
                vec!["load", "clock"],
            ],
        ),
        (
            Named::ArrowRight,
            [
                vec!["launcher", "apps"],
                vec!["spaces"],
                vec!["load", "clock"],
            ],
        ),
        (
            Named::Delete,
            [vec!["launcher", "apps"], vec![], vec!["load", "clock"]],
        ),
    ] {
        window.key(key);
        assert_eq!(zones(&window), wanted, "{key:?}");
        assert_eq!(window.app.ring(), Some(id.as_str()), "{key:?}");
    }
    window.key(Named::Enter);
    let wanted = [
        vec!["launcher", "apps"],
        vec![],
        vec!["load", "clock", "spaces"],
    ];
    assert_eq!(zones(&window), wanted);
}

#[test]
fn a_click_shows_the_buttons_that_move_a_part() {
    let mut window = open(USUAL, 0);
    press_id(&mut window, &strip::of_part("launcher"));
    assert_eq!(changes(&window), json!({}));
    let step = |towards: Towards| strip::of_step("launcher", towards);
    let parts = window.app.outline();
    let is_off = |id: String| find(&parts, &|part: &Part| part.id == id).unwrap().is_off;
    assert!(is_off(step(Towards::Left)) && is_off(step(Towards::Up)));
    press_id(&mut window, &step(Towards::Down));
    assert_eq!(zones(&window)[0], ["apps", "launcher"]);
    press_id(&mut window, &step(Towards::Right));
    assert_eq!(zones(&window)[1], ["spaces", "launcher"]);
    press_id(&mut window, &strip::of_out("launcher"));
    assert_eq!(
        zones(&window),
        [vec!["apps"], vec!["spaces"], vec!["load", "clock"]]
    );
    press_id(&mut window, &strip::of_part("launcher"));
    assert_eq!(zones(&window)[2], ["load", "clock", "launcher"]);
}

#[test]
fn nothing_moves_when_a_change_is_told() {
    for size in [WIDE, USUAL, THIN] {
        let mut window = open(size, 1);
        let before = places(&mut window);
        for act in [
            bars::Act::On("A".into(), false),
            bars::Act::Part("load".into(), "B".into()),
            bars::Act::Main("C".into()),
        ] {
            send(&mut window, Message::Bars(act));
            assert!(said(&window).is_some());
            window.picture(&format!("bar-told-{}", size.width));
            is_same(&before, &places(&mut window));
        }
        let mut window = open(size, 0);
        let before = places(&mut window);
        send(
            &mut window,
            Message::Strip(strip::Act::Mark("clock".into())),
        );
        let out = strip::Act::Out("load".into());
        send(&mut window, Message::Strip(out));
        assert!(said(&window).is_some());
        let mut now = places(&mut window);
        now.retain(|id, _| {
            ["undo", "field edge", "field style"]
                .iter()
                .any(|own| id.starts_with(own))
        });
        assert!(now.len() > 1);
        is_same(&before, &now);
    }
}

#[test]
fn nothing_moves_when_the_bar_changes() {
    for size in [WIDE, USUAL, THIN] {
        let mut window = open(size, 0);
        let before = places(&mut window);
        for (id, value) in [
            ("edge", json!("left")),
            ("edge", json!("bottom")),
            ("edge", json!("right")),
            ("style", json!("solid")),
            ("style", json!("groups")),
            ("style", json!("parts")),
            ("high", json!(88.0)),
            ("wide", json!(120.0)),
            ("letters", json!(32.0)),
            ("opacity", json!(0.0)),
        ] {
            send(&mut window, Message::Set(id.into(), value));
            is_same(&before, &places(&mut window));
        }
    }
}

#[test]
fn undo_takes_back_one_change() {
    let mut window = open(USUAL, 0);
    assert!(!window.app.section().unwrap().can_undo());
    let set = |id: &str, value: Json| Message::Set(id.into(), value);
    send(&mut window, set("edge", "left".into()));
    for value in [44.0, 45.0, 46.0] {
        send(&mut window, set("letters", value.into()));
    }
    assert_eq!(changes(&window), json!({"edge": "left", "letters": 46.0}));
    send(&mut window, Message::Undo);
    assert_eq!(changes(&window), json!({"edge": "left"}));
    assert!(!window.app.section().unwrap().can_undo());
    send(&mut window, set("style", "solid".into()));
    send(&mut window, Message::Discard);
    assert_eq!(changes(&window), json!({}));
    assert!(!window.app.section().unwrap().can_undo());
}
