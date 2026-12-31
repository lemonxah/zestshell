use crate::search::plain;
use crate::translate;
use futures_util::{Stream, StreamExt, future, stream};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::OnceCell;
use zbus::Connection;
use zbus::fdo::DBusProxy;
use zestshell_common::command::Printed;
use zestshell_common::zestwm;
pub use zestshell_settings_protocol::client::{apply, describe, run};
use zestshell_settings_protocol::client::{ask, proxy, text};
use zestshell_settings_protocol::{
    Changes, Description, Draw, Drawn, PROTOCOL, Page, Pressed, Record, Registration, find, joined,
};

const AGAIN: Duration = Duration::from_secs(2);
const WINDOW_MANAGER: &str = "org.zest.Wm";
const FIRST: [&str; 3] = ["system", "shell", "zestwm"];

#[derive(Debug, Clone, Default)]
pub struct Listed {
    pub places: Vec<Registration>,
    pub mistakes: Vec<String>,
}

pub async fn session() -> Result<&'static Connection, String> {
    static BUS: OnceCell<Connection> = OnceCell::const_new();
    BUS.get_or_try_init(Connection::session)
        .await
        .map_err(|error| format!("D-Bus cannot be reached: {}", text(error)))
}

fn runs_the_session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|names| names.split(':').any(|name| name == "zestwm"))
        && zestwm::is_there()
}

pub async fn list(bus: &Connection, folders: &[PathBuf]) -> Result<Listed, String> {
    let bus = DBusProxy::new(bus).await.map_err(text)?;
    let startable = bus.list_activatable_names().await;
    let running = bus.list_names().await;
    let names: BTreeSet<String> = startable
        .into_iter()
        .chain(running)
        .flatten()
        .map(|name| name.to_string())
        .collect();
    let is_in_system = runs_the_session();
    let (places, mistakes) = find(folders, |name| {
        names.contains(name) && !(is_in_system && name == WINDOW_MANAGER)
    });
    let mut places: Vec<Registration> = places.into_iter().map(translate::place).collect();
    places.sort_by_cached_key(|place| {
        let first = FIRST.iter().position(|id| *id == place.id);
        (first.unwrap_or(FIRST.len()), plain(&place.name))
    });
    Ok(Listed { places, mistakes })
}

pub fn watch_on(bus: Connection, name: &str) -> impl Stream<Item = ()> + use<> {
    let name = name.to_owned();
    stream::once(async move {
        let proxy = proxy(&bus, &name).await.ok()?;
        proxy.receive_signal("Changed").await.ok()
    })
    .filter_map(future::ready)
    .flatten()
    .map(|_| ())
}

pub fn watch(name: &str) -> impl Stream<Item = ()> + use<> {
    let name = name.to_owned();
    stream::once(session())
        .filter_map(|bus| future::ready(bus.ok().cloned()))
        .flat_map(move |bus| watch_on(bus, &name))
}

pub fn guest_of<'a>(place: &Registration, id: &'a str) -> Option<&'a str> {
    let (bus, _) = id.split_once('/')?;
    place
        .guests
        .iter()
        .any(|guest| guest.bus == bus)
        .then_some(bus)
}

fn owner<'a>(place: &'a Registration, id: &'a str) -> (&'a str, &'a str) {
    id.split_once('/')
        .filter(|(bus, _)| place.guests.iter().any(|guest| guest.bus == *bus))
        .unwrap_or((&place.bus, id))
}

pub async fn describe_place(bus: &Connection, place: &Registration) -> Result<Description, String> {
    let guests = place.guests.iter().map(|guest| describe(bus, &guest.bus));
    let (own, guests) = future::join(describe(bus, &place.bus), future::join_all(guests)).await;
    let own = std::iter::once((place, own));
    let mut problems = Vec::new();
    let mut pages: Option<Vec<Page>> = None;
    for (one, described) in own.chain(place.guests.iter().zip(guests)) {
        let mut description = match described {
            Ok(description) => description,
            Err(error) => {
                problems.push(format!("{}: {error}", one.name));
                continue;
            }
        };
        translate::description(&mut description);
        let mut problem = description.problem.take();
        let is_guest = one.bus != place.bus;
        if description.pages.is_empty() || !is_guest {
            problems.extend(problem.take());
        }
        for page in &mut description.pages {
            if problem.is_some() {
                page.problem.clone_from(&problem);
            }
            if is_guest {
                page.rename(&|id| *id = format!("{}/{id}", one.bus));
            }
        }
        pages.get_or_insert_default().extend(description.pages);
    }
    let problem = (!problems.is_empty()).then(|| problems.join("\n"));
    let Some(pages) = pages else {
        return Err(problem.unwrap_or_default());
    };
    let mut pages = joined(pages);
    pages.sort_by_cached_key(|page| {
        let name = (!page.first).then(|| plain(page.entry()));
        (!page.first, name)
    });
    Ok(Description {
        protocol: PROTOCOL,
        problem,
        pages,
    })
}

pub async fn apply_to_place(
    bus: &Connection,
    place: &Registration,
    changes: &Changes,
) -> Result<(), String> {
    let mut parts: BTreeMap<&str, Changes> = BTreeMap::new();
    for (id, value) in changes {
        let (owner, id) = owner(place, id);
        let part = parts.entry(owner).or_default();
        part.insert(id.to_owned(), value.clone());
    }
    if let Some(own) = parts.remove(place.bus.as_str()) {
        apply(bus, &place.bus, &own).await?;
    }
    for (guest, changes) in parts {
        apply(bus, guest, &changes).await?;
    }
    Ok(())
}

pub async fn run_in_place(
    bus: &Connection,
    place: &Registration,
    action: &str,
) -> Result<(), String> {
    let (owner, action) = owner(place, action);
    run(bus, owner, action).await
}

async fn ask_in_place(place: &Registration, id: &str, question: &Json) -> Result<Json, String> {
    let (owner, _) = owner(place, id);
    ask(session().await?, owner, question).await
}

pub async fn draw_in_place(place: &Registration, mut draw: Draw) -> Result<Drawn, String> {
    let id = draw.id.clone();
    let (bus, own) = owner(place, &id);
    draw.id = own.to_owned();
    let changes = std::mem::take(&mut draw.changes).into_iter();
    let own = changes.filter_map(|(id, value)| {
        let (owner, id) = owner(place, &id);
        (owner == bus).then(|| (id.to_owned(), value))
    });
    draw.changes = own.collect();
    let answer = ask(session().await?, bus, &draw.question()).await?;
    let mut drawn: Drawn = serde_json::from_value(answer).map_err(|error| error.to_string())?;
    if bus != place.bus {
        for values in [&mut drawn.values, &mut drawn.usual] {
            let own = std::mem::take(values).into_iter();
            let own = own.map(|(id, value)| (format!("{bus}/{id}"), value));
            *values = own.collect();
        }
    }
    Ok(drawn)
}

pub async fn try_in_place(
    place: &Registration,
    id: &str,
    command: &str,
    stays: bool,
) -> Result<Printed, String> {
    let question = json!({"try": {"run": command, "stays": stays}});
    let answer = ask_in_place(place, id, &question).await?;
    serde_json::from_value(answer).map_err(|error| error.to_string())
}

pub async fn record_in_place(place: &Registration, id: &str) -> Result<Option<String>, String> {
    let answer = ask_in_place(place, id, &Record::Start.question()).await?;
    let pressed: Pressed = serde_json::from_value(answer).map_err(|error| error.to_string())?;
    Ok(pressed.keys)
}

pub async fn stop_in_place(place: &Registration, id: &str) -> Result<(), String> {
    let question = Record::Stop.question();
    ask_in_place(place, id, &question).await.map(drop)
}

pub type Spoken = (Registration, String, String);

pub fn follow_part(part: &Spoken) -> impl Stream<Item = (String, Option<Printed>)> + use<> {
    stream::unfold((part.clone(), false), |(part, waits)| async move {
        if waits {
            tokio::time::sleep(AGAIN).await;
        }
        let (place, id, name) = &part;
        let answer = ask_in_place(place, id, &json!({"say": name})).await;
        let printed = answer
            .ok()
            .and_then(|answer| serde_json::from_value(answer).ok());
        Some(((id.clone(), printed.flatten()), (part, true)))
    })
}

pub fn watch_place(place: &Registration) -> impl Stream<Item = ()> + use<> {
    let names = std::iter::once(&place.bus).chain(place.guests.iter().map(|guest| &guest.bus));
    stream::select_all(names.map(|name| Box::pin(watch(name))))
}
