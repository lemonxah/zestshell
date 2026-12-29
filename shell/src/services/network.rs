use super::join::{self, Join, Security};
use super::power::proxy;
use super::vpn::{self, Vpn};
use super::{AGAIN, Event, SOON, Tell, is_change, until, words};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::num::NonZero;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::Instant;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};
use zestshell_common::tr;

const NAME: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const CABLE: &str = "802-3-ethernet";
const ETHERNET: u32 = 1;
const WIFI: u32 = 2;
const CONNECTED: u32 = 100;
const FAILED: u32 = 120;
const PSK: u32 = 0x100;
const LOGIN: u32 = 0x200;
const SAE: u32 = 0x400;
const UNASKED: u32 = 0x800 | 0x1000;
const LOGIN_192: u32 = 0x2000;
const IS_ON: u32 = 2;
const IS_OFF: u32 = 4;
const QUEUE: Option<NonZero<usize>> = NonZero::new(1024);
const TOGETHER: Duration = Duration::from_millis(250);

pub type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Point {
    pub name: String,
    pub strength: u8,
    pub is_secure: bool,
    pub needs_login: bool,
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
    pub vpns: Vec<Vpn>,
    pub cables: Vec<Vpn>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub name: String,
    pub problem: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Saved {
    pub path: OwnedObjectPath,
    pub kind: String,
    pub name: String,
    pub ssid: Option<String>,
    pub used: u64,
}

#[derive(Debug, Clone)]
pub struct Active {
    pub path: OwnedObjectPath,
    pub profile: String,
    pub state: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Wifi(bool),
    Scan,
    Connect(String, Option<String>),
    Disconnect,
    Forget(String),
    Join(Box<Join>),
    GiveUp,
    Vpn(String, bool),
    VpnsOff,
    Cable(String, bool),
}

struct Found {
    network: Network,
    device: Option<OwnedObjectPath>,
    points: HashMap<String, (OwnedObjectPath, u32)>,
    saved: Vec<Saved>,
    active: Vec<Active>,
}

impl Found {
    fn known(&self, ssid: &str) -> impl Iterator<Item = &Saved> {
        self.saved
            .iter()
            .filter(move |saved| saved.ssid.as_deref() == Some(ssid))
    }
}

struct Attempt {
    name: String,
    active: OwnedObjectPath,
    added: Option<OwnedObjectPath>,
    is_vpn: bool,
    is_form: bool,
    is_login: bool,
    is_missing: bool,
    device_reason: Option<u32>,
    end: Option<Result<(), u32>>,
}

impl Attempt {
    fn new(name: &str, active: OwnedObjectPath) -> Self {
        Self {
            name: name.to_owned(),
            active,
            added: None,
            is_vpn: false,
            is_form: false,
            is_login: false,
            is_missing: false,
            device_reason: None,
            end: None,
        }
    }

    fn problem(&self) -> Option<String> {
        let Some(Err(reason)) = self.end else {
            return None;
        };
        let known = if self.is_vpn {
            match reason {
                2 | 11 => return None,
                3 | 12 => tr!("The network connection was lost"),
                4 | 8 => tr!("The VPN service does not run"),
                5 => tr!("The VPN gives no valid address"),
                6 | 7 => tr!("The VPN does not answer"),
                9 => tr!("The password is missing"),
                10 => tr!("The VPN does not accept the login"),
                _ => tr!("The VPN does not connect"),
            }
        } else {
            match self.device_reason {
                _ if matches!(reason, 2 | 11) => return None,
                Some(7) if self.is_login => {
                    tr!("The network does not accept the user, the password or the certificate")
                }
                Some(7) => tr!("The password is not correct"),
                Some(5 | 15..=17) => tr!("The network gives no address"),
                Some(8..=10) => tr!("The network refuses the connection"),
                Some(11) => tr!("The network does not answer"),
                Some(53) => tr!("The network was not found"),
                _ => tr!("The network does not connect"),
            }
        };
        Some(known.into())
    }
}

pub fn saved(path: OwnedObjectPath, settings: &Settings) -> Option<Saved> {
    let connection = settings.get("connection")?;
    let text = |group: &HashMap<String, OwnedVariant>, key: &str| {
        let text: &str = group.get(key)?.downcast_ref().ok()?;
        Some(text.to_owned())
    };
    let wireless = settings
        .get("802-11-wireless")
        .filter(|wireless| text(wireless, "mode").as_deref() != Some("ap"));
    let ssid = wireless
        .and_then(|wireless| wireless.get("ssid"))
        .and_then(|name| Vec::<u8>::try_from(name.try_clone().ok()?).ok());
    let used = connection.get("timestamp");
    Some(Saved {
        path,
        kind: text(connection, "type")?,
        name: text(connection, "id").unwrap_or_default(),
        ssid: ssid.map(|name| String::from_utf8_lossy(&name).into_owned()),
        used: used
            .and_then(|used| used.downcast_ref::<u64>().ok())
            .unwrap_or(0),
    })
}

async fn all_saved(bus: &Connection) -> zbus::Result<Vec<Saved>> {
    let settings = proxy(bus, NAME, SETTINGS_PATH, SETTINGS).await?;
    let list: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
    let mut all = Vec::new();
    for path in list {
        let profile = proxy(bus, NAME, path.as_str(), PROFILE).await?;
        if let Ok(values) = profile.call::<_, _, Settings>("GetSettings", &()).await {
            all.extend(saved(path, &values));
        }
    }
    all.sort_by_key(|saved| std::cmp::Reverse(saved.used));
    Ok(all)
}

async fn all_active(bus: &Connection) -> zbus::Result<Vec<Active>> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    let paths: Vec<OwnedObjectPath> = manager.get_property("ActiveConnections").await?;
    let mut all = Vec::new();
    for path in paths {
        let active = proxy(bus, NAME, path.as_str(), ACTIVE).await?;
        let profile: zbus::Result<OwnedObjectPath> = active.get_property("Connection").await;
        let state: zbus::Result<u32> = active.get_property("State").await;
        if let (Ok(profile), Ok(state)) = (profile, state) {
            all.push(Active {
                path,
                profile: profile.to_string(),
                state,
            });
        }
    }
    Ok(all)
}

fn guard(flags: u32) -> (bool, bool) {
    let has_password = flags & (PSK | SAE) != 0;
    let needs_login = !has_password && flags & (LOGIN | LOGIN_192) != 0;
    let is_open = flags == 0 || flags & UNASKED != 0;
    (has_password || needs_login || !is_open, needs_login)
}

async fn read(bus: &Connection) -> zbus::Result<Found> {
    let saved = all_saved(bus).await?;
    let active = all_active(bus).await?;
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    let mut found = Found {
        network: Network {
            is_there: true,
            wifi_is_on: manager
                .get_property("WirelessEnabled")
                .await
                .unwrap_or(false),
            vpns: vpn::list(&saved, &active, vpn::is_vpn),
            cables: vpn::list(&saved, &active, |kind| kind == CABLE),
            ..Network::default()
        },
        device: None,
        points: HashMap::new(),
        saved,
        active,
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
            let (is_secure, needs_login) = guard(flags | old_flags);
            let seen = Point {
                strength: strength.div_ceil(5) * 5,
                is_secure,
                needs_login,
                is_active: active.as_ref() == Some(&path) && state == CONNECTED,
                is_known: found.known(&name).next().is_some(),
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

async fn delete(bus: &Connection, profile: &OwnedObjectPath) -> zbus::Result<()> {
    let profile = proxy(bus, NAME, profile.as_str(), PROFILE).await?;
    profile.call("Delete", &()).await
}

async fn turn_off(bus: &Connection, active: &OwnedObjectPath) -> zbus::Result<()> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    manager.call("DeactivateConnection", &(active,)).await
}

async fn turn_on(
    bus: &Connection,
    profile: &OwnedObjectPath,
    device: &OwnedObjectPath,
    point: &OwnedObjectPath,
) -> zbus::Result<OwnedObjectPath> {
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    let words = (profile, device, point);
    manager.call("ActivateConnection", &words).await
}

async fn add(
    bus: &Connection,
    found: &Found,
    name: &str,
    settings: join::Settings<'_>,
) -> zbus::Result<Attempt> {
    let device = found.device.as_ref();
    let device =
        device.ok_or_else(|| zbus::Error::Failure(tr!("There is no Wi-Fi device").into()))?;
    let point = match found.points.get(name) {
        Some((point, _)) => point.clone(),
        None => OwnedObjectPath::try_from("/")?,
    };
    let manager = proxy(bus, NAME, PATH, NAME).await?;
    let (added, active) = manager
        .call("AddAndActivateConnection", &(settings, device, point))
        .await?;
    Ok(Attempt {
        added: Some(added),
        ..Attempt::new(name, active)
    })
}

async fn give_up(bus: &Connection, attempt: Attempt) {
    let _ = turn_off(bus, &attempt.active).await;
    if let Some(added) = &attempt.added {
        let _ = delete(bus, added).await;
    }
}

async fn act(
    bus: &Connection,
    found: &Found,
    order: Order,
    attempts: &mut Vec<Attempt>,
) -> zbus::Result<()> {
    match order {
        Order::Wifi(on) => {
            let manager = proxy(bus, NAME, PATH, NAME).await?;
            manager.set_property("WirelessEnabled", on).await?;
        }
        Order::Scan => {
            if let Some(device) = &found.device {
                let options: HashMap<&str, Variant<'_>> = HashMap::new();
                let wireless = proxy(bus, NAME, device.as_str(), WIRELESS).await?;
                let _: () = wireless.call("RequestScan", &(options,)).await?;
            }
        }
        Order::Disconnect => {
            if let Some(device) = &found.device {
                let device = proxy(bus, NAME, device.as_str(), DEVICE).await?;
                let _: () = device.call("Disconnect", &()).await?;
            }
        }
        Order::Connect(name, password) => {
            let (Some(device), Some((point, flags))) = (&found.device, found.points.get(&name))
            else {
                return Ok(());
            };
            let known = found.known(&name).next();
            if let (Some(saved), None) = (known, &password) {
                let active = turn_on(bus, &saved.path, device, point).await?;
                attempts.push(Attempt::new(&name, active));
                return Ok(());
            }
            let only_sae = flags & SAE != 0 && flags & PSK == 0;
            let mut settings = join::Settings::new();
            if let Some(password) = &password {
                let security = join::personal(password, only_sae);
                settings.insert("802-11-wireless-security", security);
            }
            attempts.push(add(bus, found, &name, settings).await?);
        }
        Order::Forget(name) => {
            for saved in found.known(&name) {
                delete(bus, &saved.path).await?;
            }
        }
        Order::Join(join) => {
            let mut settings = join.settings();
            let flags = found.points.get(&join.name).map_or(0, |(_, flags)| *flags);
            let only_sae = !join.is_hidden && flags & SAE != 0 && flags & PSK == 0;
            if join.security == Security::Personal && only_sae {
                let security = join::personal(join.password.text(), true);
                settings.insert("802-11-wireless-security", security);
            }
            let attempt = add(bus, found, &join.name, settings).await?;
            attempts.push(Attempt {
                is_form: true,
                is_login: join.security == Security::Enterprise,
                ..attempt
            });
        }
        Order::GiveUp => {
            for attempt in attempts.extract_if(.., |attempt| attempt.is_form) {
                give_up(bus, attempt).await;
            }
        }
        Order::Vpn(path, true) | Order::Cable(path, true) => {
            let Some(saved) = found
                .saved
                .iter()
                .find(|saved| *saved.path.as_str() == *path)
            else {
                return Ok(());
            };
            let none = OwnedObjectPath::try_from("/")?;
            let active = turn_on(bus, &saved.path, &none, &none).await?;
            attempts.push(Attempt {
                is_vpn: vpn::is_vpn(&saved.kind),
                ..Attempt::new(&saved.name, active)
            });
        }
        Order::Cable(path, false) => {
            let is_meant = |active: &&Active| active.profile == path && active.state <= IS_ON;
            for active in found.active.iter().filter(is_meant) {
                turn_off(bus, &active.path).await?;
            }
        }
        Order::Vpn(..) | Order::VpnsOff => {
            let only = if let Order::Vpn(path, _) = &order {
                Some(path)
            } else {
                None
            };
            let is_meant = |vpn: &&Vpn| only.is_none_or(|path| *path == vpn.path);
            for vpn in vpn::active(&found.network.vpns).filter(is_meant) {
                for active in &found.active {
                    if active.profile == vpn.path && active.state <= IS_ON {
                        turn_off(bus, &active.path).await?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn subject(order: &Order, found: &Found) -> String {
    match order {
        Order::Connect(name, _) | Order::Forget(name) => name.clone(),
        Order::Join(join) => join.name.clone(),
        Order::Vpn(path, _) | Order::Cable(path, _) => {
            let saved = found
                .saved
                .iter()
                .find(|saved| saved.path.as_str() == *path);
            saved.map_or_else(|| "VPN".into(), |saved| saved.name.clone())
        }
        Order::VpnsOff => "VPN".into(),
        _ => tr!("Network").into(),
    }
}

fn follow(attempts: &mut [Attempt], signal: &zbus::Message) -> bool {
    let header = signal.header();
    if header.member().is_none_or(|name| *name != "StateChanged") {
        return false;
    }
    let (Some(path), Some(interface)) = (header.path(), header.interface()) else {
        return false;
    };
    let body = signal.body();
    if *interface == ACTIVE {
        let Ok((state, reason)) = body.deserialize::<(u32, u32)>() else {
            return false;
        };
        let end = match state {
            IS_ON => Ok(()),
            IS_OFF => Err(reason),
            _ => return false,
        };
        let known = attempts.iter_mut().filter(|one| *one.active == *path);
        return known.map(|attempt| attempt.end = Some(end)).count() > 0;
    }
    if *interface == DEVICE
        && let Ok((FAILED, _, reason)) = body.deserialize::<(u32, u32, u32)>()
    {
        for attempt in attempts.iter_mut().filter(|attempt| !attempt.is_vpn) {
            attempt.device_reason = Some(reason);
        }
    }
    false
}

async fn conclude(tell: &Tell, bus: &Connection, attempts: &mut Vec<Attempt>) {
    for attempt in attempts.extract_if(.., |attempt| attempt.end.is_some()) {
        let is_useless = attempt.end != Some(Ok(()));
        if let Some(added) = attempt.added.as_ref().filter(|_| is_useless) {
            let _ = delete(bus, added).await;
        }
        tell.tell(Event::Connected(Outcome {
            problem: attempt.problem(),
            name: attempt.name,
        }));
    }
}

fn look_for(attempts: &mut [Attempt], active: &[Active]) -> bool {
    let mut is_missing = false;
    for attempt in attempts.iter_mut().filter(|attempt| attempt.end.is_none()) {
        let is_there = active.iter().any(|active| active.path == attempt.active);
        if !is_there && attempt.is_missing {
            attempt.end = Some(Err(0));
        }
        attempt.is_missing = !is_there;
        is_missing |= !is_there;
    }
    is_missing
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
    let mut signals = MessageStream::for_match_rule(rule, bus, QUEUE).await?;
    let mut found = read(bus).await?;
    tell.tell(Event::Network(found.network.clone()));
    *works = true;
    let mut due = None;
    let mut attempts = Vec::new();
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else { return Ok(()) };
                let is_scan = order == Order::Scan;
                let name = subject(&order, &found);
                if let Err(error) = act(bus, &found, order, &mut attempts).await
                    && !is_scan
                {
                    let problem = Some(words(&error));
                    tell.tell(Event::Connected(Outcome { name, problem }));
                }
            }
            signal = signals.next() => {
                let Some(signal) = signal else { return Ok(()) };
                let Ok(signal) = signal else { continue };
                let is_over = follow(&mut attempts, &signal);
                let is_renamed = signal.header().member().is_some_and(|name| *name == "Updated");
                if !is_over && !is_renamed && !is_change(&signal) {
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
        conclude(tell, bus, &mut attempts).await;
        let new = read(bus).await?;
        due = look_for(&mut attempts, &new.active).then(|| Instant::now() + TOGETHER);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt(is_vpn: bool, device: Option<u32>, reason: u32) -> Option<String> {
        let active = OwnedObjectPath::try_from("/a").unwrap();
        let attempt = Attempt {
            is_vpn,
            device_reason: device,
            end: Some(Err(reason)),
            ..Attempt::new("Office", active)
        };
        attempt.problem()
    }

    fn state(interface: &str, path: &str, body: &[u32]) -> zbus::Message {
        let signal = zbus::Message::signal(path, interface, "StateChanged");
        match body {
            [state, reason] => signal.build(&(*state, *reason)),
            [new, old, reason] => signal.build(&(*new, *old, *reason)),
            _ => panic!("{body:?}"),
        }
        .unwrap()
    }

    #[test]
    fn access_points_tell_what_they_need() {
        assert_eq!(guard(0), (false, false));
        assert_eq!(guard(UNASKED), (false, false));
        assert_eq!(guard(PSK | 0x88), (true, false));
        assert_eq!(guard(SAE), (true, false));
        assert_eq!(guard(LOGIN), (true, true));
        assert_eq!(guard(LOGIN_192), (true, true));
        assert_eq!(guard(LOGIN | PSK), (true, false));
    }

    #[test]
    fn failures_have_words_and_own_actions_have_none() {
        let words = |words: &str| Some(words.to_owned());
        let password = words("The password is not correct");
        assert_eq!(attempt(false, Some(7), 3), password);
        let missing = words("The network was not found");
        assert_eq!(attempt(false, Some(53), 3), missing);
        let login = words("The VPN does not accept the login");
        assert_eq!(attempt(true, None, 10), login);
        assert_eq!(attempt(true, None, 2), None);
        assert_eq!(attempt(false, Some(39), 2), None);
        assert_eq!(
            attempt(false, None, 0),
            words("The network does not connect")
        );
    }

    #[test]
    fn an_attempt_follows_only_its_own_connection() {
        let active = |path: &str| OwnedObjectPath::try_from(path).unwrap();
        let mut attempts = [
            Attempt::new("Office", active("/1")),
            Attempt {
                is_vpn: true,
                ..Attempt::new("Work", active("/2"))
            },
        ];
        assert!(!follow(&mut attempts, &state(ACTIVE, "/1", &[1, 0])));
        assert!(!follow(
            &mut attempts,
            &state(DEVICE, "/d", &[FAILED, 50, 7])
        ));
        assert!(follow(&mut attempts, &state(ACTIVE, "/1", &[4, 3])));
        assert!(follow(&mut attempts, &state(ACTIVE, "/2", &[2, 1])));
        assert!(!follow(&mut attempts, &state(ACTIVE, "/3", &[2, 1])));
        assert_eq!(attempts[0].end, Some(Err(3)));
        assert_eq!(attempts[0].device_reason, Some(7));
        assert_eq!(attempts[1].end, Some(Ok(())));
        assert_eq!(attempts[1].device_reason, None);
    }

    #[test]
    fn a_connection_that_is_gone_twice_has_ended() {
        let path = OwnedObjectPath::try_from("/1").unwrap();
        let there = [Active {
            path: path.clone(),
            profile: "/p".into(),
            state: 1,
        }];
        let mut attempts = [Attempt::new("Office", path)];
        assert!(!look_for(&mut attempts, &there));
        assert!(look_for(&mut attempts, &[]));
        assert_eq!(attempts[0].end, None);
        assert!(!look_for(&mut attempts, &there));
        look_for(&mut attempts, &[]);
        look_for(&mut attempts, &[]);
        assert_eq!(attempts[0].end, Some(Err(0)));
    }
}
