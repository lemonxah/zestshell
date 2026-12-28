use crate::{command, percent};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use zestshell_common::process;
use zestshell_settings_protocol::{Choice, Field, Group, Page};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Level {
    value_percent: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Device {
    name: String,
    description: String,
    mute: bool,
    volume: BTreeMap<String, Level>,
    monitor_source: String,
}

impl Device {
    fn volume(&self) -> f64 {
        self.volume
            .values()
            .filter_map(|level| level.value_percent.trim_end_matches('%').parse().ok())
            .fold(0.0, f64::max)
    }

    fn is_a_monitor(&self, kind: &str) -> bool {
        kind == "source" && (self.name.ends_with(".monitor") || !self.monitor_source.is_empty())
    }
}

fn group(kind: &str, title: &str, most: f64) -> Option<Group> {
    let list = command("pactl", &["-f", "json", "list", &format!("{kind}s")]).ok()?;
    let devices: Vec<Device> = serde_json::from_str(&list).ok()?;
    let devices: Vec<&Device> = devices
        .iter()
        .filter(|device| !device.is_a_monitor(kind))
        .collect();
    let active = command("pactl", &[&format!("get-default-{kind}")]).ok()?;
    let active = devices
        .iter()
        .find(|device| device.name == active.trim())
        .or(devices.first())?;
    let options = devices
        .iter()
        .map(|device| Choice::new(&device.name, &device.description))
        .collect();
    let volume = active.volume().clamp(0.0, most);
    let id = |name: &str| format!("sound.{kind}.{name}");
    Some(Group::new(
        title,
        vec![
            Field::choice(&id("device"), "Device", &active.name, "", options),
            Field::number(&id("volume"), "Volume", volume, volume, (0.0, most, 1.0)).unit("%"),
            Field::toggle(&id("mute"), "Muted", active.mute, false),
        ],
    ))
}

pub fn page() -> Option<Page> {
    let mut groups: Vec<Group> = [("sink", "Output", 150.0), ("source", "Input", 150.0)]
        .into_iter()
        .filter_map(|(kind, title, most)| group(kind, title, most))
        .collect();
    if groups.is_empty() {
        return None;
    }
    if zestshell_common::files::has_program("pavucontrol") {
        groups.push(Group::new(
            "",
            vec![Field::action(
                "sound.mixer",
                "Profiles, ports and apps",
                "Open the mixer",
            )],
        ));
    }
    Some(Page::new("Sound", groups))
}

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    let Some((kind @ ("sink" | "source"), what)) = name.split_once('.') else {
        return Ok(());
    };
    let device = format!("@DEFAULT_{}@", kind.to_uppercase());
    match what {
        "device" => {
            let name = value.as_str().unwrap_or_default();
            command("pactl", &[&format!("set-default-{kind}"), name])
        }
        "volume" => {
            let volume = format!("{}%", percent(value));
            command("pactl", &[&format!("set-{kind}-volume"), &device, &volume])
        }
        _ => {
            let is_muted = if value == true { "1" } else { "0" };
            command("pactl", &[&format!("set-{kind}-mute"), &device, is_muted])
        }
    }
    .map(|_| ())
}

pub fn run(name: &str) -> Result<(), String> {
    match name {
        "mixer" => process::start("pavucontrol"),
        _ => Err(format!("{name} is not known")),
    }
}
