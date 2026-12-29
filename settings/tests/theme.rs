use iced::futures::channel::mpsc;
use iced::futures::executor;
use iced::{Color, Size};
use iced_test::emulator::{Emulator, Event, Mode};
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use zestshell_common::files;
use zestshell_settings::app::App;
use zestshell_settings::palette::{self, Palette};
use zestshell_settings::view;

const NAME: &str = "an_open_window_follows_the_theme";
const HOME: &str = "XDG_CONFIG_HOME";
const INSIDE: &str = "ZESTSHELL_THEME_TEST";

fn paint(file: &Path, part: u8) {
    let colour = format!("#{part:02x}{part:02x}{part:02x}");
    let theme = format!("background = \"{colour}\"\nsurface = \"{colour}\"\n");
    files::replace(file, &theme).unwrap();
}

fn follow() {
    let file = palette::file().unwrap();
    let app = iced::application(
        || App::start(Palette::default(), None, None),
        App::update,
        view::view,
    )
    .theme(|app: &App| app.palette.theme())
    .subscription(App::subscription);
    let (sender, events) = mpsc::channel(100);
    let mut events = executor::block_on_stream(events);
    let mut emulator = Emulator::new(sender, &app, Mode::Immediate, Size::new(900.0, 600.0));
    for part in [0xfa, 0x11, 0xee] {
        paint(&file, part);
        let wanted = Color::from_rgb8(part, part, part);
        while emulator.theme(&app).unwrap().palette().background != wanted {
            match events.next().unwrap() {
                Event::Action(action) => emulator.perform(&app, action),
                Event::Failed(_) | Event::Ready => {}
            }
        }
    }
    let theme = emulator.theme(&app).unwrap();
    let picture = emulator.screenshot(&app, &theme, 1.0);
    let pixels = picture.rgba.as_chunks::<4>().0;
    let painted = pixels.iter().filter(|pixel| pixel[..3] == [0xee; 3]);
    assert!(painted.count() > pixels.len() / 2);
}

#[test]
fn an_open_window_follows_the_theme() {
    if std::env::var_os(INSIDE).is_some() {
        return follow();
    }
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("zestshell");
    std::fs::create_dir(&folder).unwrap();
    paint(&folder.join("theme.toml"), 0x22);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME])
        .env(HOME, home.path())
        .env(INSIDE, "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/none")
        .spawn()
        .unwrap();
    for _ in 0..400 {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    panic!("the colours did not change");
}
