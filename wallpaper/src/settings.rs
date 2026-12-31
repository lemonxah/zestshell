use crate::config::{Changes as Edits, Config};
use crate::theme;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;
use zestshell_common::hyprland::{self, Screen, Spot};
use zestshell_common::shell;
use zestshell_common::watch::Watch;
use zestshell_settings_protocol::service::{Provider, Tell, serve_until_idle};
use zestshell_settings_protocol::{
    Changes, Choice, Description, Field, Group, Kind, Live, Monitor, PROTOCOL, Page, When,
};
use zestwall_engine::{Falling, Fit, film};

const NAME: &str = "org.zest.Wallpaper";
const IDLE: Duration = Duration::from_secs(30);
const SCENE: &str = "scene";
const EVERY: &str = "background";
const WAY: &str = "fit";
const TRAIL: &str = "effects.pointer";
const FALLING: &str = "effects.falling";
const AMOUNT: &str = "effects.amount";
const WIND: &str = "effects.wind";
const ONE: &str = "monitors.";
const EACH: &str = "each";
const CHOOSE: &str = ".choose";
const FILES: &str = "Pictures, GIFs and videos.";
const ENDINGS: [&str; 14] = [
    "png", "jpg", "jpeg", "webp", "bmp", "avif", "jxl", "gif", "mp4", "mkv", "webm", "mov", "avi",
    "m4v",
];

struct Wallpaper {
    file: PathBuf,
}

fn plain(number: f32) -> f64 {
    (f64::from(number) * 100.0).round() / 100.0
}

fn background(id: &str, label: &str, file: Option<PathBuf>, ways: &[&str], picks: bool) -> Field {
    let file = file.as_deref().and_then(|file| file.to_str());
    let mut field = Field::file(id, label, file, &ENDINGS).help(FILES);
    if let Kind::File {
        offers, chooser, ..
    } = &mut field.kind
    {
        *offers = !picks;
        *chooser = picks.then(|| format!("{id}{CHOOSE}"));
    }
    field.when = (!ways.is_empty()).then(|| When {
        hides: true,
        ..When::new(WAY, ways)
    });
    field
}

fn ways(has_names: bool) -> Vec<Choice> {
    let ways = [
        (EACH, "Each", "Every screen has its own picture."),
        (
            Fit::Repeat.name(),
            "Same",
            "Every screen shows the whole picture.",
        ),
        (
            Fit::Spread.name(),
            "Across",
            "One picture over all screens.",
        ),
        (
            Fit::Auto.name(),
            "Auto",
            "The shape of the picture decides.",
        ),
    ];
    let ways = ways.into_iter().filter(|way| has_names || way.0 != EACH);
    ways.map(|(value, label, note)| Choice {
        note: Some(note.into()),
        ..Choice::new(value, label)
    })
    .collect()
}

fn scene(screens: &[Screen], second: Option<String>, has_ways: bool) -> Field {
    let rows = hyprland::rows(screens.iter().map(|screen| Spot {
        name: &screen.name,
        x: screen.x,
        y: screen.y,
        height: screen.size().1,
    }));
    let monitors = screens.iter().map(|screen| {
        let (width, height) = screen.size();
        Monitor {
            name: screen.name.clone(),
            label: Some(screen.model.clone()).filter(|model| !model.is_empty()),
            width,
            height,
            opens: has_ways.then(|| format!("{ONE}{}", screen.name)),
            ..Monitor::default()
        }
    });
    let mut field = Field::monitors(SCENE, "Preview", &rows, monitors.collect());
    let roles = [
        ("picture", EVERY),
        ("way", WAY),
        ("pointer", TRAIL),
        ("falling", FALLING),
        ("amount", AMOUNT),
        ("wind", WIND),
    ];
    let roles = roles
        .into_iter()
        .filter(|(role, _)| has_ways || *role != "way");
    let tip = if has_ways {
        "Move the pointer over the screens to try the effects. Click a screen to change its picture."
    } else {
        "Move the pointer over the screen to try the effects."
    };
    if let Kind::Monitors { live, fixed, .. } = &mut field.kind {
        *fixed = true;
        *live = Some(Box::new(Live {
            values: second
                .map(|second| ("second".to_owned(), second.into()))
                .into_iter()
                .collect(),
            fields: roles
                .map(|(role, id)| (role.to_owned(), id.to_owned()))
                .collect(),
            tip: Some(tip.into()),
            ..Live::default()
        }));
    }
    field
}

fn backgrounds(config: &Config, screens: &[Screen], picks: bool) -> Vec<Field> {
    let connected: Vec<&str> = screens.iter().map(|screen| screen.name.as_str()).collect();
    let is_connected = |name: &str| connected.contains(&name);
    let away = config.monitors.keys().map(String::as_str);
    let away = away.filter(|name| !is_connected(name));
    let names: Vec<&str> = connected.iter().copied().chain(away).collect();
    let largest = hyprland::largest(screens).and_then(|screen| config.own(&screen.name));
    let mut own = names.iter().filter_map(|name| config.own(name));
    let every = config.every().or(largest).or_else(|| own.next());
    if let [only] = names[..] {
        let shown = config.own(only).or(every);
        return vec![background(EVERY, "Picture", shown, &[], picks)];
    }
    let has_own = |name: &&str| config.monitors.contains_key(*name);
    let is_each = if connected.is_empty() {
        names.iter().any(has_own)
    } else {
        connected.iter().any(has_own)
    };
    let way = if is_each { EACH } else { config.fit.name() };
    let usual = Config::default().fit.name();
    let mut fields = vec![
        Field::choice(WAY, "Screens", way, usual, ways(!names.is_empty())).spread(),
        background(EVERY, "Picture", every, &Fit::ALL.map(Fit::name), picks),
    ];
    fields.extend(names.iter().map(|name| {
        let label = format!("Picture on {name}");
        let own = config.own(name);
        let field = background(&format!("{ONE}{name}"), &label, own, &[EACH], picks);
        if is_connected(name) || connected.is_empty() {
            field
        } else {
            field.help("Not connected")
        }
    }));
    fields
}

fn effects(config: &Config) -> Vec<Field> {
    let (own, usual) = (&config.effects, Config::default().effects);
    let trails = [
        ("ripples", "Waves", "waves", own.ripples),
        ("gas", "Gas", "cloud", own.gas),
        ("particles", "Particles", "sparkles", own.particles),
    ];
    let options = trails.map(|(value, label, sign, _)| Choice::new(value, label).sign(sign));
    let on = trails.iter().filter(|(.., is_on)| *is_on);
    let on: Vec<String> = on.map(|(value, ..)| (*value).to_owned()).collect();
    vec![
        Field::several(
            TRAIL,
            "What the pointer leaves behind",
            &on,
            &[],
            options.into(),
        ),
        Field::choice(
            FALLING,
            "What falls",
            own.falling.name(),
            usual.falling.name(),
            Choice::list(&Falling::ALL.map(|one| (one.name(), one.label()))),
        )
        .help("The pointer blows it away."),
        Field::number(
            AMOUNT,
            "Amount",
            plain(own.amount),
            plain(usual.amount),
            (0.0, 4.0, 0.1),
        )
        .unit("×")
        .help("How much falls, and how much gas and how many particles there are."),
        Field::number(
            WIND,
            "Wind",
            plain(own.wind),
            plain(usual.wind),
            (0.0, 3.0, 0.1),
        )
        .unit("×"),
    ]
}

fn motion(config: &Config) -> Vec<Field> {
    let usual = Config::default();
    vec![
        Field::number(
            "frame-rate",
            "Highest frame rate",
            f64::from(config.frame_rate),
            f64::from(film::FASTEST),
            (1.0, f64::from(film::FASTEST), 1.0),
        )
        .help("Each monitor is drawn at its refresh rate, up to this."),
        Field::toggle(
            "pause-when-covered",
            "Pause when windows cover the background",
            config.pause_when_covered,
            usual.pause_when_covered,
        ),
        Field::toggle(
            "pause-in-games",
            "Pause while a fullscreen game is running",
            config.pause_in_games,
            usual.pause_in_games,
        )
        .help("Videos and effects stop on all monitors."),
        Field::toggle(
            "pause-in-vr",
            "Pause while a VR headset is connected",
            config.pause_in_vr,
            usual.pause_in_vr,
        )
        .help("Videos and effects stop on all monitors. Works with WiVRn."),
    ]
}

fn describe(
    config: &Config,
    screens: &[Screen],
    second: Option<String>,
    problem: Option<String>,
    picks: bool,
) -> Description {
    let backgrounds = backgrounds(config, screens, picks);
    let has_ways = backgrounds.len() > 1;
    let scene = (!screens.is_empty()).then(|| scene(screens, second, has_ways));
    let mut groups: Vec<Group> = scene
        .map(|scene| Group::new("", vec![scene]))
        .into_iter()
        .collect();
    groups.extend([
        Group::new("Background", backgrounds),
        Group::new("Effects", effects(config)),
        Group::new("Videos, GIFs and effects", motion(config)),
    ]);
    Description {
        protocol: PROTOCOL,
        problem,
        pages: vec![Page {
            columns: true,
            ..Page::new("Wallpaper", groups)
        }],
    }
}

fn change_way(known: &Description, name: &str, edits: &mut Edits) {
    let now = |id: &str| known.field(id).map(|field| &field.value);
    let file = |value: Option<&Value>| value.and_then(Value::as_str).map(PathBuf::from);
    let every = match &edits.background {
        Some(file) => file.clone(),
        None => file(now(EVERY)),
    };
    if name == EACH {
        let monitors = known.fields().filter_map(|(_, field)| {
            let name = field.id.strip_prefix(ONE)?;
            field.value.is_null().then(|| name.to_owned())
        });
        for monitor in monitors {
            let own = edits.monitors.entry(monitor);
            own.or_insert_with(|| every.clone());
        }
        return;
    }
    edits.fit = Fit::named(name);
    if now(WAY).is_some_and(|way| way == EACH) {
        edits.only_these = true;
        edits.monitors.clear();
        edits.background = Some(every);
    }
}

fn edits(known: &Description, changes: Changes) -> Result<Edits, String> {
    let mut edits = Edits::default();
    let mut way = None;
    for (id, value) in known.settled(changes)? {
        let path = value.as_str().map(PathBuf::from);
        let number = value.as_f64();
        match id.as_str() {
            SCENE => {}
            EVERY => edits.background = Some(path),
            WAY => way = value.as_str().map(str::to_owned),
            "frame-rate" => edits.frame_rate = number.map(|number| number.round() as u32),
            "pause-when-covered" => edits.pause_when_covered = value.as_bool(),
            "pause-in-games" => edits.pause_in_games = value.as_bool(),
            "pause-in-vr" => edits.pause_in_vr = value.as_bool(),
            TRAIL => {
                let trails = value.as_array().map(Vec::as_slice).unwrap_or_default();
                let has = |name: &str| Some(trails.iter().any(|trail| trail == name));
                edits.ripples = has("ripples");
                edits.gas = has("gas");
                edits.particles = has("particles");
            }
            FALLING => edits.falling = value.as_str().and_then(Falling::named),
            AMOUNT => edits.amount = number,
            WIND => edits.wind = number,
            _ => {
                let name = id.strip_prefix(ONE).unwrap_or(&id);
                edits.monitors.insert(name.to_owned(), path);
            }
        }
    }
    if let Some(way) = way {
        change_way(known, &way, &mut edits);
    }
    if known.field(WAY).is_none() && edits.background.is_some() {
        edits.only_these = true;
    }
    Ok(edits)
}

impl Wallpaper {
    fn known(&self) -> Description {
        let (config, problem) = match Config::load(&self.file) {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(error)),
        };
        let second = theme::second(&theme::file());
        let picks = shell::is_running();
        describe(&config, &hyprland::screens(), second, problem, picks)
    }
}

impl Provider for Wallpaper {
    fn describe(&mut self) -> Description {
        self.known()
    }

    fn apply(&mut self, changes: Changes) -> Result<(), String> {
        edits(&self.known(), changes)?.save(&self.file)
    }

    fn run(&mut self, id: &str) -> Result<(), String> {
        let field = id.strip_suffix(CHOOSE);
        let field = field.filter(|id| self.known().field(id).is_some());
        let monitor = match field {
            Some(EVERY) => None,
            Some(field) => field.strip_prefix(ONE),
            None => return Err(format!("{id} is not known")),
        };
        match monitor {
            Some(monitor) => shell::tell(&["wallpapers", "--monitor", monitor]),
            None => shell::tell(&["wallpapers"]),
        }
        .map(|_| ())
    }

    fn connect(&mut self, tell: Tell) {
        let files = [self.file.clone(), theme::file()];
        std::thread::spawn(move || {
            let watched = Watch::new(&files).and_then(|watch| {
                loop {
                    watch.wait()?;
                    tell.tell();
                }
            });
            let watched: std::io::Result<()> = watched;
            if let Err(error) = watched {
                eprintln!("zestwall: {error}");
            }
        });
    }
}

pub fn run(file: PathBuf) -> Result<(), String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(serve_until_idle(NAME, Wallpaper { file }, IDLE))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn screen(name: &str, x: i32) -> Screen {
        Screen {
            name: name.into(),
            model: "Screen".into(),
            width: 1920,
            height: 1080,
            x,
            ..Screen::default()
        }
    }

    fn known_with(text: &str, names: &[&str]) -> Description {
        let screens = names.iter().zip([0, 1920, 3840]);
        let screens: Vec<Screen> = screens.map(|(name, x)| screen(name, x)).collect();
        let config = Config::read(text).unwrap();
        let known = describe(&config, &screens, Some("#00ff00".into()), None, true);
        assert_eq!(known.mistakes(), Vec::<String>::new());
        known
    }

    fn known() -> Description {
        known_with(OWN, &["DP-1", "DP-2"])
    }

    fn changed(known: &Description, changes: Value) -> Edits {
        edits(known, serde_json::from_value(changes).unwrap()).unwrap()
    }

    const OWN: &str = "background = \"/a.png\"\n[monitors]\nDP-2 = \"/b.mp4\"\nDP-9 = \"/c.png\"\n";

    #[test]
    fn each_monitor_has_its_own_background() {
        let known = known();
        let value = |id: &str| known.field(id).unwrap().value.clone();
        assert_eq!(value(WAY), json!("each"));
        assert_eq!(value(EVERY), json!("/a.png"));
        assert_eq!(value("monitors.DP-1"), Value::Null);
        assert_eq!(value("monitors.DP-2"), json!("/b.mp4"));
        let away = known.field("monitors.DP-9").unwrap();
        assert_eq!(away.help.as_deref(), Some("Not connected"));
        let scene = known.field(SCENE).unwrap();
        assert_eq!(scene.value, json!([["DP-1", "DP-2"]]));
        let Kind::Monitors {
            monitors,
            live: Some(live),
            fixed: true,
            ..
        } = &scene.kind
        else {
            panic!("no preview");
        };
        assert_eq!(monitors[1].opens.as_deref(), Some("monitors.DP-2"));
        assert_eq!(live.values["second"], "#00ff00");
        assert_eq!(live.fields["way"], WAY);
    }

    #[test]
    fn a_background_of_a_monitor_that_is_away_is_not_each() {
        let text = "fit = \"spread\"\n[monitors]\nDP-9 = \"/c.png\"\n";
        let known = known_with(text, &["DP-1", "DP-2"]);
        assert_eq!(known.field(WAY).unwrap().value, json!("spread"));
        let edits = changed(&known, json!({"fit": "repeat"}));
        assert_eq!(edits.fit, Some(Fit::Repeat));
        assert!(!edits.only_these && edits.monitors.is_empty());
    }

    #[test]
    fn a_picture_is_chosen_in_the_picker_of_the_shell() {
        let text = "background = \"/a.png\"\n[monitors]\nDP-2 = \"/b.png\"\n";
        let config = Config::read(text).unwrap();
        for picks in [true, false] {
            let screens = [screen("DP-1", 0), screen("DP-2", 1920)];
            let known = describe(&config, &screens, None, None, picks);
            for id in [EVERY, "monitors.DP-1", "monitors.DP-2"] {
                let Kind::File {
                    chooser, offers, ..
                } = &known.field(id).unwrap().kind
                else {
                    panic!("{id} is not a file");
                };
                assert_eq!(*chooser, picks.then(|| format!("{id}.choose")));
                assert_eq!(*offers, !picks);
            }
        }
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("wallpaper.toml");
        let mut wallpaper = Wallpaper { file };
        for id in ["frame-rate", "nothing.choose", "monitors.none.choose"] {
            let answer = wallpaper.run(id);
            assert_eq!(answer, Err(format!("{id} is not known")));
        }
    }

    #[test]
    fn one_monitor_has_one_background() {
        let known = known_with("[monitors]\nDP-1 = \"/b.png\"\n", &["DP-1"]);
        assert!(known.field(WAY).is_none());
        assert_eq!(known.field(EVERY).unwrap().value, json!("/b.png"));
        let edits = changed(&known, json!({"background": "/c.png"}));
        assert_eq!(edits.background, Some(Some("/c.png".into())));
        assert!(edits.only_these);
        assert!(!changed(&known, json!({"frame-rate": 30})).only_these);
    }

    #[test]
    fn without_known_monitors_there_is_no_preview() {
        let known = known_with("background = \"/a.png\"\n", &[]);
        assert!(known.field(SCENE).is_none());
        assert_eq!(known.field(EVERY).unwrap().value, json!("/a.png"));
        assert_eq!(known.field(WAY).unwrap().value, json!("auto"));
        let Kind::Choice { options, .. } = &known.field(WAY).unwrap().kind else {
            panic!("no choice");
        };
        assert_eq!(options.len(), 3);
    }

    #[test]
    fn each_monitor_starts_with_the_common_background() {
        let known = known_with("background = \"/a.png\"\n", &["DP-1", "DP-2"]);
        let changes = json!({"fit": "each", "monitors.DP-1": "/c.gif"});
        let edits = changed(&known, changes);
        assert_eq!(edits.monitors["DP-1"], Some("/c.gif".into()));
        assert_eq!(edits.monitors["DP-2"], Some("/a.png".into()));
        assert!(!edits.only_these && edits.background.is_none() && edits.fit.is_none());
    }

    #[test]
    fn one_background_for_all_removes_those_of_the_monitors() {
        let edits = changed(&known(), json!({"fit": "repeat"}));
        assert_eq!(edits.fit, Some(Fit::Repeat));
        assert_eq!(edits.background, Some(Some("/a.png".into())));
        assert!(edits.only_these && edits.monitors.is_empty());
        let known = known_with(
            "[monitors]\nDP-1 = \"/b.png\"\nDP-2 = \"/c.png\"\n",
            &["DP-1", "DP-2"],
        );
        let edits = changed(&known, json!({"fit": null}));
        assert_eq!(edits.fit, Some(Fit::Auto));
        assert_eq!(edits.background, Some(Some("/b.png".into())));
        let changes = json!({"fit": "spread", "background": "/d.png"});
        let edits = changed(&known, changes);
        assert_eq!(edits.background, Some(Some("/d.png".into())));
    }

    #[test]
    fn changes_become_edits() {
        let changes = json!({
            "effects.falling": "snow", "effects.pointer": ["gas", "particles"],
            "monitors.DP-1": "/c.gif", "monitors.DP-9": null,
            "frame-rate": 30, "pause-in-games": false, "pause-in-vr": false,
        });
        let edits = changed(&known(), changes);
        assert_eq!(edits.fit, None);
        assert_eq!(edits.falling, Some(Falling::Snow));
        assert_eq!((edits.gas, edits.particles), (Some(true), Some(true)));
        assert_eq!(edits.ripples, Some(false));
        assert_eq!(edits.frame_rate, Some(30));
        assert_eq!(edits.pause_in_games, Some(false));
        assert_eq!(edits.pause_in_vr, Some(false));
        assert_eq!(edits.monitors["DP-1"], Some("/c.gif".into()));
        assert_eq!(edits.monitors["DP-9"], None);
        assert!(!edits.only_these && edits.background.is_none());
    }

    #[test]
    fn values_that_do_not_fit_are_refused() {
        for (id, value) in [
            ("fit", json!("tile")),
            ("effects.wind", json!(9)),
            ("effects.pointer", json!(["smoke"])),
            ("nothing", json!(1)),
            ("background", json!("a.png")),
        ] {
            let changes = Changes::from([(id.to_owned(), value)]);
            assert!(edits(&known(), changes).is_err(), "{id}");
        }
    }

    #[test]
    fn an_empty_change_writes_the_usual_value() {
        let changes = json!({
            "fit": null, "frame-rate": null, "effects.pointer": null, "effects.falling": null,
        });
        let edits = changed(&known(), changes);
        let usual = Config::default();
        assert_eq!(edits.fit, Some(usual.fit));
        assert_eq!(edits.frame_rate, Some(usual.frame_rate));
        assert_eq!(edits.ripples, Some(usual.effects.ripples));
        assert_eq!(edits.falling, Some(usual.effects.falling));
    }
}
