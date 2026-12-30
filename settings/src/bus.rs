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
    Button, Changes, Description, Draw, Drawn, Kind, Page, Registration, find,
};

const AGAIN: Duration = Duration::from_secs(2);
const WINDOW_MANAGER: &str = "org.zest.Wm";
const FIRST: [&str; 4] = ["shell", "system", "wallpaper", "zestwm"];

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
    places.sort_by_key(|place| {
        let first = FIRST.iter().position(|id| *id == place.id);
        first.unwrap_or(FIRST.len())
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

fn owner<'a>(place: &'a Registration, id: &'a str) -> (&'a str, &'a str) {
    id.split_once('/')
        .filter(|(bus, _)| place.guests.iter().any(|guest| guest.bus == *bus))
        .unwrap_or((&place.bus, id))
}

fn put_within(page: &mut Page, bus: &str) {
    let within = |id: &mut String| *id = format!("{bus}/{id}");
    let maybe = |id: &mut Option<String>| id.iter_mut().for_each(within);
    let within_all = |buttons: &mut Vec<Button>| {
        for button in buttons {
            within(&mut button.id);
            maybe(&mut button.opens);
            button.sets.iter_mut().for_each(|sets| within(&mut sets.id));
        }
    };
    maybe(&mut page.picker);
    let acts = page.own.iter_mut().filter_map(|own| own.undo.as_mut());
    acts.for_each(|undo| within(&mut undo.id));
    within_all(&mut page.buttons);
    for item in &mut page.items {
        within(&mut item.id);
        maybe(&mut item.within);
        maybe(&mut item.switch);
        within_all(&mut item.buttons);
    }
    for field in page.all_groups_mut().flat_map(|group| &mut group.fields) {
        within(&mut field.id);
        field.when.iter_mut().for_each(|when| within(&mut when.id));
        match &mut field.kind {
            Kind::Buttons { buttons } | Kind::Form { buttons, .. } => within_all(buttons),
            Kind::Share { holders, .. } => {
                holders.iter_mut().for_each(|one| within(&mut one.value));
            }
            Kind::Monitors {
                monitors,
                main,
                live,
                ..
            } => {
                maybe(main);
                let cards = live.iter_mut().filter_map(|live| live.card.as_mut());
                let buttons = cards.filter_map(|card| card.button.as_mut());
                buttons.for_each(|button| within(&mut button.id));
                let live = live.iter_mut().flat_map(|live| live.fields.values_mut());
                live.for_each(&within);
                monitors.iter_mut().for_each(|one| maybe(&mut one.opens));
            }
            Kind::Windows { live } => {
                live.fields.values_mut().for_each(&within);
                live.switches.iter_mut().for_each(&within);
            }
            _ => {}
        }
    }
}

pub async fn describe_place(bus: &Connection, place: &Registration) -> Result<Description, String> {
    let mut whole = describe(bus, &place.bus).await?;
    let mut problems: Vec<String> = whole.problem.take().into_iter().collect();
    for guest in &place.guests {
        match describe(bus, &guest.bus).await {
            Ok(mut description) => {
                problems.extend(description.problem.take());
                for page in &mut description.pages {
                    put_within(page, &guest.bus);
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
        let values = std::mem::take(&mut drawn.values).into_iter();
        let values = values.map(|(id, value)| (format!("{bus}/{id}"), value));
        drawn.values = values.collect();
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
