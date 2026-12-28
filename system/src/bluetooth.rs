use crate::command;
use serde_json::Value;
use zestshell_settings_protocol::{Field, Group, Page};

fn is_yes(text: &str, name: &str) -> bool {
    text.lines()
        .filter_map(|line| line.trim().split_once(':'))
        .any(|(key, value)| key == name && value.trim() == "yes")
}

fn devices(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("Device ")?.split_once(' '))
        .collect()
}

pub fn page() -> Option<Page> {
    let adapter = command("bluetoothctl", &["show"]).ok()?;
    if !adapter.contains("Powered:") {
        return None;
    }
    let mut groups = vec![Group::new(
        "",
        vec![
            Field::toggle(
                "bluetooth.power",
                "Bluetooth",
                is_yes(&adapter, "Powered"),
                true,
            )
            .help("The control centre of the bar searches for new devices."),
            Field::toggle(
                "bluetooth.discoverable",
                "Other devices can find this computer",
                is_yes(&adapter, "Discoverable"),
                false,
            ),
        ],
    )];
    let paired = command("bluetoothctl", &["devices", "Paired"]).unwrap_or_default();
    let paired: Vec<Field> = devices(&paired)
        .into_iter()
        .map(|(address, name)| {
            Field::action(&format!("bluetooth.forget.{address}"), name, "Forget").help(address)
        })
        .collect();
    if !paired.is_empty() {
        groups.push(Group::new("Paired devices", paired));
    }
    Some(Page::new("Bluetooth", groups))
}

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    let state = if value == true { "on" } else { "off" };
    command("bluetoothctl", &[name, state]).map(|_| ())
}

pub fn run(name: &str) -> Result<(), String> {
    let address = name
        .strip_prefix("forget.")
        .ok_or_else(|| format!("{name} is not known"))?;
    command("bluetoothctl", &["remove", address]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_of_bluetoothctl_are_read() {
        let text = "Controller AA (public)\n\tPowered: yes\n\tDiscoverable: no\n";
        assert!(is_yes(text, "Powered") && !is_yes(text, "Discoverable"));
        assert_eq!(
            devices("Device 11:22 My Headphones\nnothing\n"),
            [("11:22", "My Headphones")]
        );
    }
}
