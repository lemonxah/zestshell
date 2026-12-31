mod calc;
mod capture;
mod config;
mod control;
mod desktop;
mod dialog;
mod dress;
mod events;
mod gamma;
mod icons;
mod keys;
mod launcher;
mod links;
mod look;
mod message;
mod mixer;
mod notes;
mod papers;
mod remote;
mod secret;
mod services;
mod shortcuts;
mod spaces;
mod state;
mod system;
mod tiling;
mod timers;
mod view;
mod walls;
mod windows;
mod work;

use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use zestshell_common::{files, memory, time};

const HELP: &str = "\
Usage: zestshell [command]
       zsctl <command>

zestshell without a command starts the shell: bar, launcher, notifications and quick
settings. zsctl takes the same commands.

Start and stop, for both programs or only one of them:
  start|stop|restart [shell|wallpaper]
  status                                  Show what is running

Commands for the shell that is running:
  launcher [apps|windows|files|clipboard|emoji|run]
                                          Open or close the launcher
  wallpapers                              Open or close the wallpaper picker
  wallpapers --monitor <name>             Open it for the wallpaper of one monitor
  wallpapers --print [options]            Open it to choose pictures for another program. The
                                          wallpaper stays. Prints a line for each choice: the
                                          monitor, which is empty for all, a tab and the file.
                                          Ends when the picker closes:
                                          --monitor <name> --used [<name>=]<file>
                                          --endings <png,jpg> --title <text>. --check opens
                                          nothing and ends with 0 if it can be opened
  shortcuts                               Open or close the list of keyboard shortcuts
  control | calendar | notifications | system | mixer | power
                                          Open or close this popup
  lock                                    Lock the screen
  close                                   Close the open popup
  bar                                     Give the keyboard to the bar until Escape
  workspace <place>|next|previous         Go to a workspace of the focused monitor
  move-to-workspace <place>|next|previous Move the focused window there
  media play-pause|play|pause|stop|next|previous
                                          Control the player that is shown on the bar
  volume up|down|mute
  microphone up|down|mute
  caps-lock                               Show the state of caps lock
  focus-mode                              Focus by click or by pointer
  names                                   Show the name of every monitor on it
  quiet                                   Do not disturb on or off
  night                                   Night light on or off
  brightness up|down                      Of the focused monitor
  join [name]                             Connect to a Wi-Fi network. Without a name, to one
                                          that is hidden
  timer <time> [title]                    Start a timer: 10m, 1h30, 90s or 14:30
  timer stop                              Stop the timer that ends first
  keep-awake                              Keep the screen on or not
  refresh <part>                          Run the command of your own part of the bar again
  screenshot [region|monitor|window]      Take a picture of the screen. region, which is the
                                          default, lets you choose a part and draw on it.
                                          monitor and window copy and save at once
  quit

Commands that work on their own:
  wallpaper set <file> [--monitor <name>] Set the wallpaper and make its colours
  wallpaper random                        Set another wallpaper from the folders
  wallpaper show                          Print the path of the wallpaper
  theme dark|light|toggle|refresh         Change the colours
  dmenu [options]                         Choose a line of the input, with options of rofi:
                                          -p -mesg -format i|s -selected-row -sep -no-custom
  confirm [options] <question>            Ask in the middle of the screen. Prints yes or no and
                                          ends with 0 for yes:
                                          --text --yes --no --seconds. --everywhere asks on
                                          every monitor
  record start [region|monitor|window] [--sound]
                                          Record the screen into a file. --sound adds the
                                          sound of the default output
  record stop                             End the recording and its file
  record toggle [region|monitor|window] [--sound]
                                          Stop a recording, or start one
  thumbnails                              Make the pictures for the wallpaper picker
  check                                   Check the configuration file
";

fn say(text: &str) -> Result<(), String> {
    match std::io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn caps_lock() -> Result<(), String> {
    std::thread::sleep(Duration::from_millis(60));
    let is_on = std::fs::read_dir("/sys/class/leds")
        .map_err(|error| error.to_string())?
        .flatten()
        .filter(|led| led.file_name().to_string_lossy().ends_with("::capslock"))
        .filter_map(|led| std::fs::read_to_string(led.path().join("brightness")).ok())
        .any(|brightness| brightness.trim() != "0");
    remote::tell(&["caps-lock", if is_on { "on" } else { "off" }]).map(|_| ())
}

fn choose(words: &[String]) -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    let (question, _) = remote::question(words, &input)?;
    let answer = remote::send(&remote::Request::Ask(question))?;
    say(&format!("{answer}\n"))
}

fn choose_wallpaper(words: &[String]) -> Result<(), String> {
    match remote::wish(words)? {
        Some(wish) => {
            remote::choose_wallpaper(wish, |line| std::io::stdout().write_all(line.as_bytes()))
        }
        None => remote::tell(&["wallpapers", "--print", "--check"]).map(drop),
    }
}

fn confirm(words: &[String]) -> Result<(), String> {
    let request = remote::Request::Confirm(remote::confirmation(words)?);
    match remote::send(&request) {
        Ok(_) => say("yes\n"),
        Err(error) if error.is_empty() => {
            say("no\n")?;
            Err(error)
        }
        Err(error) => Err(error),
    }
}

fn run() -> Result<(), String> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let parts: Vec<&str> = words.iter().map(String::as_str).collect();
    let is_control = std::env::args_os()
        .next()
        .is_some_and(|name| Path::new(&name).file_name() == Some(control::NAME.as_ref()));
    match parts.as_slice() {
        [] if is_control => say(HELP),
        [] => {
            memory::limit();
            time::use_language();
            windows::run()
        }
        ["-h" | "--help"] => say(HELP),
        ["-V" | "--version"] => say(concat!("zestshell ", env!("CARGO_PKG_VERSION"), "\n")),
        ["wallpaper", "set", file] => work::set_wallpaper(&files::expand(file), None),
        ["wallpaper", "set", file, "--monitor", monitor] => {
            work::set_wallpaper(&files::expand(file), Some(monitor))
        }
        ["wallpaper", "random"] => work::random_wallpaper(),
        ["wallpaper", "show"] => {
            let path: Option<PathBuf> = walls::Walls::load().background();
            let path = path.ok_or("there is no wallpaper")?;
            say(&format!("{}\n", path.display()))
        }
        ["theme", "follow"] => work::follow(),
        ["theme", mode] => work::set_mode(mode),
        ["fonts", names @ ..] if !names.is_empty() => work::spread_fonts(names),
        ["thumbnails"] => work::make_thumbs(),
        ["check"] => {
            let file = config::file();
            config::Config::load(&file)?;
            say(&format!("{} is valid\n", file.display()))
        }
        ["dmenu", ..] => choose(&words[1..]),
        ["record", rest @ ..] => capture::record::run(rest),
        ["confirm", ..] => confirm(&words[1..]),
        ["wallpapers", "--print", ..] => choose_wallpaper(&words[2..]),
        ["caps-lock"] => caps_lock(),
        [order, names @ ..] if control::Order::named(order).is_some() => {
            let order = control::Order::named(order).ok_or_else(String::new)?;
            say(&control::run(order, names)?)
        }
        [first, ..]
            if first.starts_with('-') || ["fonts", "wallpaper", "theme"].contains(first) =>
        {
            Err(format!(
                "{} is not known. See zestshell --help",
                words.join(" ")
            ))
        }
        _ => {
            let answer = remote::tell(&parts)?;
            if answer.is_empty() {
                Ok(())
            } else {
                say(&format!("{answer}\n"))
            }
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if !error.is_empty() {
                eprintln!("zestshell: {error}");
            }
            ExitCode::FAILURE
        }
    }
}
