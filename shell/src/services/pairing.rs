use super::bluetooth::NAME;
use super::power::proxy;
use super::{Event, Tell, is_from, until};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{broadcast, oneshot};
use tokio::time::Instant;
use zbus::message::Header;
use zbus::{Connection, OwnedObjectPath};
use zestshell_common::tr;

pub const PATH: &str = "/org/zest/Shell/Bluetooth";
pub const DIGITS: usize = 6;
pub const LONGEST_PIN: usize = 16;
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Pin,
    Passkey,
    ShownPin(String),
    ShownPasskey(u32, usize),
    Same(u32),
    Pair,
    Service(String),
}

impl Ask {
    pub fn is_shown(&self) -> bool {
        matches!(self, Self::ShownPin(_) | Self::ShownPasskey(..))
    }

    pub fn is_typed(&self) -> bool {
        matches!(self, Self::Pin | Self::Passkey)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub id: u32,
    pub device: String,
    pub name: String,
    pub ask: Ask,
    pub is_own: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    No,
    Yes,
    Code(String),
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

pub struct Asked {
    pub device: String,
    pub name: String,
    pub ask: Ask,
    pub reply: Option<oneshot::Sender<Answer>>,
}

pub enum Call {
    Ask(Asked),
    Cancel,
    Done(String, Option<String>),
}

pub struct Agent {
    calls: UnboundedSender<Call>,
    cancels: broadcast::Sender<()>,
}

fn rejected() -> Refused {
    Refused::Rejected("The request was refused".into())
}

fn service(uuid: &str) -> String {
    let short = uuid
        .strip_suffix("-0000-1000-8000-00805f9b34fb")
        .and_then(|short| u32::from_str_radix(short, 16).ok());
    let known = match short {
        Some(0x1101) => tr!("Serial port"),
        Some(0x1103) => tr!("Modem"),
        Some(0x1105 | 0x1106) => tr!("File transfer"),
        Some(0x1108 | 0x1112 | 0x111e | 0x111f) => tr!("Calls"),
        Some(0x110a | 0x110b | 0x110d) => tr!("Audio"),
        Some(0x110c | 0x110e | 0x110f) => tr!("Media keys"),
        Some(0x1115..=0x1117) => tr!("Network"),
        Some(0x1124 | 0x1812) => tr!("Input device"),
        Some(0x112d) => tr!("SIM card"),
        Some(0x112f | 0x1130) => tr!("Phone book"),
        Some(0x1132..=0x1134) => tr!("Messages"),
        _ => return uuid.to_owned(),
    };
    known.into()
}

fn address(path: &str) -> String {
    let last = path.rsplit('/').next().unwrap_or_default();
    last.strip_prefix("dev_").unwrap_or(last).replace('_', ":")
}

async fn name(bus: &Connection, path: &str) -> String {
    let read = async {
        let device = proxy(bus, NAME, path, "org.bluez.Device1").await.ok()?;
        device.get_property::<String>("Alias").await.ok()
    };
    let name = read.await.filter(|name| !name.trim().is_empty());
    name.unwrap_or_else(|| address(path))
}

impl Agent {
    pub fn new(calls: UnboundedSender<Call>) -> Self {
        let (cancels, _) = broadcast::channel(4);
        Self { calls, cancels }
    }

    async fn show(
        &self,
        bus: &Connection,
        header: &Header<'_>,
        device: OwnedObjectPath,
        ask: Ask,
        reply: Option<oneshot::Sender<Answer>>,
    ) -> Result<(), Refused> {
        if !is_from(NAME, bus, header).await {
            return Err(rejected());
        }
        let _ = self.calls.send(Call::Ask(Asked {
            name: name(bus, &device).await,
            device: device.to_string(),
            ask,
            reply,
        }));
        Ok(())
    }

    async fn ask(
        &self,
        bus: &Connection,
        header: &Header<'_>,
        device: OwnedObjectPath,
        ask: Ask,
    ) -> Result<Answer, Refused> {
        let mut cancels = self.cancels.subscribe();
        let (reply, answer) = oneshot::channel();
        self.show(bus, header, device, ask, Some(reply)).await?;
        let cancelled = || Refused::Canceled("The request was cancelled".into());
        tokio::select! {
            answer = answer => match answer {
                Ok(Answer::No) => Err(rejected()),
                Ok(answer) => Ok(answer),
                Err(_) => Err(cancelled()),
            },
            _ = cancels.recv() => Err(cancelled()),
            () = tokio::time::sleep(PATIENCE) => Err(cancelled()),
        }
    }

    fn end(&self) {
        let _ = self.cancels.send(());
        let _ = self.calls.send(Call::Cancel);
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    async fn release(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) {
        self.cancel(header, bus).await;
    }

    async fn request_pin_code(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<String, Refused> {
        match self.ask(bus, &header, device, Ask::Pin).await? {
            Answer::Code(code) => Ok(code),
            _ => Err(rejected()),
        }
    }

    async fn display_pin_code(
        &self,
        device: OwnedObjectPath,
        code: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        let ask = Ask::ShownPin(code);
        self.show(bus, &header, device, ask, None).await
    }

    async fn request_passkey(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<u32, Refused> {
        match self.ask(bus, &header, device, Ask::Passkey).await? {
            Answer::Code(code) => code.parse().map_err(|_| rejected()),
            _ => Err(rejected()),
        }
    }

    async fn display_passkey(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        entered: u16,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        let ask = Ask::ShownPasskey(passkey, usize::from(entered).min(DIGITS));
        self.show(bus, &header, device, ask, None).await
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        let ask = Ask::Same(passkey);
        self.ask(bus, &header, device, ask).await.map(|_| ())
    }

    async fn request_authorization(
        &self,
        device: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        self.ask(bus, &header, device, Ask::Pair).await.map(|_| ())
    }

    async fn authorize_service(
        &self,
        device: OwnedObjectPath,
        uuid: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        let ask = Ask::Service(service(&uuid));
        self.ask(bus, &header, device, ask).await.map(|_| ())
    }

    async fn cancel(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) {
        if is_from(NAME, bus, &header).await {
            self.end();
        }
    }
}

struct Open {
    pairing: Pairing,
    reply: Option<oneshot::Sender<Answer>>,
    until: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Given {
    Nothing,
    Stopped(String),
    Allowed(String),
}

pub struct Desk {
    tell: Tell,
    open: Option<Open>,
    count: u32,
    patience: Duration,
}

impl Desk {
    pub fn new(tell: Tell) -> Self {
        Self {
            tell,
            open: None,
            count: 0,
            patience: PATIENCE,
        }
    }

    fn show(&self) {
        let pairing = self.open.as_ref().map(|open| open.pairing.clone());
        self.tell.tell(Event::Pairing(pairing));
    }

    pub fn about(&self, id: u32) -> Option<&str> {
        let open = self.open.as_ref().filter(|open| open.pairing.id == id);
        open.map(|open| open.pairing.device.as_str())
    }

    pub fn is_about(&self, device: &str) -> bool {
        let is_same = |open: &Open| open.pairing.device == device;
        self.open.as_ref().is_some_and(is_same)
    }

    pub fn is_shown_for(&self, device: &str) -> bool {
        let is_shown = |open: &Open| open.pairing.ask.is_shown();
        self.is_about(device) && self.open.as_ref().is_some_and(is_shown)
    }

    pub fn ask(&mut self, asked: Asked, is_own: bool) {
        let same = self.open.as_ref().filter(|open| {
            let is_passkey = |ask: &Ask| matches!(ask, Ask::ShownPasskey(..));
            let pairing = &open.pairing;
            pairing.device == asked.device && is_passkey(&pairing.ask) && is_passkey(&asked.ask)
        });
        let id = if let Some(same) = same {
            same.pairing.id
        } else {
            self.count = self.count.wrapping_add(1);
            self.count
        };
        self.open = Some(Open {
            pairing: Pairing {
                id,
                device: asked.device,
                name: asked.name,
                ask: asked.ask,
                is_own,
            },
            reply: asked.reply,
            until: Instant::now() + self.patience,
        });
        self.show();
    }

    pub fn close(&mut self) {
        if self.open.take().is_some() {
            self.show();
        }
    }

    pub fn answer(&mut self, id: u32, answer: Answer) -> Given {
        let Some(open) = self.open.take_if(|open| open.pairing.id == id) else {
            return Given::Nothing;
        };
        self.show();
        let pairing = open.pairing;
        let given = match (&pairing.ask, &answer) {
            (ask, _) if ask.is_shown() => Given::Stopped(pairing.device),
            (Ask::Service(_), Answer::Yes) => Given::Allowed(pairing.device),
            _ => Given::Nothing,
        };
        if let Some(reply) = open.reply {
            let _ = reply.send(answer);
        }
        given
    }

    pub async fn over(&mut self) {
        let Some(open) = &mut self.open else {
            return std::future::pending().await;
        };
        let due = until(Some(open.until));
        match &mut open.reply {
            Some(reply) => tokio::select! {
                () = reply.closed() => {}
                () = due => {}
            },
            None => due.await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay_client_toolkit::reexports::calloop::channel::{Channel, channel};

    fn asked(device: &str, ask: Ask) -> (Asked, oneshot::Receiver<Answer>) {
        let (reply, answer) = oneshot::channel();
        let reply = (!ask.is_shown()).then_some(reply);
        let asked = Asked {
            device: device.into(),
            name: "Keyboard".into(),
            ask,
            reply,
        };
        (asked, answer)
    }

    fn shown(events: &Channel<Event>) -> Vec<Option<Pairing>> {
        std::iter::from_fn(|| events.try_recv().ok())
            .map(|event| match event {
                Event::Pairing(pairing) => pairing,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn typed_digits_are_counted_in_the_same_dialog() {
        let (sender, events) = channel();
        let mut desk = Desk::new(Tell(sender));
        for typed in 0..=2 {
            desk.ask(asked("/a", Ask::ShownPasskey(42, typed)).0, true);
        }
        let ids: Vec<u32> = shown(&events)
            .into_iter()
            .map(|pairing| pairing.unwrap().id)
            .collect();
        assert_eq!(ids, [1, 1, 1]);
        desk.ask(asked("/b", Ask::ShownPasskey(42, 0)).0, true);
        assert_eq!(shown(&events)[0].as_ref().unwrap().id, 2);
        assert!(desk.is_about("/b") && !desk.is_about("/a"));
        assert_eq!(desk.answer(1, Answer::No), Given::Nothing);
        assert_eq!(desk.answer(2, Answer::No), Given::Stopped("/b".into()));
        assert_eq!(shown(&events), [None]);
    }

    #[tokio::test]
    async fn an_answer_reaches_only_its_question() {
        let (sender, events) = channel();
        let mut desk = Desk::new(Tell(sender));
        let (first, answer) = asked("/a", Ask::Same(7));
        desk.ask(first, false);
        let (second, allowed) = asked("/a", Ask::Service("Audio".into()));
        desk.ask(second, false);
        assert!(answer.await.is_err());
        assert_eq!(desk.answer(1, Answer::Yes), Given::Nothing);
        assert_eq!(desk.answer(2, Answer::Yes), Given::Allowed("/a".into()));
        assert_eq!(allowed.await, Ok(Answer::Yes));
        let (third, code) = asked("/a", Ask::Pin);
        desk.ask(third, true);
        let code_given = Answer::Code("0000".into());
        assert_eq!(desk.answer(3, code_given.clone()), Given::Nothing);
        assert_eq!(code.await, Ok(code_given));
        assert_eq!(shown(&events).last(), Some(&None));
    }

    #[tokio::test]
    async fn a_question_ends_when_nobody_waits_for_it_or_after_a_time() {
        let (sender, _events) = channel();
        let mut desk = Desk::new(Tell(sender));
        let (first, answer) = asked("/a", Ask::Pair);
        desk.ask(first, false);
        drop(answer);
        desk.over().await;
        desk.close();
        desk.patience = Duration::from_millis(30);
        desk.ask(asked("/a", Ask::ShownPin("1234".into())).0, true);
        let start = Instant::now();
        desk.over().await;
        assert!(start.elapsed() >= desk.patience);
    }

    #[test]
    fn devices_and_services_have_names() {
        assert_eq!(address("/org/bluez/hci0/dev_AA_BB_01"), "AA:BB:01");
        assert_eq!(service("0000110b-0000-1000-8000-00805f9b34fb"), "Audio");
        assert_eq!(service("1234"), "1234");
    }
}
