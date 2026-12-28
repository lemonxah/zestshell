mod about;
mod appearance;
mod bluetooth;
mod clock;
mod defaults;
mod desktop;
mod displays;
mod network;
mod power;
mod sound;
mod terminal;
mod trial;
mod zestwm;

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;
use zestshell_common::{hyprland, process, shell, zestwm as session};
use zestshell_settings_protocol::service::{Provider, Tell, serve_until_idle};
use zestshell_settings_protocol::{Changes, Description, PROTOCOL, Page};

const NAME: &str = "org.zest.System";
const IDLE: Duration = Duration::from_secs(40);
const HELP: &str = "\
System settings for the settings app of zestshell. D-Bus starts it.

Usage: zestshell-system             Serve the settings app until it is idle
       zestshell-system describe    Print the settings as JSON
       zestshell-system zestterm    Serve the settings of zestterm until it is idle

  -h, --help       Show this text
  -V, --version    Show the version
";

fn command(program: &str, words: &[&str]) -> Result<String, String> {
    command_within("10", program, words)
}

fn command_with_password(program: &str, words: &[&str]) -> Result<String, String> {
    command_within("180", program, words)
}

fn command_within(seconds: &str, program: &str, words: &[&str]) -> Result<String, String> {
    let mut all = vec![seconds, program];
    all.extend_from_slice(words);
    process::output("timeout", &all)
        .map_err(|error| error.trim_start_matches("timeout: ").to_owned())
}

fn is_hyprland() -> bool {
    hyprland::is_there() && !session::is_there()
}

fn percent(value: &serde_json::Value) -> i64 {
    value.as_f64().unwrap_or(0.0).round() as i64
}

struct System {
    displays: displays::Displays,
    trial: trial::Trial,
}

impl System {
    fn pages(&self, own: Option<Vec<Page>>) -> Vec<Page> {
        std::thread::scope(|scope| {
            let start = |page: fn() -> Option<Page>| scope.spawn(page);
            let is_hyprland = own.is_none();
            let displays = is_hyprland.then(|| scope.spawn(|| self.displays.page()));
            let devices = [sound::page, network::page, bluetooth::page, power::page].map(start);
            let windows = [desktop::keyboard, desktop::mouse, desktop::windows].map(|page| {
                let page: fn() -> Option<Page> = page;
                is_hyprland.then(|| start(page))
            });
            let rest = [appearance::page, defaults::page, clock::page, about::page].map(start);
            let done =
                |part: std::thread::ScopedJoinHandle<'_, Option<Page>>| part.join().ok().flatten();
            let (own_displays, own): (Vec<Page>, Vec<Page>) =
                own.into_iter().flatten().partition(zestwm::is_displays);
            let first = displays.into_iter().chain(devices).filter_map(done);
            let mut pages: Vec<Page> = own_displays.into_iter().chain(first).collect();
            pages.extend(own);
            pages.extend(windows.into_iter().flatten().filter_map(done));
            pages.extend(rest.into_iter().filter_map(done));
            pages
        })
    }

    fn known(&self) -> Description {
        let own = session::is_there().then(|| {
            zestwm::describe().unwrap_or_else(|problem| Description {
                protocol: PROTOCOL,
                problem: Some(problem),
                pages: Vec::new(),
            })
        });
        let (problem, own) = own.map_or((None, None), |own| (own.problem, Some(own.pages)));
        Description {
            protocol: PROTOCOL,
            problem,
            pages: self.pages(own),
        }
    }

    fn ask_about_displays(&self, changes: &Changes) {
        let has = |start: &str| changes.keys().any(|id| id.starts_with(start));
        if has(zestwm::DISPLAYS) {
            let known = zestwm::describe();
            if known.is_ok_and(|known| trial::is_open(&known, zestwm::ID)) {
                self.trial.ask(zestwm::run);
            } else {
                self.trial.close();
            }
        } else if has(displays::ID) && self.displays.is_tried() {
            let displays = self.displays.clone();
            let run = move |id: &str| displays.run(id.trim_start_matches(displays::ID));
            self.trial.ask(run);
        }
    }
}

impl Provider for System {
    fn describe(&mut self) -> Description {
        let mut known = self.known();
        if shell::is_running() {
            trial::without_choices(&mut known.pages);
        }
        known
    }

    fn apply(&mut self, changes: Changes) -> Result<(), String> {
        let changes = self.known().settled(changes)?;
        let is_display = |id: &str| id.starts_with(displays::ID);
        if changes.keys().any(|id| is_display(id)) {
            self.displays.apply(&changes)?;
        }
        desktop::apply(&changes)?;
        zestwm::apply(&changes)?;
        self.ask_about_displays(&changes);
        for (id, value) in &changes {
            let text = value.as_str().unwrap_or_default();
            let (part, name) = id.split_once('.').unwrap_or((id, ""));
            match part {
                "sound" => sound::set(name, value)?,
                "network" => network::set(name, value)?,
                "bluetooth" => bluetooth::set(name, value)?,
                "power" => power::set(name, text)?,
                "look" => appearance::set(name, value)?,
                "defaults" => defaults::set(name, text)?,
                "clock" => clock::set(name, value)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn run(&mut self, id: &str) -> Result<(), String> {
        if trial::is_choice(id) {
            self.trial.close();
        }
        let (part, name) = id.split_once('.').unwrap_or((id, ""));
        match part {
            "displays" => self.displays.run(name),
            "network" => network::run(name),
            "bluetooth" => bluetooth::run(name),
            "sound" => sound::run(name),
            "zestwm" => zestwm::run(name),
            _ => Err(format!("{id} is not known")),
        }
    }

    fn connect(&mut self, tell: Tell) {
        if session::is_there() {
            zestwm::tell_changes(tell.clone());
        }
        self.trial.tell = Some(tell.clone());
        self.displays.tell = Some(tell);
    }
}

fn serve(name: &str, provider: impl Provider) -> Result<(), String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(serve_until_idle(name, provider, IDLE))
        .map_err(|error| error.to_string())
}

fn run() -> Result<(), String> {
    let mut system = System {
        displays: displays::Displays::default(),
        trial: trial::Trial::default(),
    };
    let say = |text: &str| {
        std::io::stdout()
            .write_all(text.as_bytes())
            .map_err(|error| error.to_string())
    };
    match std::env::args().nth(1).as_deref() {
        None => serve(NAME, system),
        Some("zestterm") => serve(terminal::NAME, terminal::Terminal::new()),
        Some("describe") => {
            let known = system.describe();
            let text = serde_json::to_string_pretty(&known).map_err(|error| error.to_string())?;
            say(&format!("{text}\n"))
        }
        Some("-h" | "--help") => say(HELP),
        Some("-V" | "--version") => say(concat!(
            "zestshell-system ",
            env!("CARGO_PKG_VERSION"),
            "\n"
        )),
        Some(other) => Err(format!("{other} is not known. See zestshell-system --help")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zestshell-system: {error}");
            ExitCode::FAILURE
        }
    }
}
