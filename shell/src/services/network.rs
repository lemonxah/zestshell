use super::power::proxy;
use super::{AGAIN, Event, SOON, Tell, is_change, until};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::num::NonZero;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::Instant;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

const NAME: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ETHERNET: u32 = 1;
const WIFI: u32 = 2;
const CONNECTED: u32 = 100;
const PSK: u32 = 0x100;
const SAE: u32 = 0x400;
const TOGETHER: Duration = Duration::from_millis(250);

type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Point {
    pub name: String,
    pub strength: u8,
    pub is_secure: bool,
    pub is_active: bool,
    pub is_known: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Network {
    pub is_there: bool,
    pub wired: Option<String>,
    pub wifi: Option<Point>,
    pub has_wifi: bool,
    pub wifi_is_on: bool,
    pub is_connecting: bool,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Wifi(bool),
    Scan,
    Connect(String, Option<String>),
    Disconnect,
}

struct Found {
    network: Network,
    device: Option<OwnedObjectPath>,
    points: HashMap<String, (OwnedObjectPath, u32)>,
    known: HashMap<String, OwnedObjectPath>,
}

async fn known(bus: &Connection) -> zbus::Result<HashMap<String, OwnedObjectPath>> {
    let settings = proxy(bus, NAME, SETTINGS_PATH, SETTINGS).await?;
    let list: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
    let mut known = HashMap::new();
    for path in list {
        let profile = proxy(bus, NAME, path.as_str(), PROFILE).await?;
        let Ok(values) = profile.call::<_, _, Settings>("GetSettings", &()).await else {
            continue;
        };
        let name = values
            .get("802-11-wireless")
            .and_then(|wireless| wireless.get("ssid"))
            .and_then(|name| Vec::<u8>::try_from(name.try_clone().ok()?).ok());
        if let Some(name) = name {
            known.insert(String::from_utf8_lossy(&name).into_owned(), path);
        }
    }
    Ok(known)
}

async fn read(bus: &Connection, known: HashMap<String, OwnedObjectPath>) -> zbus::Result<Found> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    let mut found = Found {
        network: Network {
            is_there: true,
            wifi_is_on: manager
                .get_property("WirelessEnabled")
                .await
                .unwrap_or(false),
            ..Network::default()
        },
        device: None,
        points: HashMap::new(),
        known,
    };
    let devices: Vec<OwnedObjectPath> = manager.get_property("Devices").await?;
    for path in devices {
        let device = proxy(bus, NAME, path.as_str(), DEVICE).await?;
        let kind: u32 = device.get_property("DeviceType").await?;
        if kind != ETHERNET && kind != WIFI {
            continue;
        }
        let state: u32 = device.get_property("State").await?;
        found.network.is_connecting |= (40..CONNECTED).contains(&state);
        if kind == ETHERNET {
            let name: String = device.get_property("Interface").await?;
            let is_real: bool = device.get_property("Real").await.unwrap_or(true);
            if state == CONNECTED && is_real && found.network.wired.is_none() {
                found.network.wired = Some(name);
            }
            continue;
        }
        if found.device.is_some() {
            continue;
        }
        found.network.has_wifi = true;
        let wireless = proxy(bus, NAME, path.as_str(), WIRELESS).await?;
        found.device = Some(path);
        let active: Option<OwnedObjectPath> = wireless.get_property("ActiveAccessPoint").await.ok();
        let points: Vec<OwnedObjectPath> = wireless.get_property("AccessPoints").await?;
        for path in points {
            let point = proxy(bus, NAME, path.as_str(), POINT).await?;
            let Ok(name) = point.get_property::<Vec<u8>>("Ssid").await else {
                continue;
            };
            let name = String::from_utf8_lossy(&name).into_owned();
            if name.is_empty() {
                continue;
            }
            let flags: u32 = point.get_property("RsnFlags").await.unwrap_or(0);
            let old_flags: u32 = point.get_property("WpaFlags").await.unwrap_or(0);
            let strength: u8 = point.get_property("Strength").await.unwrap_or(0);
            let seen = Point {
                strength: strength.div_ceil(5) * 5,
                is_secure: flags | old_flags != 0,
                is_active: active.as_ref() == Some(&path) && state == CONNECTED,
                is_known: found.known.contains_key(&name),
                name: name.clone(),
            };
            if seen.is_active {
                found.network.wifi = Some(seen.clone());
            }
            let points = &mut found.network.points;
            match points.iter_mut().find(|point| point.name == name) {
                Some(point) => {
                    if seen.is_active || (seen.strength > point.strength && !point.is_active) {
                        *point = seen;
                        found.points.insert(name, (path, flags | old_flags));
                    }
                }
                None => {
                    points.push(seen);
                    found.points.insert(name, (path, flags | old_flags));
                }
            }
        }
    }
    found.network.points.sort_by(|one, other| {
        let rank = |point: &Point| (!point.is_active, !point.is_known, 100 - point.strength);
        rank(one)
            .cmp(&rank(other))
            .then_with(|| one.name.cmp(&other.name))
    });
    Ok(found)
}

async fn act(bus: &Connection, found: &Found, order: Order) -> zbus::Result<()> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    if let Order::Wifi(on) = order {
        return Ok(manager.set_property("WirelessEnabled", on).await?);
    }
    let Some(device) = &found.device else {
        return Ok(());
    };
    match order {
        Order::Wifi(_) => Ok(()),
        Order::Scan => {
            let options: HashMap<&str, Variant<'_>> = HashMap::new();
            let wireless = proxy(bus, NAME, device.as_str(), WIRELESS).await?;
            wireless.call("RequestScan", &(options,)).await
        }
        Order::Disconnect => {
            let device = proxy(bus, NAME, device.as_str(), DEVICE).await?;
            device.call("Disconnect", &()).await
        }
        Order::Connect(name, password) => {
            let Some((point, flags)) = found.points.get(&name) else {
                return Ok(());
            };
            if let (Some(profile), None) = (found.known.get(&name), &password) {
                let _: OwnedObjectPath = manager
                    .call("ActivateConnection", &(profile, device, point))
                    .await?;
                return Ok(());
            }
            let mut security: HashMap<&str, Variant<'_>> = HashMap::new();
            let mut settings: HashMap<&str, HashMap<&str, Variant<'_>>> = HashMap::new();
            if let Some(password) = &password {
                let only_sae = flags & SAE != 0 && flags & PSK == 0;
                let kind = if only_sae { "sae" } else { "wpa-psk" };
                security.insert("key-mgmt", kind.into());
                security.insert("psk", password.as_str().into());
                settings.insert("802-11-wireless-security", security);
            }
            if let (Some(profile), Some(_)) = (found.known.get(&name), &password) {
                let old = proxy(bus, NAME, profile.as_str(), PROFILE).await?;
                let _: () = old.call("Delete", &()).await?;
            }
            let _: (OwnedObjectPath, OwnedObjectPath) = manager
                .call("AddAndActivateConnection", &(settings, device, point))
                .await?;
            Ok(())
        }
    }
}

async fn serve(
    tell: &Tell,
    bus: &Connection,
    orders: &mut UnboundedReceiver<Order>,
    works: &mut bool,
) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(NAME)
        .path_namespace(PATH)
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, bus, NonZero::new(64)).await?;
    let mut found = read(bus, known(bus).await?).await?;
    tell.tell(Event::Network(found.network.clone()));
    *works = true;
    let mut due = None;
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else { return Ok(()) };
                let is_scan = order == Order::Scan;
                if let Err(error) = act(bus, &found, order).await
                    && !is_scan
                {
                    tell.tell(Event::Problem(format!("Network: {error}")));
                }
            }
            signal = signals.next() => {
                let Some(signal) = signal else { return Ok(()) };
                let Ok(signal) = signal else { continue };
                if !is_change(&signal) {
                    continue;
                }
                let is_strength = signal.header().path().is_some_and(|path| {
                    path.as_str().contains("/AccessPoint/") || path.as_str().contains("/IP")
                });
                let pause = if is_strength { TOGETHER * 20 } else { TOGETHER };
                let at = Instant::now() + pause;
                due = Some(due.map_or(at, |due: Instant| due.min(at)));
                continue;
            }
            () = until(due) => {}
        }
        due = None;
        let new = read(bus, known(bus).await?).await?;
        if new.network != found.network {
            tell.tell(Event::Network(new.network.clone()));
        }
        found = new;
    }
}

pub async fn run(tell: Tell, bus: Connection, mut orders: UnboundedReceiver<Order>) {
    let mut has_told = false;
    loop {
        let mut works = false;
        if let Err(error) = serve(&tell, &bus, &mut orders, &mut works).await
            && !works
        {
            if !std::mem::replace(&mut has_told, true) {
                eprintln!("zestshell: network: {error}");
            }
            tell.tell(Event::Network(Network::default()));
        }
        if orders.is_closed() {
            return;
        }
        tokio::time::sleep(if works { SOON } else { AGAIN * 6 }).await;
    }
}
