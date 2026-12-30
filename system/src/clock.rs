use crate::{command, command_with_password};
use serde_json::Value;
use zestshell_settings_protocol::{Choice, Field, Group, Page};

fn property<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.trim())
}

pub fn page() -> Option<Page> {
    let state = command("timedatectl", &["show"]).ok()?;
    let zones = command("timedatectl", &["list-timezones"]).unwrap_or_default();
    let zones = zones
        .lines()
        .map(|zone| Choice::new(zone, zone.replace('_', " ")))
        .collect();
    let zone = property(&state, "Timezone").unwrap_or("UTC");
    let mut fields = vec![Field::choice("clock.zone", "Time zone", zone, "", zones)];
    if property(&state, "CanNTP") == Some("yes") {
        let is_on = property(&state, "NTP") == Some("yes");
        fields.push(Field::toggle(
            "clock.ntp",
            "Set the time from the internet",
            is_on,
            true,
        ));
    }
    Some(Page::new(
        "Time and language",
        vec![Group::new("Date and time", fields).admin()],
    ))
}

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    match name {
        "zone" => {
            let zone = value.as_str().unwrap_or_default();
            command_with_password("timedatectl", &["set-timezone", zone])
        }
        _ => command_with_password("timedatectl", &["set-ntp", &value.to_string()]),
    }
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_are_found() {
        let text = "Timezone=Africa/Johannesburg\nCanNTP=yes\nNTP=no\n";
        assert_eq!(property(text, "Timezone"), Some("Africa/Johannesburg"));
        assert_eq!(property(text, "NTP"), Some("no"));
        assert_eq!(property(text, "Zone"), None);
    }
}
