use super::manager::{Found, Guard, Kind, Point};
use super::{NOTHING, Shown};
use zestshell_settings_protocol::{Button, Field, Group, Page};

pub fn encoded(ssid: &[u8]) -> String {
    ssid.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn decoded(code: &str) -> Option<Vec<u8>> {
    let pairs = code.as_bytes().chunks(2);
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
    pairs.map(byte).collect()
}

fn near(shown: &Shown, found: &Found, point: &Point) -> Field {
    let code = encoded(&point.ssid);
    let known = found.known(&point.ssid);
    let guard = match point.guard {
        Guard::Open => "Without a password",
        Guard::Password => "With a password",
        Guard::Login => "With a login",
    };
    let (state, buttons) = match known {
        Some(profile) => {
            let link = Shown::link("wifi", "", profile);
            let state = match shown.state(profile) {
                "Not connected" => "Saved",
                state => state,
            };
            (state, vec![link, shown.settings("wifi", &profile.uuid)])
        }
        None => {
            let state = shown.problems.get(&code).map_or("New", String::as_str);
            let join = Button::new(format!("wifi.join.{code}"), "Connect").or("Disconnect");
            let settings = Button::new(format!("wifi.new.{code}"), "Settings").or("Close");
            (state, vec![join, settings.only_if(false)])
        }
    };
    let help = format!("{state} · {}% · {guard}", point.strength.div_ceil(5) * 5);
    let name = String::from_utf8_lossy(&point.ssid);
    Field::buttons(&format!("wifi.near.{code}"), &name, buttons)
        .named()
        .help(help)
}

impl Shown {
    fn points<'a>(&self, found: &'a Found) -> Vec<&'a Point> {
        let mut points: Vec<&Point> = Vec::new();
        for point in &found.points {
            match points.iter_mut().find(|one| one.ssid == point.ssid) {
                Some(one) if one.strength < point.strength => *one = point,
                Some(_) => {}
                None => points.push(point),
            }
        }
        points.sort_by_cached_key(|point| {
            let seen = self.seen.iter().position(|ssid| *ssid == point.ssid);
            let name = String::from_utf8_lossy(&point.ssid).to_lowercase();
            let is_new = found.known(&point.ssid).is_none();
            let place = seen.unwrap_or(usize::MAX);
            (place, seen.is_none() && is_new, name, point.ssid.clone())
        });
        points
    }

    pub fn remember(&mut self, found: &Found) {
        for point in self.points(found) {
            if !self.seen.contains(&point.ssid) {
                self.seen.push(point.ssid.clone());
            }
        }
    }
}

pub fn page(shown: &Shown, found: &Found, extra: &[String]) -> Option<Page> {
    if !found.cards.iter().any(|card| card.kind == Kind::Wifi) {
        return None;
    }
    let help = if found.wifi_is_blocked {
        "A switch or a key of this computer has turned it off."
    } else {
        ""
    };
    let on = Field::toggle("wifi.on", "Wi-Fi", found.wifi_is_on, true).help(help);
    let points = shown.points(found);
    let near_uuids = points.iter().filter_map(|point| found.known(&point.ssid));
    let near_uuids: Vec<&str> = near_uuids.map(|profile| profile.uuid.as_str()).collect();
    let networks = Group::new(
        "Networks",
        points
            .iter()
            .map(|point| near(shown, found, point))
            .collect(),
    );
    let networks = match (found.wifi_is_on, points.is_empty()) {
        (false, _) => networks.note("Wi-Fi is off"),
        (true, true) => networks.note("No networks were found"),
        _ => networks,
    };
    let find = vec![
        Field::action("wifi.scan", "Search for networks again", "Search").only_if(found.wifi_is_on),
        Field::action("wifi.hidden", "Hidden network", "Add")
            .help("A network that does not show its name.")
            .only_if(found.wifi_is_on),
    ];
    let far = found.profiles.iter().filter(|profile| {
        profile.kind == Kind::Wifi && !near_uuids.contains(&profile.uuid.as_str())
    });
    let far: Vec<&super::Profile> = far.collect();
    let rows = far.iter().map(|profile| {
        let id = format!("wifi.saved.{}", profile.uuid);
        Field::buttons(
            &id,
            &profile.name,
            vec![shown.settings("wifi", &profile.uuid)],
        )
        .named()
        .help(
            if points
                .iter()
                .any(|point| Some(&point.ssid) == profile.ssid.as_ref())
            {
                "Another connection to a network in range"
            } else {
                "Not in range"
            },
        )
    });
    let far_uuids: Vec<&str> = far.iter().map(|profile| profile.uuid.as_str()).collect();
    let mut groups = vec![Group::new("", vec![on]), Group::new("", find), networks];
    groups.extend(shown.opened("wifi", found, extra, &near_uuids));
    let saved = Group::new("Saved networks", rows.collect());
    groups.push(if far.is_empty() {
        saved.note(NOTHING)
    } else {
        saved
    });
    groups.extend(shown.opened("wifi", found, extra, &far_uuids));
    Some(Page::new("Wi-Fi", groups))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_networks_can_be_any_bytes() {
        for ssid in ["Office".as_bytes(), "a.b c é".as_bytes(), &[0, 255, 46]] {
            assert_eq!(decoded(&encoded(ssid)).as_deref(), Some(ssid));
        }
        assert_eq!(decoded("zz"), None);
        assert_eq!(decoded("é"), None);
    }
}
