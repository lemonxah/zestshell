use super::{Event, Tell};
use futures_util::StreamExt;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use zbus::Connection;
use zbus::fdo::{DBusProxy, RequestNameFlags};
use zbus::message::Header;

const NAME: &str = "org.freedesktop.ScreenSaver";
const PATHS: [&str; 2] = ["/org/freedesktop/ScreenSaver", "/ScreenSaver"];
const LONGEST: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hold {
    owner: String,
    program: String,
}

#[derive(Debug, Default)]
struct Holds {
    last: u32,
    all: BTreeMap<u32, Hold>,
}

impl Holds {
    fn add(&mut self, owner: &str, program: &str) -> u32 {
        self.last = self.last.wrapping_add(1).max(1);
        let hold = Hold {
            owner: owner.to_owned(),
            program: program.trim().chars().take(LONGEST).collect(),
        };
        self.all.insert(self.last, hold);
        self.last
    }

    fn remove(&mut self, owner: &str, cookie: u32) -> bool {
        let is_own = self
            .all
            .get(&cookie)
            .is_some_and(|hold| hold.owner == owner);
        is_own && self.all.remove(&cookie).is_some()
    }

    fn forget(&mut self, owner: &str) -> bool {
        let before = self.all.len();
        self.all.retain(|_, hold| hold.owner != owner);
        before != self.all.len()
    }

    fn programs(&self) -> Vec<String> {
        let mut programs: Vec<String> = Vec::new();
        for hold in self.all.values() {
            if !programs.contains(&hold.program) {
                programs.push(hold.program.clone());
            }
        }
        programs
    }
}

#[derive(Clone)]
struct Saver {
    tell: Tell,
    holds: Arc<Mutex<Holds>>,
}

impl Saver {
    fn change<T>(&self, change: impl FnOnce(&mut Holds) -> T) -> T {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        let before = holds.programs();
        let done = change(&mut holds);
        let after = holds.programs();
        if before != after {
            self.tell.tell(Event::Awake(after));
        }
        done
    }
}

fn owner(header: &Header<'_>) -> String {
    header
        .sender()
        .map_or_else(String::new, |sender| sender.to_string())
}

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl Saver {
    fn inhibit(
        &self,
        #[zbus(header)] header: Header<'_>,
        application_name: String,
        _reason_for_inhibit: String,
    ) -> u32 {
        self.change(|holds| holds.add(&owner(&header), &application_name))
    }

    fn un_inhibit(&self, #[zbus(header)] header: Header<'_>, cookie: u32) {
        self.change(|holds| holds.remove(&owner(&header), cookie));
    }

    fn simulate_user_activity(&self) {
        self.tell.tell(Event::Active);
    }

    fn lock(&self) {
        self.tell.tell(Event::Lock);
    }

    async fn get_active(&self) -> bool {
        tokio::task::spawn_blocking(crate::desktop::is_locked)
            .await
            .unwrap_or(false)
    }
}

pub async fn run(tell: Tell, bus: Connection) {
    let saver = Saver {
        tell,
        holds: Arc::default(),
    };
    let follow = async || -> zbus::Result<()> {
        for path in PATHS {
            bus.object_server().at(path, saver.clone()).await?;
        }
        let mut owners = DBusProxy::new(&bus)
            .await?
            .receive_name_owner_changed()
            .await?;
        bus.request_name_with_flags(NAME, RequestNameFlags::DO_NOT_QUEUE)
            .await?;
        while let Some(change) = owners.next().await {
            let change = change.args()?;
            if change.new_owner().is_none() {
                saver.change(|holds| holds.forget(change.name().as_str()));
            }
        }
        Ok(())
    };
    if let Err(error) = follow().await {
        eprintln!("zestshell: {NAME}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_program_that_asked_can_end_its_hold() {
        let mut holds = Holds::default();
        let one = holds.add(":1.5", "Firefox");
        let two = holds.add(":1.5", "Firefox");
        let other = holds.add(":1.9", " Discord ");
        assert_eq!(holds.programs(), ["Firefox", "Discord"]);
        assert!(!holds.remove(":1.9", one));
        assert!(holds.remove(":1.5", one) && !holds.remove(":1.5", one));
        assert_eq!(holds.programs(), ["Firefox", "Discord"]);
        assert!(holds.remove(":1.5", two) && holds.forget(":1.9"));
        assert!(holds.programs().is_empty() && !holds.remove(":1.9", other));
    }
}
