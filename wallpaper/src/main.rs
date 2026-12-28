mod config;
mod covered;
mod desk;
#[allow(unsafe_code)]
mod gl;
mod headset;
mod scene;
mod settings;
mod theme;
mod tiles;

use config::{Changes, Config};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use zestshell_common::{files, memory};
use zestwall_engine::{Falling, Fit};

const HELP: &str = "Wallpaper for Wayland compositors with wlr-layer-shell.

Usage: zestwall                          Show the background
       zestwall set <file> [options]     Set the background
       zestwall clear [--monitor <name>] Remove the background
       zestwall effects [options]        Change the effects
       zestwall show                     Print the settings in use
       zestwall settings                 Serve the settings app, started by D-Bus

Options of set:
  --monitor <name>   Only for this monitor, such as DP-1
  --fit <fit>        auto, spread (over all monitors) or repeat (on each one)

Options of effects:
  --ripples <on|off>
  --gas <on|off>     The pointer leaves gas
  --particles <on|off>
  --falling <what>   none, leaves, petals, roses, blossoms, bamboo, feathers,
                     seeds, butterflies, bubbles, snow, rain or fireflies
  --amount <number>  Of what falls, of gas and of particles. 0 to 4, usually 1
  --wind <number>    0 to 3, usually 1

  -h, --help         Show this text
  -V, --version      Show the version

A background is a picture, a GIF or a video. The settings are in
~/.config/zestshell/wallpaper.toml and are read again when they change.
";

fn choice<T>(name: &str, text: &str, known: Option<T>) -> Result<T, String> {
    known.ok_or_else(|| format!("{name} cannot be {text}"))
}

fn switch(name: &str, text: &str) -> Result<bool, String> {
    let known = ["off", "on"].iter().position(|known| *known == text);
    Ok(choice(name, text, known)? == 1)
}

fn number(name: &str, text: &str, most: f64) -> Result<f64, String> {
    let known = text.parse().ok();
    choice(
        name,
        text,
        known.filter(|number| (0.0..=most).contains(number)),
    )
}

fn changes(command: &str, mut words: impl Iterator<Item = String>) -> Result<Changes, String> {
    let mut changes = Changes::default();
    let mut file = None;
    let mut monitor = None;
    while let Some(word) = words.next() {
        if !word.starts_with("--") {
            if command != "set" || file.replace(word.clone()).is_some() {
                return Err(format!("{word} is not known"));
            }
            continue;
        }
        let value = words
            .next()
            .ok_or_else(|| format!("{word} needs a value"))?;
        match (command, word.as_str()) {
            ("set" | "clear", "--monitor") => monitor = Some(value),
            ("set", "--fit") => {
                changes.fit = Some(choice(&word, &value, Fit::named(&value))?);
            }
            ("effects", "--ripples") => changes.ripples = Some(switch(&word, &value)?),
            ("effects", "--gas") => changes.gas = Some(switch(&word, &value)?),
            ("effects", "--particles") => changes.particles = Some(switch(&word, &value)?),
            ("effects", "--falling") => {
                changes.falling = Some(choice(&word, &value, Falling::named(&value))?);
            }
            ("effects", "--amount") => changes.amount = Some(number(&word, &value, 4.0)?),
            ("effects", "--wind") => changes.wind = Some(number(&word, &value, 3.0)?),
            _ => return Err(format!("{word} is not known")),
        }
    }
    let file = file
        .map(|file| {
            std::path::absolute(files::expand(&file))
                .ok()
                .filter(|path| path.is_file())
                .ok_or_else(|| format!("{file} is not a file"))
        })
        .transpose()?;
    match command {
        "set" if file.is_none() && changes.fit.is_none() => {
            return Err("set needs a file or --fit".into());
        }
        "effects" if changes == Changes::default() => {
            return Err("effects needs an option".into());
        }
        "set" | "clear" => match (monitor, file) {
            (Some(monitor), file) => {
                changes.monitors.insert(monitor, file);
            }
            (None, None) if command == "set" => {}
            (None, file) => {
                changes.background = Some(file);
                changes.only_these = true;
            }
        },
        _ => {}
    }
    Ok(changes)
}

fn lock() -> Result<File, String> {
    let path = files::runtime().join(format!(
        "zestwall-{}.lock",
        std::env::var("WAYLAND_DISPLAY")
            .unwrap_or_default()
            .replace('/', "_")
    ));
    let file = File::create(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    file.try_lock()
        .map_err(|_| "it is already running".to_owned())?;
    Ok(file)
}

fn inherited_lock() -> Result<File, String> {
    use std::os::fd::AsFd;
    std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map(File::from)
        .map_err(|error| error.to_string())
}

fn say(text: &str) -> Result<(), String> {
    match std::io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn show(file: PathBuf) -> Result<(), String> {
    let config = Config::load(&file)?;
    let mut text = format!("file: {}\n", file.display());
    let mut line = |name: &str, value: &str| {
        text.push_str(name);
        text.push_str(": ");
        text.push_str(value);
        text.push('\n');
    };
    line("background", config.background.as_deref().unwrap_or("none"));
    for (monitor, path) in &config.monitors {
        line(monitor, path);
    }
    line("fit", config.fit.name());
    for (name, is_on) in [
        ("ripples", config.effects.ripples),
        ("gas", config.effects.gas),
        ("particles", config.effects.particles),
    ] {
        line(name, if is_on { "on" } else { "off" });
    }
    line("falling", config.effects.falling.name());
    line("amount", &config.effects.amount.to_string());
    line("wind", &config.effects.wind.to_string());
    say(&text)
}

fn run() -> Result<(), String> {
    let file = config::file();
    let mut words = std::env::args().skip(1);
    let Some(command) = words.next() else {
        memory::limit();
        gl::choose_driver();
        return desk::run(file, lock()?, false);
    };
    match command.as_str() {
        desk::TAKE_OVER => {
            memory::limit();
            gl::choose_driver();
            desk::run(file, inherited_lock()?, true)
        }
        "-h" | "--help" => say(HELP),
        "-V" | "--version" => say(concat!("zestwall ", env!("CARGO_PKG_VERSION"), "\n")),
        "show" => show(file),
        "settings" => settings::run(file),
        "set" | "clear" | "effects" => changes(&command, words)?.save(&file),
        _ => Err(format!("{command} is not known. See zestwall --help")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zestwall: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(command: &str, words: &[&str]) -> Result<Changes, String> {
        changes(command, words.iter().map(|word| (*word).to_owned()))
    }

    #[test]
    fn commands_are_read() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap();
        let all = read("set", &[path, "--fit", "spread"]).unwrap();
        assert_eq!(all.background, Some(Some(file.path().into())));
        assert!(all.only_these);
        assert_eq!(all.fit, Some(Fit::Spread));
        let one = read("set", &["--monitor", "DP-1", path]).unwrap();
        assert_eq!(one.background, None);
        assert_eq!(one.monitors["DP-1"], Some(file.path().into()));
        assert_eq!(
            read("clear", &["--monitor", "A"]).unwrap().monitors["A"],
            None
        );
        assert_eq!(read("clear", &[]).unwrap().background, Some(None));
        let effects = read("effects", &["--ripples", "on", "--falling", "snow"]).unwrap();
        assert_eq!(effects.ripples, Some(true));
        let trail = read("effects", &["--gas", "on", "--particles", "off"]).unwrap();
        assert_eq!((trail.gas, trail.particles), (Some(true), Some(false)));
        assert_eq!(effects.falling, Some(Falling::Snow));
    }

    #[test]
    fn wrong_commands_are_refused() {
        for (command, words) in [
            ("set", &[][..]),
            ("set", &["/no/file.png"]),
            ("set", &["--fit", "tile"]),
            ("effects", &[]),
            ("effects", &["--ripples", "maybe"]),
            ("effects", &["--gas", "maybe"]),
            ("effects", &["--wind", "9"]),
            ("effects", &["--wind"]),
            ("clear", &["x"]),
        ] {
            assert!(read(command, words).is_err(), "{command} {words:?}");
        }
    }
}
