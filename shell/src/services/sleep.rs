use super::power::proxy;
use super::{Event, Tell};
use crate::desktop;
use futures_util::StreamExt;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{sleep, timeout};
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedFd, OwnedObjectPath, Proxy};
use zestshell_common::lang;

const NAME: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const SESSION: &str = "org.freedesktop.login1.Session";
const SESSIONS: &str = "/org/freedesktop/login1/session";
const OWN_SESSION: &str = "/org/freedesktop/login1/session/auto";
const USER: &str = "org.freedesktop.login1.User";
const OWN_USER: &str = "/org/freedesktop/login1/user/self";
const LEFT: &str = "closing";
const PATIENCE: Duration = Duration::from_secs(4);
const STEP: Duration = Duration::from_millis(50);
const MISSED: &str = "The screen was not locked before the computer went to sleep";

async fn hold(login: &Proxy<'_>, is_wanted: bool) -> zbus::Result<Option<OwnedFd>> {
    if !is_wanted {
        return Ok(None);
    }
    let words = ("sleep", "zestshell", "Lock the screen", "delay");
    login.call("Inhibit", &words).await.map(Some)
}

async fn requests(bus: &Connection) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(NAME)
        .interface(SESSION)
        .member("Lock")
        .path_namespace(SESSIONS)
        .build()?;
    MessageStream::for_match_rule(rule, bus, None).await
}

async fn own_session(bus: &Connection) -> zbus::Result<String> {
    let session = proxy(bus, NAME, OWN_SESSION, SESSION).await?;
    let state: String = session.get_property("State").await?;
    if state != LEFT {
        return session.get_property("Id").await;
    }
    let user = proxy(bus, NAME, OWN_USER, USER).await?;
    let (id, _): (String, OwnedObjectPath) = user.get_property("Display").await?;
    Ok(id)
}

async fn is_ours(bus: &Connection, path: &str) -> zbus::Result<bool> {
    let session = proxy(bus, NAME, path, SESSION).await?;
    let id: String = session.get_property("Id").await?;
    if id == own_session(bus).await? {
        return Ok(true);
    }
    let state: String = session.get_property("State").await?;
    let (user, _): (u32, OwnedObjectPath) = session.get_property("User").await?;
    Ok(state == LEFT && user == rustix::process::getuid().as_raw())
}

async fn is_locked() -> bool {
    tokio::task::spawn_blocking(desktop::is_locked)
        .await
        .unwrap_or(false)
}

async fn lock(tell: &Tell) -> bool {
    if is_locked().await {
        return true;
    }
    tell.tell(Event::Lock);
    let locked = async {
        while !is_locked().await {
            sleep(STEP).await;
        }
    };
    timeout(PATIENCE, locked).await.is_ok()
}

pub async fn run(tell: Tell, bus: Connection, mut wishes: UnboundedReceiver<bool>) {
    let mut follow = async || -> zbus::Result<()> {
        let login = proxy(&bus, NAME, PATH, "org.freedesktop.login1.Manager").await?;
        let mut sleeps = login.receive_signal("PrepareForSleep").await?;
        let mut requests = requests(&bus).await?;
        let mut is_wanted = false;
        let mut held = None;
        let mut was_locked = true;
        loop {
            tokio::select! {
                wish = wishes.recv() => {
                    let Some(wish) = wish else {
                        return Ok(());
                    };
                    if wish != is_wanted {
                        is_wanted = wish;
                        held = hold(&login, is_wanted).await?;
                    }
                }
                request = requests.next() => {
                    let Some(request) = request else {
                        return Ok(());
                    };
                    let request = request?;
                    let header = request.header();
                    let Some(path) = header.path() else {
                        continue;
                    };
                    match is_ours(&bus, path).await {
                        Ok(true) => {
                            lock(&tell).await;
                        }
                        Ok(false) => {}
                        Err(error) => eprintln!("zestshell: the request to lock: {error}"),
                    }
                }
                signal = sleeps.next() => {
                    let Some(signal) = signal else {
                        return Ok(());
                    };
                    let starts: bool = signal.body().deserialize()?;
                    if starts {
                        was_locked = !is_wanted || lock(&tell).await;
                        drop(held.take());
                    } else {
                        if !std::mem::replace(&mut was_locked, true) {
                            tell.tell(Event::Problem(lang::tr(MISSED).into()));
                        }
                        held = hold(&login, is_wanted).await?;
                    }
                }
            }
        }
    };
    if let Err(error) = follow().await {
        eprintln!("zestshell: sleep: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use zbus::connection::Builder;
    use zbus::interface;

    struct Bus {
        daemon: Child,
        address: String,
    }

    impl Bus {
        fn new() -> Self {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon is needed for this test");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            let address = address.trim().to_owned();
            Self { daemon, address }
        }

        fn connect(&self) -> Builder<'_> {
            Builder::address(self.address.as_str())
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    struct Session {
        id: &'static str,
        state: &'static str,
        user: u32,
    }

    #[interface(name = "org.freedesktop.login1.Session")]
    impl Session {
        #[zbus(property)]
        fn id(&self) -> &str {
            self.id
        }

        #[zbus(property)]
        fn state(&self) -> &str {
            self.state
        }

        #[zbus(property)]
        fn user(&self) -> (u32, OwnedObjectPath) {
            (self.user, OwnedObjectPath::try_from("/user").unwrap())
        }
    }

    struct User;

    #[interface(name = "org.freedesktop.login1.User")]
    impl User {
        #[zbus(property)]
        fn display(&self) -> (String, OwnedObjectPath) {
            ("5".into(), OwnedObjectPath::try_from("/session").unwrap())
        }
    }

    async fn found(own: (&'static str, &'static str)) -> Vec<(String, bool)> {
        let bus = Bus::new();
        let me = rustix::process::getuid().as_raw();
        let session = |id, state, user| Session { id, state, user };
        let mut login = bus
            .connect()
            .name(NAME)
            .serve_at(OWN_USER, User)
            .serve_at(OWN_SESSION, session(own.0, own.1, me));
        let sessions = [
            ("5", "active", me),
            ("2", "closing", me),
            ("7", "online", me),
            ("8", "closing", me + 1),
        ];
        for (id, state, user) in sessions {
            login = login.serve_at(format!("{SESSIONS}/{id}"), session(id, state, user));
        }
        let login = login.build().await.unwrap();
        let client = bus.connect().build().await.unwrap();
        let stranger = bus.connect().build().await.unwrap();
        let mut requests = requests(&client).await.unwrap();
        let mut found = Vec::new();
        for (id, ..) in sessions {
            let path = format!("{SESSIONS}/{id}");
            for (sender, name) in [(&stranger, "Lock"), (&login, "Unlock"), (&login, "Lock")] {
                sender
                    .emit_signal(None::<()>, path.as_str(), SESSION, name, &())
                    .await
                    .unwrap();
            }
            let wait = timeout(PATIENCE, requests.next()).await;
            let request = wait.unwrap().unwrap().unwrap();
            let header = request.header();
            assert_eq!(header.sender(), login.unique_name().map(|name| &**name));
            assert_eq!(header.path().unwrap().as_str(), path);
            found.push((id.to_owned(), is_ours(&client, &path).await.unwrap()));
        }
        assert!(timeout(STEP, requests.next()).await.is_err());
        found
    }

    #[tokio::test]
    async fn requests_for_the_own_session_and_for_what_is_left_of_older_ones_count() {
        let expected = [("5", true), ("2", true), ("7", false), ("8", false)];
        let expected = expected.map(|(id, is_ours)| (id.to_owned(), is_ours));
        assert_eq!(found(("5", "active")).await, expected);
        assert_eq!(found(("2", "closing")).await, expected);
    }
}
