use crate::remote;
use rustix::process::{Pid, Signal, getuid, kill_process};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};
use zestshell_common::{hyprland, process};

pub const NAME: &str = "zsctl";
const PAUSE: Duration = Duration::from_millis(25);
const SOFTLY: Duration = Duration::from_secs(3);
const HARDLY: Duration = Duration::from_secs(1);
const STARTING: Duration = Duration::from_secs(8);
const STEADY: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Wallpaper,
    Shell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Start,
    Stop,
    Restart,
    Status,
}

impl Order {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "start" => Some(Self::Start),
            "stop" => Some(Self::Stop),
            "restart" => Some(Self::Restart),
            "status" => Some(Self::Status),
            _ => None,
        }
    }
}

fn wait(most: Duration, is_done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !is_done() {
        if start.elapsed() > most {
            return false;
        }
        std::thread::sleep(PAUSE);
    }
    true
}

fn is_of(name: &str, words: &[u8], variables: &[u8], display: &str) -> bool {
    let mut words = words.split(|byte| *byte == 0);
    let program = words.next().unwrap_or_default();
    let program = program.rsplit(|byte| *byte == b'/').next();
    let is_main = words.all(|word| word.is_empty() || word == b"--take-over");
    let mut variables = variables.split(|byte| *byte == 0);
    program == Some(name.as_bytes())
        && is_main
        && variables
            .any(|variable| variable.strip_prefix(b"WAYLAND_DISPLAY=") == Some(display.as_bytes()))
}

fn is_gone(id: i32) -> bool {
    std::fs::read(format!("/proc/{id}/cmdline")).map_or(true, |words| words.is_empty())
}

fn end(id: i32, signals: &[(Signal, Duration)]) -> bool {
    signals.iter().any(|(signal, patience)| {
        let sent = Pid::from_raw(id).map(|id| kill_process(id, *signal));
        is_gone(id) || (matches!(sent, Some(Ok(()))) && wait(*patience, || is_gone(id)))
    })
}

impl Program {
    const ALL: [Self; 2] = [Self::Wallpaper, Self::Shell];

    fn name(self) -> &'static str {
        match self {
            Self::Wallpaper => "zestwall",
            Self::Shell => "zestshell",
        }
    }

    fn named(name: &str) -> Option<Self> {
        match name {
            "wallpaper" | "zestwall" => Some(Self::Wallpaper),
            "shell" | "zestshell" => Some(Self::Shell),
            _ => None,
        }
    }

    fn running(self) -> Vec<i32> {
        let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
        let is_own = |folder: &Path| {
            let owner = std::fs::metadata(folder).map(|about| about.uid());
            owner.is_ok_and(|owner| owner == getuid().as_raw())
        };
        std::fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| Some((entry.file_name().to_str()?.parse().ok()?, entry.path())))
            .filter(|(_, folder)| is_own(folder))
            .filter(|(_, folder)| {
                let read = |name: &str| std::fs::read(folder.join(name)).unwrap_or_default();
                is_of(self.name(), &read("cmdline"), &read("environ"), &display)
            })
            .map(|(id, _)| id)
            .collect()
    }

    fn stop(self) -> Result<(), String> {
        let running = self.running();
        if self == Self::Shell && !running.is_empty() && remote::quit() {
            wait(SOFTLY, || running.iter().all(|id| is_gone(*id)));
        }
        let signals = [(Signal::TERM, SOFTLY), (Signal::KILL, HARDLY)];
        if running.iter().all(|id| is_gone(*id) || end(*id, &signals)) {
            Ok(())
        } else {
            Err(format!("{} does not stop", self.name()))
        }
    }

    fn command(self) -> String {
        let beside = process::own_program()
            .ok()
            .map(|program| program.with_file_name(self.name()))
            .filter(|program| program.is_file());
        beside
            .as_deref()
            .and_then(Path::to_str)
            .map_or_else(|| self.name().to_owned(), process::quote)
    }

    fn is_ready(self) -> bool {
        match self {
            Self::Wallpaper => !self.running().is_empty(),
            Self::Shell => UnixStream::connect(remote::path()).is_ok(),
        }
    }

    fn start(self) -> Result<(), String> {
        if !self.running().is_empty() {
            return Ok(());
        }
        let command = self.command();
        let words = format!("hl.dsp.exec_cmd({})", hyprland::text(&command));
        if !hyprland::is_there() || hyprland::dispatch(&words).is_err() {
            process::start(&command)?;
        }
        let is_ready = wait(STARTING, || self.is_ready());
        std::thread::sleep(STEADY);
        if is_ready && !self.running().is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{0} does not start. Run {0} in a terminal to see why",
                self.name()
            ))
        }
    }

    fn status(self) -> String {
        let running: Vec<String> = self.running().iter().map(i32::to_string).collect();
        if running.is_empty() {
            format!("{}: not running\n", self.name())
        } else {
            format!("{}: running, process {}\n", self.name(), running.join(", "))
        }
    }
}

fn programs(names: &[&str]) -> Result<Vec<Program>, String> {
    if names.is_empty() {
        return Ok(Program::ALL.to_vec());
    }
    names
        .iter()
        .map(|name| {
            Program::named(name)
                .ok_or_else(|| format!("{name} is not known. Use shell or wallpaper"))
        })
        .collect()
}

pub fn run(order: Order, names: &[&str]) -> Result<String, String> {
    let programs = programs(names)?;
    if order != Order::Status && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err("WAYLAND_DISPLAY is not set. Run this inside the desktop".into());
    }
    let mut text = String::new();
    let mut problems = Vec::new();
    for program in programs {
        let done = match order {
            Order::Start => program.start(),
            Order::Stop => program.stop(),
            Order::Restart => program.stop().and_then(|()| program.start()),
            Order::Status => {
                text.push_str(&program.status());
                Ok(())
            }
        };
        problems.extend(done.err());
    }
    if problems.is_empty() {
        Ok(text)
    } else {
        Err(problems.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn only_the_main_process_of_this_display_is_meant() {
        let own = b"HOME=/\0WAYLAND_DISPLAY=wayland-1\0";
        let is = |words: &[u8]| is_of("zestwall", words, own, "wayland-1");
        assert!(is(b"zestwall\0"));
        assert!(is(b"/usr/bin/zestwall\0--take-over\0"));
        assert!(!is(b"/usr/bin/zestwall\0settings\0"));
        assert!(!is(b"/usr/bin/zestshell\0"));
        assert!(!is(b""));
        assert!(!is_of("zestwall", b"zestwall\0", own, "wayland-2"));
        assert!(!is_of("zestwall", b"zestwall\0", b"", ""));
    }

    #[test]
    fn names_choose_programs() {
        assert_eq!(programs(&[]).unwrap(), Program::ALL);
        assert_eq!(programs(&["shell"]).unwrap(), [Program::Shell]);
        assert_eq!(programs(&["zestwall"]).unwrap(), [Program::Wallpaper]);
        assert!(programs(&["bar"]).is_err());
        assert_eq!(Order::named("restart"), Some(Order::Restart));
        assert_eq!(Order::named("launcher"), None);
    }

    #[test]
    fn a_program_that_ignores_the_request_is_ended() {
        let folder = tempfile::tempdir().unwrap();
        let ready = folder.path().join("ready");
        let script = format!(
            "trap '' TERM; : > {}; while :; do sleep 0.05; done",
            process::quote(ready.to_str().unwrap())
        );
        let mut child = Command::new("sh").args(["-c", &script]).spawn().unwrap();
        let id = i32::try_from(child.id()).unwrap();
        assert!(wait(SOFTLY, || ready.exists()));
        let short = Duration::from_millis(200);
        assert!(!end(id, &[(Signal::TERM, short)]));
        assert!(end(id, &[(Signal::TERM, short), (Signal::KILL, SOFTLY)]));
        child.wait().unwrap();
        assert!(is_gone(id));
    }
}
