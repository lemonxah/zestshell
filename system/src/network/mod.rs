mod manager;
mod profile;
mod way;
mod wifi;
mod wireguard;

use crate::bus;
use manager::{Card, Found, Guard, Kind, Link, Point, Profile};
use profile::Settings;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use wireguard::Tunnel;
use zbus::Connection;
use zestshell_common::{files, process};
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Button, Changes, Field, Group, Input, Item, Page, Tab, Typed};

const EDITOR: &str = "nm-connection-editor";
const NOTHING: &str = "–";
const FILE: &str = "network.add.file";
const TUNNEL: &str = "network.add.wireguard";
const PROFILE: &str = "network.add.cable";
const ENDINGS: [&str; 2] = ["conf", "ovpn"];
const USB: [&str; 4] = ["cdc_ncm", "cdc_ether", "rndis_host", "ipheth"];
const READY: u32 = 30;
const CONNECTING: u32 = 40;

#[derive(Default)]
struct Shown {
    problems: BTreeMap<String, String>,
    busy: BTreeSet<String>,
    hidden: Option<String>,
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

fn is_usb(card: &Card) -> bool {
    card.interface.starts_with("usb") || USB.contains(&card.driver.as_str())
}

fn joined(parts: &[&str]) -> String {
    let parts = parts.iter().filter(|part| !part.is_empty());
    parts.copied().collect::<Vec<_>>().join(" · ")
}

fn addresses(key: &str, card: Option<&Card>) -> Group {
    let is_local = |address: &String| address.starts_with("fe80:");
    let mut fields = Vec::new();
    let mut add = |part: &str, label: &str, all: &[String]| {
        let (near, far): (Vec<_>, Vec<_>) = all.iter().partition(|one| is_local(one));
        let mut all: Vec<&str> = far.into_iter().chain(near).map(String::as_str).collect();
        if all.is_empty() {
            all.push("");
        }
        fields.extend(all.into_iter().enumerate().map(|(at, value)| {
            let id = format!("network.fact.{key}.{part}.{at}");
            let help = if is_local(&value.to_owned()) {
                "This network only"
            } else {
                ""
            };
            Field::fact(&id, label, value).help(help)
        }));
    };
    let all = |list: fn(&Card) -> &Vec<String>| card.map(list).map_or(&[][..], Vec::as_slice);
    add("v4", "IPv4", all(|card| &card.v4));
    add("gateway", "Gateway", all(|card| &card.gateways));
    add("dns", "DNS", all(|card| &card.servers));
    add("v6", "IPv6", all(|card| &card.v6));
    Group::new("Addresses", fields)
}

fn hardware(key: &str, card: &Card) -> Group {
    let speed = match card.speed {
        0 => String::new(),
        speed => format!("{speed} Mbit/s"),
    };
    let facts = [
        ("device", "Device", &card.interface),
        ("mac", "MAC address", &card.mac),
        ("driver", "Driver", &card.driver),
        ("speed", "Speed", &speed),
    ];
    let facts = facts.map(|(part, label, value)| {
        Field::fact(&format!("network.fact.{key}.{part}"), label, value)
    });
    Group::new("Hardware", facts.into())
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

    fn link(part: &str, at: &str, profile: &Profile) -> Button {
        let uuid = &profile.uuid;
        match profile.link {
            Link::Off => Button::new(format!("{part}.on.{uuid}{at}"), "Connect").or("Disconnect"),
            _ => Button::new(format!("{part}.off.{uuid}"), "Disconnect").or("Connect"),
        }
    }

    fn cable(&self, profile: &Profile, found: &Found) -> Item {
        let uuid = &profile.uuid;
        let fits = |card: &&Card| card.kind == Kind::Cable && card.fits.contains(uuid);
        let used = |card: &&Card| card.profile.as_ref() == Some(uuid);
        let cards: Vec<&Card> = found.cards.iter().filter(fits).collect();
        let used = found.cards.iter().find(used);
        let card = used.or_else(|| cards.first().copied());
        let is_on = profile.link == Link::On;
        let mut groups: Vec<Group> = card.map(|card| hardware(uuid, card)).into_iter().collect();
        if cards.len() > 1 {
            let rows = cards.iter().map(|card| {
                let name = &card.interface;
                let is_here = card.profile.as_ref() == Some(uuid);
                let button = if is_here {
                    Button::new(format!("network.off.{uuid}"), "Disconnect").or("Connect")
                } else {
                    Button::new(format!("network.on.{uuid}.{name}"), "Connect").or("Disconnect")
                };
                Field::buttons(&format!("network.row.{uuid}.{name}"), name, vec![button])
                    .named()
                    .help(state(card))
            });
            groups.push(Group::new("Network cards", rows.collect()));
        }
        groups.push(addresses(uuid, card.filter(|_| is_on)));
        let mut tabs = vec![Tab::new("Overview", groups)];
        tabs.extend(profile::tabs("network", profile));
        let kind = "Cable";
        let (state, at) = match card {
            Some(card) => (self.state(profile), card.interface.as_str()),
            None => ("Its card is not there or not ready.", ""),
        };
        let short = match (card, profile.link) {
            (None, _) => "Not ready",
            (_, Link::Off) => "Not connected",
            _ => state,
        };
        let button = Self::link("network", &format!(".{at}"), profile);
        Item {
            on: is_on,
            buttons: vec![button.only_if(card.is_some())],
            steps: way::steps(card, is_on),
            ..Item::new(format!("network.{uuid}"), &profile.name, tabs)
                .named()
                .sign(if card.is_some_and(is_usb) {
                    "usb"
                } else {
                    "cable"
                })
                .state(joined(&[kind, short]))
                .about(joined(&[kind, at, state]))
        }
    }

    fn card(&self, card: &Card) -> Item {
        let name = &card.interface;
        let key = format!("card-{name}");
        let known = state(card);
        let state = match self.problems.get(name) {
            Some(problem) if card.state < CONNECTING => problem,
            _ => known,
        };
        let (title, sign) = if is_usb(card) {
            ("USB network", "usb")
        } else {
            ("Cable", "cable")
        };
        let groups = vec![hardware(&key, card), addresses(&key, Some(card))];
        let button = Button::new(format!("network.start.{name}"), "Connect").or("Disconnect");
        Item {
            buttons: vec![button.only_if(card.state == READY)],
            steps: way::steps(Some(card), false),
            ..Item::new(
                format!("network.{key}"),
                title,
                vec![Tab::new("Overview", groups)],
            )
            .sign(sign)
            .state(joined(&[name, known]))
            .about(joined(&[name, state]))
        }
    }

    fn vpn(&self, profile: &Profile) -> Item {
        let mut tabs = profile::tabs("network", profile);
        tabs.rotate_right(1);
        let short = match profile.link {
            Link::Off => "Not connected",
            _ => self.state(profile),
        };
        Item {
            on: profile.link == Link::On,
            buttons: vec![Self::link("network", ".", profile)],
            ..Item::new(format!("network.{}", profile.uuid), &profile.name, tabs)
                .named()
                .sign("lock-keyhole")
                .state(joined(&["VPN", short]))
                .about(joined(&["VPN", self.state(profile)]))
        }
    }

    fn page(&self, found: &Found) -> Page {
        let of = |kind: Kind| found.profiles.iter().filter(move |one| one.kind == kind);
        let is_free = |card: &&Card| {
            let is_fit = |profile: &Profile| {
                card.fits.contains(&profile.uuid) || card.profile.as_ref() == Some(&profile.uuid)
            };
            card.kind == Kind::Cable && !of(Kind::Cable).any(is_fit)
        };
        let mut items: Vec<Item> = of(Kind::Cable).map(|one| self.cable(one, found)).collect();
        items.extend(
            found
                .cards
                .iter()
                .filter(is_free)
                .map(|card| self.card(card)),
        );
        items.extend(wifi::items(self, found));
        items.extend(of(Kind::Vpn).map(|profile| self.vpn(profile)));
        items.push(self.adding(found));
        Page {
            items,
            ..Page::new("Network", Vec::new())
        }
    }
}

impl Shown {
    fn adding(&self, found: &Found) -> Item {
        let endings = ENDINGS.map(str::to_owned).into();
        let file = Input::new("file", "File", Typed::File { endings }).least(1);
        let choose = Button::new("network.choose", "Choose a file").sends();
        let input = |id, label: &str| Input::new(id, label, Typed::Text);
        let secret = |id, label: &str| Input::new(id, label, Typed::Secret);
        let typed = vec![
            input("name", "Name").least(1),
            input("server", "Server")
                .least(1)
                .help("Such as vpn.example.org:51820"),
            input("public", "Public key of the server").least(1),
            secret("private", "Your private key").least(1),
            input("address", "Your address")
                .least(1)
                .help("Such as 10.8.0.2/24"),
            input("dns", "DNS servers").help("Empty uses those of the network."),
            input("networks", "Networks behind it").value("0.0.0.0/0, ::/0"),
            secret("shared", "Shared key").help("Only when the server has one."),
        ];
        let has_editor = files::has_program(EDITOR);
        let other = if has_editor {
            "The editor has other kinds of VPN."
        } else {
            "Install nm-connection-editor for other kinds of VPN."
        };
        let add = |id: &str| Button::new(id, "Add").sends();
        let editor = Button::new("network.editor", "Open the editor").only_if(has_editor);
        let mut ways = vec![
            Field::form(
                FILE,
                "Import a VPN file",
                "download",
                vec![file],
                vec![choose],
            )
            .help("WireGuard .conf or OpenVPN .ovpn. Most providers give you one.")
            .telling("It is added without connecting.", None),
            Field::form(
                TUNNEL,
                "Set up a VPN by hand",
                "shield",
                typed,
                vec![add("network.tunnel"), editor],
            )
            .help("WireGuard. Type the server and keys yourself.")
            .telling(other, None),
            Field::form(
                PROFILE,
                "Another profile for a cable",
                "cable",
                vec![input("name", "Name").least(1)],
                vec![add("network.profile")],
            )
            .help("For example with a fixed address for one place."),
        ];
        if found.cards.iter().any(|card| card.kind == Kind::Wifi) {
            ways.push(wifi::joining(self, found.wifi_is_on));
        }
        let tabs = vec![Tab::new("Add", vec![Group::new("", ways)])];
        Item {
            adds: true,
            ..Item::new("network.add", "Add VPN or profile", tabs)
                .sign("plus")
                .about("What do you want to set up?")
        }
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

    pub fn page(&self) -> Option<Page> {
        let mut found = look().ok()?;
        way::look(&mut found);
        let mut shown = self.shown();
        shown.remember(&found);
        Some(shown.page(&found))
    }

    fn work<F>(&self, key: &str, work: impl FnOnce(Connection) -> F + Send + 'static)
    where
        F: Future<Output = Option<String>> + Send,
    {
        let mut shown = self.shown();
        shown.problems.remove(key);
        shown.busy.insert(key.to_owned());
        drop(shown);
        let (key, shown) = (key.to_owned(), self.shown.clone());
        bus::start(self.tell.clone(), async move {
            let problem = match bus::system().await {
                Ok(bus) => work(bus).await,
                Err(error) => Some(error),
            };
            let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
            shown.busy.remove(&key);
            if let Some(problem) = problem {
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

    fn start_card(&self, name: &str) {
        let own = name.to_owned();
        self.work(name, async move |bus| {
            let found = match manager::read(&bus).await {
                Ok(found) => found,
                Err(error) => return Some(bus::words(&error)),
            };
            let card = found.cards.iter().find(|card| card.interface == own)?;
            manager::connect_card(&bus, &card.path).await
        });
    }

    pub fn run(&self, name: &str) -> Result<(), String> {
        let (what, rest) = split(name);
        match what {
            "on" => {
                let (uuid, at) = split(rest);
                self.turn_on(uuid, at);
                Ok(())
            }
            "off" => with(async |bus| manager::disconnect(&bus, rest).await),
            "start" => {
                self.start_card(rest);
                Ok(())
            }
            "forget" => with(async |bus| manager::forget(&bus, rest).await),
            "editor" => process::start(EDITOR),
            "scan" => with(async |bus| {
                let found = manager::read(&bus).await?;
                manager::scan(&bus, &found).await
            }),
            "hidden" => ask_shell(&["join"]),
            "join" => self.join(rest, None),
            _ => Err(format!("{name} is not known")),
        }
    }

    fn join(&self, code: &str, words: Option<&str>) -> Result<(), String> {
        let ssid = wifi::decoded(code).ok_or("The name of the network cannot be read")?;
        let point = look()?.points.into_iter().find(|point| point.ssid == ssid);
        let point = point.ok_or("The network was not found")?;
        let settings = match (point.guard, words) {
            (Guard::Open, _) => Settings::new(),
            (Guard::Password, Some(words)) => profile::password(words, point.only_sae)?,
            _ => return ask_shell(&["join", &String::from_utf8_lossy(&ssid)]),
        };
        self.work(code, async move |bus| {
            manager::connect_new(&bus, &point, &settings).await
        });
        Ok(())
    }

    fn join_hidden(&self, name: &str, words: Option<&str>) -> Result<(), String> {
        let settings = profile::hidden(name, words)?;
        let mut cards = look()?.cards.into_iter();
        let card = cards.find(|card| card.kind == Kind::Wifi);
        let point = Point {
            card: card.ok_or("There is no Wi-Fi card")?.path,
            path: "/".into(),
            ..Point::default()
        };
        let code = wifi::encoded(name.as_bytes());
        self.shown().hidden = Some(code.clone());
        self.work(&code, async move |bus| {
            manager::connect_new(&bus, &point, &settings).await
        });
        Ok(())
    }

    fn sent(&self, id: &str, words: &Value) -> Result<(), String> {
        let word = |id: &str| words[id].as_str().unwrap_or_default().to_owned();
        match id {
            FILE => import(Path::new(&word("file"))),
            TUNNEL => add_tunnel(&wireguard::by_hand(&word), word("name").trim()),
            PROFILE => add(&profile::cable(word("name").trim(), &uuid()?)?),
            wifi::HIDDEN => {
                let password = word("password");
                let password = (word("security") != "open").then_some(password.as_str());
                self.join_hidden(&word("name"), password)
            }
            _ => match id.strip_prefix("wifi.near.") {
                Some(code) => self.join(code, Some(&word("password"))),
                None => Err(format!("{id} is not known")),
            },
        }
    }

    pub fn apply(&self, changes: &Changes) -> Result<(), String> {
        let mut all: BTreeMap<&str, HashMap<&str, &Value>> = BTreeMap::new();
        for (id, value) in changes {
            if id == wifi::SWITCH {
                with(async |bus| manager::turn_wifi(&bus, *value == true).await)?;
            } else if value.is_object() && is_own(id) {
                self.sent(id, value)?;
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

fn is_own(id: &str) -> bool {
    id.starts_with("network.") || id.starts_with("wifi.")
}

fn look() -> Result<Found, String> {
    bus::wait(async {
        let read = manager::read(&bus::system().await?).await;
        read.map_err(|error| bus::words(&error))
    })
}

fn uuid() -> Result<String, String> {
    let uuid = std::fs::read_to_string("/proc/sys/kernel/random/uuid");
    uuid.map(|uuid| uuid.trim().to_owned())
        .map_err(|error| error.to_string())
}

fn add(settings: &Settings) -> Result<(), String> {
    bus::wait(async { manager::add(&bus::system().await?, settings).await })
}

fn add_tunnel(tunnel: &Tunnel, name: &str) -> Result<(), String> {
    let found = look()?;
    let known = found.profiles.iter().filter_map(|profile| {
        let connection = profile.settings.get("connection")?;
        bus::text(connection, "interface-name")
    });
    let cards = found.cards.iter().map(|card| card.interface.clone());
    let used: Vec<String> = known.chain(cards).collect();
    let interface = wireguard::interface(name, &used);
    add(&tunnel.settings(name, &interface, &uuid()?)?)
}

fn import(file: &Path) -> Result<(), String> {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let text = std::fs::read_to_string(file);
    let text = text.map_err(|error| format!("{}: {error}", file.display()))?;
    if text.to_lowercase().contains("[interface]") {
        return add_tunnel(&Tunnel::read(&text)?, &name);
    }
    let path = file.to_string_lossy();
    let words = ["connection", "import", "type", "openvpn", "file", &path];
    process::output("nmcli", &words).map(|_| ())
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
    use super::*;
    use serde_json::json;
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
                card("eth2", Kind::Cable, &[]),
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

    fn all(shown: &Shown, found: &Found) -> Description {
        let known = Description {
            protocol: PROTOCOL,
            pages: vec![shown.page(found)],
            ..Description::default()
        };
        assert_eq!(known.mistakes(), Vec::<String>::new());
        known
    }

    fn item<'a>(known: &'a Description, id: &str) -> &'a Item {
        let item = known.pages[0].item(id);
        item.unwrap_or_else(|| panic!("{id} is not there"))
    }

    fn ids(buttons: &[Button]) -> Vec<&str> {
        buttons.iter().map(|button| button.id.as_str()).collect()
    }

    fn buttons<'a>(known: &'a Description, id: &str) -> Vec<&'a str> {
        let field = known.field(id).unwrap_or_else(|| panic!("{id}"));
        let (Type::Buttons { buttons } | Type::Form { buttons, .. }) = &field.kind else {
            panic!("{field:?}");
        };
        ids(buttons)
    }

    fn told(known: &Description, id: &str) -> (Option<String>, Option<String>) {
        match &known.field(id).unwrap().kind {
            Type::Form { note, problem, .. } => (note.clone(), problem.clone()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_connection_is_an_item_with_its_settings() {
        let mut found = found();
        let shown = Shown::default();
        let known = all(&shown, &found);
        let items = known.pages[0].items.iter();
        let listed: Vec<&str> = items
            .filter(|item| item.within.is_none())
            .map(|item| item.id.as_str())
            .collect();
        let wanted = ["any", "away", "desk", "card-eth2"];
        let wanted = wanted.map(|id| format!("network.{id}"));
        assert_eq!(listed[..4], wanted);
        assert_eq!(listed[4..], ["wifi", "network.work", "network.add"]);
        for uuid in ["any", "away", "desk", "work"] {
            let item = item(&known, &format!("network.{uuid}"));
            assert!(item.named && item.holds(&format!("network.at.{uuid}.v4-method")));
        }
        for uuid in ["cafe", "home"] {
            let item = item(&known, &format!("wifi.{uuid}"));
            assert_eq!(item.within.as_deref(), Some("wifi"));
            assert!(item.holds(&format!("wifi.at.{uuid}.v4-method")));
        }
        assert_eq!(
            ids(&item(&known, "network.any").buttons),
            ["network.on.any.eth0"]
        );
        let row = "network.row.any.eth1";
        assert_eq!(buttons(&known, row), ["network.on.any.eth1"]);
        assert!(known.field("network.row.desk.eth0").is_none());
        let away = item(&known, "network.away");
        assert!(away.buttons[0].disabled);
        assert_eq!(away.state.as_deref(), Some("Cable · Not ready"));
        assert_eq!(
            ids(&item(&known, "network.work").buttons),
            ["network.on.work."]
        );
        let free = item(&known, "network.card-eth2");
        assert_eq!(ids(&free.buttons), ["network.start.eth2"]);

        let home = format!("wifi.near.{}", wifi::encoded(b"Home"));
        assert_eq!(buttons(&known, &home), ["wifi.on.home", "wifi.open.home"]);
        assert_eq!(told(&known, &home).0.as_deref(), Some("Saved"));
        let new = wifi::encoded(b"New");
        let near = format!("wifi.near.{new}");
        assert_eq!(buttons(&known, &near), [format!("wifi.join.{new}")]);
        let field = known.field(&near).unwrap();
        assert!(field.accepts(&json!({"password": "long enough"})));
        assert!(!field.accepts(&json!({"password": "short"})));
        let cafe = "wifi.saved.cafe";
        assert_eq!(buttons(&known, cafe), ["wifi.on.cafe", "wifi.open.cafe"]);
        assert_eq!(told(&known, cafe).0.as_deref(), Some("Not in range"));
        for (id, words, fits) in [
            (wifi::HIDDEN, json!({"name": "A", "security": "open"}), true),
            (
                wifi::HIDDEN,
                json!({"name": "A", "security": "password"}),
                false,
            ),
            (FILE, json!({"file": "/a.conf"}), true),
            (PROFILE, json!({"name": ""}), false),
        ] {
            assert_eq!(known.field(id).unwrap().accepts(&words), fits, "{id}");
        }
        found.cards.retain(|card| card.kind != Kind::Wifi);
        assert!(all(&shown, &found).pages[0].item("wifi").is_none());
    }

    #[test]
    fn a_network_stays_in_its_place_while_it_is_joined() {
        let mut found = found();
        let mut shown = Shown::default();
        let order = |known: &Description| -> Vec<String> {
            known.fields().map(|(_, field)| field.id.clone()).collect()
        };
        let before = order(&all(&shown, &found));
        let code = wifi::encoded(b"New");
        let near = format!("wifi.near.{code}");
        shown.busy.insert(code.clone());
        found.profiles.push(Profile {
            uuid: "joining".into(),
            name: "New".into(),
            kind: Kind::Wifi,
            ssid: Some(b"New".to_vec()),
            link: Link::Connecting,
            ..Profile::default()
        });
        let known = all(&shown, &found);
        assert_eq!(order(&known), before);
        assert_eq!(told(&known, &near).0.as_deref(), Some("Connecting"));
        shown.busy.clear();
        let joined = all(&shown, &found);
        assert_eq!(buttons(&joined, &near)[0], "wifi.off.joining");
        assert!(joined.pages[0].item("wifi.joining").is_some());
        found.profiles.pop();
        shown.problems.insert(code, "It was wrong".into());
        let failed = all(&shown, &found);
        assert_eq!(order(&failed), before);
        let wanted = (Some("Did not connect".into()), Some("It was wrong".into()));
        assert_eq!(told(&failed, &near), wanted);
    }

    #[test]
    fn nothing_moves_when_a_connection_changes() {
        let mut found = found();
        let mut shown = Shown::default();
        let places = |known: &Description| -> Vec<String> {
            let items = known.pages[0].items.iter();
            let items = items.map(|item| {
                let counts = (item.buttons.len(), item.steps.len(), item.tabs.len());
                format!("{} {counts:?}", item.id)
            });
            let fields = known.fields().map(|(_, field)| field.id.clone());
            items.chain(fields).collect()
        };
        let before = places(&all(&shown, &found));
        for link in [Link::Connecting, Link::On] {
            let is_on = link == Link::On;
            found.cards[0].state = if is_on { manager::CONNECTED } else { 50 };
            found.cards[0].profile = Some("desk".into());
            found.cards[0].v4 = vec!["10.0.0.2/24".into()];
            for uuid in [3, 4] {
                found.profiles[uuid].link = link;
            }
            let known = all(&shown, &found);
            assert_eq!(places(&known), before);
            let desk = item(&known, "network.desk");
            assert_eq!(ids(&desk.buttons), ["network.off.desk"]);
            assert_eq!(desk.on, is_on);
            let address = known.field("network.fact.desk.v4.0").unwrap();
            assert_eq!(address.value, if is_on { "10.0.0.2/24" } else { "" });
        }
        let problem = "There is no cable";
        shown.problems.insert("any".into(), problem.into());
        shown.problems.insert("eth2".into(), problem.into());
        let known = all(&shown, &found);
        assert_eq!(places(&known), before);
        for (id, start) in [("any", "Cable · eth0"), ("card-eth2", "eth2")] {
            let about = &item(&known, &format!("network.{id}")).about;
            assert_eq!(*about, Some(format!("{start} · {problem}")));
        }
    }

    #[test]
    fn networks_keep_their_place_when_others_come_or_are_saved() {
        let mut found = found();
        let mut shown = Shown::default();
        let order = |shown: &Shown, found: &Found| -> Vec<String> {
            let known = all(shown, found);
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
        assert_eq!(order(&shown, &found), ["Home", "Bakery", "New"]);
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
        let card = Card {
            v6: vec!["fe80::1/64".into(), "2001:db8::1/64".into()],
            ..Card::default()
        };
        let group = addresses("a", Some(&card));
        let values = group.fields.iter().map(|field| field.value.as_str());
        let values: Vec<&str> = values.map(Option::unwrap).collect();
        assert_eq!(values, ["", "", "", "2001:db8::1/64", "fe80::1/64"]);
        assert_eq!(group.fields[3].help, None);
        assert_eq!(group.fields[4].help.as_deref(), Some("This network only"));
    }

    #[test]
    fn a_card_on_usb_is_known() {
        let card = |interface: &str, driver: &str| Card {
            interface: interface.into(),
            driver: driver.into(),
            ..Card::default()
        };
        assert!(is_usb(&card("usb0", "cdc_ncm")) && is_usb(&card("enp0s20", "cdc_ncm")));
        assert!(!is_usb(&card("enp9s0", "r8169")));
    }
}
