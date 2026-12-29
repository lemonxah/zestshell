use super::{AGAIN, Event, Tell};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::num::NonZero;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::proxy::{Builder, CacheProperties};
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Proxy};
use zestshell_common::tr;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Battery {
    pub part: f32,
    pub is_charging: bool,
    pub is_full: bool,
    pub seconds: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    Mouse,
    Keyboard,
    Headset,
    Controller,
    Phone,
    #[default]
    Other,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Charge {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub part: Option<f32>,
    pub is_charging: bool,
    pub open: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    pub active: String,
    pub names: Vec<String>,
}

const CHARGING: u32 = 1;
const FULL: u32 = 4;
const BATTERY: u32 = 2;
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const TOGETHER: Duration = Duration::from_millis(400);

fn kind(number: u32) -> Option<Kind> {
    Some(match number {
        1 | 4 => return None,
        5 => Kind::Mouse,
        6 => Kind::Keyboard,
        8 => Kind::Phone,
        12 => Kind::Controller,
        17..=19 => Kind::Headset,
        _ => Kind::Other,
    })
}

pub async fn proxy(
    bus: &Connection,
    name: &str,
    path: &str,
    interface: &str,
) -> zbus::Result<Proxy<'static>> {
    Builder::new(bus)
        .destination(name.to_owned())
        .path(path.to_owned())
        .interface(interface.to_owned())
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

pub async fn changes(
    bus: &Connection,
    name: &str,
    path: &str,
) -> zbus::Result<zbus::proxy::SignalStream<'static>> {
    proxy(bus, name, path, "org.freedesktop.DBus.Properties")
        .await?
        .receive_signal("PropertiesChanged")
        .await
}

async fn read_battery(proxy: &Proxy<'_>) -> zbus::Result<Option<Battery>> {
    let is_there: bool = proxy.get_property("IsPresent").await?;
    let kind: u32 = proxy.get_property("Type").await?;
    if !is_there || kind != BATTERY {
        return Ok(None);
    }
    let state: u32 = proxy.get_property("State").await?;
    let part: f64 = proxy.get_property("Percentage").await?;
    let is_charging = state == CHARGING;
    let seconds = if is_charging {
        proxy.get_property("TimeToFull").await?
    } else {
        proxy.get_property("TimeToEmpty").await?
    };
    Ok(Some(Battery {
        part: (part / 100.0) as f32,
        is_charging,
        is_full: state == FULL,
        seconds,
    }))
}

pub async fn battery(tell: Tell, bus: Connection) {
    const NAME: &str = "org.freedesktop.UPower";
    const PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
    let follow = async || -> zbus::Result<()> {
        let device = proxy(&bus, NAME, PATH, "org.freedesktop.UPower.Device").await?;
        let mut changed = changes(&bus, NAME, PATH).await?;
        let mut last = None;
        loop {
            let battery = read_battery(&device).await?;
            if last.as_ref() != Some(&battery) {
                tell.tell(Event::Battery(battery.clone()));
                last = Some(battery);
            }
            if changed.next().await.is_none() {
                return Ok(());
            }
        }
    };
    if let Err(error) = follow().await {
        eprintln!("zestshell: battery: {error}");
    }
}

async fn read_charge(bus: &Connection, path: &str) -> zbus::Result<Option<Charge>> {
    let device = proxy(bus, UPOWER, path, DEVICE).await?;
    let number: u32 = device.get_property("Type").await?;
    let supplies: bool = device.get_property("PowerSupply").await?;
    let is_there: bool = device.get_property("IsPresent").await?;
    let Some(kind) = kind(number).filter(|_| is_there && !supplies) else {
        return Ok(None);
    };
    let state: u32 = device.get_property("State").await?;
    let part: f64 = device.get_property("Percentage").await?;
    let name: String = device.get_property("Model").await?;
    Ok(Some(Charge {
        id: path.to_owned(),
        name: if name.is_empty() {
            "Battery".into()
        } else {
            name
        },
        kind,
        part: Some((part / 100.0).clamp(0.0, 1.0) as f32),
        is_charging: state == CHARGING,
        open: None,
    }))
}

async fn read_charges(bus: &Connection) -> zbus::Result<Vec<Charge>> {
    let service = proxy(bus, UPOWER, UPOWER_PATH, UPOWER).await?;
    let paths: Vec<OwnedObjectPath> = service.call("EnumerateDevices", &()).await?;
    let mut charges = Vec::new();
    for path in paths {
        if let Ok(Some(charge)) = read_charge(bus, path.as_str()).await {
            charges.push(charge);
        }
    }
    charges.sort_by(|one, other| one.name.cmp(&other.name).then(one.id.cmp(&other.id)));
    Ok(charges)
}

pub async fn devices(tell: Tell, bus: Connection) {
    let follow = async || -> zbus::Result<()> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(UPOWER)
            .path_namespace(UPOWER_PATH)
            .build()?;
        let mut signals = MessageStream::for_match_rule(rule, &bus, NonZero::new(64)).await?;
        let mut last = Vec::new();
        loop {
            let charges = read_charges(&bus).await?;
            if charges != last {
                tell.tell(Event::Devices(charges.clone()));
                last = charges;
            }
            if signals.next().await.is_none() {
                return Ok(());
            }
            let settled = async { while signals.next().await.is_some() {} };
            let _ = tokio::time::timeout(TOGETHER, settled).await;
        }
    };
    if let Err(error) = follow().await {
        eprintln!("zestshell: batteries of devices: {error}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Critical,
    Low,
    Fine,
}

pub fn level(part: f32, low: u32, critical: u32) -> Level {
    let percent = (part * 100.0).round() as u32;
    if percent <= critical {
        Level::Critical
    } else if percent <= low {
        Level::Low
    } else {
        Level::Fine
    }
}

#[derive(Debug, Default)]
pub struct Warned(HashMap<String, Level>);

impl Warned {
    pub fn is_news(&mut self, id: &str, part: f32, is_charging: bool, levels: (u32, u32)) -> bool {
        let level = if is_charging {
            Level::Fine
        } else {
            level(part, levels.0, levels.1)
        };
        let before = self.0.insert(id.to_owned(), level);
        level < before.unwrap_or(Level::Fine)
    }

    pub fn keep(&mut self, is_there: impl Fn(&str) -> bool) {
        self.0.retain(|id, _| is_there(id));
    }
}

async fn read_profiles(proxy: &Proxy<'_>) -> zbus::Result<Profiles> {
    let active: String = proxy.get_property("ActiveProfile").await?;
    let list: Vec<HashMap<String, OwnedVariant>> = proxy.get_property("Profiles").await?;
    let names = list
        .iter()
        .filter_map(|profile| {
            let name: &str = profile.get("Profile")?.downcast_ref().ok()?;
            Some(name.to_owned())
        })
        .collect();
    Ok(Profiles { active, names })
}

pub async fn profiles(tell: Tell, bus: Connection, mut orders: UnboundedReceiver<String>) {
    const PLACES: [(&str, &str); 2] = [
        (
            "org.freedesktop.UPower.PowerProfiles",
            "/org/freedesktop/UPower/PowerProfiles",
        ),
        ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
    ];
    for (name, path) in PLACES {
        let Ok(service) = proxy(&bus, name, path, name).await else {
            continue;
        };
        let Ok(first) = read_profiles(&service).await else {
            continue;
        };
        let Ok(mut changed) = changes(&bus, name, path).await else {
            continue;
        };
        tell.tell(Event::Profiles(first));
        loop {
            tokio::select! {
                order = orders.recv() => {
                    let Some(profile) = order else { return };
                    if let Err(error) = service.set_property("ActiveProfile", profile).await {
                        tell.tell(Event::Problem(tr!("Power profile: {}", error)));
                    }
                }
                signal = changed.next() => if signal.is_none() {
                    break;
                },
            }
            if let Ok(profiles) = read_profiles(&service).await {
                tell.tell(Event::Profiles(profiles));
            }
        }
        tokio::time::sleep(AGAIN).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_battery_is_told_once_for_each_level() {
        let mut warned = Warned::default();
        let mut news = |part: f32, charging: bool| warned.is_news("a", part, charging, (15, 5));
        assert!(!news(0.4, false));
        assert!(news(0.15, false) && !news(0.12, false));
        assert!(news(0.05, false) && !news(0.04, false));
        assert!(!news(0.08, false));
        assert!(!news(0.08, true));
        assert!(news(0.09, false));
        warned.keep(|_| false);
        assert!(warned.is_news("a", 0.1, false, (15, 5)));
    }
}
