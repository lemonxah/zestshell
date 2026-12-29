mod manager;
mod profile;
mod wifi;

use crate::bus;
use manager::{Card, Found, Kind, Link, Profile};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zbus::Connection;
use zestshell_common::{files, process};
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Button, Changes, Field, Group, Page};

const EDITOR: &str = "nm-connection-editor";
const NOTHING: &str = "–";

#[derive(Default)]
struct Shown {
    open: Option<String>,
    problems: BTreeMap<String, String>,
    seen: Vec<Vec<u8>>,
}

#[derive(Clone, Default)]
pub struct Network {
    shown: Arc<Mutex<Shown>>,
    tell: Option<Tell>,
}

fn is_news(signal: &zbus::Message) -> bool {
    let header = signal.header();
    let is_strength = header
        .path()
        .is_some_and(|path| path.as_str().contains("/AccessPoint/"));
    let is_saved = header.member().is_some_and(|name| *name == "Updated");
    !is_strength && (is_saved || bus::is_change(signal))
}

fn state(card: &Card) -> &'static str {
    match card.state {
        10 => "Not managed",
        20 if card.kind == Kind::Cable && !card.has_cable => "No cable",
        20 => "Not ready",
        40..=99 => "Connecting",
        100 => "Connected",
        _ => "Not connected",
    }
}

fn first(all: &[String]) -> String {
    let is_far = |address: &&String| !address.starts_with("fe80:");
    match (all.iter().find(is_far).or(all.first()), all.len()) {
        (None, _) => NOTHING.into(),
        (Some(one), 1) => one.clone(),
        (Some(one), count) => format!("{one} (+{})", count - 1),
    }
}

fn or_nothing(text: &str) -> &str {
    if text.is_empty() { NOTHING } else { text }
}

fn details(card: &Card) -> String {
    let speed = match card.speed {
        0 => NOTHING.into(),
        speed => format!("{speed} Mbit/s"),
    };
    let servers = card.servers.join(", ");
    [
        ("State", state(card)),
        ("IPv4", &first(&card.v4)),
        ("IPv6", &first(&card.v6)),
        ("Gateway", &first(&card.gateways)),
        ("DNS", or_nothing(&servers)),
        ("Speed", &speed),
        ("MAC address", or_nothing(&card.mac)),
        ("Driver", or_nothing(&card.driver)),
    ]
    .map(|(name, value)| format!("{name}: {value}"))
    .join("\n")
}

impl Shown {
    fn state(&self, profile: &Profile) -> &str {
        match profile.link {
            Link::On => "Connected",
            Link::Connecting => "Connecting",
            Link::Off => self
                .problems
                .get(&profile.uuid)
                .map_or("Not connected", String::as_str),
        }
    }

    fn is_open(&self, uuid: &str) -> bool {
        self.open.as_deref() == Some(uuid)
    }

    fn settings(&self, part: &str, uuid: &str) -> Button {
        let (words, other) = if self.is_open(uuid) {
            ("Close", "Settings")
        } else {
            ("Settings", "Close")
        };
        Button::new(format!("{part}.open.{uuid}"), words).or(other)
    }

    fn link(part: &str, at: &str, profile: &Profile) -> Button {
        let uuid = &profile.uuid;
        match profile.link {
            Link::Off => Button::new(format!("{part}.on.{uuid}{at}"), "Connect").or("Disconnect"),
            _ => Button::new(format!("{part}.off.{uuid}"), "Disconnect").or("Connect"),
        }
    }

    fn row(&self, part: &str, at: &str, profile: &Profile) -> Field {
        let uuid = &profile.uuid;
        let link = Self::link(part, &format!(".{at}"), profile);
        let buttons = vec![link, self.settings(part, uuid)];
        Field::buttons(&format!("{part}.row.{uuid}.{at}"), &profile.name, buttons)
            .named()
            .help(self.state(profile))
    }

    fn opened(&self, part: &str, found: &Found, extra: &[String], shown: &[&str]) -> Vec<Group> {
        let is_open = |uuid: &&&str| self.is_open(uuid) || extra.iter().any(|one| one == **uuid);
        let open = shown.iter().filter(is_open);
        let open = open.filter_map(|uuid| found.profile(uuid));
        open.flat_map(|profile| profile::groups(part, profile))
            .collect()
    }

    fn card(&self, card: &Card, found: &Found) -> Group {
        let kind = if card.kind == Kind::Wifi {
            "Wi-Fi"
        } else {
            "Cable"
        };
        let title = format!("{kind}: {}", card.interface);
        let rows = found.profiles.iter().filter(|profile| {
            let is_used = card.profile.as_ref() == Some(&profile.uuid);
            is_used || (card.kind == Kind::Cable && card.fits.contains(&profile.uuid))
        });
        let rows = rows.map(|profile| self.row("network", &card.interface, profile));
        Group::new(&title, rows.collect()).note(details(card))
    }

    fn page(&self, found: &Found, extra: &[String]) -> Page {
        let mut groups = Vec::new();
        let mut placed: Vec<&str> = Vec::new();
        for card in &found.cards {
            let group = self.card(card, found);
            let is_here = |uuid: &str| {
                let start = format!("network.row.{uuid}.");
                group
                    .fields
                    .iter()
                    .any(|field| field.id.starts_with(&start))
            };
            let here = found.profiles.iter().map(|profile| profile.uuid.as_str());
            let here: Vec<&str> = here
                .filter(|uuid| is_here(uuid) && !placed.contains(uuid))
                .collect();
            groups.push(group);
            groups.extend(self.opened("network", found, extra, &here));
            placed.extend(here);
        }
        let mut others = |title: &str, kind: Kind| {
            let rest = found.profiles.iter().filter(|one| one.kind == kind);
            let rest: Vec<&Profile> = rest
                .filter(|one| !placed.contains(&one.uuid.as_str()))
                .collect();
            let rows = rest.iter().map(|profile| match kind {
                Kind::Vpn => self.row("network", "", profile),
                _ => {
                    let buttons = vec![self.settings("network", &profile.uuid)];
                    let id = format!("network.row.{}.", profile.uuid);
                    Field::buttons(&id, &profile.name, buttons)
                        .named()
                        .help("Its card is not there or not ready.")
                }
            });
            let rows: Vec<Field> = rows.collect();
            if !rows.is_empty() {
                groups.push(Group::new(title, rows));
            }
            let rest: Vec<&str> = rest.iter().map(|profile| profile.uuid.as_str()).collect();
            groups.extend(self.opened("network", found, extra, &rest));
        };
        others("Other connections", Kind::Cable);
        others("VPN", Kind::Vpn);
        let mut more = vec![
            Field::action("network.new", "New connection for a cable", "Add")
                .help("For example with a fixed address."),
        ];
        if files::has_program(EDITOR) {
            let editor = Field::action("network.editor", "Add a VPN and more", "Open the editor");
            more.push(editor);
        }
        groups.push(Group::new("More", more));
        Page::new("Network", groups)
    }
}

fn split(name: &str) -> (&str, &str) {
    name.split_once('.').unwrap_or((name, ""))
}

impl Network {
    pub fn connect(&mut self, tell: Tell) {
        bus::follow(manager::NAME, tell.clone(), is_news);
        self.tell = Some(tell);
    }

    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn pages(&self, changes: &Changes) -> Vec<Page> {
        let read = async {
            manager::read(&bus::system().await?)
                .await
                .map_err(|error| bus::words(&error))
        };
        let Ok(found) = bus::wait(read) else {
            return Vec::new();
        };
        let extra: Vec<String> = changes
            .keys()
            .filter_map(|id| Some(setting(id)?.0.to_owned()))
            .collect();
        let mut shown = self.shown();
        shown.remember(&found);
        let wifi = wifi::page(&shown, &found, &extra);
        wifi.into_iter()
            .chain([shown.page(&found, &extra)])
            .collect()
    }

    fn work<F>(&self, key: &str, work: impl FnOnce(Connection) -> F + Send + 'static)
    where
        F: Future<Output = Option<String>> + Send,
    {
        self.shown().problems.remove(key);
        let (key, shown) = (key.to_owned(), self.shown.clone());
        bus::start(self.tell.clone(), async move {
            let problem = match bus::system().await {
                Ok(bus) => work(bus).await,
                Err(error) => Some(error),
            };
            if let Some(problem) = problem {
                let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                shown.problems.insert(key, problem);
            }
        });
    }

    fn turn_on(&self, uuid: &str, at: &str) {
        let (own, at) = (uuid.to_owned(), at.to_owned());
        self.work(uuid, async move |bus| {
            let found = match manager::read(&bus).await {
                Ok(found) => found,
                Err(error) => return Some(bus::words(&error)),
            };
            let profile = found.profile(&own)?;
            let card = found.cards.iter().find(|card| card.interface == at);
            let point = found
                .points
                .iter()
                .find(|point| Some(&point.ssid) == profile.ssid.as_ref());
            let card = card
                .map(|card| &card.path)
                .or(point.map(|point| &point.card));
            let point = point.map(|point| point.path.as_str());
            manager::connect(&bus, &profile.path, card.map(String::as_str), point).await
        });
    }

    pub fn run(&self, name: &str) -> Result<(), String> {
        let (what, rest) = split(name);
        match what {
            "open" => {
                let mut shown = self.shown();
                shown.open = (!shown.is_open(rest)).then(|| rest.to_owned());
                Ok(())
            }
            "on" => {
                let (uuid, at) = split(rest);
                self.turn_on(uuid, at);
                Ok(())
            }
            "off" => with(async |bus| manager::disconnect(&bus, rest).await),
            "forget" => {
                with(async |bus| manager::forget(&bus, rest).await)?;
                self.shown().open.take_if(|open| open == rest);
                Ok(())
            }
            "new" => {
                let add = async { manager::add_cable(&bus::system().await?).await };
                let uuid = bus::wait(add)?;
                self.shown().open = Some(uuid);
                Ok(())
            }
            "editor" => process::start(EDITOR),
            "scan" => with(async |bus| {
                let found = manager::read(&bus).await?;
                manager::scan(&bus, &found).await
            }),
            "hidden" => ask_shell(&["join"]),
            "join" => self.join(rest),
            _ => Err(format!("{name} is not known")),
        }
    }

    fn join(&self, code: &str) -> Result<(), String> {
        let ssid = wifi::decoded(code).ok_or("The name of the network cannot be read")?;
        let read = async {
            manager::read(&bus::system().await?)
                .await
                .map_err(|error| bus::words(&error))
        };
        let found = bus::wait(read)?;
        let point = found.points.into_iter().find(|point| point.ssid == ssid);
        let point = point.ok_or("The network was not found")?;
        if point.guard != manager::Guard::Open {
            return ask_shell(&["join", &String::from_utf8_lossy(&ssid)]);
        }
        self.work(code, async move |bus| {
            manager::connect_open(&bus, &point).await
        });
        Ok(())
    }

    pub fn apply(&self, changes: &Changes) -> Result<(), String> {
        let mut all: BTreeMap<&str, HashMap<&str, &Value>> = BTreeMap::new();
        for (id, value) in changes {
            if id == "wifi.on" {
                with(async |bus| manager::turn_wifi(&bus, *value == true).await)?;
            } else if let Some((uuid, key)) = setting(id) {
                all.entry(uuid).or_default().insert(key, value);
            }
        }
        for (uuid, changes) in &all {
            bus::wait(async { manager::save(&bus::system().await?, uuid, changes).await })?;
        }
        Ok(())
    }
}

fn setting(id: &str) -> Option<(&str, &str)> {
    let rest = id
        .strip_prefix("network.at.")
        .or_else(|| id.strip_prefix("wifi.at."))?;
    rest.split_once('.')
}

fn with(work: impl AsyncFnOnce(Connection) -> zbus::Result<()>) -> Result<(), String> {
    bus::wait(async {
        work(bus::system().await?)
            .await
            .map_err(|error| bus::words(&error))
    })
}

fn ask_shell(words: &[&str]) -> Result<(), String> {
    process::output("zestshell", words).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::manager::{Guard, Point};
    use super::*;
    use zestshell_settings_protocol::{Description, Kind as Type, PROTOCOL};

    fn found() -> Found {
        let profile = |uuid: &str, kind: Kind, ssid: Option<&str>| Profile {
            uuid: uuid.into(),
            name: uuid.into(),
            path: format!("/{uuid}"),
            kind,
            ssid: ssid.map(|ssid| ssid.as_bytes().to_vec()),
            ..Profile::default()
        };
        let card = |interface: &str, kind: Kind, fits: &[&str]| Card {
            interface: interface.into(),
            path: format!("/{interface}"),
            kind,
            state: 30,
            fits: fits.iter().map(ToString::to_string).collect(),
            ..Card::default()
        };
        let point = |ssid: &str, strength: u8| Point {
            ssid: ssid.into(),
            strength,
            guard: Guard::Password,
            ..Point::default()
        };
        Found {
            wifi_is_on: true,
            cards: vec![
                card("eth0", Kind::Cable, &["any", "desk"]),
                card("eth1", Kind::Cable, &["any"]),
                card("wlan0", Kind::Wifi, &["home"]),
            ],
            points: vec![point("New", 90), point("Home", 40), point("Home", 61)],
            profiles: vec![
                profile("any", Kind::Cable, None),
                profile("away", Kind::Cable, None),
                profile("cafe", Kind::Wifi, Some("Cafe")),
                profile("desk", Kind::Cable, None),
                profile("home", Kind::Wifi, Some("Home")),
                profile("work", Kind::Vpn, None),
            ],
            ..Found::default()
        }
    }

    fn all(shown: &Shown, found: &Found, extra: &[String]) -> Description {
        let wifi = wifi::page(shown, found, extra);
        let known = Description {
            protocol: PROTOCOL,
            pages: wifi.into_iter().chain([shown.page(found, extra)]).collect(),
            ..Description::default()
        };
        assert_eq!(known.mistakes(), Vec::<String>::new());
        known
    }

    fn buttons(known: &Description, id: &str) -> Vec<String> {
        let field = known.field(id).unwrap_or_else(|| panic!("{id}"));
        let Type::Buttons { buttons } = &field.kind else {
            panic!("{field:?}");
        };
        buttons.iter().map(|button| button.id.clone()).collect()
    }

    fn help(known: &Description, id: &str) -> String {
        known.field(id).unwrap().help.clone().unwrap()
    }

    #[test]
    fn every_connection_has_a_row_and_no_row_is_there_twice() {
        let mut found = found();
        let mut shown = Shown::default();
        let known = all(&shown, &found, &[]);
        let rows = ["network.row.", "wifi.near.", "wifi.saved."];
        for (_, field) in known.fields() {
            let is_row = rows.iter().any(|row| field.id.starts_with(row));
            assert_eq!(field.named, is_row, "{}", field.id);
        }
        let on = ["network.on.any.eth1", "network.open.any"];
        assert_eq!(buttons(&known, "network.row.any.eth1"), on);
        assert_eq!(buttons(&known, "network.row.away."), ["network.open.away"]);
        assert_eq!(buttons(&known, "network.row.work.")[0], "network.on.work.");
        let home = format!("wifi.near.{}", wifi::encoded(b"Home"));
        assert_eq!(buttons(&known, &home), ["wifi.on.home", "wifi.open.home"]);
        assert_eq!(help(&known, &home), "Saved · 65% · With a password");
        let new = wifi::encoded(b"New");
        let join = format!("wifi.join.{new}");
        let settings = format!("wifi.new.{new}");
        assert_eq!(
            buttons(&known, &format!("wifi.near.{new}")),
            [join, settings]
        );
        assert_eq!(buttons(&known, "wifi.saved.cafe"), ["wifi.open.cafe"]);

        for uuid in ["any", "away", "cafe", "home", "work"] {
            shown.open = Some(uuid.into());
            let known = all(&shown, &found, &[]);
            let own = |id: &str| id.contains(&format!(".at.{uuid}."));
            assert!(known.fields().any(|(_, field)| own(&field.id)), "{uuid}");
        }
        shown.open = None;
        let known = all(&shown, &found, &["away".into()]);
        assert!(known.field("network.at.away.v4-method").is_some());
        found.cards.retain(|card| card.kind != Kind::Wifi);
        assert_eq!(all(&shown, &found, &[]).pages.len(), 1);
    }

    #[test]
    fn rows_stay_in_their_place_when_a_connection_changes() {
        let mut found = found();
        let mut shown = Shown::default();
        let ids = |known: &Description| -> Vec<String> {
            known.fields().map(|(_, field)| field.id.clone()).collect()
        };
        let lines = |known: &Description| -> Vec<usize> {
            let groups = known.pages.iter().flat_map(|page| &page.groups);
            let notes = groups.map(|group| group.note.as_deref().unwrap_or_default());
            notes.map(|note| note.lines().count()).collect()
        };
        let before = all(&shown, &found, &[]);
        for link in [Link::Connecting, Link::On] {
            found.cards[0].state = if link == Link::On { 100 } else { 50 };
            found.cards[0].profile = Some("desk".into());
            found.cards[0].v4 = vec!["10.0.0.2/24".into(), "10.0.0.3/24".into()];
            for uuid in [3, 4] {
                found.profiles[uuid].link = link;
            }
            let after = all(&shown, &found, &[]);
            assert_eq!((ids(&after), lines(&after)), (ids(&before), lines(&before)));
            assert_eq!(
                buttons(&after, "network.row.desk.eth0")[0],
                "network.off.desk"
            );
        }
        assert!(details(&found.cards[0]).contains("IPv4: 10.0.0.2/24 (+1)"));
        shown
            .problems
            .insert("any".into(), "There is no cable".into());
        let known = all(&shown, &found, &[]);
        assert_eq!(ids(&known), ids(&before));
        assert_eq!(help(&known, "network.row.any.eth0"), "There is no cable");
    }

    #[test]
    fn networks_keep_their_place_when_others_come_or_are_saved() {
        let mut found = found();
        let mut shown = Shown::default();
        let order = |shown: &Shown, found: &Found| -> Vec<String> {
            let known = all(shown, found, &[]);
            let ids = known.fields().map(|(_, field)| field.id.clone());
            let ids = ids.filter_map(|id| wifi::decoded(id.strip_prefix("wifi.near.")?));
            ids.map(|ssid| String::from_utf8(ssid).unwrap()).collect()
        };
        assert_eq!(order(&shown, &found), ["Home", "New"]);
        shown.remember(&found);
        found.points.push(Point {
            ssid: "Bakery".into(),
            ..Point::default()
        });
        assert_eq!(order(&shown, &found), ["Home", "New", "Bakery"]);
        shown.remember(&found);
        found.profiles[2].ssid = Some("Bakery".into());
        assert_eq!(order(&shown, &found), ["Home", "New", "Bakery"]);
        assert_eq!(order(&Shown::default(), &found), ["Bakery", "Home", "New"]);
    }

    #[test]
    fn settings_of_connections_are_found_by_their_name() {
        assert_eq!(setting("network.at.u-1.v4-dns"), Some(("u-1", "v4-dns")));
        assert_eq!(setting("wifi.at.u-1.name"), Some(("u-1", "name")));
        assert_eq!(setting("wifi.on"), None);
        assert_eq!(setting("bluetooth.at.a.name"), None);
    }

    #[test]
    fn an_address_of_the_whole_network_is_shown_first() {
        let all = ["fe80::1/64".to_owned(), "2001:db8::1/64".to_owned()];
        assert_eq!(first(&all), "2001:db8::1/64 (+1)");
        assert_eq!(first(&all[..1]), "fe80::1/64");
        assert_eq!(first(&[]), NOTHING);
    }
}
