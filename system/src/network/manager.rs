use super::profile::{self, CABLE, Settings, WIRELESS};
use crate::bus::{Values, number, path, paths, proxy, tables, text, truth, values, words};
use serde_json::Value;
use std::collections::HashMap;
use std::net::Ipv6Addr;
use std::time::Duration;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant};

pub const NAME: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const V4: &str = "org.freedesktop.NetworkManager.IP4Config";
const V6: &str = "org.freedesktop.NetworkManager.IP6Config";
pub const CONNECTED: u32 = 100;
const ETHERNET: u32 = 1;
const WIRELESS_CARD: u32 = 2;
const PSK: u32 = 0x100;
const SAE: u32 = 0x400;
const PASSWORD: u32 = PSK | SAE;
const LOGIN: u32 = 0x200 | 0x2000;
const UNASKED: u32 = 0x800 | 0x1000;
const IS_CONNECTING: u32 = 1;
const IS_ON: u32 = 2;
const DNS_AS_TEXT: (u32, u32) = (1, 42);
const LOOK: Duration = Duration::from_millis(250);
const LOOKS: usize = 480;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Cable,
    Wifi,
    Vpn,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Off,
    Connecting,
    On,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Guard {
    #[default]
    Open,
    Password,
    Login,
}

#[derive(Debug, Default)]
pub struct Profile {
    pub path: String,
    pub uuid: String,
    pub name: String,
    pub kind: Kind,
    pub ssid: Option<Vec<u8>>,
    pub link: Link,
    pub is_own: bool,
    pub settings: Settings,
}

#[derive(Debug, Default)]
pub struct Card {
    pub path: String,
    pub interface: String,
    pub kind: Kind,
    pub state: u32,
    pub has_cable: bool,
    pub mac: String,
    pub driver: String,
    pub speed: u32,
    pub profile: Option<String>,
    pub fits: Vec<String>,
    pub v4: Vec<String>,
    pub v6: Vec<String>,
    pub gateways: Vec<String>,
    pub servers: Vec<String>,
    pub internet: u32,
    pub has_gateway: Option<bool>,
    pub has_dns: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Point {
    pub ssid: Vec<u8>,
    pub path: String,
    pub card: String,
    pub strength: u8,
    pub guard: Guard,
    pub only_sae: bool,
}

#[derive(Debug, Default)]
pub struct Found {
    pub wifi_is_on: bool,
    pub wifi_is_blocked: bool,
    pub cards: Vec<Card>,
    pub points: Vec<Point>,
    pub profiles: Vec<Profile>,
}

impl Found {
    pub fn profile(&self, uuid: &str) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.uuid == uuid)
    }

    pub fn known(&self, ssid: &[u8]) -> Option<&Profile> {
        let mut known = self
            .profiles
            .iter()
            .filter(|one| one.ssid.as_deref() == Some(ssid));
        let on = known.clone().find(|one| one.link != Link::Off);
        on.or_else(|| known.next())
    }
}

fn kind(name: &str) -> Option<Kind> {
    match name {
        CABLE => Some(Kind::Cable),
        WIRELESS => Some(Kind::Wifi),
        "vpn" | "wireguard" => Some(Kind::Vpn),
        _ => None,
    }
}

pub fn guard(flags: u32) -> Guard {
    if flags & PASSWORD != 0 {
        Guard::Password
    } else if flags & LOGIN != 0 {
        Guard::Login
    } else if flags == 0 || flags & UNASKED != 0 {
        Guard::Open
    } else {
        Guard::Password
    }
}

fn profile(path: String, settings: Settings) -> Option<Profile> {
    let connection = settings.get("connection")?;
    let wireless = settings.get(WIRELESS);
    if wireless.is_some_and(|wireless| text(wireless, "mode").as_deref() == Some("ap")) {
        return None;
    }
    let ssid = wireless.and_then(|wireless| wireless.get("ssid"));
    let permissions = connection.get("permissions").cloned();
    let permissions = permissions
        .map(Vec::<String>::try_from)
        .and_then(Result::ok);
    Some(Profile {
        path,
        uuid: text(connection, "uuid")?,
        name: text(connection, "id").unwrap_or_default(),
        kind: kind(&text(connection, "type")?)?,
        ssid: ssid.and_then(|ssid| Vec::<u8>::try_from(ssid.clone()).ok()),
        link: Link::Off,
        is_own: permissions.is_some_and(|permissions| !permissions.is_empty()),
        settings,
    })
}

async fn profiles(bus: &Connection) -> zbus::Result<Vec<Profile>> {
    let settings = proxy(bus, NAME, SETTINGS_PATH, SETTINGS).await?;
    let list: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
    let mut all = Vec::new();
    for path in list {
        let one = proxy(bus, NAME, path.as_str(), PROFILE).await?;
        if let Ok(settings) = one.call("GetSettings", &()).await {
            all.extend(profile(path.to_string(), settings));
        }
    }
    all.sort_by_key(|profile| (profile.name.to_lowercase(), profile.uuid.clone()));
    Ok(all)
}

async fn addresses(bus: &Connection, card: &mut Card, device: &Values) {
    for (key, interface) in [("Ip4Config", V4), ("Ip6Config", V6)] {
        let Some(at) = path(device, key) else {
            continue;
        };
        let Ok(config) = values(bus, NAME, &at, interface).await else {
            continue;
        };
        let address = |one: &Values| {
            let (address, length) = (text(one, "address")?, number(one, "prefix")?);
            Some(format!("{address}/{length}"))
        };
        let all = tables(&config, "AddressData");
        let all = all.iter().filter_map(address).collect();
        if interface == V4 {
            card.v4 = all;
            let servers = tables(&config, "NameserverData");
            card.servers
                .extend(servers.iter().filter_map(|one| text(one, "address")));
        } else {
            card.v6 = all;
            let servers = config
                .get("Nameservers")
                .cloned()
                .map(Vec::<Vec<u8>>::try_from);
            let servers = servers.and_then(Result::ok).unwrap_or_default().into_iter();
            let servers = servers.filter_map(|one| <[u8; 16]>::try_from(one).ok());
            card.servers
                .extend(servers.map(|one| Ipv6Addr::from(one).to_string()));
        }
        card.gateways
            .extend(text(&config, "Gateway").filter(|gateway| !gateway.is_empty()));
    }
}

async fn points(bus: &Connection, card: &str, wireless: &Values) -> Vec<Point> {
    let mut all: Vec<Point> = Vec::new();
    for path in paths(wireless, "AccessPoints") {
        let Ok(point) = values(bus, NAME, &path, POINT).await else {
            continue;
        };
        let ssid = point.get("Ssid").cloned().map(Vec::<u8>::try_from);
        let Some(ssid) = ssid.and_then(Result::ok).filter(|ssid| !ssid.is_empty()) else {
            continue;
        };
        let flags = |key| number(&point, key).unwrap_or(0);
        let flags = flags("RsnFlags") | flags("WpaFlags");
        let seen = Point {
            ssid,
            path,
            card: card.to_owned(),
            strength: point
                .get("Strength")
                .and_then(|it| it.downcast_ref().ok())
                .unwrap_or(0),
            guard: guard(flags),
            only_sae: flags & SAE != 0 && flags & PSK == 0,
        };
        match all.iter_mut().find(|point| point.ssid == seen.ssid) {
            Some(point) if point.strength < seen.strength => *point = seen,
            Some(_) => {}
            None => all.push(seen),
        }
    }
    all
}

pub async fn read(bus: &Connection) -> zbus::Result<Found> {
    let manager = values(bus, NAME, PATH, NAME).await?;
    let mut found = Found {
        wifi_is_on: truth(&manager, "WirelessEnabled").unwrap_or(false),
        wifi_is_blocked: truth(&manager, "WirelessHardwareEnabled") == Some(false),
        profiles: profiles(bus).await?,
        ..Found::default()
    };
    let is_checked = truth(&manager, "ConnectivityCheckEnabled").unwrap_or(false);
    let mut active = HashMap::new();
    for at in paths(&manager, "ActiveConnections") {
        let Ok(one) = values(bus, NAME, &at, ACTIVE).await else {
            continue;
        };
        let link = match number(&one, "State") {
            Some(IS_CONNECTING) => Link::Connecting,
            Some(IS_ON) => Link::On,
            _ => Link::Off,
        };
        let uuid = text(&one, "Uuid").unwrap_or_default();
        if let Some(profile) = found
            .profiles
            .iter_mut()
            .find(|profile| profile.uuid == uuid)
        {
            profile.link = link;
        }
        active.insert(at, uuid);
    }
    for at in paths(&manager, "Devices") {
        let Ok(device) = values(bus, NAME, &at, DEVICE).await else {
            continue;
        };
        let (kind, interface) = match number(&device, "DeviceType") {
            Some(ETHERNET) => (Kind::Cable, WIRED),
            Some(WIRELESS_CARD) => (Kind::Wifi, WIFI),
            _ => continue,
        };
        if truth(&device, "Real") == Some(false) {
            continue;
        }
        let own = values(bus, NAME, &at, interface).await.unwrap_or_default();
        let speed = match kind {
            Kind::Wifi => number(&own, "Bitrate").unwrap_or(0) / 1000,
            _ => number(&own, "Speed").unwrap_or(0),
        };
        let fits = paths(&device, "AvailableConnections");
        let fits = found
            .profiles
            .iter()
            .filter(|profile| fits.contains(&profile.path));
        let mut card = Card {
            interface: text(&device, "Interface").unwrap_or_default(),
            kind,
            state: number(&device, "State").unwrap_or(0),
            has_cable: truth(&own, "Carrier").unwrap_or(true),
            mac: text(&device, "HwAddress").unwrap_or_default(),
            driver: text(&device, "Driver").unwrap_or_default(),
            speed,
            internet: ["Ip4Connectivity", "Ip6Connectivity"]
                .into_iter()
                .filter_map(|key| number(&device, key).filter(|_| is_checked))
                .max()
                .unwrap_or(0),
            profile: path(&device, "ActiveConnection").and_then(|at| active.get(&at).cloned()),
            fits: fits.map(|profile| profile.uuid.clone()).collect(),
            ..Card::default()
        };
        addresses(bus, &mut card, &device).await;
        if kind == Kind::Wifi {
            found.points.extend(points(bus, &at, &own).await);
        }
        card.path = at;
        found.cards.push(card);
    }
    found
        .cards
        .sort_by(|one, other| one.interface.cmp(&other.interface));
    Ok(found)
}

pub async fn turn_wifi(bus: &Connection, is_on: bool) -> zbus::Result<()> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    Ok(manager.set_property("WirelessEnabled", is_on).await?)
}

pub async fn scan(bus: &Connection, found: &Found) -> zbus::Result<()> {
    for card in found.cards.iter().filter(|card| card.kind == Kind::Wifi) {
        let wireless = proxy(bus, NAME, &card.path, WIFI).await?;
        let options: HashMap<&str, Variant<'_>> = HashMap::new();
        let _: () = wireless.call("RequestScan", &(options,)).await?;
    }
    Ok(())
}

fn object(path: Option<&str>) -> zbus::Result<OwnedObjectPath> {
    OwnedObjectPath::try_from(path.unwrap_or("/").to_owned())
}

fn reason(number: u32) -> &'static str {
    match number {
        7..=10 => "The password is missing or not correct",
        5 | 15..=17 => "The network gives no address",
        11 => "The network does not answer",
        40 => "There is no cable",
        53 => "The network was not found",
        _ => "The connection failed",
    }
}

async fn watch(bus: &Connection, active: &str, card: Option<&str>) -> Option<String> {
    let mut last = 0;
    for _ in 0..LOOKS {
        if let Some(card) = card
            && let Ok(device) = proxy(bus, NAME, card, DEVICE).await
            && let Ok((_, why)) = device.get_property::<(u32, u32)>("StateReason").await
            && why != 0
        {
            last = why;
        }
        let state = match proxy(bus, NAME, active, ACTIVE).await {
            Ok(active) => active.get_property::<u32>("State").await.ok(),
            Err(_) => None,
        };
        match state {
            Some(IS_ON) => return None,
            Some(0 | IS_CONNECTING) => tokio::time::sleep(LOOK).await,
            _ => return Some(reason(last).into()),
        }
    }
    Some("The network does not answer".into())
}

pub async fn connect(
    bus: &Connection,
    profile: &str,
    card: Option<&str>,
    point: Option<&str>,
) -> Option<String> {
    let start = async || -> zbus::Result<OwnedObjectPath> {
        let manager = proxy(bus, NAME, PATH, NAME).await?;
        let words = (object(Some(profile))?, object(card)?, object(point)?);
        manager.call("ActivateConnection", &words).await
    };
    match start().await {
        Ok(active) => watch(bus, active.as_str(), card).await,
        Err(error) => Some(words(&error)),
    }
}

pub async fn connect_card(bus: &Connection, card: &str) -> Option<String> {
    let point = Point {
        card: card.to_owned(),
        path: "/".to_owned(),
        ..Point::default()
    };
    connect_new(bus, &point, &Settings::new()).await
}

pub async fn connect_new(bus: &Connection, point: &Point, settings: &Settings) -> Option<String> {
    let start = async || -> zbus::Result<(OwnedObjectPath, OwnedObjectPath)> {
        let manager = proxy(bus, NAME, PATH, NAME).await?;
        let words = (
            settings,
            object(Some(&point.card))?,
            object(Some(&point.path))?,
        );
        manager.call("AddAndActivateConnection", &words).await
    };
    let (added, active) = match start().await {
        Ok(started) => started,
        Err(error) => return Some(words(&error)),
    };
    let problem = watch(bus, active.as_str(), Some(&point.card)).await;
    if problem.is_some()
        && let Ok(profile) = proxy(bus, NAME, added.as_str(), PROFILE).await
    {
        let _: zbus::Result<()> = profile.call("Delete", &()).await;
    }
    problem
}

pub async fn disconnect(bus: &Connection, uuid: &str) -> zbus::Result<()> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    let known = values(bus, NAME, PATH, NAME).await?;
    for at in paths(&known, "ActiveConnections") {
        let one = values(bus, NAME, &at, ACTIVE).await.unwrap_or_default();
        if text(&one, "Uuid").as_deref() == Some(uuid) {
            let _: () = manager
                .call("DeactivateConnection", &(object(Some(&at))?,))
                .await?;
        }
    }
    Ok(())
}

async fn by_uuid(bus: &Connection, uuid: &str) -> zbus::Result<OwnedObjectPath> {
    let settings = proxy(bus, NAME, SETTINGS_PATH, SETTINGS).await?;
    settings.call("GetConnectionByUuid", &(uuid,)).await
}

pub async fn forget(bus: &Connection, uuid: &str) -> zbus::Result<()> {
    let at = by_uuid(bus, uuid).await?;
    proxy(bus, NAME, at.as_str(), PROFILE)
        .await?
        .call("Delete", &())
        .await
}

pub async fn add(bus: &Connection, all: &Settings) -> Result<(), String> {
    let add = async || -> zbus::Result<OwnedObjectPath> {
        let settings = proxy(bus, NAME, SETTINGS_PATH, SETTINGS).await?;
        settings.call("AddConnection", &(all,)).await
    };
    add().await.map(drop).map_err(|error| words(&error))
}

fn has_dns_as_text(version: &str) -> bool {
    let mut parts = version
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let version = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    version >= DNS_AS_TEXT
}

async fn reconnect(bus: &Connection, uuid: &str, profile: &str) -> zbus::Result<()> {
    let known = values(bus, NAME, PATH, NAME).await?;
    for at in paths(&known, "ActiveConnections") {
        let one = values(bus, NAME, &at, ACTIVE).await.unwrap_or_default();
        if text(&one, "Uuid").as_deref() != Some(uuid) || truth(&one, "Vpn") == Some(true) {
            continue;
        }
        for card in paths(&one, "Devices") {
            let device = proxy(bus, NAME, &card, DEVICE).await?;
            let words = (Settings::new(), 0_u64, 0_u32);
            let used: zbus::Result<()> = device.call("Reapply", &words).await;
            if used.is_err() {
                let manager = proxy(bus, NAME, PATH, NAME).await?;
                let words = (object(Some(profile))?, object(Some(&card))?, object(None)?);
                let _: OwnedObjectPath = manager.call("ActivateConnection", &words).await?;
            }
        }
    }
    Ok(())
}

pub async fn save(
    bus: &Connection,
    uuid: &str,
    changes: &HashMap<&str, &Value>,
) -> Result<(), String> {
    let told = |error: zbus::Error| words(&error);
    let version = values(bus, NAME, PATH, NAME).await.map_err(told)?;
    let has_new_keys = has_dns_as_text(&text(&version, "Version").unwrap_or_default());
    let at = by_uuid(bus, uuid).await.map_err(told)?;
    let one = proxy(bus, NAME, at.as_str(), PROFILE).await.map_err(told)?;
    let mut settings: HashMap<String, HashMap<String, OwnedVariant>> =
        one.call("GetSettings", &()).await.map_err(told)?;
    profile::change(&mut settings, changes, has_new_keys)?;
    let _: () = one.call("Update", &(&settings,)).await.map_err(told)?;
    if profile::needs_reconnect(changes) {
        reconnect(bus, uuid, at.as_str()).await.map_err(told)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use zbus::interface;

    const HOME: &str = "/profile/home";
    const NEW: &str = "/profile/new";
    const LINK: &str = "/active/1";
    const CARD: &str = "/card/1";

    fn at(path: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(path.to_owned()).unwrap()
    }

    fn owned(value: impl Into<Variant<'static>>) -> OwnedVariant {
        OwnedVariant::try_from(value.into()).unwrap()
    }

    #[derive(Default)]
    struct World {
        said: Vec<String>,
        saved: Option<Settings>,
        states: Vec<u32>,
        why: u32,
        reapplies: bool,
    }

    #[derive(Clone, Default)]
    struct Mock(Arc<Mutex<World>>);

    impl Mock {
        fn say(&self, words: String) {
            self.0.lock().unwrap().said.push(words);
        }

        fn said(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap().said)
        }

        fn will(&self, states: &[u32], why: u32) {
            let mut world = self.0.lock().unwrap();
            world.states = states.to_vec();
            world.why = why;
        }
    }

    struct Main(Mock);
    struct Store(Mock);
    struct Saved(Mock, &'static str);
    struct Active(Mock);
    struct Device(Mock);
    struct Wired;
    struct Config;

    #[interface(name = "org.freedesktop.NetworkManager")]
    impl Main {
        #[zbus(property)]
        fn version(&self) -> &str {
            "1.58.1"
        }

        #[zbus(property)]
        fn active_connections(&self) -> Vec<OwnedObjectPath> {
            vec![at(LINK)]
        }

        #[zbus(property)]
        fn devices(&self) -> Vec<OwnedObjectPath> {
            vec![at(CARD), at("/card/gone")]
        }

        #[zbus(property)]
        fn wireless_enabled(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn connectivity_check_enabled(&self) -> bool {
            true
        }

        fn activate_connection(
            &self,
            profile: OwnedObjectPath,
            card: OwnedObjectPath,
            point: OwnedObjectPath,
        ) -> OwnedObjectPath {
            self.0.say(format!("on {profile} {card} {point}"));
            at(LINK)
        }

        fn add_and_activate_connection(
            &self,
            _settings: Settings,
            card: OwnedObjectPath,
            point: OwnedObjectPath,
        ) -> (OwnedObjectPath, OwnedObjectPath) {
            self.0.say(format!("add {card} {point}"));
            (at(NEW), at(LINK))
        }

        fn deactivate_connection(&self, active: OwnedObjectPath) {
            self.0.say(format!("off {active}"));
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Settings")]
    impl Store {
        fn list_connections(&self) -> Vec<OwnedObjectPath> {
            vec![at(HOME)]
        }

        fn get_connection_by_uuid(&self, uuid: &str) -> zbus::fdo::Result<OwnedObjectPath> {
            let unknown = || zbus::fdo::Error::Failed("it is not there".into());
            (uuid == "u-1").then(|| at(HOME)).ok_or_else(unknown)
        }

        fn add_connection(&self, settings: Settings) -> OwnedObjectPath {
            let name = text(&settings["connection"], "id").unwrap();
            let is_auto = truth(&settings["connection"], "autoconnect");
            self.0.say(format!("new {name} {is_auto:?}"));
            at(NEW)
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
    impl Saved {
        fn get_settings(&self) -> Settings {
            let pairs = [("id", "Home"), ("uuid", "u-1"), ("type", CABLE)];
            let pairs = pairs.map(|(key, value)| (key.to_owned(), owned(value)));
            Settings::from([("connection".to_owned(), pairs.into_iter().collect())])
        }

        fn update(&self, settings: Settings) {
            self.0.0.lock().unwrap().saved = Some(settings);
            self.0.say("update".into());
        }

        fn delete(&self) {
            self.0.say(format!("delete {}", self.1));
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
    impl Active {
        #[zbus(property)]
        fn uuid(&self) -> &str {
            "u-1"
        }

        #[zbus(property)]
        fn devices(&self) -> Vec<OwnedObjectPath> {
            vec![at(CARD)]
        }

        #[zbus(property)]
        fn state(&self) -> u32 {
            let mut world = self.0.0.lock().unwrap();
            if world.states.len() > 1 {
                world.states.remove(0)
            } else {
                world.states.first().copied().unwrap_or(IS_ON)
            }
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Device")]
    impl Device {
        #[zbus(property)]
        fn device_type(&self) -> u32 {
            ETHERNET
        }

        #[zbus(property)]
        fn interface(&self) -> &str {
            "eth0"
        }

        #[zbus(property)]
        fn state(&self) -> u32 {
            100
        }

        #[zbus(property)]
        fn state_reason(&self) -> (u32, u32) {
            (100, self.0.0.lock().unwrap().why)
        }

        #[zbus(property)]
        fn active_connection(&self) -> OwnedObjectPath {
            at(LINK)
        }

        #[zbus(property)]
        fn available_connections(&self) -> Vec<OwnedObjectPath> {
            vec![at(HOME)]
        }

        #[zbus(property, name = "Ip4Connectivity")]
        fn internet(&self) -> u32 {
            4
        }

        #[zbus(property, name = "Ip4Config")]
        fn v4(&self) -> OwnedObjectPath {
            at("/v4")
        }

        fn reapply(
            &self,
            _settings: Settings,
            _version: u64,
            _flags: u32,
        ) -> zbus::fdo::Result<()> {
            self.0.say("reapply".into());
            let can = self.0.0.lock().unwrap().reapplies;
            can.then_some(())
                .ok_or_else(|| zbus::fdo::Error::Failed("cannot".into()))
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.Device.Wired")]
    impl Wired {
        #[zbus(property)]
        fn speed(&self) -> u32 {
            2500
        }

        #[zbus(property)]
        fn carrier(&self) -> bool {
            true
        }
    }

    #[interface(name = "org.freedesktop.NetworkManager.IP4Config")]
    impl Config {
        #[zbus(property)]
        fn address_data(&self) -> Vec<Values> {
            let address = ("address".to_owned(), owned("10.0.0.2"));
            vec![Values::from([
                address,
                ("prefix".to_owned(), owned(24_u32)),
            ])]
        }

        #[zbus(property)]
        fn nameserver_data(&self) -> Vec<Values> {
            vec![Values::from([("address".to_owned(), owned("10.0.0.1"))])]
        }

        #[zbus(property)]
        fn gateway(&self) -> &str {
            "10.0.0.1"
        }
    }

    async fn served(daemon: &Daemon) -> (Mock, Connection, Connection) {
        let (mock, server) = (Mock::default(), daemon.connect().await);
        let objects = server.object_server();
        objects.at(PATH, Main(mock.clone())).await.unwrap();
        objects
            .at(SETTINGS_PATH, Store(mock.clone()))
            .await
            .unwrap();
        objects.at(HOME, Saved(mock.clone(), HOME)).await.unwrap();
        objects.at(NEW, Saved(mock.clone(), NEW)).await.unwrap();
        objects.at(LINK, Active(mock.clone())).await.unwrap();
        objects.at(CARD, Device(mock.clone())).await.unwrap();
        objects.at(CARD, Wired).await.unwrap();
        objects.at("/v4", Config).await.unwrap();
        server.request_name(NAME).await.unwrap();
        (mock, server, daemon.connect().await)
    }

    #[tokio::test]
    async fn cards_and_connections_are_read() {
        let daemon = Daemon::new();
        let (_mock, _server, bus) = served(&daemon).await;
        let found = read(&bus).await.unwrap();
        assert!(found.wifi_is_on && !found.wifi_is_blocked);
        let [card] = found.cards.as_slice() else {
            panic!("{:?}", found.cards);
        };
        assert_eq!(
            (card.interface.as_str(), card.speed, card.state),
            ("eth0", 2500, 100)
        );
        assert_eq!(card.internet, 4);
        assert_eq!(card.profile.as_deref(), Some("u-1"));
        assert_eq!(card.fits, ["u-1"]);
        assert_eq!(card.v4, ["10.0.0.2/24"]);
        assert_eq!(
            (&card.gateways, &card.servers),
            (&vec!["10.0.0.1".into()], &vec!["10.0.0.1".into()])
        );
        let home = found.profile("u-1").unwrap();
        assert_eq!(
            (home.name.as_str(), home.link, home.is_own),
            ("Home", Link::On, false)
        );
    }

    #[tokio::test]
    async fn settings_are_saved_and_used_at_once() {
        let daemon = Daemon::new();
        let (mock, _server, bus) = served(&daemon).await;
        let (name, server, wrong) = (json!("Office"), json!("9.9.9.9"), json!("nine"));
        save(&bus, "u-1", &HashMap::from([("name", &name)]))
            .await
            .unwrap();
        assert_eq!(mock.said(), ["update"]);
        let changes = HashMap::from([("v4-dns", &server)]);
        save(&bus, "u-1", &changes).await.unwrap();
        let again = format!("on {HOME} {CARD} /");
        assert_eq!(mock.said(), ["update", "reapply", &again]);
        mock.0.lock().unwrap().reapplies = true;
        save(&bus, "u-1", &changes).await.unwrap();
        assert_eq!(mock.said(), ["update", "reapply"]);
        let saved = mock.0.lock().unwrap().saved.take().unwrap();
        assert_eq!(text(&saved["connection"], "uuid").as_deref(), Some("u-1"));
        assert!(saved["ipv4"].contains_key("dns-data"));
        assert!(
            save(&bus, "u-1", &HashMap::from([("v4-dns", &wrong)]))
                .await
                .is_err()
        );
        assert_eq!(
            save(&bus, "u-2", &changes).await.unwrap_err(),
            "it is not there"
        );
        assert_eq!(mock.said(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_connection_tells_why_it_failed() {
        let daemon = Daemon::new();
        let (mock, _server, bus) = served(&daemon).await;
        mock.will(&[IS_CONNECTING, IS_ON], 0);
        assert_eq!(connect(&bus, HOME, Some(CARD), None).await, None);
        assert_eq!(mock.said(), [format!("on {HOME} {CARD} /")]);
        mock.will(&[IS_CONNECTING, 4], 7);
        let problem = connect(&bus, HOME, Some(CARD), None).await;
        assert_eq!(
            problem.as_deref(),
            Some("The password is missing or not correct")
        );
        mock.said();
        let point = Point {
            path: "/point/1".into(),
            card: CARD.into(),
            ..Point::default()
        };
        mock.will(&[IS_ON], 0);
        let none = Settings::new();
        assert_eq!(connect_new(&bus, &point, &none).await, None);
        assert_eq!(mock.said(), [format!("add {CARD} /point/1")]);
        mock.will(&[4], 53);
        assert!(connect_new(&bus, &point, &none).await.is_some());
        assert_eq!(mock.said().last().unwrap(), &format!("delete {NEW}"));
        mock.will(&[IS_ON], 0);
        assert_eq!(connect_card(&bus, CARD).await, None);
        assert_eq!(mock.said(), [format!("add {CARD} /")]);
    }

    #[tokio::test]
    async fn connections_are_added_turned_off_and_deleted() {
        let daemon = Daemon::new();
        let (mock, _server, bus) = served(&daemon).await;
        disconnect(&bus, "u-2").await.unwrap();
        disconnect(&bus, "u-1").await.unwrap();
        forget(&bus, "u-1").await.unwrap();
        let cable = profile::cable("Workshop", "u-9").unwrap();
        add(&bus, &cable).await.unwrap();
        let new = "new Workshop Some(false)";
        assert_eq!(
            mock.said(),
            [&format!("off {LINK}"), &format!("delete {HOME}"), new]
        );
    }

    #[test]
    fn networks_tell_how_they_are_guarded() {
        assert_eq!(guard(0), Guard::Open);
        assert_eq!(guard(UNASKED), Guard::Open);
        assert_eq!(guard(0x100 | 0x88), Guard::Password);
        assert_eq!(guard(0x400), Guard::Password);
        assert_eq!(guard(0x200), Guard::Login);
        assert_eq!(guard(0x300), Guard::Password);
    }

    #[test]
    fn old_versions_get_dns_servers_as_numbers() {
        assert!(has_dns_as_text("1.58.1") && has_dns_as_text("1.42.0") && has_dns_as_text("2.0"));
        assert!(!has_dns_as_text("1.36.6") && !has_dns_as_text(""));
    }
}
