use super::network::Settings;
use super::plugin::{self, Known, Places, Said};
use super::power::proxy;
use super::{Event, Tell, is_from, owner, until, words};
use crate::secret::Secret;
use futures_util::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{broadcast, oneshot};
use tokio::time::Instant;
use zbus::message::Header;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant};
use zeroize::Zeroizing;
use zestshell_common::tr;

const NAME: &str = "org.freedesktop.NetworkManager";
const MANAGER: &str = "org.freedesktop.NetworkManager.AgentManager";
const MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
const OWN_PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
const OWN_NAME: &str = "org.zest.Shell";
const TAKES_HINTS: u32 = 1;
const MAY_ASK: u32 = 1;
const IS_AGAIN: u32 = 2;
const IS_WANTED: u32 = 4;
const PATIENCE: Duration = Duration::from_secs(118);
const AGAIN: Duration = Duration::from_secs(30);
const VPN: &str = "vpn";
const MESSAGE: &str = "x-vpn-message:";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub is_shown: bool,
    pub value: Secret,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub id: u32,
    pub name: String,
    pub text: String,
    pub is_vpn: bool,
    pub is_again: bool,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Answer(u32, Vec<Field>),
    Cancel(u32),
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    PermissionDenied(String),
    UserCanceled(String),
    AgentCanceled(String),
    NoSecrets(String),
}

#[derive(Default)]
pub struct Request {
    pub name: String,
    pub uuid: String,
    pub setting: String,
    pub service: String,
    pub data: Vec<(String, String)>,
    pub secrets: Known,
    pub hints: Vec<String>,
    pub text: String,
    pub is_again: bool,
    pub kind: String,
}

struct Talk {
    asked: Asked,
    reply: oneshot::Sender<Vec<Field>>,
}

struct Agent {
    tell: Tell,
    calls: UnboundedSender<Talk>,
    cancels: broadcast::Sender<(OwnedObjectPath, String)>,
    places: Places,
}

type Answer = HashMap<String, HashMap<String, OwnedVariant>>;

fn text(settings: &Settings, group: &str, key: &str) -> Option<String> {
    let text: &str = settings.get(group)?.get(key)?.downcast_ref().ok()?;
    Some(text.to_owned())
}

fn pairs(settings: &Settings, group: &str, key: &str) -> Vec<(String, String)> {
    let read = || {
        let pairs = settings.get(group)?.get(key)?.try_clone().ok()?;
        HashMap::<String, String>::try_from(pairs).ok()
    };
    let mut pairs = Vec::from_iter(read().unwrap_or_default());
    pairs.sort();
    pairs
}

fn network(settings: &Settings) -> Option<String> {
    let ssid = settings.get("802-11-wireless")?.get("ssid")?;
    let ssid = Vec::<u8>::try_from(ssid.try_clone().ok()?).ok()?;
    Some(String::from_utf8_lossy(&ssid).into_owned())
}

fn kind(settings: &Settings, setting: &str) -> String {
    let known = match setting {
        "802-11-wireless-security" => text(settings, setting, "key-mgmt"),
        "802-1x" => settings.get(setting).and_then(|login| {
            let methods = login.get("eap")?.try_clone().ok()?;
            Vec::<String>::try_from(methods).ok()?.into_iter().next()
        }),
        _ => None,
    };
    known.unwrap_or_default()
}

fn request(settings: &Settings, setting: &str, hints: Vec<String>, flags: u32) -> Request {
    let message = hints.iter().find_map(|hint| hint.strip_prefix(MESSAGE));
    let secrets = pairs(settings, VPN, "secrets").into_iter();
    Request {
        name: network(settings)
            .or_else(|| text(settings, "connection", "id"))
            .unwrap_or_default(),
        uuid: text(settings, "connection", "uuid").unwrap_or_default(),
        service: text(settings, VPN, "service-type").unwrap_or_default(),
        data: pairs(settings, VPN, "data"),
        secrets: secrets
            .map(|(key, value)| (key, Zeroizing::new(value)))
            .collect(),
        text: message.unwrap_or_default().to_owned(),
        is_again: flags & IS_AGAIN != 0,
        kind: kind(settings, setting),
        setting: setting.to_owned(),
        hints,
    }
}

fn label(key: &str) -> String {
    match key {
        "psk" | "password" | "leap-password" => tr!("Password").into(),
        "private-key-password" | "cert-pass" => tr!("Password of the private key").into(),
        "private-key" => tr!("Private key").into(),
        "pin" => "PIN".into(),
        key if key.starts_with("wep-key") => tr!("Key").into(),
        key => key.replace('-', " "),
    }
}

fn fields(request: &Request) -> Vec<Field> {
    let hinted = || {
        let hints = request.hints.iter();
        hints
            .filter(|hint| !hint.contains(':'))
            .cloned()
            .collect::<Vec<_>>()
    };
    let keys = match (request.setting.as_str(), request.kind.as_str()) {
        ("802-11-wireless-security", "none") => vec!["wep-key0".to_owned()],
        ("802-11-wireless-security", "ieee8021x") => vec!["leap-password".to_owned()],
        ("802-11-wireless-security", _) => vec!["psk".to_owned()],
        ("802-1x", "tls") => vec!["private-key-password".to_owned()],
        ("802-1x", _) => vec!["password".to_owned()],
        ("wireguard", _) => {
            let mut hints = hinted();
            hints.retain(|hint| !hint.starts_with("peers."));
            if hints.is_empty() && request.hints.is_empty() {
                hints.push("private-key".to_owned());
            }
            hints
        }
        (VPN, _) => {
            let flags = request.data.iter().filter_map(|(key, value)| {
                let key = key.strip_suffix("-flags")?;
                (!matches!(value.as_str(), "0" | "4")).then(|| key.to_owned())
            });
            flags.collect()
        }
        _ => hinted(),
    };
    let keys = match request.setting.as_str() {
        VPN if keys.is_empty() => hinted(),
        _ => keys,
    };
    let keys = match request.setting.as_str() {
        "wireguard" => keys,
        _ if keys.is_empty() => vec!["password".to_owned()],
        _ => keys,
    };
    keys.into_iter()
        .map(|key| Field {
            label: label(&key),
            key,
            ..Field::default()
        })
        .collect()
}

fn answer(setting: &str, known: Known, fields: Vec<Field>) -> zbus::Result<Answer> {
    let typed = fields.iter().map(|field| (&field.key, field.value.text()));
    let known = known.iter().map(|(key, value)| (key, value.as_str()));
    let values: HashMap<&String, &str> = known.chain(typed).collect();
    let group = if setting == VPN {
        let values: HashMap<&str, &str> = values
            .iter()
            .map(|(key, value)| (key.as_str(), *value))
            .collect();
        let values = Variant::from(values).try_into_owned()?;
        HashMap::from([("secrets".to_owned(), values)])
    } else {
        let owned = |(key, value): (&String, &str)| {
            Ok((key.clone(), Variant::from(value).try_into_owned()?))
        };
        values.into_iter().map(owned).collect::<zbus::Result<_>>()?
    };
    Ok(Answer::from([(setting.to_owned(), group)]))
}

fn no_secrets() -> Refused {
    Refused::NoSecrets("There is no password".into())
}

fn dismissed() -> Refused {
    Refused::UserCanceled("The dialog was dismissed".into())
}

impl Agent {
    async fn find(&self, request: Request) -> Result<Answer, Refused> {
        let is_vpn = matches!(request.setting.as_str(), VPN | "wireguard");
        let said = if request.setting == VPN {
            plugin::ask(&self.places, &request).await
        } else {
            Said::Nothing
        };
        let found = match said {
            Said::Cancelled => return Err(dismissed()),
            Said::Found(found) => found,
            Said::Nothing => plugin::Found {
                fields: fields(&request),
                ..plugin::Found::default()
            },
        };
        if found.fields.is_empty() {
            if found.known.is_empty() {
                return Err(no_secrets());
            }
            return Ok(answer(&request.setting, found.known, Vec::new())?);
        }
        let (reply, typed) = oneshot::channel();
        let asked = Asked {
            id: 0,
            name: request.name,
            text: if request.text.is_empty() {
                found.text
            } else {
                request.text
            },
            is_vpn,
            is_again: request.is_again,
            fields: found.fields,
        };
        let _ = self.calls.send(Talk { asked, reply });
        let typed = typed.await.map_err(|_| dismissed())?;
        Ok(answer(&request.setting, found.known, typed)?)
    }
}

async fn cancelled(
    mut cancels: broadcast::Receiver<(OwnedObjectPath, String)>,
    path: &OwnedObjectPath,
    setting: &str,
) {
    loop {
        match cancels.recv().await {
            Ok((other, wanted)) if other == *path && wanted == setting => return,
            Err(broadcast::error::RecvError::Closed) => return,
            _ => {}
        }
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Agent {
    #[allow(clippy::too_many_arguments)]
    async fn get_secrets(
        &self,
        connection: Settings,
        connection_path: OwnedObjectPath,
        setting_name: String,
        hints: Vec<String>,
        flags: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<Answer, Refused> {
        let cancels = self.cancels.subscribe();
        if !is_from(NAME, bus, &header).await {
            let words = "Only NetworkManager can ask".into();
            return Err(Refused::PermissionDenied(words));
        }
        if flags & MAY_ASK == 0 {
            return Err(no_secrets());
        }
        let request = request(&connection, &setting_name, hints, flags);
        if flags & IS_WANTED == 0 {
            let name = &request.name;
            let words = tr!(
                "{}: A password is needed. Connect to it to enter the password",
                name
            );
            self.tell.tell(Event::Problem(words));
            return Err(no_secrets());
        }
        let gone = || Refused::AgentCanceled("The request was cancelled".into());
        tokio::select! {
            answer = self.find(request) => answer,
            () = cancelled(cancels, &connection_path, &setting_name) => Err(gone()),
            () = tokio::time::sleep(PATIENCE) => Err(gone()),
        }
    }

    async fn cancel_get_secrets(
        &self,
        connection_path: OwnedObjectPath,
        setting_name: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) {
        if is_from(NAME, bus, &header).await {
            let _ = self.cancels.send((connection_path, setting_name));
        }
    }

    fn save_secrets(&self, _connection: Settings, _connection_path: OwnedObjectPath) {}

    fn delete_secrets(&self, _connection: Settings, _connection_path: OwnedObjectPath) {}
}

struct Desk {
    tell: Tell,
    current: Option<Talk>,
    waiting: VecDeque<Talk>,
    count: u32,
}

impl Desk {
    fn show(&self) {
        let asked = self.current.as_ref().map(|talk| talk.asked.clone());
        self.tell.tell(Event::Secrets(asked.map(Box::new)));
    }

    fn next(&mut self) {
        self.waiting.retain(|talk| !talk.reply.is_closed());
        self.current = self.waiting.pop_front();
        self.show();
    }

    fn begin(&mut self, mut talk: Talk) {
        self.count = self.count.wrapping_add(1);
        talk.asked.id = self.count;
        self.waiting.push_back(talk);
        if self.current.is_none() {
            self.next();
        }
    }

    fn obey(&mut self, order: Order) {
        let (Order::Answer(id, _) | Order::Cancel(id)) = &order;
        let Some(talk) = self.current.take_if(|talk| talk.asked.id == *id) else {
            return;
        };
        if let Order::Answer(_, fields) = order {
            let _ = talk.reply.send(fields);
        }
        self.next();
    }

    async fn over(&mut self) {
        match &mut self.current {
            Some(talk) => talk.reply.closed().await,
            None => std::future::pending().await,
        }
    }
}

async fn register(bus: &Connection) -> zbus::Result<()> {
    let manager = proxy(bus, NAME, MANAGER_PATH, MANAGER).await?;
    let words = (OWN_NAME, TAKES_HINTS);
    manager.call("RegisterWithCapabilities", &words).await
}

async fn follow(
    tell: Tell,
    bus: Connection,
    orders: &mut UnboundedReceiver<Order>,
    places: Places,
) -> zbus::Result<()> {
    let (calls, mut called) = unbounded_channel();
    let agent = Agent {
        tell: tell.clone(),
        calls,
        cancels: broadcast::channel(16).0,
        places,
    };
    bus.object_server().at(OWN_PATH, agent).await?;
    let manager = proxy(&bus, NAME, MANAGER_PATH, MANAGER).await?;
    let mut owners = manager.receive_owner_changed().await?;
    let mut desk = Desk {
        tell,
        current: None,
        waiting: VecDeque::new(),
        count: 0,
    };
    let mut due = owner(&bus, NAME).await.map(|_| Instant::now());
    let mut problem = String::new();
    loop {
        tokio::select! {
            order = orders.recv() => match order {
                Some(order) => desk.obey(order),
                None => return Ok(()),
            },
            Some(talk) = called.recv() => desk.begin(talk),
            () = desk.over() => desk.next(),
            Some(new) = owners.next() => {
                due = new.is_some().then(Instant::now);
                desk.waiting.clear();
                if desk.current.take().is_some() {
                    desk.show();
                }
            }
            () = until(due) => {
                due = None;
                if let Err(error) = register(&bus).await {
                    due = Some(Instant::now() + AGAIN);
                    let error = words(&error);
                    if error != problem {
                        eprintln!("zestshell: passwords of networks: {error}");
                        problem = error;
                    }
                }
            }
        }
    }
}

pub async fn run(tell: Tell, bus: Connection, mut orders: UnboundedReceiver<Order>) {
    if let Err(error) = follow(tell, bus, &mut orders, Places::default()).await {
        eprintln!("zestshell: passwords of networks: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::super::polkit::tests::Daemon;
    use super::*;
    use smithay_client_toolkit::reexports::calloop::channel::{Channel, channel};
    use std::sync::Arc;
    use tokio::sync::Notify;
    use tokio::time::{sleep, timeout};

    const PATIENCE_OF_TEST: Duration = Duration::from_secs(10);

    fn settings(groups: &[(&str, &[(&str, Variant<'_>)])]) -> Settings {
        let group = |values: &[(&str, Variant<'_>)]| {
            let values = values.iter();
            let values = values.map(|(key, value)| {
                let value = value.try_to_owned().unwrap();
                ((*key).to_owned(), value)
            });
            values.collect()
        };
        let groups = groups.iter();
        groups
            .map(|(name, values)| ((*name).to_owned(), group(values)))
            .collect()
    }

    fn office(group: &str, values: &[(&str, Variant<'_>)]) -> Settings {
        let ssid = b"Office".to_vec();
        settings(&[
            ("connection", &[("id", "Office 1".into())]),
            ("802-11-wireless", &[("ssid", ssid.into())]),
            (group, values),
        ])
    }

    fn keys(request: &Request) -> Vec<String> {
        fields(request).into_iter().map(|field| field.key).collect()
    }

    #[test]
    fn a_wifi_network_asks_for_what_its_security_needs() {
        let security = "802-11-wireless-security";
        let ask = |group: &str, key: &str, value: Variant<'_>| {
            let settings = office(group, &[(key, value)]);
            let request = request(&settings, group, Vec::new(), MAY_ASK);
            assert_eq!(request.name, "Office");
            keys(&request)
        };
        assert_eq!(ask(security, "key-mgmt", "wpa-psk".into()), ["psk"]);
        assert_eq!(ask(security, "key-mgmt", "sae".into()), ["psk"]);
        assert_eq!(ask(security, "key-mgmt", "none".into()), ["wep-key0"]);
        let methods = |name: &str| Variant::from(vec![name.to_owned()]);
        assert_eq!(ask("802-1x", "eap", methods("peap")), ["password"]);
        let of_key = ["private-key-password"];
        assert_eq!(ask("802-1x", "eap", methods("tls")), of_key);
    }

    #[test]
    fn a_vpn_asks_for_its_hints_or_its_flags() {
        let ask = |setting: &str, data: &[(&str, &str)], hints: &[&str]| {
            let data: HashMap<String, String> = data
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect();
            let id = ("connection", [("id", "Work".into())]);
            let values = [("data", data.into())];
            let settings = settings(&[(id.0, &id.1), (VPN, &values)]);
            let hints = hints.iter().map(|hint| (*hint).to_owned()).collect();
            request(&settings, setting, hints, MAY_ASK | IS_AGAIN)
        };
        let hinted = ask(VPN, &[], &["x-vpn-message:Enter the code", "code"]);
        assert_eq!(hinted.text, "Enter the code");
        assert!(hinted.is_again);
        assert_eq!(keys(&hinted), ["code"]);
        let flagged = [("cert-pass-flags", "4"), ("password-flags", "2")];
        assert_eq!(keys(&ask(VPN, &flagged, &[])), ["password"]);
        assert_eq!(keys(&ask(VPN, &[], &[])), ["password"]);
        let tunnel = "wireguard";
        assert_eq!(keys(&ask(tunnel, &[], &[])), ["private-key"]);
        let peer = ["peers.abc.preshared-key"];
        assert!(keys(&ask(tunnel, &[], &peer)).is_empty());
    }

    struct Manager(Arc<Notify>);

    #[zbus::interface(name = "org.freedesktop.NetworkManager.AgentManager")]
    impl Manager {
        fn register_with_capabilities(&self, id: &str, abilities: u32) {
            assert_eq!((id, abilities), (OWN_NAME, TAKES_HINTS));
            self.0.notify_one();
        }
    }

    async fn asked(events: &Channel<Event>) -> Option<Asked> {
        let wait = async {
            loop {
                match events.try_recv() {
                    Ok(Event::Secrets(asked)) => return asked.map(|asked| *asked),
                    Ok(other) => panic!("{other:?}"),
                    Err(_) => sleep(Duration::from_millis(5)).await,
                }
            }
        };
        let wait = timeout(PATIENCE_OF_TEST, wait).await;
        wait.expect("nothing was asked")
    }

    async fn get(
        bus: &Connection,
        shell: &str,
        settings: &Settings,
        setting: &str,
        flags: u32,
    ) -> Result<Answer, String> {
        let agent = proxy(bus, shell, OWN_PATH, NAME_OF_AGENT).await.unwrap();
        let path = OwnedObjectPath::try_from("/1").unwrap();
        let hints: Vec<String> = Vec::new();
        let words = (settings, path, setting, hints, flags);
        let answer: zbus::Result<Answer> = agent.call("GetSecrets", &words).await;
        answer.map_err(|error| match error {
            zbus::Error::MethodError(name, ..) => {
                name.rsplit('.').next().unwrap_or_default().to_owned()
            }
            other => other.to_string(),
        })
    }

    const NAME_OF_AGENT: &str = "org.freedesktop.NetworkManager.SecretAgent";

    #[tokio::test]
    async fn networkmanager_gets_what_is_typed_and_nobody_else() {
        let daemon = Daemon::new();
        let registered = Arc::new(Notify::new());
        let made = daemon
            .connect()
            .serve_at(MANAGER_PATH, Manager(registered.clone()))
            .name(NAME);
        let networks = made.build().await.unwrap();
        let own = daemon.connect().build().await.unwrap();
        let shell = own.unique_name().unwrap().to_string();
        let (sender, events) = channel();
        let (orders, mut receiver) = unbounded_channel();
        let nowhere = Places {
            plugins: Vec::new(),
            programs: Vec::new(),
        };
        let work = async {
            let followed = follow(Tell(sender), own.clone(), &mut receiver, nowhere).await;
            followed.unwrap();
        };
        let wanted = MAY_ASK | IS_WANTED;
        let security = "802-11-wireless-security";
        let check = async move {
            registered.notified().await;
            let wifi = office(security, &[("key-mgmt", "wpa-psk".into())]);
            let answers = async {
                let mut asked = asked(&events).await.unwrap();
                assert_eq!((asked.name.as_str(), asked.is_vpn), ("Office", false));
                asked.fields[0].value.add("orange 1");
                let answer = Order::Answer(asked.id, asked.fields);
                orders.send(answer).unwrap();
            };
            let call = get(&networks, &shell, &wifi, security, wanted);
            let (answer, ()) = tokio::join!(call, answers);
            let answer = answer.unwrap();
            let typed: &str = answer[security]["psk"].downcast_ref().unwrap();
            assert_eq!(typed, "orange 1");
            assert_eq!(asked(&events).await, None);

            let work = settings(&[("connection", &[("id", "Work".into())]), (VPN, &[])]);
            let answers = async {
                let mut asked = asked(&events).await.unwrap();
                assert!(asked.is_vpn);
                asked.fields[0].value.add("pear");
                let answer = Order::Answer(asked.id, asked.fields);
                orders.send(answer).unwrap();
            };
            let call = get(&networks, &shell, &work, VPN, wanted);
            let (answer, ()) = tokio::join!(call, answers);
            let secrets = pairs(&answer.unwrap(), VPN, "secrets");
            assert_eq!(secrets, [("password".to_owned(), "pear".to_owned())]);
            assert_eq!(asked(&events).await, None);

            let answers = async {
                let asked = asked(&events).await.unwrap();
                orders.send(Order::Cancel(asked.id)).unwrap();
            };
            let call = get(&networks, &shell, &work, VPN, wanted);
            let (answer, ()) = tokio::join!(call, answers);
            assert_eq!(answer.unwrap_err(), "UserCanceled");
            assert_eq!(asked(&events).await, None);

            let cancels = async {
                asked(&events).await.unwrap();
                let agent = proxy(&networks, &shell, OWN_PATH, NAME_OF_AGENT).await;
                let path = OwnedObjectPath::try_from("/1").unwrap();
                let agent = agent.unwrap();
                let done: () = agent.call("CancelGetSecrets", &(path, VPN)).await.unwrap();
                done
            };
            let call = get(&networks, &shell, &work, VPN, wanted);
            let (answer, ()) = tokio::join!(call, cancels);
            assert_eq!(answer.unwrap_err(), "AgentCanceled");
            assert_eq!(asked(&events).await, None);

            let silent = get(&networks, &shell, &work, VPN, 0).await;
            assert_eq!(silent.unwrap_err(), "NoSecrets");
            let unwanted = get(&networks, &shell, &work, VPN, MAY_ASK).await;
            assert_eq!(unwanted.unwrap_err(), "NoSecrets");
            assert!(matches!(events.try_recv(), Ok(Event::Problem(_))));
            let stranger = daemon.connect().build().await.unwrap();
            let theft = get(&stranger, &shell, &work, VPN, wanted).await;
            assert_eq!(theft.unwrap_err(), "PermissionDenied");
            drop(orders);
        };
        let all = async { tokio::join!(work, check) };
        timeout(PATIENCE_OF_TEST * 3, all).await.unwrap();
    }
}
