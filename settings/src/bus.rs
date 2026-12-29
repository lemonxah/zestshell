use crate::translate;
use futures_util::{Stream, StreamExt, future, stream};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tokio::sync::OnceCell;
use zbus::Connection;
use zbus::fdo::DBusProxy;
use zestshell_common::zestwm;
pub use zestshell_settings_protocol::client::{apply, describe, run};
use zestshell_settings_protocol::client::{proxy, text};
use zestshell_settings_protocol::{Changes, Description, Registration, find};

const WINDOW_MANAGER: &str = "org.zest.Wm";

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
    let places = places.into_iter().map(translate::place).collect();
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

fn owner<'a>(place: &'a Registration, id: &'a str) -> (&'a str, &'a str) {
    id.split_once('/')
        .filter(|(bus, _)| place.guests.iter().any(|guest| guest.bus == *bus))
        .unwrap_or((&place.bus, id))
}

pub async fn describe_place(bus: &Connection, place: &Registration) -> Result<Description, String> {
    let mut whole = describe(bus, &place.bus).await?;
    let mut problems: Vec<String> = whole.problem.take().into_iter().collect();
    for guest in &place.guests {
        match describe(bus, &guest.bus).await {
            Ok(mut description) => {
                problems.extend(description.problem.take());
                let groups = description
                    .pages
                    .iter_mut()
                    .flat_map(|page| &mut page.groups);
                for field in groups.flat_map(|group| &mut group.fields) {
                    field.id = format!("{}/{}", guest.bus, field.id);
                }
                whole.pages.append(&mut description.pages);
            }
            Err(error) => problems.push(format!("{}: {error}", guest.name)),
        }
    }
    whole.problem = (!problems.is_empty()).then(|| problems.join("\n"));
    translate::description(&mut whole);
    Ok(whole)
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

pub fn watch_place(place: &Registration) -> impl Stream<Item = ()> + use<> {
    let names = std::iter::once(&place.bus).chain(place.guests.iter().map(|guest| &guest.bus));
    stream::select_all(names.map(|name| Box::pin(watch(name))))
}
