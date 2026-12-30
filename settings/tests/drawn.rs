mod window;

use futures_util::StreamExt;
use iced::advanced::widget::Id;
use iced::{Event, Rectangle, Size, Task, mouse, window as events};
use iced_test::core::clipboard;
use iced_test::runtime::{Action, task};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::{Builder, Runtime};
use window::{Window, spots};
use zbus::{connection, fdo, interface};
use zestshell_settings::app::{App, Message};
use zestshell_settings::bus::Listed;
use zestshell_settings::outline::{Part, find, of_field, stops};
use zestshell_settings::palette::Palette;
use zestshell_settings_protocol::{Description, PATH, Registration};

const NAME: &str = "org.example.System";
const INSIDE: &str = "ZESTSHELL_DRAWN_TEST";
const SIZES: [Size; 3] = [
    Size::new(1500.0, 2000.0),
    Size::new(900.0, 2400.0),
    Size::new(480.0, 3600.0),
];
const LONGEST: Duration = Duration::from_secs(10);
const PREVIEW: &str = "preview";
const THEME: &str = "theme";
const GLOW: &str = "glow";

type Seen = Arc<Mutex<Vec<Json>>>;

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn alone(name: &str, test: fn()) {
    if std::env::var_os(INSIDE).is_some() {
        return test();
    }
    let folder = tempfile::tempdir().unwrap();
    let address = format!(
        "--address=unix:path={}",
        folder.path().join("bus").display()
    );
    let daemon = Command::new("dbus-daemon")
        .args([
            "--session",
            "--nofork",
            "--nopidfile",
            "--print-address",
            &address,
        ])
        .stdout(Stdio::piped())
        .spawn();
    let mut daemon = Daemon(daemon.expect("dbus-daemon is needed for this test"));
    let mut known = String::new();
    let out = daemon.0.stdout.take().unwrap();
    BufReader::new(out).read_line(&mut known).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(INSIDE, folder.path())
        .env("DBUS_SESSION_BUS_ADDRESS", known.trim())
        .status();
    assert!(status.unwrap().success());
}

struct Program {
    seen: Seen,
    folder: PathBuf,
}

#[interface(name = "org.zest.Settings1")]
impl Program {
    fn ask(&self, question: String) -> fdo::Result<String> {
        let question: Json = serde_json::from_str(&question).unwrap();
        let draw = &question["draw"];
        self.seen.lock().unwrap().push(draw.clone());
        let pending = draw["changes"]["theme"].as_str();
        let theme = draw["option"].as_str().or(pending).unwrap_or("glass");
        if theme == "gone" {
            return Err(fdo::Error::Failed("it is gone".into()));
        }
        let has_glow = draw["changes"]["glow"].as_bool().unwrap_or(theme == "neon");
        let colour = [
            if theme == "neon" { 200 } else { 20 },
            if has_glow { 200 } else { 20 },
            90,
        ];
        let side = |name: &str| draw[name].as_f64().unwrap() as u32;
        let (width, height) = (side("width"), side("height"));
        let file = self.folder.join(format!("{colour:?} {width} {height}.png"));
        image::RgbImage::from_pixel(width, height, image::Rgb(colour))
            .save(&file)
            .unwrap();
        let problem = (theme == "broken").then_some("/home/a/broken.css:1: colour is not known");
        let answer =
            json!({"picture": file, "values": {"glow": theme == "neon"}, "problem": problem});
        Ok(answer.to_string())
    }
}

struct Stage {
    window: Window,
    runtime: Runtime,
    seen: Seen,
}

fn page() -> Json {
    let own = |value: &str, label: &str, group: &str| json!({"value": value, "label": label, "group": group, "note": "A line about it"});
    json!({"protocol": 1, "pages": [
        {"title": "Appearance", "groups": [
            {"fields": [{"id": PREVIEW, "label": "Preview", "type": "windows", "drawn": true,
                "live": {"switches": [GLOW], "tip": "Sizes are as on the screen."}}]},
            {"title": "Theme", "fields": [
                {"id": THEME, "label": "Theme", "type": "choice", "drawn": true, "value": "glass", "usual": "glass", "options": [
                    own("glass", "Dynamic", "Built in"), own("flat", "Flat", "Built in"),
                    own("neon", "Neon", "Your own"), own("broken", "Broken", "Your own"), own("gone", "Gone", "Your own")]},
                {"id": "file", "label": "File", "type": "text", "value": "", "usual": ""},
            ]},
        ]},
        {"title": "Effects", "groups": [{"title": "Glow", "fields": [
            {"id": GLOW, "label": "Glow", "type": "toggle", "value": false, "usual": false}]}]},
    ]})
}

impl Stage {
    fn open(size: Size) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let seen = Seen::default();
        let program = Program {
            seen: Arc::clone(&seen),
            folder: std::env::var_os(INSIDE).unwrap().into(),
        };
        let (ready, is_ready) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let runtime = Builder::new_current_thread().enable_all().build().unwrap();
            runtime.block_on(async {
                let bus = connection::Builder::session().serve_at(PATH, program);
                let _bus = bus.name(NAME).build().await.unwrap();
                ready.send(()).unwrap();
                std::future::pending::<()>().await;
            });
        });
        is_ready.recv_timeout(LONGEST).unwrap();
        let place = Registration {
            id: "system".into(),
            name: "System".into(),
            bus: NAME.into(),
            ..Registration::default()
        };
        let listed = Listed {
            places: vec![place],
            mistakes: Vec::new(),
        };
        let mut app = App::new(Palette::default(), None);
        drop(app.update(Message::Listed(Ok(listed))));
        let mut stage = Self {
            window: Window::of(app, size),
            runtime,
            seen,
        };
        stage.describe();
        drop(stage.window.app.update(Message::Waited));
        drop(stage.window.app.update(Message::Page(0, 0)));
        stage
    }

    fn describe(&mut self) {
        let description = Description::read(page().to_string().as_bytes());
        assert_eq!(description.as_ref().err(), None);
        self.tell(Message::Described(0, 1, Box::new(description)));
    }

    fn work(&mut self, task: Task<Message>) {
        let Some(mut actions) = task::into_stream(task) else {
            return;
        };
        while let Some(action) = self
            .runtime
            .block_on(async { tokio::time::timeout(LONGEST, actions.next()).await })
            .unwrap()
        {
            if let Action::Output(message @ Message::Drawn(..)) = action {
                self.tell(message);
            }
        }
    }

    fn tell(&mut self, message: Message) {
        let task = self.window.app.update(message);
        self.work(task);
    }

    fn redraw(&mut self) -> usize {
        let mut messages = Vec::new();
        let redraw = Event::Window(events::Event::RedrawRequested(Instant::now()));
        self.window.interface(|interface, renderer| {
            let cursor = mouse::Cursor::Unavailable;
            let _ = interface.update(
                &[redraw],
                cursor,
                renderer,
                &mut clipboard::Null,
                &mut messages,
            );
        });
        let count = messages.len();
        for message in messages {
            self.tell(message);
        }
        count
    }

    fn part(&self, id: &str) -> Part {
        let parts = self.window.app.outline();
        let part = find(&parts, &|part: &Part| part.id == id);
        part.unwrap_or_else(|| panic!("{id} is not there")).clone()
    }

    fn press(&mut self, id: &str) {
        let press = self.part(id).press;
        self.tell(press.unwrap_or_else(|| panic!("{id} cannot be pressed")));
    }

    fn places(&mut self) -> BTreeMap<String, Rectangle> {
        let parts = self.window.app.outline();
        let ids: Vec<String> = stops(&parts).iter().map(|part| part.id.clone()).collect();
        let spots = spots(&mut self.window);
        let place = |id: String| {
            let own = Id::from(id.clone());
            let spot = spots.iter().find(|(id, ..)| *id == own)?;
            Some((id, spot.1))
        };
        ids.into_iter().filter_map(place).collect()
    }

    fn colour(&mut self, name: &str, id: &str) -> [u8; 3] {
        let own = Id::from(id.to_owned());
        let spots = spots(&mut self.window);
        let place = spots.iter().find(|(id, ..)| *id == own).unwrap().1;
        let picture = self.window.picture(name);
        let [red, green, blue, _] = picture
            .get_pixel((place.x + 60.0) as u32, (place.y + 40.0) as u32)
            .0;
        [red, green, blue]
    }

    fn changes(&self) -> Json {
        json!(self.window.app.section().unwrap().open().unwrap().changes)
    }

    fn asked(&self) -> Vec<Json> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

fn card(theme: &str) -> String {
    of_field(THEME, &format!("option {theme}"))
}

fn preview() -> String {
    of_field(PREVIEW, "preview")
}

fn switch() -> String {
    of_field(PREVIEW, &format!("switch {GLOW}"))
}

#[test]
fn themes_are_drawn_by_the_program() {
    alone("themes_are_drawn_by_the_program", || {
        let mut stage = Stage::open(SIZES[0]);
        assert_eq!(stage.redraw(), 6);
        assert_eq!(stage.redraw(), 0);
        let asked = stage.asked();
        assert_eq!(asked.len(), 6);
        let whole = asked.iter().find(|draw| draw["id"] == PREVIEW).unwrap();
        assert_eq!(
            (&whole["option"], &whole["height"]),
            (&Json::Null, &json!(250.0))
        );
        assert_eq!(whole["titles"].as_array().unwrap().len(), 4);
        assert_eq!(whole["scale"], json!(1.0));
        let cards = asked.iter().filter(|draw| draw["id"] == THEME);
        assert!(
            cards
                .clone()
                .all(|draw| draw["titles"].as_array().unwrap().len() == 2)
        );
        assert_eq!(cards.count(), 5);
        assert_eq!(stage.colour("drawn", &preview()), [20, 20, 90]);
        assert_eq!(stage.colour("drawn", &card("neon")), [200, 200, 90]);
        stage.tell(Message::Scaled(1.5));
        let asked = stage.asked();
        assert!(asked.len() == 6 && asked.iter().all(|draw| draw["scale"] == json!(1.5)));
    });
}

#[test]
fn switches_follow_the_theme() {
    alone("switches_follow_the_theme", || {
        let mut stage = Stage::open(SIZES[0]);
        stage.redraw();
        assert_eq!(stage.part(&switch()).is_on, Some(false));
        stage.press(&card("neon"));
        assert_eq!(stage.changes(), json!({"theme": "neon"}));
        assert_eq!(stage.part(&switch()).is_on, Some(true));
        assert_eq!(stage.colour("drawn-neon", &preview()), [200, 200, 90]);
        stage.press(&switch());
        assert_eq!(stage.part(&switch()).is_on, Some(false));
        assert_eq!(stage.changes()["theme"], "neon");
        assert!(stage.changes().get(GLOW).is_some());
        stage.describe();
        assert_eq!(stage.part(&switch()).is_on, Some(false));
        assert!(stage.changes().get(GLOW).is_some());
        stage.press(&switch());
        assert_eq!(stage.changes(), json!({"theme": "neon"}));
        stage.press(&card("glass"));
        assert_eq!(stage.changes(), json!({}));
        assert_eq!(stage.part(&switch()).is_on, Some(false));
        stage.press(&switch());
        assert_eq!(stage.changes(), json!({GLOW: true}));
        let last = stage.asked().pop().unwrap();
        assert_eq!(last["changes"], json!({GLOW: true}));
    });
}

#[test]
fn nothing_moves_when_a_theme_is_chosen() {
    alone("nothing_moves_when_a_theme_is_chosen", || {
        for size in SIZES {
            let mut stage = Stage::open(size);
            let before = stage.places();
            assert!(before.contains_key(&switch()) && before.len() > 7);
            stage.redraw();
            stage.window.picture(&format!("drawn-{}", size.width));
            let ids = [
                card("neon"),
                switch(),
                card("broken"),
                card("gone"),
                card("glass"),
            ];
            for id in ids {
                stage.press(&id);
                stage.redraw();
                let after = stage.places();
                for (id, place) in &before {
                    assert_eq!(after.get(id), Some(place), "{id} moved at {}", size.width);
                }
            }
        }
    });
}

#[test]
fn problems_are_shown_on_the_cards() {
    alone("problems_are_shown_on_the_cards", || {
        let mut stage = Stage::open(SIZES[0]);
        stage.redraw();
        let texts = |stage: &mut Stage| -> Vec<String> {
            stage
                .window
                .texts()
                .into_iter()
                .map(|(text, ..)| text)
                .collect()
        };
        let all = texts(&mut stage);
        for text in [
            "broken.css:1: colour is not known",
            "it is gone",
            "Built in",
            "Your own",
        ] {
            assert!(all.iter().any(|own| own == text), "{text}: {all:?}");
        }
        assert_eq!(all.iter().filter(|text| *text == "Built in").count(), 1);
        stage.press(&card("gone"));
        assert_eq!(stage.colour("drawn-gone", &preview()), [20, 20, 90]);
        assert_eq!(stage.asked().len(), 12);
        assert_eq!(stage.redraw(), 0);
        assert!(stage.asked().is_empty());
    });
}
