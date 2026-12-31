mod banner;

use crate::command;
use std::fs::read_to_string;
use zestshell_common::zestwm;
use zestshell_settings_protocol::service::Answer;
use zestshell_settings_protocol::{Draw, Drawn, Field, Group, Live, Page};

const NAME: &str = "Zest";
const BANNER: &str = "about.banner";
const SHELL: &str = env!("CARGO_PKG_VERSION");

fn quoted(text: &str, name: &str) -> Option<String> {
    let value = text
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| *key == name)?
        .1;
    Some(value.trim_matches('"').to_owned())
}

fn after_colon(text: &str, name: &str) -> Option<String> {
    let (_, value) = text
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.trim() == name)?;
    Some(value.trim().to_owned())
}

fn product() -> Option<String> {
    let part = |name: &str| {
        let text = read_to_string(format!("/sys/class/dmi/id/{name}")).ok()?;
        Some(text.trim().to_owned()).filter(|text| !text.is_empty() && !text.contains("System "))
    };
    let vendor = part("sys_vendor").or_else(|| part("board_vendor"));
    let name = part("product_name").or_else(|| part("board_name"))?;
    Some(vendor.map_or(name.clone(), |vendor| format!("{vendor} {name}")))
}

fn memory() -> Option<String> {
    let text = after_colon(&read_to_string("/proc/meminfo").ok()?, "MemTotal")?;
    let kibibytes: f64 = text.split(' ').next()?.parse().ok()?;
    Some(format!("{:.1} GiB", kibibytes / f64::from(1 << 20)))
}

fn graphics() -> Option<String> {
    let text = command("lspci", &[]).ok()?;
    let names: Vec<&str> = text
        .lines()
        .filter(|line| {
            ["VGA compatible", "3D controller", "Display controller"]
                .iter()
                .any(|kind| line.contains(kind))
        })
        .filter_map(|line| line.split_once(": "))
        .map(|(_, name)| name.split(" (rev").next().unwrap_or(name))
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn lines(pairs: Vec<(&str, Option<String>)>) -> String {
    let lines: Vec<String> = pairs
        .into_iter()
        .filter_map(|(name, value)| Some(format!("{name}: {}", value?)))
        .collect();
    lines.join("\n")
}

fn first_line(program: &str, words: &[&str]) -> Option<String> {
    let text = command(program, words).ok()?;
    text.lines().next().map(str::to_owned)
}

fn versions() -> Vec<String> {
    let manager = zestwm::version().map(|version| format!("zestwm {version}"));
    let shell = format!("zestshell {SHELL}");
    manager.into_iter().chain([shell]).collect()
}

pub fn is_own(draw: &Result<Draw, String>) -> bool {
    draw.as_ref().is_ok_and(|draw| draw.id == BANNER)
}

pub fn drawn(draw: Draw) -> Answer {
    Box::new(move || {
        let size = (draw.width, draw.height);
        let picture = banner::draw(NAME, &versions(), size, draw.scale);
        let drawn = Drawn {
            picture: banner::kept(&picture.ok_or("there is no room for the picture")?)?,
            ..Drawn::default()
        };
        serde_json::to_value(drawn).map_err(|error| error.to_string())
    })
}

pub fn page() -> Option<Page> {
    let release = read_to_string("/etc/os-release").unwrap_or_default();
    let processor = read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| after_colon(&text, "model name"));
    let hyprland = crate::is_hyprland()
        .then(|| first_line("hyprctl", &["version"]))
        .flatten()
        .and_then(|line| line.split(' ').nth(1).map(str::to_owned));
    let computer = lines(vec![
        ("Name", first_line("uname", &["-n"])),
        ("Model", product()),
        ("Processor", processor),
        ("Graphics", graphics()),
        ("Memory", memory()),
    ]);
    let system = lines(vec![
        ("System", quoted(&release, "PRETTY_NAME")),
        ("Kernel", first_line("uname", &["-r"])),
        ("Hyprland", hyprland),
        ("zestwm", zestwm::version()),
        ("zestshell", Some(SHELL.to_owned())),
    ]);
    let live = Live {
        tip: Some("A window manager for Wayland with its own shell and settings.".into()),
        ..Live::default()
    };
    Some(Page::new(
        "About",
        vec![
            Group::new("", vec![Field::windows(BANNER, NAME, live).drawn()]),
            Group::new("Computer", Vec::new()).note(computer),
            Group::new("Programs", Vec::new()).note(system),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_found_in_system_files() {
        assert_eq!(
            quoted("NAME=\"A\"\nPRETTY_NAME=\"Arch Linux\"\n", "PRETTY_NAME").as_deref(),
            Some("Arch Linux")
        );
        assert_eq!(
            after_colon("a : b\nmodel name\t: CPU: 9\n", "model name").as_deref(),
            Some("CPU: 9")
        );
    }
}
