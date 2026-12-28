use iced::Size;
use iced_test::Simulator;
use zestshell_common::{files, fonts as installed};
use zestshell_settings::app::{App, Message};
use zestshell_settings::fonts;
use zestshell_settings::palette::Palette;
use zestshell_settings::view::view;

fn width(app: &App) -> f32 {
    let size = Size::new(1040.0, 760.0);
    let mut screen = Simulator::with_size(iced::Settings::default(), size, view(app));
    let title = screen.find("Settings").unwrap();
    title.bounds().width
}

#[test]
fn an_open_window_uses_the_overall_font() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("shell.toml");
    let [plain, fixed] = ["sans-serif", "monospace"].map(|name| installed::family(name).unwrap());
    let mut app = App::new(Palette::default(), None);
    let mut wear = |name: &str| {
        files::replace(&file, &format!("font = \"{name}\"\n")).unwrap();
        let worn = fonts::overall(&file);
        assert_eq!(worn.as_deref(), Some(name));
        drop(app.update(Message::Worn(worn)));
        width(&app)
    };
    let first = wear(&plain);
    if plain != fixed {
        assert_ne!(wear(&fixed), first);
    }
    assert_eq!(wear(&plain), first);
}
