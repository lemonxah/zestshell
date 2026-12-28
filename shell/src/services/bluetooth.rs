use super::power::proxy;
use super::{AGAIN, Event, SOON, Tell, is_change, until};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::num::NonZero;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::Instant;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

const NAME: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const TOGETHER: Duration = Duration::from_millis(200);

type Values = HashMap<String, OwnedVariant>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Values>>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub path: String,
    pub name: String,
    pub icon: String,
    pub is_connected: bool,
    pub is_paired: bool,
    pub battery: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bluetooth {
    pub is_there: bool,
    pub is_on: bool,
    pub is_searching: bool,
    pub devices: Vec<Device>,
}

impl Bluetooth {
    pub fn connected(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| device.is_connected)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Power(bool),
    Search(bool),
    Connect(String),
    Disconnect(String),
    Forget(String),
}

fn truth(values: &Values, key: &str) -> bool {
    values
        .get(key)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn words(values: &Values, key: &str) -> Option<String> {
    let text: &str = values.get(key)?.downcast_ref().ok()?;
    Some(text.to_owned())
}

fn read(objects: &Objects) -> (Bluetooth, Option<String>) {
    let mut bluetooth = Bluetooth::default();
    let mut adapter = None;
    let mut paths: Vec<_> = objects.keys().collect();
    paths.sort_by_key(|path| path.to_string());
    for path in paths {
        let parts = &objects[path];
        if let Some(values) = parts.get(ADAPTER)
            && adapter.is_none()
        {
            adapter = Some(path.to_string());
            bluetooth.is_there = true;
            bluetooth.is_on = truth(values, "Powered");
            bluetooth.is_searching = truth(values, "Discovering");
        }
        let Some(values) = parts.get(DEVICE) else {
            continue;
        };
        let is_paired = truth(values, "Paired");
        let Some(name) =
            words(values, "Name").or_else(|| is_paired.then(|| words(values, "Alias")).flatten())
        else {
            continue;
        };
        bluetooth.devices.push(Device {
            path: path.to_string(),
            name,
            icon: words(values, "Icon").unwrap_or_default(),
            is_connected: truth(values, "Connected"),
            is_paired,
            battery: parts
                .get(BATTERY)
                .and_then(|values| values.get("Percentage")?.downcast_ref::<u8>().ok()),
        });
    }
    bluetooth.devices.sort_by(|one, other| {
        let rank = |device: &Device| (!device.is_connected, !device.is_paired);
        rank(one)
            .cmp(&rank(other))
            .then_with(|| one.name.cmp(&other.name))
    });
    (bluetooth, adapter)
}

async fn load(bus: &Connection) -> zbus::Result<(Bluetooth, Option<String>)> {
    let manager = proxy(bus, NAME, "/", "org.freedesktop.DBus.ObjectManager").await?;
    let objects: Objects = manager.call("GetManagedObjects", &()).await?;
    Ok(read(&objects))
}

async fn act(bus: Connection, adapter: String, order: Order) -> zbus::Result<()> {
    let device = async |path: &str| proxy(&bus, NAME, path, DEVICE).await;
    let own = proxy(&bus, NAME, &adapter, ADAPTER).await?;
    match order {
        Order::Power(on) => Ok(own.set_property("Powered", on).await?),
        Order::Search(true) => {
            let filter: HashMap<&str, Variant<'_>> = HashMap::new();
            let _: () = own.call("SetDiscoveryFilter", &(filter,)).await?;
            own.call("StartDiscovery", &()).await
        }
        Order::Search(false) => own.call("StopDiscovery", &()).await,
        Order::Connect(path) => {
            let device = device(&path).await?;
            if !device.get_property::<bool>("Paired").await? {
                let _: () = device.call("Pair", &()).await?;
                device.set_property("Trusted", true).await?;
            }
            device.call("Connect", &()).await
        }
        Order::Disconnect(path) => device(&path).await?.call("Disconnect", &()).await,
        Order::Forget(path) => {
            let path = OwnedObjectPath::try_from(path)?;
            own.call("RemoveDevice", &(path,)).await
        }
    }
}

struct Agent;

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    fn request_confirmation(&self, _device: OwnedObjectPath, _passkey: u32) {}

    fn request_authorization(&self, _device: OwnedObjectPath) {}

    fn authorize_service(&self, _device: OwnedObjectPath, _uuid: String) {}

    fn cancel(&self) {}
}

async fn serve(
    tell: &Tell,
    bus: &Connection,
    orders: &mut UnboundedReceiver<Order>,
    works: &mut bool,
) -> zbus::Result<()> {
    const AGENT: &str = "/org/zest/Shell/Bluetooth";
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(NAME)
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, bus, NonZero::new(64)).await?;
    let (mut last, mut adapter) = load(bus).await?;
    tell.tell(Event::Bluetooth(last.clone()));
    let _ = bus.object_server().at(AGENT, Agent).await;
    let agents = proxy(bus, NAME, "/org/bluez", "org.bluez.AgentManager1").await?;
    let own = OwnedObjectPath::try_from(AGENT)?;
    let _ = agents
        .call::<_, _, ()>("RegisterAgent", &(own, "NoInputNoOutput"))
        .await;
    *works = true;
    let mut due = None;
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else { return Ok(()) };
                let Some(adapter) = adapter.clone() else { continue };
                let (tell, bus) = (tell.clone(), bus.clone());
                tokio::task::spawn_local(async move {
                    if let Err(error) = act(bus, adapter, order).await {
                        tell.tell(Event::Problem(format!("Bluetooth: {error}")));
                    }
                });
                continue;
            }
            signal = signals.next() => {
                let Some(signal) = signal else { return Ok(()) };
                if signal.is_ok_and(|signal| is_change(&signal)) {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                continue;
            }
            () = until(due) => {}
        }
        due = None;
        let (new, own) = load(bus).await?;
        adapter = own;
        if new != last {
            last = new;
            tell.tell(Event::Bluetooth(last.clone()));
        }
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
                eprintln!("zestshell: Bluetooth: {error}");
            }
            tell.tell(Event::Bluetooth(Bluetooth::default()));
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

    #[test]
    fn devices_without_a_name_are_left_out_and_connected_ones_come_first() {
        let values = |pairs: &[(&str, Variant<'_>)]| -> Values {
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap()))
                .collect()
        };
        let device =
            |pairs: &[(&str, Variant<'_>)]| HashMap::from([(DEVICE.to_owned(), values(pairs))]);
        let path = |text: &str| OwnedObjectPath::try_from(text).unwrap();
        let mut objects = Objects::from([
            (
                path("/org/bluez/hci0"),
                HashMap::from([(
                    ADAPTER.to_owned(),
                    values(&[("Powered", Variant::from(true))]),
                )]),
            ),
            (
                path("/org/bluez/hci0/a"),
                device(&[("Name", "Mouse".into()), ("Paired", true.into())]),
            ),
            (
                path("/org/bluez/hci0/b"),
                device(&[("Alias", "AA-BB".into())]),
            ),
            (
                path("/org/bluez/hci0/c"),
                device(&[("Name", "Phones".into()), ("Connected", true.into())]),
            ),
        ]);
        objects
            .get_mut(&path("/org/bluez/hci0/c"))
            .unwrap()
            .insert(BATTERY.into(), values(&[("Percentage", 70_u8.into())]));
        let (bluetooth, adapter) = read(&objects);
        assert_eq!(adapter.as_deref(), Some("/org/bluez/hci0"));
        assert!(bluetooth.is_there && bluetooth.is_on);
        let names: Vec<&str> = bluetooth.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Phones", "Mouse"]);
        assert_eq!(bluetooth.devices[0].battery, Some(70));
    }
}
