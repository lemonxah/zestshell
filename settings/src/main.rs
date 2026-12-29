use iced::{Size, window};
use std::io::Write;
use std::process::ExitCode;
use zestshell_common::tr;
use zestshell_settings::app::App;
use zestshell_settings::palette::{self, Palette};
use zestshell_settings::{bus, fonts, translate, view};
use zestshell_settings_protocol::{Registration, folders};

const HELP: &str = "Settings of zestshell and of the programs that add theirs.

Usage: zestshell-settings [program [setting]]
       zestshell-settings --list
       zestshell-settings --check <program>

  [program]            Open the settings of this program, such as zestlogin
  [setting]            Open the page with this setting, such as system bluetooth.
                       The start of its name up to a dot is enough
  --list               List the programs with settings
  --check <program>    Read the settings of a program and report mistakes
  -h, --help           Show this text
  -V, --version        Show the version
";

fn wait<T>(work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.map_err(|error| error.to_string())?.block_on(work)
}

fn show(wanted: Option<String>, goal: Option<String>) -> Result<(), String> {
    translate::use_language();
    let palette = palette::file().map_or_else(Palette::default, |file| Palette::load(&file));
    if let Some(family) = fonts::overall(&fonts::file()) {
        fonts::wear(&family);
    }
    iced::application(
        move || App::start(palette, wanted.clone(), goal.clone()),
        App::update,
        view::view,
    )
    .title(tr!("Settings"))
    .theme(|app: &App| app.palette.theme())
    .style(App::style)
    .subscription(App::subscription)
    .window(window::Settings {
        size: Size::new(1040.0, 760.0),
        min_size: Some(Size::new(480.0, 420.0)),
        platform_specific: window::settings::PlatformSpecific {
            application_id: "zestshell-settings".to_owned(),
            ..Default::default()
        },
        ..window::Settings::default()
    })
    .run()
    .map_err(|error| error.to_string())
}

fn with_guests(place: &Registration) -> impl Iterator<Item = &Registration> {
    std::iter::once(place).chain(&place.guests)
}

async fn list() -> Result<String, String> {
    let listed = bus::list(bus::session().await?, &folders()).await?;
    for mistake in &listed.mistakes {
        eprintln!("zestshell-settings: {mistake}");
    }
    let lines = listed.places.iter().flat_map(with_guests);
    Ok(lines
        .map(|place| format!("{}\t{}\t{}\n", place.id, place.name, place.bus))
        .collect())
}

async fn check(name: &str) -> Result<String, String> {
    let listed = bus::list(bus::session().await?, &folders()).await?;
    let place = listed
        .places
        .iter()
        .flat_map(with_guests)
        .find(|place| place.id == name)
        .ok_or_else(|| {
            let mistakes = listed.mistakes.join("\n");
            format!("{name} has no settings here. {mistakes}")
        })?;
    let description = bus::describe(bus::session().await?, &place.bus).await?;
    let (pages, fields) = (description.pages.len(), description.fields().count());
    Ok(format!(
        "{pages} pages with {fields} settings, no mistakes\n"
    ))
}

fn run(words: &[String]) -> Result<(), String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let answer = match words[..] {
        [] => return show(None, None),
        ["-h" | "--help"] => HELP.to_owned(),
        ["-V" | "--version"] => format!("zestshell-settings {}\n", env!("CARGO_PKG_VERSION")),
        ["--list"] => wait(list())?,
        ["--check", name] => wait(check(name))?,
        [name] if !name.starts_with('-') => return show(Some(name.to_owned()), None),
        [name, setting] if !name.starts_with('-') && !setting.starts_with('-') => {
            return show(Some(name.to_owned()), Some(setting.to_owned()));
        }
        _ => return Err("these options are not known. See zestshell-settings --help".into()),
    };
    write!(std::io::stdout(), "{answer}").map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zestshell-settings: {error}");
            ExitCode::FAILURE
        }
    }
}
