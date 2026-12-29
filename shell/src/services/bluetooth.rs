use super::pairing::{self, Agent, Answer, Call, Desk, Given};
use super::power::proxy;
use super::{AGAIN, Event, SOON, Tell, is_change, until, words as detail};
use futures_util::StreamExt;
use std::collections::{HashMap, HashSet};
use std::num::NonZero;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};
use zestshell_common::tr;

pub const NAME: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENTS: &str = "org.bluez.AgentManager1";
const AGENTS_PATH: &str = "/org/bluez";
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
    pub is_busy: bool,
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
    Answer(u32, Answer),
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
            is_busy: false,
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

async fn join(bus: &Connection, path: &str, is_paired: bool) -> zbus::Result<()> {
    let device = proxy(bus, NAME, path, DEVICE).await?;
    if !is_paired {
        let paired: zbus::Result<()> = device.call("Pair", &()).await;
        match paired {
            Err(error) if !is_known(&error) => return Err(error),
            _ => device.set_property("Trusted", true).await?,
        }
    }
    device.call("Connect", &()).await
}

fn is_known(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, ..) if name.ends_with(".AlreadyExists"))
}

fn problem(error: &zbus::Error) -> String {
    let words = detail(error);
    let zbus::Error::MethodError(name, ..) = error else {
        return words;
    };
    let last = name.rsplit('.').next().unwrap_or_default();
    let known = match last {
        "AuthenticationFailed" => tr!("The pairing failed. The code may be wrong"),
        "AuthenticationCanceled" => tr!("The pairing was cancelled"),
        "AuthenticationRejected" => tr!("The pairing was refused"),
        "AuthenticationTimeout" => tr!("The pairing took too long"),
        "ConnectionAttemptFailed" => tr!("The device does not answer"),
        "InProgress" => tr!("It is already being connected"),
        _ if words.contains("page-timeout") || words.contains("Host is down") => {
            tr!("The device does not answer")
        }
        _ => return words,
    };
    known.into()
}

async fn act(bus: &Connection, adapter: &str, order: Order) -> zbus::Result<()> {
    let device = async |path: &str| proxy(bus, NAME, path, DEVICE).await;
    let own = proxy(bus, NAME, adapter, ADAPTER).await?;
    match order {
        Order::Power(on) => Ok(own.set_property("Powered", on).await?),
        Order::Search(true) => {
            let filter: HashMap<&str, Variant<'_>> = HashMap::new();
            let _: () = own.call("SetDiscoveryFilter", &(filter,)).await?;
            own.call("StartDiscovery", &()).await
        }
        Order::Search(false) => own.call("StopDiscovery", &()).await,
        Order::Connect(path) => {
            let is_paired = device(&path).await?.get_property("Paired").await?;
            join(bus, &path, is_paired).await
        }
        Order::Disconnect(path) => device(&path).await?.call("Disconnect", &()).await,
        Order::Forget(path) => {
            let path = OwnedObjectPath::try_from(path)?;
            own.call("RemoveDevice", &(path,)).await
        }
        Order::Answer(..) => Ok(()),
    }
}

async fn trust(bus: &Connection, path: &str, connects: bool) -> zbus::Result<()> {
    let device = proxy(bus, NAME, path, DEVICE).await?;
    device.set_property("Trusted", true).await?;
    if connects && !device.get_property::<bool>("Connected").await? {
        let _: () = device.call("Connect", &()).await?;
    }
    Ok(())
}

struct Work {
    tell: Tell,
    bus: Connection,
    calls: UnboundedSender<Call>,
    known: Bluetooth,
    adapter: Option<String>,
    busy: HashSet<String>,
    foreign: HashSet<String>,
    refused: HashSet<String>,
    desk: Desk,
}

impl Work {
    fn show(&self) {
        let mut shown = self.known.clone();
        for device in &mut shown.devices {
            device.is_busy = self.busy.contains(&device.path);
        }
        self.tell.tell(Event::Bluetooth(shown));
    }

    fn name_of(&self, path: &str) -> String {
        let known = self.known.devices.iter().find(|one| one.path == path);
        known.map_or_else(|| "Bluetooth".into(), |device| device.name.clone())
    }

    fn start(&self, path: String, work: impl Future<Output = zbus::Result<()>> + 'static) {
        let name = self.name_of(&path);
        let calls = self.calls.clone();
        tokio::task::spawn_local(async move {
            let error = work.await.err();
            let words = error.map(|error| format!("{name}: {}", problem(&error)));
            let _ = calls.send(Call::Done(path, words));
        });
    }

    fn trust(&self, path: String, connects: bool) {
        let (bus, device) = (self.bus.clone(), path.clone());
        self.start(path, async move { trust(&bus, &device, connects).await });
    }

    fn obey(&mut self, order: Order) {
        let bus = self.bus.clone();
        if let Order::Answer(id, answer) = order {
            let device = self.desk.about(id).map(str::to_owned);
            if let Some(path) = device.filter(|_| answer == Answer::No) {
                self.foreign.remove(&path);
                self.refused.insert(path);
            }
            match self.desk.answer(id, answer) {
                Given::Stopped(path) => {
                    tokio::task::spawn_local(async move {
                        if let Ok(device) = proxy(&bus, NAME, &path, DEVICE).await {
                            let _: zbus::Result<()> = device.call("CancelPairing", &()).await;
                        }
                    });
                }
                Given::Allowed(path) => self.trust(path, false),
                Given::Nothing => {}
            }
            return;
        }
        let Some(adapter) = self.adapter.clone() else {
            return;
        };
        let path = match &order {
            Order::Connect(path) if !self.busy.insert(path.clone()) => return,
            Order::Connect(path) => {
                self.refused.remove(path);
                self.show();
                path.clone()
            }
            Order::Disconnect(path) | Order::Forget(path) => path.clone(),
            _ => String::new(),
        };
        self.start(path, async move { act(&bus, &adapter, order).await });
    }

    fn hear(&mut self, call: Call) {
        match call {
            Call::Ask(asked) => {
                let is_own = self.busy.contains(&asked.device);
                if !is_own && !matches!(asked.ask, pairing::Ask::Service(_)) {
                    self.foreign.insert(asked.device.clone());
                }
                self.desk.ask(asked, is_own);
            }
            Call::Cancel => self.desk.close(),
            Call::Done(path, problem) => {
                let is_refused = self.refused.remove(&path);
                if let Some(problem) = problem.filter(|_| !is_refused) {
                    self.tell.tell(Event::Problem(problem));
                }
                if self.desk.is_about(&path) {
                    self.desk.close();
                }
                if self.busy.remove(&path) {
                    self.show();
                }
            }
        }
    }

    async fn load(&mut self) -> zbus::Result<()> {
        let (new, adapter) = load(&self.bus).await?;
        self.adapter = adapter;
        for device in &new.devices {
            let path = &device.path;
            let before = self.known.devices.iter().find(|one| one.path == *path);
            let is_new = device.is_paired && before.is_none_or(|before| !before.is_paired);
            let is_gone = !device.is_connected && before.is_some_and(|one| one.is_connected);
            if (is_new || is_gone) && self.desk.is_shown_for(path) {
                self.desk.close();
            }
            if is_new && self.foreign.remove(path) {
                self.trust(path.clone(), true);
            } else if is_gone {
                self.foreign.remove(path);
            }
        }
        if new != self.known {
            self.known = new;
            self.show();
        }
        Ok(())
    }

    fn forget(&mut self) {
        self.known = Bluetooth::default();
        self.adapter = None;
        self.busy.clear();
        self.foreign.clear();
        self.refused.clear();
        self.desk.close();
        self.show();
    }
}

async fn register(bus: &Connection) -> zbus::Result<()> {
    let agents = proxy(bus, NAME, AGENTS_PATH, AGENTS).await?;
    let own = OwnedObjectPath::try_from(pairing::PATH)?;
    let words = (&own, "KeyboardDisplay");
    let registered: zbus::Result<()> = agents.call("RegisterAgent", &words).await;
    if let Err(error) = registered
        && !is_known(&error)
    {
        return Err(error);
    }
    agents.call("RequestDefaultAgent", &(&own,)).await
}

async fn unregister(bus: &Connection) -> zbus::Result<()> {
    let agents = proxy(bus, NAME, AGENTS_PATH, AGENTS).await?;
    let own = OwnedObjectPath::try_from(pairing::PATH)?;
    agents.call("UnregisterAgent", &(own,)).await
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
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, bus, NonZero::new(64)).await?;
    let manager = proxy(bus, NAME, AGENTS_PATH, AGENTS).await?;
    let mut owners = manager.receive_owner_changed().await?;
    let (calls, mut called) = unbounded_channel();
    let (known, adapter) = load(bus).await?;
    let mut work = Work {
        tell: tell.clone(),
        bus: bus.clone(),
        calls: calls.clone(),
        known,
        adapter,
        busy: HashSet::new(),
        foreign: HashSet::new(),
        refused: HashSet::new(),
        desk: Desk::new(tell.clone()),
    };
    work.show();
    let _ = bus.object_server().remove::<Agent, _>(pairing::PATH).await;
    let _ = bus
        .object_server()
        .at(pairing::PATH, Agent::new(calls))
        .await;
    if let Err(error) = register(bus).await {
        eprintln!("zestshell: Bluetooth: {}", detail(&error));
    }
    let mut is_there = true;
    *works = true;
    let mut due = None;
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else {
                    let _ = unregister(bus).await;
                    return Ok(());
                };
                work.obey(order);
                continue;
            }
            Some(call) = called.recv() => {
                work.hear(call);
                continue;
            }
            () = work.desk.over() => {
                work.desk.close();
                continue;
            }
            Some(new) = owners.next() => {
                if new.is_some() {
                    return Ok(());
                }
                is_there = false;
                due = None;
                work.forget();
                continue;
            }
            signal = signals.next() => {
                let Some(signal) = signal else { return Ok(()) };
                if is_there && signal.is_ok_and(|signal| is_change(&signal)) {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                continue;
            }
            () = until(due) => {}
        }
        due = None;
        work.load().await?;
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
        let pause = tokio::time::sleep(if works { SOON } else { AGAIN * 6 });
        tokio::select! {
            () = pause => {}
            None = orders.recv(), if !works => return,
        }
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

    use super::super::polkit::tests::Daemon;
    use super::pairing::{Ask, Pairing};
    use smithay_client_toolkit::reexports::calloop::channel::{Channel, channel};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::time::{sleep, timeout};
    use zbus::interface;

    const PHONES: &str = "/org/bluez/hci0/dev_AA_01";
    const PATIENCE: Duration = Duration::from_secs(10);

    #[derive(Clone, Default)]
    struct Said(Arc<Mutex<Vec<String>>>);

    impl Said {
        fn say(&self, words: &str) {
            self.0.lock().unwrap().push(words.to_owned());
        }

        fn has(&self, words: &str) -> bool {
            self.0.lock().unwrap().iter().any(|said| said == words)
        }

        async fn wait(&self, words: &str) {
            let wait = async {
                while !self.has(words) {
                    sleep(Duration::from_millis(5)).await;
                }
            };
            let found = timeout(PATIENCE, wait).await;
            assert!(found.is_ok(), "{words}: {:?}", self.0.lock().unwrap());
        }
    }

    struct Agents(Said);

    #[interface(name = "org.bluez.AgentManager1")]
    impl Agents {
        fn register_agent(&self, path: OwnedObjectPath, ability: &str) {
            self.0.say(&format!("{path} {ability}"));
        }

        fn request_default_agent(&self, _path: OwnedObjectPath) {
            self.0.say("default");
        }

        fn unregister_agent(&self, path: OwnedObjectPath) {
            self.0.say(&format!("{path} left"));
        }
    }

    #[derive(Clone, Default)]
    struct Phones {
        said: Said,
        is_paired: Arc<AtomicBool>,
    }

    struct All(Phones);

    #[interface(name = "org.freedesktop.DBus.ObjectManager")]
    impl All {
        fn get_managed_objects(&self) -> Objects {
            let is_paired = self.0.is_paired.load(Ordering::Relaxed);
            let part = |name: &str, values: &[(&str, Variant<'_>)]| {
                let values = values.iter();
                let values = values.map(|(key, value)| {
                    let value = value.try_to_owned().unwrap();
                    ((*key).to_owned(), value)
                });
                HashMap::from([(name.to_owned(), values.collect())])
            };
            let path = |path: &str| OwnedObjectPath::try_from(path).unwrap();
            let phones = [("Name", "Phones".into()), ("Paired", is_paired.into())];
            Objects::from([
                (
                    path("/org/bluez/hci0"),
                    part(ADAPTER, &[("Powered", true.into())]),
                ),
                (path(PHONES), part(DEVICE, &phones)),
            ])
        }
    }

    async fn ask<B>(bus: &Connection, to: &str, method: &str, body: &B) -> zbus::Result<()>
    where
        B: serde::ser::Serialize + zbus::DynamicType,
    {
        let agent = proxy(bus, to, pairing::PATH, "org.bluez.Agent1").await?;
        agent.call_method(method, body).await.map(|_| ())
    }

    #[interface(name = "org.bluez.Device1")]
    impl Phones {
        #[zbus(property)]
        fn alias(&self) -> &str {
            "Phones"
        }

        #[zbus(property)]
        fn paired(&self) -> bool {
            self.is_paired.load(Ordering::Relaxed)
        }

        #[zbus(property)]
        fn connected(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn trusted(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn set_trusted(&self, is_trusted: bool) {
            self.said.say(&format!("trusted {is_trusted}"));
        }

        fn connect(&self) {
            self.said.say("connect");
        }

        fn cancel_pairing(&self) {
            self.said.say("cancelled");
        }

        async fn pair(
            &self,
            #[zbus(header)] header: zbus::message::Header<'_>,
            #[zbus(connection)] bus: &Connection,
        ) -> zbus::fdo::Result<()> {
            let shell = header.sender().unwrap().to_string();
            let path = OwnedObjectPath::try_from(PHONES).unwrap();
            let asked = ask(bus, &shell, "RequestConfirmation", &(path, 7_u32)).await;
            self.said.say(&format!("same {}", asked.is_ok()));
            asked.map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
        }
    }

    async fn asked(events: &Channel<Event>) -> Option<Pairing> {
        let wait = async {
            loop {
                match events.try_recv() {
                    Ok(Event::Pairing(pairing)) => return pairing,
                    Ok(_) => {}
                    Err(_) => sleep(Duration::from_millis(5)).await,
                }
            }
        };
        timeout(PATIENCE, wait).await.expect("no pairing was told")
    }

    async fn serve_all(daemon: &Daemon, said: &Said) -> Connection {
        let phones = Phones {
            said: said.clone(),
            ..Phones::default()
        };
        let made = daemon
            .connect()
            .serve_at("/", All(phones.clone()))
            .serve_at(PHONES, phones)
            .serve_at(AGENTS_PATH, Agents(said.clone()))
            .name(NAME);
        made.build().await.unwrap()
    }

    #[tokio::test]
    async fn pairings_of_both_sides_are_asked_and_trusted() {
        let daemon = Daemon::new();
        let said = Said::default();
        let bluez = serve_all(&daemon, &said).await;
        let own = daemon.connect().build().await.unwrap();
        let shell = own.unique_name().unwrap().to_string();
        let (sender, events) = channel();
        let (orders, receiver) = unbounded_channel();
        let path = || OwnedObjectPath::try_from(PHONES).unwrap();
        let work = run(Tell(sender), own.clone(), receiver);
        let check = async move {
            said.wait("default").await;
            assert!(said.has(&format!("{} KeyboardDisplay", pairing::PATH)));

            orders.send(Order::Connect(PHONES.into())).unwrap();
            let pairing = asked(&events).await.unwrap();
            assert_eq!((pairing.name.as_str(), pairing.is_own), ("Phones", true));
            assert_eq!(pairing.ask, Ask::Same(7));
            let yes = Order::Answer(pairing.id, Answer::Yes);
            orders.send(yes).unwrap();
            said.wait("same true").await;
            said.wait("trusted true").await;
            said.wait("connect").await;
            assert_eq!(asked(&events).await, None);
            said.0.lock().unwrap().clear();

            let typed = |count: u16| (path(), 123_u32, count);
            for count in 0..=1 {
                let shown = ask(&bluez, &shell, "DisplayPasskey", &typed(count)).await;
                shown.unwrap();
                let pairing = asked(&events).await.unwrap();
                assert_eq!(pairing.ask, Ask::ShownPasskey(123, count.into()));
                assert!(!pairing.is_own);
            }
            let phones = bluez.object_server();
            let phones = phones.interface::<_, Phones>(PHONES).await.unwrap();
            let paired = phones.get().await;
            paired.is_paired.store(true, Ordering::Relaxed);
            let emitter = phones.signal_emitter();
            paired.paired_changed(emitter).await.unwrap();
            drop(paired);
            assert_eq!(asked(&events).await, None);
            said.wait("trusted true").await;
            said.wait("connect").await;

            let about = (path(),);
            let asks = ask(&bluez, &shell, "RequestPasskey", &about);
            let answers = async {
                let pairing = asked(&events).await.unwrap();
                orders.send(Order::Answer(pairing.id, Answer::No)).unwrap();
            };
            let (refused, ()) = tokio::join!(asks, answers);
            let error = refused.unwrap_err();
            let zbus::Error::MethodError(name, ..) = &error else {
                panic!("{error}");
            };
            assert_eq!(name.as_str(), "org.bluez.Error.Rejected");
            assert_eq!(asked(&events).await, None);

            let shown = ask(&bluez, &shell, "DisplayPinCode", &(path(), "12")).await;
            shown.unwrap();
            assert!(asked(&events).await.is_some());
            ask(&bluez, &shell, "Cancel", &()).await.unwrap();
            assert_eq!(asked(&events).await, None);

            let stranger = daemon.connect().build().await.unwrap();
            let asks = ask(&stranger, &shell, "RequestAuthorization", &about);
            assert!(asks.await.is_err());

            drop(orders);
            said.wait(&format!("{} left", pairing::PATH)).await;
        };
        let local = tokio::task::LocalSet::new();
        let all = local.run_until(async { tokio::join!(work, check) });
        timeout(PATIENCE * 3, all).await.unwrap();
    }
}
