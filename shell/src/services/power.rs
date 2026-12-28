use super::{AGAIN, Event, Tell};
use futures_util::StreamExt;
use std::collections::HashMap;
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::proxy::{Builder, CacheProperties};
use zbus::{Connection, OwnedVariant, Proxy};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Battery {
    pub part: f32,
    pub is_charging: bool,
    pub is_full: bool,
    pub seconds: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profiles {
    pub active: String,
    pub names: Vec<String>,
}

const CHARGING: u32 = 1;
const FULL: u32 = 4;
const BATTERY: u32 = 2;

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
                        tell.tell(Event::Problem(format!("Power profile: {error}")));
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
