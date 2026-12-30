use super::power::{Charge, Kind};
use super::{Event, Tell};
use crate::config::{Command, Config, Signs};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::process::Stdio;
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const AGAIN: Duration = Duration::from_secs(15);
const PATIENCE: Duration = Duration::from_secs(30);
const LONGEST: usize = 400;
const ID: &str = "command:";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    pub text: String,
    pub tip: String,
    pub classes: Vec<String>,
    pub alt: String,
    pub part: Option<f32>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Classes {
    One(String),
    Many(Vec<String>),
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Written {
    text: Option<serde_json::Value>,
    tooltip: Option<String>,
    class: Option<Classes>,
    alt: Option<String>,
    percentage: Option<f32>,
}

pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let tag = &rest[start + 1..];
        let is_tag = tag.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '/');
        match tag.find('>').filter(|_| is_tag) {
            Some(end) => {
                plain.push_str(&rest[..start]);
                if tag[..end]
                    .trim_end_matches(['/', ' '])
                    .eq_ignore_ascii_case("br")
                {
                    plain.push('\n');
                }
                rest = &tag[end + 1..];
            }
            None => {
                plain.push_str(&rest[..=start]);
                rest = tag;
            }
        }
    }
    plain.push_str(rest);
    if !plain.contains('&') {
        return plain;
    }
    plain
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

pub fn read(line: &str) -> Output {
    let line = line.trim();
    if line.starts_with('{')
        && let Ok(written) = serde_json::from_str::<Written>(line)
    {
        let text = match written.text {
            Some(serde_json::Value::String(text)) => text,
            Some(serde_json::Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        return Output {
            text: plain(&text).trim().chars().take(LONGEST).collect(),
            tip: plain(&written.tooltip.unwrap_or_default()),
            classes: match written.class {
                Some(Classes::One(class)) => class.split_whitespace().map(str::to_owned).collect(),
                Some(Classes::Many(classes)) => classes,
                None => Vec::new(),
            },
            alt: written.alt.unwrap_or_default(),
            part: written
                .percentage
                .map(|part| (part / 100.0).clamp(0.0, 1.0)),
        };
    }
    Output {
        text: line.chars().take(LONGEST).collect(),
        ..Output::default()
    }
}

fn filled(pattern: &str, output: &Output) -> String {
    let mut filled = String::with_capacity(pattern.len() + output.text.len());
    let mut rest = pattern;
    while let Some(start) = rest.find('{') {
        let (before, inside) = rest.split_at(start);
        filled.push_str(before);
        let end = inside.find('}').map_or(inside.len(), |end| end + 1);
        let (mark, after) = inside.split_at(end);
        match mark {
            "{}" | "{text}" => filled.push_str(&output.text),
            "{alt}" => filled.push_str(&output.alt),
            "{percentage}" => {
                if let Some(part) = output.part {
                    filled.push_str(&format!("{:.0}", part * 100.0));
                }
            }
            other => filled.push_str(other),
        }
        rest = after;
    }
    filled.push_str(rest);
    filled
}

impl Command {
    pub fn is_empty(&self, output: &Output) -> bool {
        self.run.is_some() && output.text.is_empty() && output.alt.is_empty()
    }

    pub fn words(&self, name: &str, output: &Output) -> String {
        if self.is_empty(output) {
            return String::new();
        }
        match &self.text {
            Some(pattern) => filled(pattern, output),
            None if self.run.is_none() && self.icon.is_none() => name.to_owned(),
            None => output.text.clone(),
        }
    }

    pub fn sign(&self, output: &Output) -> Option<&String> {
        let own = match &self.icons {
            Some(Signs::Steps(steps)) => output.part.and_then(|part| {
                let at = (part * steps.len() as f32) as usize;
                steps.get(at.min(steps.len().saturating_sub(1)))
            }),
            Some(Signs::States(states)) => std::iter::once(&output.alt)
                .chain(&output.classes)
                .find_map(|state| states.get(state))
                .or_else(|| states.get("default")),
            None => None,
        };
        own.or(self.icon.as_ref())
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

async fn follow(tell: Tell, name: String, command: String) {
    loop {
        if let Ok(mut child) = shell(&command).spawn()
            && let Some(output) = child.stdout.take()
        {
            let mut lines = BufReader::with_capacity(1024, output).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tell.tell(Event::Command(name.clone(), read(&line)));
            }
            let _ = child.wait().await;
        }
        tell.tell(Event::Command(name.clone(), Output::default()));
        tokio::time::sleep(AGAIN).await;
    }
}

async fn repeat(tell: Tell, name: String, command: String, every: u64, again: Rc<Notify>) {
    loop {
        let output = tokio::time::timeout(PATIENCE, shell(&command).output()).await;
        let output = output
            .ok()
            .and_then(Result::ok)
            .map(|output| read(&String::from_utf8_lossy(&output.stdout)))
            .unwrap_or_default();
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
    running: BTreeMap<String, Running>,
}

impl Commands {
    pub fn new(tell: Tell) -> Self {
        Self {
            tell,
            running: BTreeMap::new(),
        }
    }

    pub fn start(&mut self, config: &Config) {
        self.running.retain(|name, running| {
            let is_same = config.commands.get(name) == Some(&running.command);
            let stays = is_same && config.uses_command(name);
            if !stays {
                running.task.abort();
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
        let task = match command.every {
            Some(every) => {
                tokio::task::spawn_local(repeat(tell, own, run, every, Rc::clone(&again)))
            }
            None => tokio::task::spawn_local(follow(tell, own, run)),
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
    fn the_output_of_waybar_modules_is_read() {
        let line = r#"{"text": "<span size='11pt'>85%</span>", "class": ["charging"], "tooltip": "a &amp; b<br/>c", "alt": "usb", "percentage": 85}"#;
        let output = read(line);
        assert_eq!(output.text, "85%");
        assert_eq!(output.tip, "a & b\nc");
        assert_eq!(output.classes, ["charging"]);
        assert_eq!(output.part, Some(0.85));
        assert_eq!(
            read("{\"text\": 5, \"class\": \"a b\"}").classes,
            ["a", "b"]
        );
        assert_eq!(read("  plain text\n").text, "plain text");
    }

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
            let mut commands = Commands::new(Tell(sender));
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

    #[test]
    fn markup_is_removed_and_other_signs_stay() {
        assert_eq!(plain("<b>1 < 2</b> &lt;a&gt;"), "1 < 2 <a>");
        assert_eq!(plain("a < b > c"), "a < b > c");
        assert_eq!(plain("open <b"), "open <b");
    }
}
