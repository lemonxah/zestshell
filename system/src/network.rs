use crate::command;
use serde_json::Value;
use zestshell_common::{files, process};
use zestshell_settings_protocol::{Field, Group, Page};

const EDITOR: &str = "nm-connection-editor";

fn parts(line: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => parts
                .last_mut()
                .unwrap_or(&mut String::new())
                .extend(letters.next()),
            ':' => parts.push(String::new()),
            _ => {
                if let Some(last) = parts.last_mut() {
                    last.push(letter);
                }
            }
        }
    }
    parts
}

fn table(words: &[&str]) -> Option<Vec<Vec<String>>> {
    let mut all = vec!["-t", "-e", "yes"];
    all.extend_from_slice(words);
    let text = command("nmcli", &all).ok()?;
    Some(text.lines().map(parts).collect())
}

fn devices(rows: &[Vec<String>]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .filter_map(|row| match row.as_slice() {
            [device, kind, state, connection] if kind == "ethernet" || kind == "wifi" => {
                let kind = if kind == "wifi" { "Wi-Fi" } else { "Cable" };
                Some(if connection.is_empty() {
                    format!("{kind} {device}: {state}")
                } else {
                    format!("{kind} {device}: {state}, {connection}")
                })
            }
            _ => None,
        })
        .collect();
    lines.join("\n")
}

pub fn page() -> Option<Page> {
    let rows = table(&["-f", "DEVICE,TYPE,STATE,CONNECTION", "device"])?;
    let mut groups = vec![Group::new("Devices", Vec::new()).note(devices(&rows))];
    let has_wifi = rows
        .iter()
        .any(|row| row.get(1).is_some_and(|kind| kind == "wifi"));
    if has_wifi {
        let is_on = command("nmcli", &["radio", "wifi"]).is_ok_and(|text| text.trim() == "enabled");
        let field = Field::toggle("network.wifi", "Wi-Fi", is_on, true)
            .help("The quick settings of the bar have the list of networks.");
        groups.push(Group::new("Wi-Fi", vec![field]));
    }
    let saved = table(&["-f", "NAME,UUID,TYPE", "connection", "show"]).unwrap_or_default();
    let saved: Vec<Field> = saved
        .iter()
        .filter_map(|row| match row.as_slice() {
            [name, uuid, kind] if kind == "802-11-wireless" => Some(Field::action(
                &format!("network.forget.{uuid}"),
                name,
                "Forget",
            )),
            _ => None,
        })
        .collect();
    if !saved.is_empty() {
        groups.push(Group::new("Saved networks", saved));
    }
    if files::has_program(EDITOR) {
        let field = Field::action(
            "network.editor",
            "Addresses, VPN and more",
            "Open the editor",
        );
        groups.push(Group::new("", vec![field]));
    }
    Some(Page::new("Network", groups))
}

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    if name != "wifi" {
        return Ok(());
    }
    let state = if value == true { "on" } else { "off" };
    command("nmcli", &["radio", "wifi", state]).map(|_| ())
}

pub fn run(name: &str) -> Result<(), String> {
    if name == "editor" {
        return process::start(EDITOR);
    }
    let uuid = name
        .strip_prefix("forget.")
        .ok_or_else(|| format!("{name} is not known"))?;
    command("nmcli", &["connection", "delete", "uuid", uuid]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_of_nmcli_are_read() {
        assert_eq!(parts(r"a\:b:c::d\\"), ["a:b", "c", "", r"d\"]);
        let rows = [
            parts("enp9s0:ethernet:connected:Wired connection 1"),
            parts("wlp8s0:wifi:disconnected:"),
            parts("lo:loopback:connected (externally):lo"),
        ];
        assert_eq!(
            devices(&rows),
            "Cable enp9s0: connected, Wired connection 1\nWi-Fi wlp8s0: disconnected"
        );
    }
}
