use crate::bus::{self, Values, number, proxy, text, truth, values, words};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot;
use zbus::{Connection, OwnedObjectPath, Variant};
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Button, Changes, Field, Group, Kind, Page};

const NAME: &str = "org.bluez";
const START: &str = "/org/bluez/";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const SEARCH: Duration = Duration::from_secs(90);
const NOTHING: &str = "–";
const NOISE: [&str; 5] = [
    "RSSI",
    "TxPower",
    "ManufacturerData",
    "ServiceData",
    "AdvertisingFlags",
];
const SERVICES: [(&str, &str); 16] = [
    ("1101", "Serial port"),
    ("1105", "Files"),
    ("1108", "Headset"),
    ("110a", "Sound source"),
    ("110b", "Sound output"),
    ("110c", "Remote control"),
    ("110e", "Remote control"),
    ("1112", "Headset"),
    ("1115", "Network"),
    ("1116", "Network"),
    ("111e", "Hands-free"),
    ("111f", "Hands-free"),
    ("1124", "Input device"),
    ("112f", "Contacts"),
    ("1812", "Input device"),
    ("180f", "Battery"),
];

type Objects = HashMap<OwnedObjectPath, HashMap<String, Values>>;

#[derive(Debug, Default)]
struct Adapter {
    id: String,
    name: String,
    alias: String,
    is_on: bool,
    is_blocked: bool,
    is_visible: bool,
    is_pairable: bool,
    seconds: u32,
}

#[derive(Debug, Default)]
struct Device {
    id: String,
    name: Option<String>,
    alias: String,
    address: String,
    icon: String,
    is_connected: bool,
    is_paired: bool,
    is_trusted: bool,
    is_blocked: bool,
    wakes: Option<bool>,
    battery: Option<u8>,
    services: Vec<String>,
}

#[derive(Debug, Default)]
struct Found {
    adapters: Vec<Adapter>,
    devices: Vec<Device>,
}

#[derive(Default)]
struct Shown {
    open: Option<String>,
    problems: BTreeMap<String, String>,
    seen: Vec<String>,
    busy: BTreeSet<String>,
    search: Option<oneshot::Sender<()>>,
    searches: u64,
}

#[derive(Clone, Default)]
pub struct Bluetooth {
    shown: Arc<Mutex<Shown>>,
    tell: Option<Tell>,
}

fn is_news(signal: &zbus::Message) -> bool {
    if !bus::is_change(signal) {
        return false;
    }
    let body = signal.body();
    let Ok((_, changed, gone)) = body.deserialize::<(String, Values, Vec<String>)>() else {
        return true;
    };
    let mut keys = changed.keys().chain(&gone);
    keys.any(|key| !NOISE.contains(&key.as_str()))
}

fn service(id: &str) -> Option<&'static str> {
    let short = id.strip_prefix("0000")?.get(..4)?;
    let known = SERVICES.iter().find(|(service, _)| *service == short);
    known.map(|(_, name)| *name)
}

fn adapter(id: &str, values: &Values) -> Adapter {
    let is = |key: &str| truth(values, key).unwrap_or(false);
    Adapter {
        id: id.to_owned(),
        name: text(values, "Name").unwrap_or_default(),
        alias: text(values, "Alias").unwrap_or_default(),
        is_on: is("Powered"),
        is_blocked: text(values, "PowerState").as_deref() == Some("off-blocked"),
        is_visible: is("Discoverable"),
        is_pairable: is("Pairable"),
        seconds: number(values, "DiscoverableTimeout").unwrap_or(0),
    }
}

fn device(id: &str, values: &Values, battery: Option<&Values>) -> Device {
    let is = |key: &str| truth(values, key).unwrap_or(false);
    let ids = values.get("UUIDs").cloned().map(Vec::<String>::try_from);
    let ids = ids.and_then(Result::ok).unwrap_or_default();
    let mut services: Vec<String> = Vec::new();
    for name in ids.iter().filter_map(|id| service(id)) {
        if !services.iter().any(|known| known == name) {
            services.push(name.to_owned());
        }
    }
    let battery = battery.and_then(|battery| battery.get("Percentage")?.downcast_ref().ok());
    Device {
        id: id.to_owned(),
        name: text(values, "Name"),
        alias: text(values, "Alias").unwrap_or_default(),
        address: text(values, "Address").unwrap_or_default(),
        icon: text(values, "Icon").unwrap_or_default(),
        is_connected: is("Connected"),
        is_paired: is("Paired"),
        is_trusted: is("Trusted"),
        is_blocked: is("Blocked"),
        wakes: truth(values, "WakeAllowed"),
        battery,
        services,
    }
}

fn sorted(objects: &Objects) -> Found {
    let mut found = Found::default();
    for (path, parts) in objects {
        let Some(id) = path.as_str().strip_prefix(START) else {
            continue;
        };
        if let Some(values) = parts.get(ADAPTER) {
            found.adapters.push(adapter(id, values));
        }
        if let Some(values) = parts.get(DEVICE) {
            found.devices.push(device(id, values, parts.get(BATTERY)));
        }
    }
    found.adapters.sort_by(|one, other| one.id.cmp(&other.id));
    let key = |device: &Device| (device.alias.to_lowercase(), device.id.clone());
    found.devices.sort_by_cached_key(key);
    found
}

async fn read(bus: &Connection) -> zbus::Result<Found> {
    let manager = proxy(bus, NAME, "/", "org.freedesktop.DBus.ObjectManager").await?;
    let objects: Objects = manager.call("GetManagedObjects", &()).await?;
    Ok(sorted(&objects))
}

fn icon(name: &str) -> &'static str {
    match name {
        "audio-headset" | "audio-headphones" => "Headphones",
        "audio-card" => "Speaker",
        "input-mouse" => "Mouse",
        "input-keyboard" => "Keyboard",
        "input-gaming" => "Controller",
        "input-tablet" => "Tablet",
        "phone" => "Phone",
        "computer" => "Computer",
        _ => NOTHING,
    }
}

fn details(device: &Device) -> String {
    let services = match device.services.as_slice() {
        [] => NOTHING.into(),
        services => services.join(" · "),
    };
    [
        ("Address", device.address.as_str()),
        ("Kind", icon(&device.icon)),
        ("Services", &services),
    ]
    .map(|(name, value)| format!("{name}: {value}"))
    .join("\n")
}

fn general(adapter: &Adapter, title: &str) -> Group {
    let id = |key: &str| format!("bluetooth.adapter.{}.{key}", adapter.id);
    let power = Field::toggle(&id("power"), "Bluetooth", adapter.is_on, true);
    let power = if adapter.is_blocked {
        power.help("A switch, a key or a program has blocked it.")
    } else {
        power
    };
    let visible = Field::toggle(
        &id("visible"),
        "Other devices can find this computer",
        adapter.is_visible,
        false,
    );
    let visible = match adapter.seconds / 60 {
        0 => visible,
        minutes => visible.help(format!("It turns off by itself after {minutes} minutes.")),
    };
    let fields = vec![
        power,
        visible,
        Field::toggle(
            &id("pairable"),
            "Other devices can pair with this computer",
            adapter.is_pairable,
            true,
        ),
        Field::text(
            &id("alias"),
            "Name of this computer",
            &adapter.alias,
            &adapter.name,
        ),
    ];
    Group::new(title, fields)
}

impl Shown {
    fn is_open(&self, id: &str) -> bool {
        self.open.as_deref() == Some(id)
    }

    fn put_in_order(&mut self, devices: &mut [Device]) {
        for device in devices.iter() {
            if !self.seen.contains(&device.id) {
                self.seen.push(device.id.clone());
            }
        }
        devices.sort_by_key(|device| self.seen.iter().position(|id| *id == device.id));
    }

    fn state(&self, device: &Device) -> &str {
        let problem = self.problems.get(&device.id).map(String::as_str);
        if self.busy.contains(&device.id) {
            "Connecting"
        } else if device.is_connected {
            "Connected"
        } else if device.is_blocked {
            "Blocked"
        } else {
            problem.unwrap_or(if device.is_paired {
                "Not connected"
            } else {
                "New"
            })
        }
    }

    fn row(&self, device: &Device) -> Field {
        let id = &device.id;
        let is_free = !self.busy.contains(id);
        let buttons = if device.is_paired || device.is_connected {
            let link = if device.is_connected {
                Button::new(format!("bluetooth.off.{id}"), "Disconnect").or("Connect")
            } else {
                Button::new(format!("bluetooth.on.{id}"), "Connect").or("Disconnect")
            };
            let (words, other) = if self.is_open(id) {
                ("Close", "Settings")
            } else {
                ("Settings", "Close")
            };
            let settings = Button::new(format!("bluetooth.open.{id}"), words).or(other);
            let link = link.only_if(is_free && !device.is_blocked);
            vec![link, settings]
        } else {
            vec![Button::new(format!("bluetooth.on.{id}"), "Pair").only_if(is_free)]
        };
        let state = self.state(device);
        let help = match device.battery.filter(|_| device.is_connected) {
            Some(battery) => format!("{state} · {battery}% · {}", device.address),
            None => format!("{state} · {}", device.address),
        };
        Field::buttons(&format!("bluetooth.device.{id}"), &device.alias, buttons)
            .named()
            .help(help)
    }

    fn page(&self, found: &Found, extra: &[&str]) -> Option<Page> {
        let has_one = found.adapters.len() == 1;
        let title = |adapter: &Adapter| match has_one {
            true => String::new(),
            false => format!("{}: {}", adapter.id, adapter.name),
        };
        let adapters = found.adapters.iter();
        let mut groups: Vec<Group> = adapters.map(|one| general(one, &title(one))).collect();
        if groups.is_empty() {
            return None;
        }
        let is_kept = |device: &&Device| device.is_paired || device.is_connected;
        let (kept, others): (Vec<&Device>, Vec<&Device>) = found.devices.iter().partition(is_kept);
        let paired = Group::new(
            "Paired devices",
            kept.iter().map(|one| self.row(one)).collect(),
        );
        groups.push(if kept.is_empty() {
            paired.note(NOTHING)
        } else {
            paired
        });
        let is_open = |device: &&&Device| self.is_open(&device.id) || extra.contains(&&*device.id);
        groups.extend(kept.iter().filter(is_open).map(|device| settings(device)));
        let is_on = found.adapters.iter().any(|adapter| adapter.is_on);
        let search = match &self.search {
            Some(_) => Button::new("bluetooth.stop", "Stop").or("Search"),
            None => Button::new("bluetooth.search", "Search").or("Stop"),
        };
        let search = vec![search.only_if(is_on)];
        let search = Field::buttons("bluetooth.new", "Search for devices", search);
        let mut new = vec![search.help(if self.search.is_some() {
            "Searching. The device has to be ready to be paired."
        } else {
            "The device has to be ready to be paired."
        })];
        let named = others.into_iter().filter(|device| device.name.is_some());
        new.extend(named.map(|device| self.row(device)));
        groups.push(Group::new("New devices", new));
        Some(Page::new("Bluetooth", groups))
    }
}

fn settings(device: &Device) -> Group {
    let id = |key: &str| format!("bluetooth.at.{}.{key}", device.id);
    let name = Value::from(device.alias.as_str());
    let usual = device.name.as_deref().map_or(Value::Null, Value::from);
    let mut fields = vec![
        Field::new(&id("alias"), "Name", name, usual, Kind::Text),
        Field::toggle(&id("trusted"), "Trusted", device.is_trusted, true)
            .help("It may connect without a question."),
        Field::toggle(&id("blocked"), "Blocked", device.is_blocked, false)
            .help("It cannot connect."),
    ];
    if let Some(wakes) = device.wakes {
        let wake = Field::toggle(&id("wake"), "It can wake this computer", wakes, wakes);
        fields.push(wake);
    }
    let forget = vec![Button::new(
        format!("bluetooth.forget.{}", device.id),
        "Forget",
    )];
    let forget = Field::buttons(&id("forget"), "Forget this device", forget);
    fields.push(forget.help("It has to be paired again."));
    Group::new(&device.alias, fields)
        .named()
        .note(details(device))
}

fn is_known(error: &zbus::Error, end: &str) -> bool {
    matches!(error, zbus::Error::MethodError(name, ..) if name.ends_with(end))
}

fn problem(error: &zbus::Error) -> String {
    let words = words(error);
    let zbus::Error::MethodError(name, ..) = error else {
        return words;
    };
    let known = match name.rsplit('.').next().unwrap_or_default() {
        "AuthenticationFailed" => "The pairing failed. The code may be wrong",
        "AuthenticationCanceled" => "The pairing was cancelled",
        "AuthenticationRejected" => "The pairing was refused",
        "AuthenticationTimeout" => "The pairing took too long",
        "ConnectionAttemptFailed" => "The device does not answer",
        _ if words.contains("page-timeout") || words.contains("Host is down") => {
            "The device does not answer"
        }
        _ => return words,
    };
    known.into()
}

async fn join(bus: &Connection, path: &str) -> zbus::Result<()> {
    let device = proxy(bus, NAME, path, DEVICE).await?;
    if !device.get_property::<bool>("Paired").await? {
        let paired: zbus::Result<()> = device.call("Pair", &()).await;
        match paired {
            Err(error) if !is_known(&error, ".AlreadyExists") => return Err(error),
            _ => device.set_property("Trusted", true).await?,
        }
    }
    let connected: zbus::Result<()> = device.call("Connect", &()).await;
    match connected {
        Err(error) if is_known(&error, ".InProgress") => Ok(()),
        Err(error) if is_known(&error, ".AlreadyConnected") => Ok(()),
        done => done,
    }
}

async fn search(bus: &Connection, stop: oneshot::Receiver<()>) -> zbus::Result<()> {
    let found = read(bus).await?;
    let mut started = Vec::new();
    for one in found.adapters.iter().filter(|adapter| adapter.is_on) {
        let adapter = proxy(bus, NAME, &format!("{START}{}", one.id), ADAPTER).await?;
        let filter: HashMap<&str, Variant<'_>> = HashMap::new();
        let _: () = adapter.call("SetDiscoveryFilter", &(filter,)).await?;
        let _: () = adapter.call("StartDiscovery", &()).await?;
        started.push(adapter);
    }
    let _ = tokio::time::timeout(SEARCH, stop).await;
    for adapter in started {
        let _: () = adapter.call("StopDiscovery", &()).await?;
    }
    Ok(())
}

impl Bluetooth {
    pub fn connect(&mut self, tell: Tell) {
        bus::follow(NAME, tell.clone(), is_news);
        self.tell = Some(tell);
    }

    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn page(&self, changes: &Changes) -> Option<Page> {
        let found = bus::wait(async {
            read(&bus::system().await?)
                .await
                .map_err(|error| words(&error))
        });
        let mut found = found.ok()?;
        let extra = changes.keys().filter_map(|id| Some(setting(id)?.0));
        let mut shown = self.shown();
        shown.put_in_order(&mut found.devices);
        shown.page(&found, &extra.collect::<Vec<_>>())
    }

    fn join(&self, id: &str) {
        let mut shown = self.shown();
        if !shown.busy.insert(id.to_owned()) {
            return;
        }
        shown.problems.remove(id);
        let (id, all) = (id.to_owned(), self.shown.clone());
        bus::start(self.tell.clone(), async move {
            let path = format!("{START}{id}");
            let problem = match bus::system().await {
                Ok(bus) => join(&bus, &path).await.err().map(|error| problem(&error)),
                Err(error) => Some(error),
            };
            let mut shown = all.lock().unwrap_or_else(PoisonError::into_inner);
            shown.busy.remove(&id);
            if let Some(problem) = problem {
                shown.problems.insert(id, problem);
            }
        });
    }

    fn search(&self) {
        let (stop, stopped) = oneshot::channel();
        let mut shown = self.shown();
        shown.search = Some(stop);
        shown.searches += 1;
        let (turn, all) = (shown.searches, self.shown.clone());
        bus::start(self.tell.clone(), async move {
            if let Ok(bus) = bus::system().await
                && let Err(error) = search(&bus, stopped).await
            {
                eprintln!("zestshell-system: Bluetooth: {}", words(&error));
            }
            let mut shown = all.lock().unwrap_or_else(PoisonError::into_inner);
            if shown.searches == turn {
                shown.search = None;
            }
        });
    }

    pub fn run(&self, name: &str) -> Result<(), String> {
        let (what, id) = name.split_once('.').unwrap_or((name, ""));
        let path = format!("{START}{id}");
        match what {
            "open" => {
                let mut shown = self.shown();
                shown.open = (!shown.is_open(id)).then(|| id.to_owned());
            }
            "on" => self.join(id),
            "off" => with(async |bus| {
                let device = proxy(&bus, NAME, &path, DEVICE).await?;
                device.call("Disconnect", &()).await
            })?,
            "forget" => {
                with(async |bus| {
                    let known = values(&bus, NAME, &path, DEVICE).await?;
                    let adapter = bus::path(&known, "Adapter").unwrap_or_default();
                    let adapter = proxy(&bus, NAME, &adapter, ADAPTER).await?;
                    let path = OwnedObjectPath::try_from(path.as_str())?;
                    adapter.call("RemoveDevice", &(path,)).await
                })?;
                self.shown().open.take_if(|open| open == id);
            }
            "search" => self.search(),
            "stop" => {
                if let Some(stop) = self.shown().search.take() {
                    let _ = stop.send(());
                }
            }
            _ => return Err(format!("{name} is not known")),
        }
        Ok(())
    }

    pub fn apply(&self, changes: &Changes) -> Result<(), String> {
        for (id, value) in changes {
            let rest = id.strip_prefix("bluetooth.adapter.");
            let (at, key, interface) =
                match (rest.and_then(|rest| rest.split_once('.')), setting(id)) {
                    (Some((at, key)), _) => (at, key, ADAPTER),
                    (None, Some((at, key))) => (at, key, DEVICE),
                    _ => continue,
                };
            let property = match key {
                "power" => "Powered",
                "visible" => "Discoverable",
                "pairable" => "Pairable",
                "alias" => "Alias",
                "trusted" => "Trusted",
                "blocked" => "Blocked",
                "wake" => "WakeAllowed",
                _ => return Err(format!("{id} is not known")),
            };
            with(async |bus| {
                let object = proxy(&bus, NAME, &format!("{START}{at}"), interface).await?;
                match value.as_str() {
                    Some(words) => object.set_property(property, words.trim()).await?,
                    None => object.set_property(property, *value == true).await?,
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

fn setting(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("bluetooth.at.")?.split_once('.')
}

fn with(work: impl AsyncFnOnce(Connection) -> zbus::Result<()>) -> Result<(), String> {
    bus::wait(async {
        work(bus::system().await?)
            .await
            .map_err(|error| problem(&error))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::OwnedVariant;
    use zestshell_settings_protocol::{Description, PROTOCOL};

    fn table(pairs: Vec<(&str, Variant<'_>)>) -> Values {
        let owned = |value| OwnedVariant::try_from(value).unwrap();
        let pairs = pairs.into_iter();
        pairs
            .map(|(key, value)| (key.to_owned(), owned(value)))
            .collect()
    }

    fn objects() -> Objects {
        let adapter = table(vec![
            ("Name", "desk".into()),
            ("Alias", "My desk".into()),
            ("Powered", true.into()),
            ("DiscoverableTimeout", 180_u32.into()),
        ]);
        let sink = "0000110b-0000-1000-8000-00805f9b34fb";
        let phones = table(vec![
            ("Name", "Phones".into()),
            ("Alias", "Music".into()),
            ("Address", "AA:01".into()),
            ("Icon", "audio-headset".into()),
            ("Paired", true.into()),
            ("Connected", true.into()),
            ("UUIDs", vec![sink, sink, "abc"].into()),
        ]);
        let new = |name: Option<&'static str>| {
            let mut pairs = vec![("Alias", "BB-02".into()), ("Address", "BB:02".into())];
            pairs.extend(name.map(|name| ("Name", name.into())));
            table(pairs)
        };
        let path = |path: &str| OwnedObjectPath::try_from(path.to_owned()).unwrap();
        let one = |name: &str, values| HashMap::from([(name.to_owned(), values)]);
        let mut phones = one(DEVICE, phones);
        phones.insert(BATTERY.into(), table(vec![("Percentage", 70_u8.into())]));
        Objects::from([
            (path("/org/bluez"), HashMap::new()),
            (path("/org/bluez/hci0"), one(ADAPTER, adapter)),
            (path("/org/bluez/hci0/dev_1"), phones),
            (
                path("/org/bluez/hci0/dev_2"),
                one(DEVICE, new(Some("Mouse"))),
            ),
            (path("/org/bluez/hci0/dev_3"), one(DEVICE, new(None))),
        ])
    }

    fn known(shown: &Shown, found: &Found, extra: &[&str]) -> Description {
        let known = Description {
            protocol: PROTOCOL,
            pages: shown.page(found, extra).into_iter().collect(),
            ..Description::default()
        };
        assert_eq!(known.mistakes(), Vec::<String>::new());
        known
    }

    fn row(known: &Description, id: &str) -> (String, Vec<(String, bool)>) {
        let field = known.field(id).unwrap_or_else(|| panic!("{id}"));
        let Kind::Buttons { buttons } = &field.kind else {
            panic!("{field:?}");
        };
        let buttons = buttons.iter().map(|one| (one.id.clone(), one.disabled));
        (field.help.clone().unwrap_or_default(), buttons.collect())
    }

    #[test]
    fn devices_are_shown_with_what_can_be_done() {
        let found = sorted(&objects());
        let mut shown = Shown::default();
        let all = known(&shown, &found, &[]);
        let (help, buttons) = row(&all, "bluetooth.device.hci0/dev_1");
        assert_eq!(help, "Connected · 70% · AA:01");
        assert!(all.field("bluetooth.device.hci0/dev_1").unwrap().named);
        assert_eq!(buttons[0], ("bluetooth.off.hci0/dev_1".into(), false));
        let (help, buttons) = row(&all, "bluetooth.device.hci0/dev_2");
        assert_eq!(help, "New · BB:02");
        assert_eq!(buttons, [("bluetooth.on.hci0/dev_2".into(), false)]);
        assert!(all.field("bluetooth.device.hci0/dev_3").is_none());
        assert_eq!(
            all.field("bluetooth.adapter.hci0.alias").unwrap().value,
            "My desk"
        );

        let ids = |all: &Description| -> Vec<String> {
            all.fields().map(|(_, field)| field.id.clone()).collect()
        };
        shown.busy.insert("hci0/dev_2".into());
        let busy = known(&shown, &found, &[]);
        assert_eq!(ids(&busy), ids(&all));
        assert!(row(&busy, "bluetooth.device.hci0/dev_2").1[0].1);
        shown.busy.clear();
        shown
            .problems
            .insert("hci0/dev_2".into(), "It failed".into());
        shown.search = Some(oneshot::channel().0);
        let failed = known(&shown, &found, &[]);
        assert_eq!(ids(&failed), ids(&all));
        assert_eq!(
            row(&failed, "bluetooth.device.hci0/dev_2").0,
            "It failed · BB:02"
        );
        assert_eq!(row(&failed, "bluetooth.new").1[0].0, "bluetooth.stop");
        assert!(shown.page(&Found::default(), &[]).is_none());
    }

    #[test]
    fn a_device_that_is_found_later_comes_last() {
        let mut shown = Shown::default();
        let named = |id: &str| Device {
            id: id.into(),
            ..Device::default()
        };
        let mut devices = [named("b"), named("c")];
        shown.put_in_order(&mut devices);
        let mut devices = [named("a"), named("b"), named("c")];
        shown.put_in_order(&mut devices);
        assert_eq!(devices.map(|device| device.id), ["b", "c", "a"]);
    }

    #[test]
    fn a_device_opens_with_its_settings() {
        let found = sorted(&objects());
        let id = "hci0/dev_1";
        let shown = Shown {
            open: Some(id.into()),
            ..Shown::default()
        };
        for all in [
            known(&shown, &found, &[]),
            known(&Shown::default(), &found, &[id]),
        ] {
            let trusted = all.field("bluetooth.at.hci0/dev_1.trusted").unwrap();
            assert_eq!(trusted.value, false);
            assert!(all.field("bluetooth.at.hci0/dev_1.wake").is_none());
            let notes = all.pages[0]
                .groups
                .iter()
                .filter_map(|group| group.note.as_deref());
            let notes: Vec<&str> = notes.collect();
            assert_eq!(
                notes,
                ["Address: AA:01\nKind: Headphones\nServices: Sound output"]
            );
        }
        assert_eq!(
            setting("bluetooth.at.hci0/dev_1.alias"),
            Some((id, "alias"))
        );
    }

    #[test]
    fn signals_about_the_strength_are_no_news() {
        let signal = |keys: &[&str]| {
            let changed: HashMap<&str, Variant<'_>> = keys
                .iter()
                .map(|key| (*key, Variant::from(1_u32)))
                .collect();
            let name = "org.freedesktop.DBus.Properties";
            let signal = zbus::Message::signal("/a", name, "PropertiesChanged");
            signal
                .build(&(DEVICE, changed, Vec::<&str>::new()))
                .unwrap()
        };
        assert!(!is_news(&signal(&["RSSI", "ManufacturerData"])));
        assert!(is_news(&signal(&["RSSI", "Connected"])));
    }
}
