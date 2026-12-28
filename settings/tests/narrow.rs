use iced::{Rectangle, Size};
use iced_test::Simulator;
use serde_json::{Value as Json, json};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::palette::Palette;
use zestshell_settings::view::view;
use zestshell_settings_protocol::{Description, Registration};

const LABELS: [&str; 9] = [
    "Name", "Font", "Speed", "Layout", "Colour", "Picture", "Test", "Switch", "Apps",
];

fn page() -> App {
    let options = json!([{"value": "a", "label": "One"}, {"value": "b", "label": "Two"}]);
    let fields: Vec<Json> = vec![
        json!({"id": "name", "label": "Name", "type": "text", "value": "words", "usual": ""}),
        json!({"id": "font", "label": "Font", "type": "font", "sized": true, "value": "Sans 10", "usual": ""}),
        json!({"id": "speed", "label": "Speed", "type": "number", "min": 0, "max": 9, "step": 1, "value": 5, "usual": 1}),
        json!({"id": "layout", "label": "Layout", "type": "choice", "value": "a", "usual": "b", "options": options}),
        json!({"id": "colour", "label": "Colour", "type": "colour", "value": "#ffffff", "usual": "#000000"}),
        json!({"id": "picture", "label": "Picture", "type": "file", "value": "/a.png"}),
        json!({"id": "test", "label": "Test", "type": "action", "button": "Try the setting"}),
        json!({"id": "switch", "label": "Switch", "type": "toggle", "value": true, "usual": false}),
        json!({"id": "apps", "label": "Apps", "type": "list", "value": ["a"], "usual": [], "options": options}),
    ];
    let text = json!({"protocol": 1, "pages": [{"title": "All", "groups": [{"title": "Kinds", "fields": fields}]}]});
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
    let description = Description::read(text.to_string().as_bytes());
    assert_eq!(description.as_ref().err(), None);
    drop(app.update(Message::Described(0, 1, Box::new(description))));
    app
}

fn places(app: &App, width: f32) -> Vec<Rectangle> {
    let size = Size::new(width, 1600.0);
    let mut screen = Simulator::with_size(iced::Settings::default(), size, view(app));
    if let Some(folder) = std::env::var_os("PICTURES") {
        let picture = screen.snapshot(&app.palette.theme()).unwrap();
        let file = std::path::PathBuf::from(folder).join(format!("narrow-{width}"));
        assert!(picture.matches_image(file).unwrap());
    }
    let mut place = |label: &str| screen.find(label).unwrap().bounds();
    LABELS.map(&mut place).to_vec()
}

#[test]
fn labels_are_shown_at_every_width() {
    let app = page();
    let usual = places(&app, 1040.0);
    for width in [480.0, 590.0, 640.0, 760.0, 900.0, 1040.0, 2532.0] {
        for (label, (now, usual)) in LABELS.iter().zip(places(&app, width).iter().zip(&usual)) {
            assert_eq!(now.size(), usual.size(), "{label} at {width}");
        }
    }
}
