use super::power::{changes, proxy};
use super::{Event, Tell};
use futures_util::StreamExt;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::process::Stdio;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use zbus::fdo::DBusProxy;
use zbus::{Connection, OwnedVariant, Variant};
use zestshell_ui::Picture;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const COVER: u32 = 240;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Player {
    pub name: String,
    pub app: String,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<String>,
    pub length: i64,
    pub has_next: bool,
    pub has_previous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    PlayPause,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

fn words(value: &Variant<'_>) -> String {
    match value {
        Variant::Str(text) => text.as_str().to_owned(),
        Variant::Array(list) => list
            .inner()
            .iter()
            .map(words)
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Variant::Variant(inner) => words(inner),
        _ => String::new(),
    }
}

fn number(value: &Variant<'_>) -> i64 {
    match value {
        Variant::I64(number) => *number,
        Variant::U64(number) => i64::try_from(*number).unwrap_or(0),
        Variant::I32(number) => i64::from(*number),
        Variant::U32(number) => i64::from(*number),
        Variant::F64(number) => *number as i64,
        _ => 0,
    }
}

async fn read(bus: &Connection, name: &str) -> zbus::Result<Player> {
    let player = proxy(bus, name, PATH, PLAYER).await?;
    let status: String = player.get_property("PlaybackStatus").await?;
    let metadata: HashMap<String, OwnedVariant> =
        player.get_property("Metadata").await.unwrap_or_default();
    let app: Option<String> = proxy(bus, name, PATH, "org.mpris.MediaPlayer2")
        .await?
        .get_property("Identity")
        .await
        .ok();
    let text = |key: &str| {
        metadata
            .get(key)
            .map_or_else(String::new, |value| words(value))
    };
    Ok(Player {
        name: name.to_owned(),
        app: app
            .filter(|app| !app.is_empty())
            .unwrap_or_else(|| name.trim_start_matches(PREFIX).to_owned()),
        is_playing: status == "Playing",
        title: text("xesam:title"),
        artist: text("xesam:artist"),
        album: text("xesam:album"),
        art: Some(text("mpris:artUrl")).filter(|art| !art.is_empty()),
        length: metadata
            .get("mpris:length")
            .map_or(0, |value| number(value)),
        has_next: player.get_property("CanGoNext").await.unwrap_or(false),
        has_previous: player.get_property("CanGoPrevious").await.unwrap_or(false),
    })
}

fn decoded(path: &str) -> PathBuf {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let code = tail
            .get(..2)
            .filter(|_| *first == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        if let Some(byte) = code {
            bytes.push(byte);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
            rest = tail;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned().into()
}

async fn cover(url: String) -> Option<Picture> {
    if let Some(path) = url.strip_prefix("file://") {
        let path = decoded(path);
        return tokio::task::spawn_blocking(move || Picture::load(&path, COVER))
            .await
            .ok()?;
    }
    if !url.starts_with("https://") {
        return None;
    }
    let output = tokio::process::Command::new("curl")
        .args(["-sfL", "--proto", "=https", "--max-time", "10"])
        .args(["--max-filesize", "8388608", "--", &url])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let data = output.stdout;
    tokio::task::spawn_blocking(move || Picture::read(&data, COVER))
        .await
        .ok()?
}

async fn follow(bus: Connection, name: String, found: UnboundedSender<(String, Option<Player>)>) {
    let Ok(mut changed) = changes(&bus, &name, PATH).await else {
        return;
    };
    loop {
        if let Ok(player) = read(&bus, &name).await
            && found.send((name.clone(), Some(player))).is_err()
        {
            return;
        }
        if changed.next().await.is_none() {
            return;
        }
    }
}

async fn serve(
    tell: &Tell,
    bus: &Connection,
    orders: &mut UnboundedReceiver<(String, Order)>,
) -> zbus::Result<()> {
    let names = DBusProxy::new(bus).await?;
    let mut owners = names.receive_name_owner_changed().await?;
    let (found, mut finds) = unbounded_channel();
    let mut tasks: BTreeMap<String, JoinHandle<()>> = BTreeMap::new();
    let mut players: Vec<Player> = Vec::new();
    let mut art: Option<String> = None;
    let start =
        |name: &str| tokio::task::spawn_local(follow(bus.clone(), name.to_owned(), found.clone()));
    for name in names.list_names().await? {
        if name.starts_with(PREFIX) {
            tasks.insert(name.to_string(), start(&name));
        }
    }
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some((name, order)) = order else { return Ok(()) };
                let method = match order {
                    Order::PlayPause => "PlayPause",
                    Order::Play => "Play",
                    Order::Pause => "Pause",
                    Order::Stop => "Stop",
                    Order::Next => "Next",
                    Order::Previous => "Previous",
                };
                let done = async {
                    proxy(bus, &name, PATH, PLAYER).await?.call::<_, _, ()>(method, &()).await
                };
                if let Err(error) = done.await {
                    tell.tell(Event::Problem(format!("Media: {error}")));
                }
                continue;
            }
            owner = owners.next() => {
                let Some(owner) = owner else { return Ok(()) };
                let Ok(owner) = owner.args() else { continue };
                let name = owner.name().as_str();
                if !name.starts_with(PREFIX) {
                    continue;
                }
                if let Some(task) = tasks.remove(name) {
                    task.abort();
                    players.retain(|player| player.name != name);
                }
                if owner.new_owner().is_some() {
                    tasks.insert(name.to_owned(), start(name));
                    continue;
                }
            }
            find = finds.recv() => {
                let Some((name, Some(player))) = find else { continue };
                if !tasks.contains_key(&name) || players.contains(&player) {
                    continue;
                }
                let is_new = player.is_playing;
                let place = players.iter().position(|known| known.name == name);
                if let Some(place) = place {
                    players.remove(place);
                }
                let place = if is_new { 0 } else { place.unwrap_or(players.len()) };
                players.insert(place.min(players.len()), player);
            }
        }
        tell.tell(Event::Media(players.clone()));
        let wanted = players.first().and_then(|player| player.art.clone());
        if wanted != art {
            art.clone_from(&wanted);
            if let Some(url) = wanted {
                let tell = tell.clone();
                tokio::task::spawn_local(async move {
                    let picture = cover(url.clone()).await;
                    tell.tell(Event::Art(url, picture));
                });
            }
        }
    }
}

pub async fn run(tell: Tell, bus: Connection, mut orders: UnboundedReceiver<(String, Order)>) {
    if let Err(error) = serve(&tell, &bus, &mut orders).await {
        eprintln!("zestshell: media: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_in_addresses_are_decoded() {
        assert_eq!(decoded("/a%20b/%C3%A9.png"), PathBuf::from("/a b/é.png"));
        assert_eq!(decoded("/100%"), PathBuf::from("/100%"));
        assert_eq!(decoded("/%zz"), PathBuf::from("/%zz"));
    }
}
