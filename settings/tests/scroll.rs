use iced::mouse::{self, ScrollDelta};
use iced::{Color, Event, Point, Size, Theme, theme};
use iced_test::Simulator;
use serde_json::{Value as Json, json};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::palette::Palette;
use zestshell_settings::view::view;
use zestshell_settings_protocol::{Description, Registration};

fn long_page() -> App {
    let fields: Vec<Json> = (0..140)
        .map(|at| json!({"id": format!("f{at}"), "label": format!("Field {at}"), "type": "toggle", "value": false}))
        .collect();
    let text = json!({"protocol": 1, "pages": [{"title": "Long", "groups": [{"title": "All", "fields": fields}]}]});
    let place = Registration {
        id: "shell".into(),
        name: "Shell".into(),
        bus: "org.example.shell".into(),
        ..Default::default()
    };
    let listed = Listed {
        places: vec![place],
        mistakes: Vec::new(),
    };
    let mut app = App::new(Palette::default(), None);
    drop(app.update(Message::Listed(Ok(listed))));
    let description = Description::read(text.to_string().as_bytes());
    drop(app.update(Message::Described(0, 1, Box::new(description))));
    app
}

#[test]
fn a_scrolled_page_is_repainted_in_one_piece() {
    let mut app = long_page();
    let size = Size::new(1040.0, 760.0);
    let mut screen = Simulator::with_size(iced::Settings::default(), size, view(&app));
    screen.point_at(Point::new(600.0, 400.0));
    let delta = ScrollDelta::Lines { x: 0.0, y: -1.0 };
    let wheel = Event::Mouse(mouse::Event::WheelScrolled { delta });
    let _ = screen.simulate([wheel]);
    let messages: Vec<Message> = screen.into_messages().collect();
    assert!(matches!(messages[..], [Message::Rolled]));
    let before = app.style(&Theme::Dark).background_color;
    drop(app.update(Message::Rolled));
    assert_ne!(app.style(&Theme::Dark).background_color, before);
}

#[test]
fn a_repaint_keeps_the_visible_colour() {
    let mut app = App::new(Palette::default(), None);
    for level in 0..=255 {
        let palette = theme::Palette {
            background: Color::from_rgb8(level, level, level),
            ..theme::Palette::DARK
        };
        let theme = Theme::custom("level", palette);
        let usual = theme::default(&theme).background_color;
        for _ in 0..=u8::MAX {
            drop(app.update(Message::Rolled));
            let drawn = app.style(&theme).background_color;
            assert!((0.0..=1.0).contains(&drawn.r));
            assert_eq!(drawn.into_rgba8(), usual.into_rgba8());
        }
    }
}
