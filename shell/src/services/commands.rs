use super::power::{Charge, Kind};
use super::{Event, Tell};
use crate::config::{Command, Config};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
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

async fn repeat(tell: Tell, name: String, command: String, every: Duration) {
    loop {
        let output = tokio::time::timeout(PATIENCE, shell(&command).output()).await;
        let output = output
            .ok()
            .and_then(Result::ok)
            .map(|output| read(&String::from_utf8_lossy(&output.stdout)))
            .unwrap_or_default();
        tell.tell(Event::Command(name.clone(), output));
        tokio::time::sleep(every).await;
    }
}

pub struct Commands {
    tell: Tell,
    running: BTreeMap<String, (Command, JoinHandle<()>)>,
}

impl Commands {
    pub fn new(tell: Tell) -> Self {
        Self {
            tell,
            running: BTreeMap::new(),
        }
    }

    pub fn start(&mut self, config: &Config) {
        self.running.retain(|name, (command, task)| {
            let stays = config.commands.get(name) == Some(command) && config.uses_command(name);
            if !stays {
                task.abort();
            }
            stays
        });
        for (name, command) in &config.commands {
            if !config.uses_command(name) || self.running.contains_key(name) {
                continue;
            }
            let (tell, run) = (self.tell.clone(), command.run.clone());
            let task = match command.every {
                Some(seconds) => {
                    let every = Duration::from_secs(seconds.max(1));
                    tokio::task::spawn_local(repeat(tell, name.clone(), run, every))
                }
                None => tokio::task::spawn_local(follow(tell, name.clone(), run)),
            };
            self.running.insert(name.clone(), (command.clone(), task));
        }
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

    #[test]
    fn markup_is_removed_and_other_signs_stay() {
        assert_eq!(plain("<b>1 < 2</b> &lt;a&gt;"), "1 < 2 <a>");
        assert_eq!(plain("a < b > c"), "a < b > c");
        assert_eq!(plain("open <b"), "open <b");
    }
}
