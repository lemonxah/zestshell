use super::power::proxy;
use super::{Event, Tell, until};
use crate::secret::Secret;
use futures_util::StreamExt;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::process::{Child, Command};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio::time::Instant;
use zbus::message::Header;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

const NAME: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
const OWN_PATH: &str = "/org/zest/Shell/PolicyAgent";
const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const OWN_USER: &str = "/org/freedesktop/login1/user/self";
const AGAIN: Duration = Duration::from_secs(30);
const WRONG: &str = "That was not correct. Try again";
const BROKEN: &str = "The password cannot be checked";
const PASSWORD: &str = "Password";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prompt {
    pub text: String,
    pub is_shown: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remark {
    pub text: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct User {
    pub id: u32,
    pub name: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Login {
    pub id: u32,
    pub message: String,
    pub action: String,
    pub program: String,
    pub users: Vec<User>,
    pub user: usize,
    pub prompt: Option<Prompt>,
    pub remark: Option<Remark>,
    pub is_checking: bool,
    pub is_stopped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Use(bool),
    Answer(u32, Secret),
    User(u32, usize),
    Again(u32),
    Cancel(u32),
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    Failed(String),
    Cancelled(String),
    NotAuthorized(String),
}

type Reply = oneshot::Sender<Result<(), Refused>>;

struct Asked {
    action: String,
    message: String,
    program: String,
    cookie: String,
    users: Vec<u32>,
}

enum Call {
    Begin(Asked, Reply),
    Cancel(String),
}

struct Agent(UnboundedSender<Call>);

fn dismissed() -> Refused {
    Refused::Cancelled("The dialog was dismissed".into())
}

async fn owner(bus: &Connection) -> Option<String> {
    let names = zbus::fdo::DBusProxy::new(bus).await.ok()?;
    let name = NAME.try_into().ok()?;
    let owner = names.get_name_owner(name).await.ok()?;
    Some(owner.as_str().to_owned())
}

async fn is_from_polkit(bus: &Connection, header: &Header<'_>) -> bool {
    let owner = owner(bus).await;
    owner.is_some() && header.sender().map(|sender| sender.as_str()) == owner.as_deref()
}

fn program(details: &HashMap<String, String>) -> String {
    let read = |id: &String| {
        let id: u32 = id.parse().ok()?;
        let folder = PathBuf::from(format!("/proc/{id}"));
        let file = std::fs::read_link(folder.join("exe")).ok();
        let name = file.and_then(|file| Some(file.file_name()?.to_str()?.to_owned()));
        name.or_else(|| {
            let name = std::fs::read_to_string(folder.join("comm")).ok()?;
            Some(name.trim().to_owned())
        })
    };
    ["polkit.subject-pid", "polkit.caller-pid"]
        .into_iter()
        .filter_map(|key| details.get(key))
        .find_map(read)
        .unwrap_or_default()
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    #[allow(clippy::too_many_arguments)]
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedVariant>)>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        if !is_from_polkit(bus, &header).await {
            return Err(Refused::NotAuthorized("Only polkit can ask".into()));
        }
        let user = |(kind, about): &(String, HashMap<String, OwnedVariant>)| {
            let id = about.get("uid").filter(|_| kind == "unix-user")?;
            id.downcast_ref::<u32>().ok()
        };
        let (reply, answer) = oneshot::channel();
        let asked = Asked {
            action: action_id,
            message,
            program: program(&details),
            cookie,
            users: identities.iter().filter_map(user).collect(),
        };
        let _ = self.0.send(Call::Begin(asked, reply));
        answer.await.unwrap_or_else(|_| Err(dismissed()))
    }

    async fn cancel_authentication(
        &self,
        cookie: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refused> {
        if !is_from_polkit(bus, &header).await {
            return Err(Refused::NotAuthorized("Only polkit can ask".into()));
        }
        let _ = self.0.send(Call::Cancel(cookie));
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct Checkers {
    socket: PathBuf,
    programs: Vec<PathBuf>,
}

impl Default for Checkers {
    fn default() -> Self {
        let programs = [
            "/usr/lib/polkit-1/polkit-agent-helper-1",
            "/usr/lib/policykit-1/polkit-agent-helper-1",
            "/usr/libexec/polkit-agent-helper-1",
        ];
        Self {
            socket: "/run/polkit/agent-helper.socket".into(),
            programs: programs.into_iter().map(PathBuf::from).collect(),
        }
    }
}

struct Checker {
    lines: Lines<Box<dyn AsyncBufRead + Unpin>>,
    input: Box<dyn AsyncWrite + Unpin>,
    _child: Option<Child>,
}

impl Checker {
    async fn start(places: &Checkers, user: &str, cookie: &str) -> Result<Self, String> {
        if let Ok(stream) = UnixStream::connect(&places.socket).await {
            let (output, input) = stream.into_split();
            let output: Box<dyn AsyncBufRead + Unpin> = Box::new(BufReader::new(output));
            let mut checker = Self {
                lines: output.lines(),
                input: Box::new(input),
                _child: None,
            };
            checker.write(user).await?;
            checker.write(cookie).await?;
            return Ok(checker);
        }
        let program = places
            .programs
            .iter()
            .find(|program| program.is_file())
            .ok_or("polkit-agent-helper-1 is not installed")?;
        let mut child = Command::new(program)
            .arg(user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("{}: {error}", program.display()))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(BROKEN.into());
        };
        let output: Box<dyn AsyncBufRead + Unpin> = Box::new(BufReader::new(output));
        let mut checker = Self {
            lines: output.lines(),
            input: Box::new(input),
            _child: Some(child),
        };
        checker.write(cookie).await?;
        Ok(checker)
    }

    async fn write(&mut self, line: &str) -> Result<(), String> {
        let write = async {
            self.input.write_all(line.as_bytes()).await?;
            self.input.write_all(b"\n").await?;
            self.input.flush().await
        };
        write.await.map_err(|error| error.to_string())
    }
}

fn plain(escaped: &str) -> String {
    let mut bytes = Vec::with_capacity(escaped.len());
    let mut rest = escaped.bytes().peekable();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        match rest.next() {
            Some(digit @ b'0'..=b'7') => {
                let mut value = u32::from(digit - b'0');
                for _ in 0..2 {
                    let Some(digit) = rest.next_if(|digit| (b'0'..=b'7').contains(digit)) else {
                        break;
                    };
                    value = value * 8 + u32::from(digit - b'0');
                }
                bytes.push(value as u8);
            }
            Some(b'n' | b't' | b'r' | b'v' | b'f') => bytes.push(b' '),
            Some(b'b') | None => {}
            Some(other) => bytes.push(other),
        }
    }
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

#[derive(Debug, PartialEq, Eq)]
enum Said {
    Asks(Prompt),
    Tells(Remark),
    Accepts,
    Refuses,
}

fn said(line: &str) -> Said {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let ask = |is_shown| {
        let text = plain(rest).trim_end_matches(':').trim_end().to_owned();
        Said::Asks(Prompt { text, is_shown })
    };
    let tell = |is_error| {
        let text = plain(rest);
        Said::Tells(Remark { text, is_error })
    };
    match word {
        "PAM_PROMPT_ECHO_OFF" => ask(false),
        "PAM_PROMPT_ECHO_ON" => ask(true),
        "PAM_ERROR_MSG" => tell(true),
        "PAM_TEXT_INFO" => tell(false),
        "SUCCESS" => Said::Accepts,
        _ => Said::Refuses,
    }
}

fn accounts(text: &str, wanted: &[u32], own: u32) -> Vec<User> {
    let user = |id: &u32| {
        text.lines().find_map(|line| {
            let parts: Vec<&str> = line.split(':').collect();
            let [name, _, number, _, about, ..] = parts.as_slice() else {
                return None;
            };
            (number.parse() == Ok(*id)).then(|| {
                let full = about.split(',').next().unwrap_or_default().trim();
                User {
                    id: *id,
                    name: (*name).to_owned(),
                    label: if full.is_empty() { name } else { full }.to_owned(),
                }
            })
        })
    };
    let mut users: Vec<User> = wanted.iter().filter_map(user).collect();
    users.sort_by_key(|user| user.id != own);
    users
}

async fn users(wanted: &[u32]) -> Vec<User> {
    let ids: Vec<String> = wanted.iter().map(u32::to_string).collect();
    let known = Command::new("getent").arg("passwd").args(&ids).output();
    let text = match known.await {
        Ok(output) if !output.stdout.is_empty() => output.stdout,
        _ => std::fs::read("/etc/passwd").unwrap_or_default(),
    };
    let own = rustix::process::getuid().as_raw();
    accounts(&String::from_utf8_lossy(&text), wanted, own)
}

struct Talk {
    login: Login,
    cookie: String,
    reply: Reply,
    checker: Option<Checker>,
    secret: Option<Secret>,
    has_answered: bool,
    has_remarked: bool,
}

impl Talk {
    fn ready(&mut self) {
        self.checker = None;
        self.secret = None;
        self.has_answered = false;
        self.has_remarked = false;
        self.login.prompt = Some(Prompt {
            text: PASSWORD.into(),
            is_shown: false,
        });
        self.login.is_checking = false;
        self.login.is_stopped = false;
    }

    fn stop(&mut self) {
        self.checker = None;
        self.secret = None;
        self.login.prompt = None;
        self.login.is_checking = false;
        self.login.is_stopped = true;
        if !self.has_remarked {
            self.login.remark = Some(Remark {
                text: BROKEN.into(),
                is_error: true,
            });
        }
    }

    async fn listen(&mut self) -> Said {
        let Some(checker) = &mut self.checker else {
            return std::future::pending().await;
        };
        match checker.lines.next_line().await {
            Ok(Some(line)) => said(&line),
            _ => Said::Refuses,
        }
    }

    fn remark(&mut self, new: Remark) {
        let old = self.login.remark.take().filter(|_| self.has_remarked);
        self.has_remarked = true;
        self.login.remark = Some(match old {
            Some(old) => Remark {
                text: format!("{} {}", old.text, new.text),
                is_error: old.is_error || new.is_error,
            },
            None => new,
        });
    }

    async fn answer(&mut self, secret: Secret, places: &Checkers) {
        if self.login.prompt.take().is_none() {
            return;
        }
        self.has_remarked = false;
        self.login.remark = None;
        self.login.is_checking = true;
        if self.checker.is_some() {
            self.send(&secret).await;
            return;
        }
        let name = &self.login.users[self.login.user].name;
        match Checker::start(places, name, &self.cookie).await {
            Ok(checker) => {
                self.checker = Some(checker);
                self.secret = Some(secret);
            }
            Err(error) => {
                eprintln!("zestshell: polkit: {error}");
                self.stop();
            }
        }
    }

    async fn send(&mut self, secret: &Secret) {
        let Some(checker) = &mut self.checker else {
            return;
        };
        self.has_answered = true;
        if checker.write(secret.text()).await.is_err() {
            self.stop();
        }
    }

    async fn ask(&mut self, prompt: Prompt) {
        if is_a_password(&prompt)
            && let Some(secret) = self.secret.take()
        {
            self.login.is_checking = true;
            self.send(&secret).await;
            return;
        }
        self.login.prompt = Some(prompt);
        self.login.is_checking = false;
    }
}

struct Desk {
    tell: Tell,
    places: Checkers,
    current: Option<Talk>,
    waiting: VecDeque<Talk>,
    count: u32,
}

impl Desk {
    fn show(&self) {
        let login = self.current.as_ref().map(|talk| talk.login.clone());
        self.tell.tell(Event::Login(login.map(Box::new)));
    }

    fn next(&mut self) {
        self.current = self.waiting.pop_front();
        if let Some(talk) = &mut self.current {
            talk.ready();
        }
        self.show();
    }

    fn end(&mut self, result: Result<(), Refused>) {
        if let Some(talk) = self.current.take() {
            drop(talk.checker);
            let _ = talk.reply.send(result);
        }
        self.next();
    }

    fn clear(&mut self) {
        self.waiting.clear();
        if self.current.take().is_some() {
            self.show();
        }
    }

    async fn begin(&mut self, asked: Asked, reply: Reply) {
        let users = users(&asked.users).await;
        if users.is_empty() {
            let _ = reply.send(Err(Refused::Failed("There is no account to use".into())));
            return;
        }
        self.count = self.count.wrapping_add(1);
        self.waiting.push_back(Talk {
            login: Login {
                id: self.count,
                message: asked.message,
                action: asked.action,
                program: asked.program,
                users,
                ..Login::default()
            },
            cookie: asked.cookie,
            reply,
            checker: None,
            secret: None,
            has_answered: false,
            has_remarked: false,
        });
        if self.current.is_none() {
            self.next();
        }
    }

    async fn call(&mut self, call: Call) {
        match call {
            Call::Begin(asked, reply) => self.begin(asked, reply).await,
            Call::Cancel(cookie) => {
                self.waiting.retain(|talk| talk.cookie != cookie);
                let is_current = |talk: &Talk| talk.cookie == cookie;
                if self.current.as_ref().is_some_and(is_current) {
                    self.end(Err(dismissed()));
                }
            }
        }
    }

    async fn obey(&mut self, order: Order) {
        let places = self.places.clone();
        let id = match &order {
            Order::Use(_) => return,
            Order::Answer(id, _) | Order::User(id, _) => *id,
            Order::Again(id) | Order::Cancel(id) => *id,
        };
        let current = self.current.as_mut();
        let Some(talk) = current.filter(|talk| talk.login.id == id) else {
            return;
        };
        match order {
            Order::Use(_) => {}
            Order::Answer(_, secret) => talk.answer(secret, &places).await,
            Order::User(_, at) => {
                if at >= talk.login.users.len() || talk.login.user == at {
                    return;
                }
                talk.login.user = at;
                talk.login.remark = None;
                talk.ready();
            }
            Order::Again(_) => {
                if !talk.login.is_stopped {
                    return;
                }
                talk.login.remark = None;
                talk.ready();
            }
            Order::Cancel(_) => {
                self.end(Err(dismissed()));
                return;
            }
        }
        self.show();
    }

    async fn listen(&mut self) -> Said {
        match &mut self.current {
            Some(talk) => talk.listen().await,
            None => std::future::pending().await,
        }
    }

    async fn hear(&mut self, said: Said) {
        let Some(talk) = &mut self.current else {
            return;
        };
        match said {
            Said::Asks(prompt) => talk.ask(prompt).await,
            Said::Tells(remark) => {
                talk.login.is_checking &= talk.secret.is_none();
                talk.remark(remark);
            }
            Said::Accepts => {
                self.end(Ok(()));
                return;
            }
            Said::Refuses if talk.has_answered => {
                if !talk.has_remarked {
                    talk.login.remark = Some(Remark {
                        text: WRONG.into(),
                        is_error: true,
                    });
                }
                talk.ready();
            }
            Said::Refuses => talk.stop(),
        }
        self.show();
    }
}

async fn session(bus: &Connection) -> zbus::Result<String> {
    let manager = proxy(bus, LOGIN, LOGIN_PATH, "org.freedesktop.login1.Manager").await?;
    let found = manager
        .call("GetSessionByPID", &(std::process::id(),))
        .await;
    let found: Result<OwnedObjectPath, _> = found;
    if let Ok(path) = found {
        let session = proxy(bus, LOGIN, &path, "org.freedesktop.login1.Session").await?;
        return session.get_property("Id").await;
    }
    let user = proxy(bus, LOGIN, OWN_USER, "org.freedesktop.login1.User").await?;
    let (id, _): (String, OwnedObjectPath) = user.get_property("Display").await?;
    Ok(id)
}

fn language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_else(|| "en_US.UTF-8".into())
}

async fn register(bus: &Connection, authority: &Proxy<'_>) -> zbus::Result<()> {
    let id = session(bus).await?;
    let about = HashMap::from([("session-id", Variant::from(id.as_str()))]);
    let subject = ("unix-session", about);
    let words = (subject, language(), OWN_PATH);
    authority.call("RegisterAuthenticationAgent", &words).await
}

async fn unregister(bus: &Connection, authority: &Proxy<'_>) -> zbus::Result<()> {
    let id = session(bus).await?;
    let about = HashMap::from([("session-id", Variant::from(id.as_str()))]);
    let words = (("unix-session", about), OWN_PATH);
    authority
        .call("UnregisterAuthenticationAgent", &words)
        .await
}

async fn follow(
    tell: Tell,
    bus: Connection,
    mut orders: UnboundedReceiver<Order>,
    places: Checkers,
) -> zbus::Result<()> {
    let (calls, mut called) = unbounded_channel();
    bus.object_server().at(OWN_PATH, Agent(calls)).await?;
    let authority = proxy(&bus, NAME, PATH, AUTHORITY).await?;
    let mut owners = authority.receive_owner_changed().await?;
    let mut desk = Desk {
        tell,
        places,
        current: None,
        waiting: VecDeque::new(),
        count: 0,
    };
    let mut is_wanted = false;
    let mut registered = None;
    let mut due = None;
    let mut problem = String::new();
    loop {
        tokio::select! {
            order = orders.recv() => match order {
                None => return Ok(()),
                Some(Order::Use(is_on)) => {
                    is_wanted = is_on;
                    if is_wanted && registered.is_none() {
                        due = Some(Instant::now());
                    } else if !is_wanted {
                        due = None;
                        problem.clear();
                        if registered.take().is_some() {
                            let _ = unregister(&bus, &authority).await;
                            desk.clear();
                        }
                    }
                }
                Some(order) => desk.obey(order).await,
            },
            Some(call) = called.recv() => desk.call(call).await,
            Some(new) = owners.next() => {
                let new = new.map(|new| new.as_str().to_owned());
                if new.is_none() || new != registered {
                    registered = None;
                    desk.clear();
                    due = new.filter(|_| is_wanted).map(|_| Instant::now());
                }
            }
            () = until(due) => match register(&bus, &authority).await {
                Ok(()) => {
                    registered = owner(&bus).await;
                    due = None;
                    problem.clear();
                }
                Err(error) => {
                    due = Some(Instant::now() + AGAIN);
                    let error = error.to_string();
                    if error != problem {
                        eprintln!("zestshell: polkit: {error}");
                        problem = error;
                    }
                }
            },
            said = desk.listen() => desk.hear(said).await,
        }
    }
}

pub async fn run(tell: Tell, bus: Connection, orders: UnboundedReceiver<Order>) {
    if let Err(error) = follow(tell, bus, orders, Checkers::default()).await {
        eprintln!("zestshell: polkit: {error}");
    }
}

pub fn is_a_password(prompt: &Prompt) -> bool {
    !prompt.is_shown && prompt.text.to_lowercase().starts_with("password")
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay_client_toolkit::reexports::calloop::channel::{Channel, channel};
    use std::io::BufRead;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::net::UnixListener;
    use tokio::time::{sleep, timeout};
    use zbus::connection::Builder;
    use zbus::interface;

    const PATIENCE: Duration = Duration::from_secs(10);
    const SETTLED: Duration = Duration::from_millis(50);
    const COOKIE: &str = "1-abc-1-def";

    #[test]
    fn answers_of_the_helper_are_read() {
        let prompt = |text: &str, is_shown| {
            Said::Asks(Prompt {
                text: text.into(),
                is_shown,
            })
        };
        assert_eq!(
            said("PAM_PROMPT_ECHO_OFF Password: "),
            prompt("Password", false)
        );
        assert_eq!(said("PAM_PROMPT_ECHO_ON Code:"), prompt("Code", true));
        assert_eq!(said("PAM_PROMPT_ECHO_OFF "), prompt("", false));
        let remark = Remark {
            text: "Straße \"a\" b".into(),
            is_error: true,
        };
        let line = r#"PAM_ERROR_MSG Stra\303\237e \"a\"\nb"#;
        assert_eq!(said(line), Said::Tells(remark));
        assert_eq!(said("SUCCESS"), Said::Accepts);
        assert_eq!(said("FAILURE"), Said::Refuses);
        assert_eq!(said("other"), Said::Refuses);
    }

    #[test]
    fn the_own_account_is_offered_first() {
        let text = "root:x:0:0::/root:/bin/sh\nann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/sh\nbad\n";
        let users = accounts(text, &[0, 7, 1000], 1000);
        let known: Vec<(u32, &str, &str)> = users
            .iter()
            .map(|user| (user.id, user.name.as_str(), user.label.as_str()))
            .collect();
        assert_eq!(known, [(1000, "ann", "Ann Lee"), (0, "root", "root")]);
    }

    struct Daemon {
        child: std::process::Child,
        address: String,
    }

    impl Daemon {
        fn new() -> Self {
            let mut child = std::process::Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon is needed for this test");
            let mut address = String::new();
            std::io::BufReader::new(child.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            Self {
                child,
                address: address.trim().to_owned(),
            }
        }

        fn connect(&self) -> Builder<'_> {
            Builder::address(self.address.as_str())
        }
    }

    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    #[derive(Clone, Default)]
    struct Authority(Arc<Mutex<Vec<String>>>);

    type Subject = (String, HashMap<String, OwnedVariant>);

    #[interface(name = "org.freedesktop.PolicyKit1.Authority")]
    impl Authority {
        fn register_authentication_agent(&self, subject: Subject, _language: String, path: String) {
            let id = subject.1["session-id"].downcast_ref::<String>().unwrap();
            let line = format!("{} {id} {path}", subject.0);
            self.0.lock().unwrap().push(line);
        }

        fn unregister_authentication_agent(&self, subject: Subject, _path: String) {
            self.0.lock().unwrap().push(format!("{} left", subject.0));
        }
    }

    struct Manager;

    #[interface(name = "org.freedesktop.login1.Manager")]
    impl Manager {
        #[zbus(name = "GetSessionByPID")]
        fn session_of(&self, _id: u32) -> OwnedObjectPath {
            OwnedObjectPath::try_from("/session").unwrap()
        }
    }

    struct Session;

    #[interface(name = "org.freedesktop.login1.Session")]
    impl Session {
        #[zbus(property)]
        fn id(&self) -> &str {
            "5"
        }
    }

    async fn check(stream: UnixStream) {
        let (output, mut input) = stream.into_split();
        let mut lines = BufReader::new(output).lines();
        let mut line = async || lines.next_line().await.unwrap().unwrap_or_default();
        assert!(!line().await.is_empty());
        assert_eq!(line().await, COOKIE);
        input
            .write_all(b"PAM_PROMPT_ECHO_OFF Password: \n")
            .await
            .unwrap();
        let answer: &[u8] = match line().await.as_str() {
            "orange" => b"SUCCESS\n",
            _ => b"FAILURE\n",
        };
        let _ = input.write_all(answer).await;
    }

    async fn next(events: &Channel<Event>, is_wanted: fn(Option<&Login>) -> bool) -> Option<Login> {
        let wait = async {
            loop {
                match events.try_recv() {
                    Ok(Event::Login(login)) if is_wanted(login.as_deref()) => {
                        return login.map(|login| *login);
                    }
                    Ok(_) => {}
                    Err(_) => sleep(Duration::from_millis(5)).await,
                }
            }
        };
        timeout(PATIENCE, wait).await.expect("nothing was shown")
    }

    async fn begin(from: &Connection, to: &str) -> zbus::Result<()> {
        let own = rustix::process::getuid().as_raw();
        let user = HashMap::from([("uid", Variant::from(own))]);
        let details = HashMap::from([("polkit.subject-pid", std::process::id().to_string())]);
        let words = (
            "a.b",
            "Is it you?",
            "",
            details,
            COOKIE,
            vec![("unix-user", user)],
        );
        let agent = "org.freedesktop.PolicyKit1.AuthenticationAgent";
        let agent = proxy(from, to, OWN_PATH, agent).await?;
        agent.call("BeginAuthentication", &words).await
    }

    async fn ask(from: &Connection, to: &str) -> tokio::task::JoinHandle<zbus::Result<()>> {
        let (from, to) = (from.clone(), to.to_owned());
        tokio::spawn(async move { begin(&from, &to).await })
    }

    fn answer(orders: &UnboundedSender<Order>, id: u32, text: &str) {
        orders.send(Order::Answer(id, secret(text))).unwrap();
    }

    async fn wait_for(authority: &Authority, count: usize) -> Vec<String> {
        let wait = async {
            loop {
                let lines = authority.0.lock().unwrap().clone();
                if lines.len() >= count {
                    return lines;
                }
                sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(PATIENCE, wait).await.expect("polkit was not told")
    }

    async fn talk() {
        let daemon = Daemon::new();
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("helper");
        let listener = UnixListener::bind(&socket).unwrap();
        let checks = Arc::new(AtomicUsize::new(0));
        let started = checks.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                started.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(check(stream));
            }
        });
        let checks = || checks.load(Ordering::SeqCst);
        let authority = Authority::default();
        let server = daemon.connect().name(NAME).name(LOGIN);
        let server = server.serve_at(PATH, authority.clone());
        let server = server.serve_at(LOGIN_PATH, Manager);
        let server = server.serve_at("/session", Session);
        let polkit = server.build().await.unwrap();
        let client = daemon.connect().build().await.unwrap();
        let stranger = daemon.connect().build().await.unwrap();
        let own = client.unique_name().unwrap().to_string();
        let (sender, events) = channel();
        let (orders, ordered) = unbounded_channel();
        let places = Checkers {
            socket,
            programs: Vec::new(),
        };
        tokio::task::spawn_local(follow(Tell(sender), client, ordered, places));
        orders.send(Order::Use(true)).unwrap();
        let told = wait_for(&authority, 1).await;
        assert_eq!(told, [format!("unix-session 5 {OWN_PATH}")]);

        let refused = begin(&stranger, &own).await.unwrap_err().to_string();
        assert!(refused.contains("NotAuthorized"), "{refused}");

        let is_asked = |login: Option<&Login>| login.is_some_and(|login| login.prompt.is_some());
        let asked = ask(&polkit, &own).await;
        let login = next(&events, is_asked).await.unwrap();
        assert_eq!(
            (login.message.as_str(), login.users.len()),
            ("Is it you?", 1)
        );
        assert!(!login.program.is_empty());
        assert!(is_a_password(login.prompt.as_ref().unwrap()));
        sleep(SETTLED).await;
        assert_eq!(checks(), 0);
        answer(&orders, login.id, "apple");
        let again = next(&events, is_asked).await.unwrap();
        assert_eq!(again.id, login.id);
        assert_eq!(again.remark.unwrap().text, WRONG);
        assert!(!asked.is_finished());
        sleep(SETTLED).await;
        assert_eq!(checks(), 1);
        answer(&orders, login.id, "orange");
        assert_eq!(next(&events, |login| login.is_none()).await, None);
        asked.await.unwrap().unwrap();

        let asked = ask(&polkit, &own).await;
        let login = next(&events, is_asked).await.unwrap();
        orders.send(Order::Cancel(login.id)).unwrap();
        assert_eq!(next(&events, |login| login.is_none()).await, None);
        let refused = asked.await.unwrap().unwrap_err().to_string();
        assert!(refused.contains("Cancelled"), "{refused}");
        sleep(SETTLED).await;
        assert_eq!(checks(), 2);

        orders.send(Order::Use(false)).unwrap();
        assert_eq!(wait_for(&authority, 2).await[1], "unix-session left");
    }

    #[tokio::test]
    async fn a_password_is_asked_for_until_it_is_right() {
        tokio::task::LocalSet::new().run_until(talk()).await;
    }

    async fn check_with_code(stream: UnixStream) -> [String; 2] {
        let (output, mut input) = stream.into_split();
        let mut lines = BufReader::new(output).lines();
        let mut line = async || lines.next_line().await.unwrap().unwrap_or_default();
        line().await;
        assert_eq!(line().await, COOKIE);
        let question = b"PAM_PROMPT_ECHO_OFF Verification code: \n";
        input.write_all(question).await.unwrap();
        let code = line().await;
        let question = b"PAM_PROMPT_ECHO_OFF Password: \n";
        input.write_all(question).await.unwrap();
        let password = line().await;
        input.write_all(b"SUCCESS\n").await.unwrap();
        [code, password]
    }

    fn secret(text: &str) -> Secret {
        let mut secret = Secret::default();
        secret.add(text);
        secret
    }

    #[tokio::test]
    async fn a_password_is_not_the_answer_to_another_question() {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("helper");
        let listener = UnixListener::bind(&socket).unwrap();
        let checked = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            check_with_code(stream).await
        });
        let (sender, _events) = channel();
        let mut desk = Desk {
            tell: Tell(sender),
            places: Checkers {
                socket,
                programs: Vec::new(),
            },
            current: None,
            waiting: VecDeque::new(),
            count: 0,
        };
        let (reply, answer) = oneshot::channel();
        let asked = Asked {
            action: "a.b".into(),
            message: String::new(),
            program: String::new(),
            cookie: COOKIE.into(),
            users: vec![rustix::process::getuid().as_raw()],
        };
        desk.call(Call::Begin(asked, reply)).await;
        let id = desk.current.as_ref().unwrap().login.id;
        desk.obey(Order::Answer(id, secret("orange"))).await;
        let said = desk.listen().await;
        desk.hear(said).await;
        let login = &desk.current.as_ref().unwrap().login;
        assert_eq!(login.prompt.as_ref().unwrap().text, "Verification code");
        assert!(!login.is_checking);
        desk.obey(Order::Answer(id, secret("123"))).await;
        for _ in 0..2 {
            let said = timeout(PATIENCE, desk.listen()).await.unwrap();
            desk.hear(said).await;
        }
        assert!(desk.current.is_none());
        answer.await.unwrap().unwrap();
        assert_eq!(checked.await.unwrap(), ["123", "orange"]);
    }
}
