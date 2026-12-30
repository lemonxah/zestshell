mod pages;
mod window;

use iced::Size;
use pages::PAGES;
use serde_json::{Value as Json, json};
use window::Window;
use zestshell_common::{fonts as installed, lang};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::palette::Palette;
use zestshell_settings_protocol::{Description, Registration};

const WIDE: f32 = 1040.0;
const NARROW: f32 = 700.0;

fn app(titles: &[&str]) -> App {
    let page = |(at, title): (usize, &&str)| {
        let fields = json!([{"id": format!("switch{at}"), "label": "Switch", "type": "toggle", "value": true}]);
        json!({"title": title, "groups": [{"title": "Group", "fields": fields}]})
    };
    let pages: Vec<Json> = titles.iter().enumerate().map(page).collect();
    let text = json!({"protocol": 1, "pages": pages}).to_string();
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
    let mut app = App::new(Palette::default(), None);
    drop(app.update(Message::Listed(Ok(listed))));
    let description = Description::read(text.as_bytes());
    assert_eq!(description.as_ref().err(), None);
    drop(app.update(Message::Described(0, 1, Box::new(description))));
    app
}

fn labels(window: &mut Window, width: f32, titles: &[&str]) -> Vec<f32> {
    window.size = Size::new(width, 1800.0);
    let texts = window.texts();
    let place = |title: &&str| {
        let found = texts.iter().find(|(content, ..)| content == title);
        found.unwrap_or_else(|| panic!("{title} is not there")).1
    };
    titles.iter().map(|title| place(title).width).collect()
}

#[test]
fn page_names_are_whole_in_every_language_and_font() {
    for language in ["en", "de", "es", "fr"] {
        lang::choose(Some(language));
        let titles = PAGES.map(|page| lang::known(page).unwrap_or(page));
        let titles = &titles[1..];
        let app = app(&[&["-"], titles].concat());
        let mut window = Window::of(app, Size::new(WIDE, 1800.0));
        for font in ["sans-serif", "monospace"] {
            let family = installed::family(font);
            assert!(family.is_some(), "{font}");
            drop(window.app.update(Message::Worn(family)));
            let side = labels(&mut window, WIDE, titles);
            drop(window.app.update(Message::Menu));
            let menu = labels(&mut window, NARROW, titles);
            drop(window.app.update(Message::Menu));
            for (title, (side, menu)) in titles.iter().zip(side.iter().zip(&menu)) {
                assert_eq!(side, menu, "{language}, {font}: {title}");
            }
        }
    }
}
