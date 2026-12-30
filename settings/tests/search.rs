mod window;

use iced::advanced::widget::{Operation, operation};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};
use iced::{Color, Event, Rectangle, Size};
use iced_test::selector::{Candidate, Selector};
use serde_json::{Value as Json, json};
use std::process::Command;
use std::time::Duration;
use window::{Window, press, press_last, seen, spot};
use zestshell_settings::app::{App, Message, field_id};
use zestshell_settings::bus::Listed;
use zestshell_settings::palette::Palette;
use zestshell_settings_protocol::{Description, Registration};

const WIDE: Size = Size::new(1040.0, 700.0);
const THIN: Size = Size::new(480.0, 700.0);
const INSIDE: &str = "ZESTSHELL_SEARCH_TEST";
const SHELL: usize = 0;
const SYSTEM: usize = 1;
const WALLPAPER: usize = 2;
const TERM: usize = 3;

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

fn programs() -> Vec<(Registration, Description)> {
    let all: Vec<Json> = serde_json::from_str(include_str!("programs.json")).unwrap();
    let read = |program: &Json| {
        let word = |name: &str| program[name].as_str().unwrap().to_owned();
        let place = Registration {
            id: word("id"),
            name: word("name"),
            bus: format!("org.example.{}", word("id")),
            ..Registration::default()
        };
        let text = program["description"].to_string();
        (place, Description::read(text.as_bytes()).unwrap())
    };
    all.iter().map(read).collect()
}

fn send(app: &mut App, message: Message) {
    drop(app.update(message));
}

fn listed(palette: Palette) -> App {
    let mut app = App::new(palette, None);
    let places = programs().into_iter().map(|(place, _)| place).collect();
    let mistakes = Vec::new();
    send(&mut app, Message::Listed(Ok(Listed { places, mistakes })));
    app
}

fn describe(app: &mut App, at: usize) {
    let (_, description) = programs().swap_remove(at);
    send(app, Message::Described(at, 1, Box::new(Ok(description))));
}

fn painted(palette: Palette, size: Size) -> Window {
    let mut app = listed(palette);
    (0..programs().len()).for_each(|at| describe(&mut app, at));
    send(&mut app, Message::Page(SHELL, 0));
    let mut window = Window::of(app, size);
    window.patience = Duration::from_millis(50);
    window
}

fn open(size: Size) -> Window {
    painted(Palette::default(), size)
}

fn light() -> Palette {
    Palette {
        background: Color::from_rgb8(0xf3, 0xf4, 0xf6),
        surface: Color::from_rgb8(0xff, 0xff, 0xff),
        raised: Color::from_rgb8(0xe9, 0xeb, 0xef),
        text: Color::from_rgb8(0x1c, 0x1f, 0x24),
        muted: Color::from_rgb8(0x57, 0x5e, 0x6a),
        accent: Color::from_rgb8(0x1f, 0x66, 0xb5),
        accent_text: Color::WHITE,
        border: Color::from_rgb8(0xb9, 0xbf, 0xc9),
        success: Color::from_rgb8(0x1d, 0x75, 0x38),
        warning: Color::from_rgb8(0x8a, 0x5a, 0x00),
        danger: Color::from_rgb8(0xb3, 0x26, 0x1e),
    }
}

fn control(window: &mut Window, letter: &str) {
    window.send([Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character(letter.into()),
        modified_key: Key::Character(letter.into()),
        physical_key: Physical::Code(Code::KeyF),
        location: Location::Standard,
        modifiers: Modifiers::CTRL,
        text: None,
        repeat: false,
    })]);
}

fn find(window: &mut Window, words: &str) {
    control(window, "f");
    window.write(words);
}

fn labels(window: &Window) -> Vec<&str> {
    let hits = window.app.search.hits.iter();
    hits.map(|hit| hit.label.as_str()).collect()
}

fn page(window: &Window) -> (usize, usize) {
    (window.app.chosen, window.app.section().unwrap().page)
}

fn line(window: &mut Window, field: &str) -> (Rectangle, Option<Rectangle>) {
    let wanted = field_id(field);
    let mut operation = Selector::find_all(move |candidate: Candidate<'_>| match candidate {
        Candidate::Container {
            id: Some(id),
            bounds,
            visible_bounds,
        } => (*id == wanted).then_some((bounds, visible_bounds)),
        _ => None::<(Rectangle, Option<Rectangle>)>,
    });
    window.interface(|interface, renderer| {
        interface.operate(renderer, &mut operation::black_box(&mut operation));
    });
    match Operation::finish(&operation) {
        operation::Outcome::Some(found) if !found.is_empty() => found[0],
        _ => panic!("{field} is not there"),
    }
}

fn set(window: &mut Window, id: &str, value: Json) {
    send(&mut window.app, Message::Set(id.into(), value));
}

fn changes(window: &Window, at: usize) -> Json {
    json!(window.app.sections[&at].open().unwrap().changes)
}

#[test]
fn a_setting_of_another_program_is_found_and_shown() {
    alone("a_setting_of_another_program_is_found_and_shown", || {
        for (name, size) in [("wide", WIDE), ("thin", THIN)] {
            let mut window = open(size);
            assert_eq!(page(&window), (SHELL, 0));
            find(&mut window, "sticky");
            assert_eq!(labels(&window), ["Sticky keys"]);
            assert_eq!(seen(&mut window, "System › Keyboard › Input").len(), 1);
            window.key(Named::Enter);
            assert_eq!(page(&window), (SYSTEM, 2));
            assert!(!window.app.search.is_on());
            let (bounds, visible) = line(&mut window, "keyboard.sticky");
            assert_eq!(visible.unwrap().height, bounds.height, "{name}");
            assert!(window.app.is_lit("keyboard.sticky"));
            let lit = window.picture(&format!("found-{name}"));
            let places = window.texts();
            send(&mut window.app, Message::Dim(1));
            assert!(!window.app.is_lit("keyboard.sticky"));
            assert_eq!(window.texts(), places);
            assert_ne!(window.picture(&format!("found-later-{name}")), lit);
        }
    });
}

#[test]
fn a_result_is_chosen_with_the_arrows_or_the_mouse() {
    alone("a_result_is_chosen_with_the_arrows_or_the_mouse", || {
        let mut window = open(WIDE);
        find(&mut window, "opacity");
        assert_eq!(labels(&window), ["Opacity", "Opacity"]);
        window.key(Named::ArrowDown);
        window.key(Named::ArrowDown);
        window.key(Named::ArrowUp);
        window.key(Named::ArrowDown);
        window.key(Named::Enter);
        assert_eq!(page(&window), (TERM, 0));
        assert!(window.app.is_lit("look.opacity"));
        find(&mut window, "volume");
        press(&mut window, "System › Sound › Output", 0);
        assert_eq!(page(&window), (SYSTEM, 1));
        assert!(window.app.is_lit("sound.volume"));
        find(&mut window, "nothing like this");
        window.picture("search-nothing");
        window.key(Named::Enter);
        assert_eq!(page(&window), (SYSTEM, 1));
    });
}

#[test]
fn labels_come_before_options_and_accents_do_not_matter() {
    let mut window = open(WIDE);
    find(&mut window, "LAYOUT");
    let first = labels(&window)[..3].to_vec();
    let wanted = [
        "Layout",
        "A layout for each window",
        "Show the layout on the bar",
    ];
    assert_eq!(first, wanted);
    window.picture("search-wide");
    find(&mut window, "francais");
    assert_eq!(labels(&window), ["Layout"]);
    assert_eq!(seen(&mut window, "Français").len(), 1);
    window.picture("search-option");
}

#[test]
fn escape_clears_the_search_and_the_page_is_where_it_was() {
    let mut window = open(Size::new(1040.0, 420.0));
    window.press_at(iced::Point::new(260.0, 200.0));
    window.scroll(120.0);
    let before = window.texts();
    let top = seen(&mut window, "Parts")[0];
    find(&mut window, "clock");
    assert!(window.app.search.is_on());
    assert!(seen(&mut window, "Results").len() == 1);
    window.key(Named::Escape);
    assert!(!window.app.search.is_on());
    assert_eq!(seen(&mut window, "Parts")[0], top);
    assert_eq!(window.texts(), before);
    window.write("bar");
    assert_eq!(window.app.search.words, "bar");
    control(&mut window, "f");
    window.write("mouse");
    assert_eq!(window.app.search.words, "mouse");
}

#[test]
fn changes_are_kept_during_a_search_and_a_jump() {
    alone("changes_are_kept_during_a_search_and_a_jump", || {
        let mut window = open(WIDE);
        set(&mut window, "bar.height", json!(40));
        find(&mut window, "blur");
        assert_eq!(changes(&window, SHELL), json!({"bar.height": 40}));
        window.key(Named::Enter);
        assert_eq!(page(&window), (WALLPAPER, 1));
        set(&mut window, "effects.blur", json!(3));
        window.picture("changes-in-two");
        find(&mut window, "height");
        window.key(Named::Enter);
        assert_eq!(page(&window), (SHELL, 0));
        assert_eq!(changes(&window, SHELL), json!({"bar.height": 40}));
        assert_eq!(changes(&window, WALLPAPER), json!({"effects.blur": 3}));
        assert_eq!(seen(&mut window, "1 change").len(), 1);
    });
}

#[test]
fn a_program_that_cannot_be_read_does_not_stop_the_search() {
    let mut app = listed(Palette::default());
    describe(&mut app, SHELL);
    describe(&mut app, WALLPAPER);
    let mut window = Window::of(app, WIDE);
    find(&mut window, "background");
    assert_eq!(labels(&window), ["Background", "Play the sound of a video"]);
    let reading = "The settings are still being read";
    assert_eq!(seen(&mut window, reading).len(), 1);
    let before = window.place("Background");
    let gone = |at| Message::Described(at, 1, Box::new(Err("no answer".into())));
    send(&mut window.app, gone(SYSTEM));
    send(&mut window.app, gone(TERM));
    let without = "Without System, zestterm, which cannot be read";
    assert_eq!(seen(&mut window, without).len(), 1);
    assert_eq!(window.place("Background"), before);
    assert_eq!(labels(&window), ["Background", "Play the sound of a video"]);
    window.picture("search-unread");
}

#[test]
fn settings_that_are_read_later_are_found_and_the_marked_line_stays() {
    let mut app = listed(Palette::default());
    describe(&mut app, WALLPAPER);
    let mut window = Window::of(app, WIDE);
    find(&mut window, "sound");
    assert_eq!(labels(&window), ["Play the sound of a video"]);
    describe(&mut window.app, SYSTEM);
    assert_eq!(labels(&window).len(), 3);
    window.key(Named::ArrowDown);
    let marked = |window: &Window| {
        let search = &window.app.search;
        search.hits[search.marked].id.clone()
    };
    let before = marked(&window);
    describe(&mut window.app, SHELL);
    assert_eq!(marked(&window), before);
}

#[test]
fn nothing_beside_the_results_moves_during_a_search() {
    for size in [WIDE, THIN] {
        let mut window = open(size);
        let wide = ["Settings", "Shell", "Bar", "Colours", "System", "zestterm"];
        let mut around: Vec<&str> = vec!["Discard", "Apply", "No changes"];
        if size == WIDE {
            around.extend(wide);
        }
        let place = |window: &mut Window| {
            let places = around.iter().map(|label| window.place(label));
            places.collect::<Vec<_>>()
        };
        let usual = place(&mut window);
        let mut heads = Vec::new();
        for words in ["e", "layout", "sticky", "nothing like this"] {
            find(&mut window, words);
            assert_eq!(place(&mut window), usual, "{words}");
            let count = window.app.search.hits.len();
            let count = if count == 1 {
                "1 result".to_owned()
            } else {
                format!("{count} results")
            };
            assert_eq!(seen(&mut window, &count).len(), 1, "{count}");
            heads.push((window.place("Results"), window.place(&count).y));
        }
        assert!(heads.iter().all(|head| *head == heads[0]));
        window.key(Named::Escape);
        assert_eq!(place(&mut window), usual);
    }
}

#[test]
fn nothing_moves_when_a_change_is_made_reset_or_refused() {
    for size in [WIDE, THIN] {
        let mut window = open(size);
        let labels = |window: &mut Window| {
            let changing = ["No changes", "1 change", "Reset", "36 px", "40 px"];
            let mut texts = window.texts();
            texts.retain(|(words, ..)| !changing.contains(&words.as_str()));
            texts
        };
        let usual = labels(&mut window);
        set(&mut window, "bar.height", json!(40));
        spot(&mut window, "field bar.height/reset");
        window.picture(&format!("change-{}", size.width));
        assert_eq!(labels(&mut window), usual);
        let refused = Message::Applied(SHELL, Err("the password was not right".into()));
        send(&mut window.app, refused);
        let mut now = labels(&mut window);
        now.retain(|(words, ..)| words != "the password was not right" && words != "Close");
        assert_eq!(now, usual);
        send(&mut window.app, Message::Dismiss);
        send(&mut window.app, Message::Discard);
        assert_eq!(labels(&mut window), usual);
    }
}

#[test]
fn a_narrow_window_reaches_every_page() {
    alone("a_narrow_window_reaches_every_page", || {
        let mut window = open(THIN);
        assert!(seen(&mut window, "System").is_empty());
        let bar = window.place("Apply");
        for (at, (place, description)) in programs().into_iter().enumerate() {
            for (number, wanted) in description.pages.iter().enumerate() {
                send(&mut window.app, Message::Menu);
                window.picture(&format!("menu-{}", place.id));
                assert!(window.app.shows_menu);
                assert_eq!(window.place("Apply"), bar);
                if window.app.is_tabbed(at) {
                    press_last(&mut window, &place.name);
                    if number > 0 {
                        press_last(&mut window, &wanted.title);
                    }
                } else {
                    press_last(&mut window, &wanted.title);
                }
                assert!(!window.app.shows_menu, "{}", wanted.title);
                assert_eq!(page(&window), (at, number));
            }
        }
        send(&mut window.app, Message::Menu);
        window.key(Named::Escape);
        assert!(!window.app.shows_menu);
    });
}

#[test]
fn the_marked_result_stays_in_view_and_only_lines_in_view_are_built() {
    let mut window = open(Size::new(900.0, 420.0));
    find(&mut window, "e");
    let count = window.app.search.hits.len();
    assert!(count > 25, "{count}");
    for _ in 0..count + 3 {
        window.key(Named::ArrowDown);
        let marked = window.app.search.hits[window.app.search.marked].clone();
        let lines = seen(&mut window, &marked.path);
        assert!(lines.iter().any(|line| line.height > 10.0), "{marked:?}");
        let built = window.texts();
        let built = built.iter().filter(|(words, ..)| words.contains(" › "));
        assert!(built.count() < 16);
    }
    assert_eq!(window.app.search.marked, count - 1);
    window.picture("search-end");
    for _ in 0..count {
        window.key(Named::ArrowUp);
    }
    assert_eq!((window.app.search.marked, window.app.search.top), (0, 0.0));
}

#[test]
fn the_search_and_the_open_list_do_not_meet() {
    let mut window = open(WIDE);
    send(&mut window.app, Message::Page(0, 3));
    let field = window.field("Monitor");
    window.press_at(field);
    let is_open = |window: &Window| {
        let section = window.app.section().unwrap();
        section.open().unwrap().list.is_some()
    };
    assert!(is_open(&window));
    find(&mut window, "accent");
    assert!(!is_open(&window));
    assert_eq!(window.app.search.words, "accent");
}

#[test]
fn both_themes_are_drawn() {
    for (name, palette) in [("dark", Palette::default()), ("light", light())] {
        for (width, size) in [("wide", WIDE), ("thin", THIN)] {
            let mut window = painted(palette, size);
            window.picture(&format!("{name}-{width}-page"));
            set(&mut window, "bar.height", json!(40));
            set(&mut window, "bar.opacity", json!(50));
            window.picture(&format!("{name}-{width}-changed"));
            find(&mut window, "key");
            window.key(Named::ArrowDown);
            window.picture(&format!("{name}-{width}-search"));
            window.key(Named::Escape);
            send(&mut window.app, Message::Menu);
            window.picture(&format!("{name}-{width}-menu"));
        }
    }
}
