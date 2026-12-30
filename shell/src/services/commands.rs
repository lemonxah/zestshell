use super::power::{Charge, Kind};
use super::trial::Board;
use super::{Event, Tell};
use crate::config::{Command, Config};
use std::collections::BTreeMap;
use std::process::Stdio;
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Notify;
use tokio::task::JoinHandle;
pub use zestshell_common::command::{Output, plain, read};

const AGAIN: Duration = Duration::from_secs(15);
const PATIENCE: Duration = Duration::from_secs(30);
const ID: &str = "command:";

impl Command {
    pub fn is_empty(&self, output: &Output) -> bool {
        self.face().is_empty(output)
    }

    pub fn words(&self, name: &str, output: &Output) -> String {
        self.face().words(name, output)
    }

    pub fn sign(&self, output: &Output) -> Option<&str> {
        self.face().sign(output)
    }

    pub fn tip(&self, output: &Output) -> String {
        if output.tip.is_empty() {
            self.tip.clone().unwrap_or_default()
        } else {
            output.tip.clone()
        }
    }
}

fn kind(icon: Option<&str>) -> Kind {
    match icon {
        Some("mouse") => Kind::Mouse,
        Some("keyboard") => Kind::Keyboard,
        Some("headphones") => Kind::Headset,
        Some("gamepad-2") => Kind::Controller,
        Some("smartphone") => Kind::Phone,
        _ => Kind::Other,
    }
}

pub fn charges(config: &Config, outputs: &BTreeMap<String, Output>) -> Vec<Charge> {
    let charge = |(name, command): (&String, &Command)| {
        let title = command.battery.as_ref()?;
        let output = outputs.get(name)?;
        let is_charging = output.classes.iter().any(|class| class == "charging");
        (output.part.is_some() || is_charging).then(|| Charge {
            id: format!("{ID}{name}"),
            name: title.clone(),
            kind: kind(command.icon.as_deref()),
            part: output.part,
            is_charging,
            open: command.click.clone(),
        })
    };
    config.commands.iter().filter_map(charge).collect()
}

pub fn is_command(id: &str) -> bool {
    id.starts_with(ID)
}

fn shell(command: &str) -> tokio::process::Command {
    let mut process = tokio::process::Command::new("sh");
    process
        .args(["-c", command])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    process
}

async fn follow(tell: Tell, board: Board, name: String, command: String) {
    loop {
        let mut is_silent = true;
        if let Ok(mut child) = shell(&command).spawn()
            && let Some(output) = child.stdout.take()
        {
            let mut lines = BufReader::with_capacity(1024, output).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tell.tell(Event::Command(name.clone(), read(&line)));
                board.write(&name, &line);
                is_silent = false;
            }
            if let Ok(ended) = child.wait().await
                && is_silent
            {
                board.end(&name, ended);
            }
        }
        tell.tell(Event::Command(name.clone(), Output::default()));
        tokio::time::sleep(AGAIN).await;
    }
}

async fn repeat(
    (tell, board): (Tell, Board),
    name: String,
    command: String,
    every: u64,
    again: Rc<Notify>,
) {
    loop {
        let output = tokio::time::timeout(PATIENCE, shell(&command).output()).await;
        let output = output.ok().and_then(Result::ok).map(|output| {
            let printed = String::from_utf8_lossy(&output.stdout);
            if output.status.success() || !printed.trim().is_empty() {
                board.write(&name, printed.trim());
            } else {
                board.end(&name, output.status);
            }
            read(&printed)
        });
        let output = output.unwrap_or_default();
        tell.tell(Event::Command(name.clone(), output));
        if every == 0 {
            again.notified().await;
        } else {
            let _ = tokio::time::timeout(Duration::from_secs(every), again.notified()).await;
        }
    }
}

struct Running {
    command: Command,
    task: JoinHandle<()>,
    again: Rc<Notify>,
}

pub struct Commands {
    tell: Tell,
    board: Board,
    running: BTreeMap<String, Running>,
}

impl Commands {
    pub fn new(tell: Tell, board: Board) -> Self {
        Self {
            tell,
            board,
            running: BTreeMap::new(),
        }
    }

    pub fn start(&mut self, config: &Config) {
        self.running.retain(|name, running| {
            let is_same = config.commands.get(name) == Some(&running.command);
            let stays = is_same && config.uses_command(name);
            if !stays {
                running.task.abort();
                self.board.wipe(name);
            }
            stays
        });
        for (name, command) in &config.commands {
            if config.uses_command(name) && !self.running.contains_key(name) {
                self.run(name, command.clone());
            }
        }
    }

    pub fn again(&mut self, name: &str) {
        let Some(running) = self.running.get(name) else {
            return;
        };
        if running.command.every.is_some() {
            running.again.notify_one();
            return;
        }
        running.task.abort();
        let command = running.command.clone();
        self.run(name, command);
    }

    fn run(&mut self, name: &str, command: Command) {
        let Some(run) = command.run.clone() else {
            return;
        };
        let again = Rc::new(Notify::new());
        let (tell, own) = (self.tell.clone(), name.to_owned());
        let board = self.board.clone();
        let task = match command.every {
            Some(every) => {
                let again = Rc::clone(&again);
                tokio::task::spawn_local(repeat((tell, board), own, run, every, again))
            }
            None => tokio::task::spawn_local(follow(tell, board, own, run)),
        };
        let running = Running {
            command,
            task,
            again,
        };
        self.running.insert(name.to_owned(), running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_with_a_battery_is_listed_while_it_tells_one() {
        let text = "[commands.pad]\nrun = \"a\"\nicon = \"gamepad-2\"\nclick = \"b\"\nbattery = \"Pad\"\n[commands.other]\nrun = \"a\"\n";
        let config = Config::read(text).unwrap();
        assert!(config.uses_command("pad") && !config.uses_command("other"));
        let listed = |line: &str| {
            let outputs = ["pad", "other"].map(|name| (name.to_owned(), read(line)));
            charges(&config, &outputs.into())
        };
        let pad = Charge {
            id: "command:pad".into(),
            name: "Pad".into(),
            kind: Kind::Controller,
            part: Some(0.4),
            is_charging: false,
            open: Some("b".into()),
        };
        assert!(is_command(&pad.id));
        assert_eq!(
            listed(r#"{"text":"40%","percentage":40,"class":[]}"#),
            std::slice::from_ref(&pad)
        );
        let cable = Charge {
            part: None,
            is_charging: true,
            ..pad
        };
        assert_eq!(
            listed(r#"{"text":"USB","class":["usb","charging"]}"#),
            [cable]
        );
        assert_eq!(listed(r#"{"text":"","tooltip":"","class":"absent"}"#), []);
    }

    fn command(text: &str) -> Command {
        let config = Config::read(&format!("[commands.a]\n{text}")).unwrap();
        config.commands["a"].clone()
    }

    #[test]
    fn a_pattern_is_filled_in() {
        let output = read(r#"{"text":"{alt}","alt":"usb","percentage":84.6}"#);
        let words = |pattern: &str| {
            let command = command(&format!("run = \"x\"\ntext = \"{pattern}\"\n"));
            command.words("a", &output)
        };
        assert_eq!(words("{} on {alt}, {percentage}%"), "{alt} on usb, 85%");
        assert_eq!(words("{text} {other} {"), "{alt} {other} {");
        assert_eq!(words("still"), "still");
        let plain = command("run = \"x\"\n");
        assert_eq!(plain.words("a", &output), "{alt}");
        let pattern = command("run = \"x\"\ntext = \"CPU {}\"\n");
        assert!(pattern.is_empty(&Output::default()));
        assert_eq!(pattern.words("a", &Output::default()), "");
    }

    #[test]
    fn a_button_has_no_command() {
        let nothing = Output::default();
        for (text, words) in [
            ("click = \"x\"\n", "a"),
            ("icon = \"sun\"\n", ""),
            ("icon = \"sun\"\ntext = \"Light\"\n", "Light"),
        ] {
            let button = command(text);
            assert!(!button.is_empty(&nothing));
            assert_eq!(button.words("a", &nothing), words);
        }
        assert_eq!(command("tip = \"b\"\n").tip(&nothing), "b");
        let output = read(r#"{"text":"1","tooltip":"c"}"#);
        assert_eq!(command("run = \"x\"\ntip = \"b\"\n").tip(&output), "c");
    }

    #[test]
    fn the_icon_follows_the_state() {
        let steps = command("run = \"x\"\nicon = \"cpu\"\nicons = [\"a\", \"b\", \"c\"]\n");
        for (part, icon) in [(0, "a"), (33, "a"), (34, "b"), (99, "c"), (100, "c")] {
            let output = read(&format!("{{\"text\":\"1\",\"percentage\":{part}}}"));
            assert_eq!(steps.sign(&output).unwrap(), icon, "{part}");
        }
        assert_eq!(steps.sign(&read("1")).unwrap(), "cpu");
        let none = command("run = \"x\"\nicons = []\n");
        assert_eq!(none.sign(&read(r#"{"percentage":5}"#)), None);
        let states = "run = \"x\"\nicons = { on = \"sun\", low = \"moon\", default = \"cpu\" }\n";
        let states = command(states);
        for (line, icon) in [
            (r#"{"alt":"on","class":"low"}"#, "sun"),
            (r#"{"alt":"x","class":["y","low"]}"#, "moon"),
            ("1", "cpu"),
        ] {
            assert_eq!(states.sign(&read(line)).unwrap(), icon, "{line}");
        }
    }

    #[test]
    fn a_command_runs_again_when_it_is_asked() {
        let folder = tempfile::tempdir().unwrap();
        let count = folder.path().join("count");
        let count = count.display();
        let text = format!(
            "[bar]\nright = [\"once\", \"stays\", \"button\"]\n\
             [commands.once]\nrun = \"echo x >> {count}; wc -l < {count}\"\nevery = 0\n\
             [commands.stays]\nrun = \"echo $$; sleep 60\"\n\
             [commands.button]\nicon = \"sun\"\n"
        );
        let config = Config::read(&text).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (sender, heard) = smithay_client_toolkit::reexports::calloop::channel::channel();
        let next = |wanted: &'static str| {
            let heard = &heard;
            async move {
                for _ in 0..500 {
                    while let Ok(event) = heard.try_recv() {
                        if let Event::Command(name, output) = event
                            && name == wanted
                            && !output.text.is_empty()
                        {
                            return output.text;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                panic!("{wanted} did not run");
            }
        };
        tokio::task::LocalSet::new().block_on(&runtime, async {
            let mut commands = Commands::new(Tell(sender), Board::default());
            commands.start(&config);
            assert_eq!(next("once").await, "1");
            commands.again("once");
            assert_eq!(next("once").await, "2");
            commands.again("stays");
            let first = next("stays").await;
            commands.again("stays");
            assert_ne!(next("stays").await, first);
            commands.again("button");
            commands.again("nothing");
            assert_eq!(commands.running.len(), 2);
        });
    }
}
