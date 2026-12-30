use super::manager::{CONNECTED, Card, Found, Guard, Kind, Link, Point, Profile};
use super::{Shown, addresses, hardware, joined, profile, state, way};
use crate::bus::truth;
use zestshell_settings_protocol::{
    Button, Choice, Field, Group, Input, Item, Kind as Type, Tab, Typed,
};

pub const HIDDEN: &str = "network.add.wifi";
pub const SWITCH: &str = "wifi.on";
const SHORTEST: usize = 8;

pub fn encoded(ssid: &[u8]) -> String {
    ssid.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn decoded(code: &str) -> Option<Vec<u8>> {
    let pairs = code.as_bytes().chunks(2);
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
    pairs.map(byte).collect()
}

fn settings(profile: &Profile) -> Button {
    let settings = Button::new(format!("wifi.open.{}", profile.uuid), "Settings");
    settings.opens(format!("wifi.{}", profile.uuid))
}

fn bars(strength: u8) -> &'static str {
    match strength {
        0..25 => "wifi-zero",
        25..50 => "wifi-low",
        50..75 => "wifi-high",
        _ => "wifi",
    }
}

fn row(id: &str, name: &str, sign: &str, inputs: Vec<Input>, buttons: Vec<Button>) -> Field {
    Field::form(id, name, sign, inputs, buttons).named()
}

fn is_there(profile: &Profile, points: &[&Point]) -> bool {
    let mut near = points.iter().map(|point| &point.ssid);
    let wireless = profile.settings.get(profile::WIRELESS);
    let is_hidden = wireless.and_then(|values| truth(values, "hidden"));
    is_hidden == Some(true) || near.any(|ssid| Some(ssid) == profile.ssid.as_ref())
}

fn saved(shown: &Shown, profile: &Profile, points: &[&Point]) -> Field {
    let is_there = is_there(profile, points);
    let problem = shown.problems.get(&profile.uuid).map(String::as_str);
    let note = match profile.link {
        Link::On => "Connected",
        Link::Connecting => "Connecting",
        Link::Off if problem.is_some() => "Did not connect",
        Link::Off if is_there => "Saved",
        Link::Off => "Not in range",
    };
    let can = is_there || profile.link != Link::Off;
    let link = Shown::link("wifi", "", profile).only_if(can);
    let buttons = vec![link, settings(profile)];
    let id = format!("wifi.saved.{}", profile.uuid);
    row(&id, &profile.name, "wifi-zero", Vec::new(), buttons)
        .noted(note)
        .lit_if(profile.link == Link::On)
        .telling("", problem.filter(|_| profile.link == Link::Off))
}

fn known(shown: &Shown, profile: &Profile, point: &Point) -> Field {
    let field = saved(shown, profile, &[point]);
    let mut field = Field {
        id: format!("wifi.near.{}", encoded(&point.ssid)),
        label: String::from_utf8_lossy(&point.ssid).into_owned(),
        ..field
    };
    if let Type::Form { sign, .. } = &mut field.kind {
        *sign = Some(bars(point.strength).into());
    }
    field
}

fn new(shown: &Shown, point: &Point) -> Field {
    let code = encoded(&point.ssid);
    let is_busy = shown.busy.contains(&code);
    let problem = shown.problems.get(&code).filter(|_| !is_busy);
    let join = Button::new(format!("wifi.join.{code}"), "Connect").only_if(!is_busy);
    let (note, about, inputs, join) = match point.guard {
        Guard::Password => (
            "Password",
            "NetworkManager keeps it. Next time it connects by itself.",
            vec![Input::new("password", "Password", Typed::Secret).least(SHORTEST)],
            join.sends(),
        ),
        Guard::Login => ("Login", "Asks for a user and a password.", Vec::new(), join),
        Guard::Open => (
            "Open",
            "Others nearby can read what is sent without encryption.",
            Vec::new(),
            join,
        ),
    };
    let note = match problem {
        _ if is_busy => "Connecting",
        Some(_) => "Did not connect",
        None => note,
    };
    let name = String::from_utf8_lossy(&point.ssid);
    let id = format!("wifi.near.{code}");
    row(&id, &name, bars(point.strength), inputs, vec![join])
        .noted(note)
        .telling(about, problem.map(String::as_str))
}

pub fn joining(shown: &Shown, is_on: bool) -> Field {
    let guards = [("password", "Password"), ("open", "None")];
    let inputs = vec![
        Input::new("name", "Name", Typed::Text).least(1),
        Input::new(
            "security",
            "Security",
            Typed::Choice {
                options: Choice::list(&guards),
            },
        )
        .value("password"),
        Input::new("password", "Password", Typed::Secret)
            .least(SHORTEST)
            .when("security", &["password"]),
    ];
    let code = shown.hidden.as_ref();
    let is_busy = code.is_some_and(|code| shown.busy.contains(code));
    let problem = code.and_then(|code| shown.problems.get(code));
    let problem = problem.filter(|_| !is_busy).map(String::as_str);
    let buttons = vec![
        Button::new("wifi.search", "Connect")
            .sends()
            .only_if(is_on && !is_busy),
        Button::new("wifi.hidden", "With a login"),
    ];
    let field = Field::form(HIDDEN, "Hidden Wi-Fi network", "wifi", inputs, buttons)
        .help("You need its exact name.")
        .telling(if is_on { "" } else { "Wi-Fi is off" }, problem);
    if is_busy {
        field.noted("Connecting")
    } else {
        field
    }
}

impl Shown {
    fn is_joining(&self, profile: &Profile) -> bool {
        let ssid = profile.ssid.as_deref();
        ssid.is_some_and(|ssid| self.busy.contains(&encoded(ssid)))
    }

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

fn networks(shown: &Shown, found: &Found) -> Vec<Group> {
    let points = shown.points(found);
    let is_joining = |point: &Point| shown.busy.contains(&encoded(&point.ssid));
    let profile = |point: &Point| found.known(&point.ssid).filter(|_| !is_joining(point));
    let near: Vec<(&Point, &Profile)> = points
        .iter()
        .filter_map(|point| Some((*point, profile(point)?)))
        .collect();
    let far = found.profiles.iter().filter(|one| {
        let is_listed = near.iter().any(|(_, known)| known.uuid == one.uuid);
        one.kind == Kind::Wifi && !is_listed && !shown.is_joining(one)
    });
    let mut rows: Vec<Field> = near
        .iter()
        .map(|(point, profile)| known(shown, profile, point))
        .collect();
    rows.extend(far.map(|profile| saved(shown, profile, &points)));
    let others = points.iter().filter(|point| profile(point).is_none());
    let others: Vec<Field> = others.map(|point| new(shown, point)).collect();
    let is_on = found.wifi_is_on;
    let nothing = match (is_on, others.is_empty()) {
        (false, _) => Some("Wi-Fi is off"),
        (true, true) => Some("No networks were found"),
        _ => None,
    };
    let others = Group::new("Others nearby", others);
    let find = vec![
        Button::new("wifi.scan", "Search again").only_if(is_on),
        Button::new("wifi.find", "Join a hidden network").opens(HIDDEN),
    ];
    let mut groups = vec![Group::new(
        "",
        vec![Field::toggle(SWITCH, "Wi-Fi", is_on, true).at_once()],
    )];
    if !rows.is_empty() {
        groups.push(Group::new("Networks you know", rows));
    }
    groups.push(match nothing {
        Some(words) => others.note(words),
        None => others,
    });
    let find = Field::buttons("wifi.missing", "Is a network missing?", find);
    groups.push(Group::new("", vec![find]));
    groups
}

fn network(shown: &Shown, profile: &Profile, points: &[&Point], card: &Card) -> Item {
    let is_there = is_there(profile, points);
    let state = match shown.state(profile) {
        "Not connected" if !is_there => "Not in range",
        state => state,
    };
    let is_on = profile.link == Link::On;
    let facts = vec![
        hardware(&profile.uuid, card),
        addresses(&profile.uuid, is_on.then_some(card)),
    ];
    let mut tabs = vec![Tab::new("Overview", facts)];
    tabs.extend(profile::tabs("wifi", profile));
    let link = Shown::link("wifi", "", profile);
    Item {
        on: is_on,
        buttons: vec![link.only_if(is_there || profile.link != Link::Off)],
        steps: way::steps(Some(card), is_on),
        ..Item::new(format!("wifi.{}", profile.uuid), &profile.name, tabs)
            .named()
            .sign("wifi")
            .about(joined(&["Wi-Fi", state]))
            .within("wifi")
    }
}

pub fn items(shown: &Shown, found: &Found) -> Vec<Item> {
    let mut cards = found.cards.iter().filter(|card| card.kind == Kind::Wifi);
    let used = cards.clone().find(|card| card.profile.is_some());
    let Some(card) = used.or_else(|| cards.next()) else {
        return Vec::new();
    };
    let points = shown.points(found);
    let profile = card.profile.as_ref().and_then(|uuid| found.profile(uuid));
    let state = if found.wifi_is_on { state(card) } else { "Off" };
    let name = profile.map_or("", |profile| profile.name.as_str());
    let about = if found.wifi_is_blocked {
        "A switch or a key of this computer has turned it off."
    } else {
        state
    };
    let mut groups = networks(shown, found);
    groups.push(hardware(&format!("card-{}", card.interface), card));
    let whole = Item {
        on: card.state == CONNECTED,
        ..Item::new("wifi", "Wi-Fi", vec![Tab::new("Networks", groups)])
            .sign("wifi")
            .state(state)
            .about(joined(&[&card.interface, name, about]))
            .switch(SWITCH)
    };
    let saved = found.profiles.iter().filter(|one| one.kind == Kind::Wifi);
    let saved = saved.filter(|one| !shown.is_joining(one));
    let saved = saved.map(|profile| network(shown, profile, &points, card));
    std::iter::once(whole).chain(saved).collect()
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
