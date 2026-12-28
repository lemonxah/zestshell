use crate::config::{Changes as Edits, Config};
use std::path::PathBuf;
use std::time::Duration;
use zestshell_common::hyprland;
use zestshell_settings_protocol::service::{Provider, serve_until_idle};
use zestshell_settings_protocol::{Changes, Choice, Description, Field, Group, PROTOCOL, Page};
use zestwall_engine::{Falling, Fit, film};

const NAME: &str = "org.zest.Wallpaper";
const IDLE: Duration = Duration::from_secs(30);
const ONE: &str = "monitors.";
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

fn describe(
    config: &Config,
    monitors: &[(String, String)],
    problem: Option<String>,
) -> Description {
    let usual = Config::default();
    let mut names = monitors.to_vec();
    for name in config.monitors.keys() {
        if !names.iter().any(|(known, _)| known == name) {
            names.push((name.clone(), format!("{name}, not connected")));
        }
    }
    let own = names.iter().map(|(name, label)| {
        let file = config.own(name);
        let file = file.as_deref().and_then(|file| file.to_str());
        Field::file(&format!("{ONE}{name}"), label, file, &ENDINGS)
    });
    let every = config.every();
    let every = every.as_deref().and_then(|file| file.to_str());
    let effects = &config.effects;
    let pages = vec![
        Page::new(
            "Background",
            vec![
                Group::new(
                    "All monitors",
                    vec![
                        Field::file("background", "Background", every, &ENDINGS)
                            .help("A picture, a GIF or a video."),
                        Field::choice(
                            "fit",
                            "Fit",
                            config.fit.name(),
                            usual.fit.name(),
                            Choice::list(&[
                                ("auto", "By its shape"),
                                ("spread", "One over all monitors"),
                                ("repeat", "The same on each monitor"),
                            ]),
                        ),
                    ],
                ),
                Group::new("One monitor", own.collect())
                    .note("A background here is used instead of the one for all monitors."),
                Group::new(
                    "Videos, GIFs and effects",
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
                    ],
                ),
            ],
        ),
        Page::new(
            "Effects",
            vec![Group::new(
                "",
                vec![
                    Field::toggle("effects.ripples", "Water ripples", effects.ripples, false)
                        .help("The pointer moves the background like water."),
                    Field::toggle("effects.gas", "Gas", effects.gas, false)
                        .help("The pointer leaves gas in the colours of the theme."),
                    Field::toggle("effects.particles", "Particles", effects.particles, false)
                        .help("The pointer leaves glowing particles in the colours of the theme."),
                    Field::choice(
                        "effects.falling",
                        "In the air",
                        effects.falling.name(),
                        usual.effects.falling.name(),
                        Choice::list(&Falling::ALL.map(|one| (one.name(), one.label()))),
                    )
                    .help("The pointer blows it away."),
                    Field::number(
                        "effects.amount",
                        "Amount",
                        plain(effects.amount),
                        plain(usual.effects.amount),
                        (0.0, 4.0, 0.1),
                    )
                    .help("How much falls, and how much gas and how many particles there are."),
                    Field::number(
                        "effects.wind",
                        "Wind",
                        plain(effects.wind),
                        plain(usual.effects.wind),
                        (0.0, 3.0, 0.1),
                    ),
                ],
            )],
        ),
    ];
    Description {
        protocol: PROTOCOL,
        problem,
        pages,
    }
}

fn edits(known: &Description, changes: Changes) -> Result<Edits, String> {
    let mut edits = Edits::default();
    for (id, value) in known.settled(changes)? {
        let path = value.as_str().map(PathBuf::from);
        let number = value.as_f64();
        match id.as_str() {
            "background" => edits.background = Some(path),
            "fit" => edits.fit = value.as_str().and_then(Fit::named),
            "frame-rate" => edits.frame_rate = number.map(|number| number.round() as u32),
            "pause-when-covered" => edits.pause_when_covered = value.as_bool(),
            "pause-in-games" => edits.pause_in_games = value.as_bool(),
            "pause-in-vr" => edits.pause_in_vr = value.as_bool(),
            "effects.ripples" => edits.ripples = value.as_bool(),
            "effects.gas" => edits.gas = value.as_bool(),
            "effects.particles" => edits.particles = value.as_bool(),
            "effects.falling" => edits.falling = value.as_str().and_then(Falling::named),
            "effects.amount" => edits.amount = number,
            "effects.wind" => edits.wind = number,
            _ => {
                let name = id.strip_prefix(ONE).unwrap_or(&id);
                edits.monitors.insert(name.to_owned(), path);
            }
        }
    }
    Ok(edits)
}

impl Wallpaper {
    fn known(&self) -> Description {
        let (config, problem) = match Config::load(&self.file) {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(error)),
        };
        describe(&config, &hyprland::monitor_labels(), problem)
    }
}

impl Provider for Wallpaper {
    fn describe(&mut self) -> Description {
        self.known()
    }

    fn apply(&mut self, changes: Changes) -> Result<(), String> {
        edits(&self.known(), changes)?.save(&self.file)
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
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    fn known() -> Description {
        let config = Config {
            background: Some("/a.png".into()),
            monitors: BTreeMap::from([("DP-9".into(), "/b.mp4".into())]),
            ..Config::default()
        };
        describe(&config, &[("DP-1".into(), "DP-1 Screen".into())], None)
    }

    #[test]
    fn the_description_has_no_mistakes() {
        let known = known();
        assert_eq!(known.mistakes(), Vec::<String>::new());
        assert_eq!(known.field("background").unwrap().value, json!("/a.png"));
        assert_eq!(known.field("monitors.DP-1").unwrap().value, Value::Null);
        assert_eq!(known.field("monitors.DP-9").unwrap().value, json!("/b.mp4"));
    }

    #[test]
    fn changes_become_edits() {
        let changes = Changes::from([
            ("fit".into(), json!("spread")),
            ("effects.falling".into(), json!("snow")),
            ("effects.gas".into(), json!(true)),
            ("effects.particles".into(), json!(true)),
            ("monitors.DP-1".into(), json!("/c.gif")),
            ("monitors.DP-9".into(), Value::Null),
            ("frame-rate".into(), json!(30)),
            ("pause-in-games".into(), json!(false)),
            ("pause-in-vr".into(), json!(false)),
        ]);
        let edits = edits(&known(), changes).unwrap();
        assert_eq!(edits.fit, Some(Fit::Spread));
        assert_eq!(edits.falling, Some(Falling::Snow));
        assert_eq!((edits.gas, edits.particles), (Some(true), Some(true)));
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
            ("nothing", json!(1)),
            ("background", json!("a.png")),
        ] {
            let changes = Changes::from([(id.to_owned(), value)]);
            assert!(edits(&known(), changes).is_err(), "{id}");
        }
    }

    #[test]
    fn an_empty_change_writes_the_usual_value() {
        let names = ["fit", "frame-rate", "effects.ripples", "effects.falling"];
        let changes = names.map(|name| (name.to_owned(), Value::Null));
        let edits = edits(&known(), Changes::from(changes)).unwrap();
        let usual = Config::default();
        assert_eq!(edits.fit, Some(usual.fit));
        assert_eq!(edits.frame_rate, Some(usual.frame_rate));
        assert_eq!(edits.ripples, Some(usual.effects.ripples));
        assert_eq!(edits.falling, Some(usual.effects.falling));
    }
}
