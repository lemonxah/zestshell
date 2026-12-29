use super::power::proxy;
use super::{Event, Tell};
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use std::collections::{BTreeMap, HashMap};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use zbus::fdo::{DBusProxy, RequestNameFlags};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant};
use zestshell_common::time;
use zestshell_ui::Picture;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const DEEPEST: usize = 8;
const WANTED_SIDE: i32 = 32;

type Pixmap = (i32, i32, Vec<u8>);
type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub address: String,
    pub id: String,
    pub title: String,
    pub icon: String,
    pub icon_folder: String,
    pub picture: Option<Picture>,
    pub needs_attention: bool,
    pub is_passive: bool,
    pub menu: Option<String>,
    pub only_menu: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Box(bool),
    Radio(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Line,
    Item {
        id: i32,
        label: String,
        is_enabled: bool,
        check: Option<Check>,
        icon: Option<Picture>,
        children: Vec<Entry>,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Menu {
    pub address: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Click(String, i32, i32),
    MiddleClick(String, i32, i32),
    Scroll(String, i32),
    OpenMenu(String, i32, i32),
    Choose(String, i32),
}

type Register = UnboundedSender<String>;

struct Watcher {
    register: Register,
    known: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string).unwrap_or_default();
        let address = if service.starts_with('/') {
            format!("{sender}{service}")
        } else {
            format!("{service}{ITEM_PATH}")
        };
        let is_new = self.known.lock().is_ok_and(|mut known| {
            let is_new = !known.contains(&address);
            if is_new {
                known.push(address.clone());
            }
            is_new
        });
        if is_new {
            Self::status_notifier_item_registered(&emitter, &address).await?;
            let _ = self.register.send(address);
        }
        Ok(())
    }

    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.known
            .lock()
            .map(|known| known.clone())
            .unwrap_or_default()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

fn split(address: &str) -> Option<(&str, &str)> {
    address.split_at_checked(address.find('/')?)
}

fn picture(pixmaps: Vec<Pixmap>) -> Option<Picture> {
    let (width, height, mut data) = pixmaps
        .into_iter()
        .filter(|(width, height, data)| {
            (1..=1024).contains(width)
                && (1..=1024).contains(height)
                && data.len() == *width as usize * *height as usize * 4
        })
        .min_by_key(|(width, _, _)| {
            if *width >= WANTED_SIDE {
                *width
            } else {
                10_000 - *width
            }
        })?;
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.rotate_left(1);
    }
    Picture::from_rgba(width as u32, height as u32, data)
}

async fn read(bus: &Connection, address: &str) -> zbus::Result<Item> {
    let (name, path) = split(address).ok_or(zbus::Error::InvalidReply)?;
    let item = proxy(bus, name, path, ITEM).await?;
    let id: String = item.get_property("Id").await?;
    let text = async |key: &str| item.get_property::<String>(key).await.unwrap_or_default();
    let status = text("Status").await;
    let needs_attention = status == "NeedsAttention";
    let (icon_key, pixmap_key) = if needs_attention {
        ("AttentionIconName", "AttentionIconPixmap")
    } else {
        ("IconName", "IconPixmap")
    };
    let mut icon = text(icon_key).await;
    let mut pixmaps = Vec::new();
    if icon.is_empty() {
        pixmaps = item.get_property(pixmap_key).await.unwrap_or_default();
    }
    if needs_attention && icon.is_empty() && pixmaps.is_empty() {
        icon = text("IconName").await;
        if icon.is_empty() {
            pixmaps = item.get_property("IconPixmap").await.unwrap_or_default();
        }
    }
    let tip: (String, Vec<Pixmap>, String, String) =
        item.get_property("ToolTip").await.unwrap_or_default();
    let title = [tip.2, text("Title").await]
        .into_iter()
        .find(|title| !title.is_empty())
        .unwrap_or_else(|| id.clone());
    let menu: Option<OwnedObjectPath> = item.get_property("Menu").await.ok();
    Ok(Item {
        address: address.to_owned(),
        id,
        title,
        icon,
        icon_folder: text("IconThemePath").await,
        picture: picture(pixmaps),
        needs_attention,
        is_passive: status == "Passive",
        menu: menu
            .map(|path| path.to_string())
            .filter(|path| path.len() > 1),
        only_menu: item.get_property("ItemIsMenu").await.unwrap_or(false),
    })
}

async fn follow(bus: Connection, address: String, found: UnboundedSender<(String, Option<Item>)>) {
    let watch = async {
        let (name, path) = split(&address).ok_or(zbus::Error::InvalidReply)?;
        let item = proxy(&bus, name, path, ITEM).await?;
        let mut signals = item.receive_all_signals().await?;
        loop {
            let new = read(&bus, &address).await?;
            if found.send((address.clone(), Some(new))).is_err() || signals.next().await.is_none() {
                return Ok::<(), zbus::Error>(());
            }
        }
    };
    let gone = async {
        let Some((name, _)) = split(&address) else {
            return;
        };
        let Ok(names) = DBusProxy::new(&bus).await else {
            return;
        };
        let Ok(mut owners) = names
            .receive_name_owner_changed_with_args(&[(0, name)])
            .await
        else {
            return;
        };
        if let Ok(name) = BusName::try_from(name)
            && !names.name_has_owner(name).await.unwrap_or(false)
        {
            return;
        }
        while let Some(owner) = owners.next().await {
            if owner.args().is_ok_and(|owner| owner.new_owner().is_none()) {
                return;
            }
        }
    };
    if let Either::Left((Err(error), _)) = select(pin!(watch), pin!(gone)).await {
        eprintln!("zestshell: tray: {address}: {error}");
    }
    let _ = found.send((address, None));
}

fn label(text: &str) -> String {
    let mut label = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '_' {
            if letters.peek() == Some(&'_') {
                letters.next();
                label.push('_');
            }
        } else {
            label.push(letter);
        }
    }
    label
}

fn entry(layout: Layout, depth: usize) -> Option<Entry> {
    let (id, values, children) = layout;
    let text = |key: &str| -> Option<&str> { values.get(key)?.downcast_ref().ok() };
    let truth = |key: &str| -> Option<bool> { values.get(key)?.downcast_ref().ok() };
    if truth("visible") == Some(false) {
        return None;
    }
    if text("type") == Some("separator") {
        return Some(Entry::Line);
    }
    let is_on = values
        .get("toggle-state")
        .and_then(|value| value.downcast_ref::<i32>().ok())
        == Some(1);
    let icon = values
        .get("icon-data")
        .and_then(|value| match &**value {
            Variant::Array(bytes) => Some(
                bytes
                    .inner()
                    .iter()
                    .filter_map(|byte| match byte {
                        Variant::U8(byte) => Some(*byte),
                        _ => None,
                    })
                    .collect::<Vec<u8>>(),
            ),
            _ => None,
        })
        .and_then(|data| Picture::read(&data, WANTED_SIDE as u32));
    Some(Entry::Item {
        id,
        label: label(text("label").unwrap_or_default()),
        is_enabled: truth("enabled").unwrap_or(true),
        check: match text("toggle-type") {
            Some("checkmark") => Some(Check::Box(is_on)),
            Some("radio") => Some(Check::Radio(is_on)),
            _ => None,
        },
        icon,
        children: entries(children, depth + 1),
    })
}

fn entries(children: Vec<OwnedVariant>, depth: usize) -> Vec<Entry> {
    if depth > DEEPEST {
        return Vec::new();
    }
    let mut entries: Vec<Entry> = children
        .into_iter()
        .filter_map(|child| entry(Layout::try_from(child).ok()?, depth))
        .collect();
    entries.dedup_by(|one, other| *one == Entry::Line && *other == Entry::Line);
    if entries.last() == Some(&Entry::Line) {
        entries.pop();
    }
    if entries.first() == Some(&Entry::Line) {
        entries.remove(0);
    }
    entries
}

async fn menu(bus: &Connection, item: &Item) -> zbus::Result<Menu> {
    let (name, _) = split(&item.address).ok_or(zbus::Error::InvalidReply)?;
    let path = item.menu.as_deref().ok_or(zbus::Error::InvalidReply)?;
    let menu = proxy(bus, name, path, MENU).await?;
    let _ = menu.call::<_, _, bool>("AboutToShow", &(0_i32,)).await;
    let wanted: Vec<&str> = Vec::new();
    let (_, layout): (u32, Layout) = menu.call("GetLayout", &(0_i32, -1_i32, wanted)).await?;
    Ok(Menu {
        address: item.address.clone(),
        entries: entries(layout.2, 0),
    })
}

async fn act(tell: &Tell, bus: &Connection, items: &[Item], order: Order) -> zbus::Result<()> {
    let address = match &order {
        Order::Click(address, ..)
        | Order::MiddleClick(address, ..)
        | Order::Scroll(address, _)
        | Order::OpenMenu(address, ..)
        | Order::Choose(address, _) => address,
    };
    let Some(item) = items.iter().find(|item| item.address == *address) else {
        return Ok(());
    };
    let (name, path) = split(&item.address).ok_or(zbus::Error::InvalidReply)?;
    let service = proxy(bus, name, path, ITEM).await?;
    match order {
        Order::Click(_, x, y) => {
            if item.only_menu && item.menu.is_some() {
                tell.tell(Event::Menu(menu(bus, item).await?));
                return Ok(());
            }
            let done: zbus::Result<()> = service.call("Activate", &(x, y)).await;
            if done.is_err() && item.menu.is_some() {
                tell.tell(Event::Menu(menu(bus, item).await?));
                return Ok(());
            }
            done
        }
        Order::MiddleClick(_, x, y) => service.call("SecondaryActivate", &(x, y)).await,
        Order::Scroll(_, steps) => service.call("Scroll", &(steps, "vertical")).await,
        Order::OpenMenu(_, x, y) => {
            if item.menu.is_none() {
                return service.call("ContextMenu", &(x, y)).await;
            }
            tell.tell(Event::Menu(menu(bus, item).await?));
            Ok(())
        }
        Order::Choose(_, id) => {
            let path = item.menu.as_deref().ok_or(zbus::Error::InvalidReply)?;
            let menu = proxy(bus, name, path, MENU).await?;
            let now = time::seconds() as u32;
            menu.call("Event", &(id, "clicked", Variant::I32(0), now))
                .await
        }
    }
}

async fn serve(
    tell: &Tell,
    bus: &Connection,
    orders: &mut UnboundedReceiver<Order>,
) -> zbus::Result<()> {
    let known = Arc::new(Mutex::new(Vec::new()));
    let (register, mut registered) = unbounded_channel();
    let watcher = Watcher {
        register,
        known: known.clone(),
    };
    bus.object_server().at(WATCHER_PATH, watcher).await?;
    bus.request_name_with_flags(WATCHER, RequestNameFlags::REPLACE_EXISTING)
        .await?;
    let emitter = SignalEmitter::new(bus, WATCHER_PATH)?;
    Watcher::status_notifier_host_registered(&emitter).await?;
    let (found, mut finds) = unbounded_channel();
    let mut tasks: BTreeMap<String, JoinHandle<()>> = BTreeMap::new();
    let mut items: Vec<Item> = Vec::new();
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else { return Ok(()) };
                if let Err(error) = act(tell, bus, &items, order).await {
                    tell.tell(Event::Problem(format!("Tray: {error}")));
                }
                continue;
            }
            address = registered.recv() => {
                if let Some(address) = address {
                    let task = follow(bus.clone(), address.clone(), found.clone());
                    tasks.insert(address, tokio::task::spawn_local(task));
                }
                continue;
            }
            find = finds.recv() => match find {
                Some((address, Some(item))) => {
                    match items.iter_mut().find(|known| known.address == address) {
                        Some(known) if *known == item => continue,
                        Some(known) => *known = item,
                        None => items.push(item),
                    }
                }
                Some((address, None)) => {
                    tasks.remove(&address);
                    if let Ok(mut known) = known.lock() {
                        known.retain(|known| *known != address);
                    }
                    let _ = Watcher::status_notifier_item_unregistered(&emitter, &address).await;
                    items.retain(|item| item.address != address);
                }
                None => continue,
            }
        }
        tell.tell(Event::Tray(items.clone()));
    }
}

pub async fn run(tell: Tell, bus: Connection, mut orders: UnboundedReceiver<Order>) {
    if let Err(error) = serve(&tell, &bus, &mut orders).await {
        eprintln!("zestshell: tray: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_lose_their_mnemonics() {
        assert_eq!(label("_File __x"), "File _x");
    }

    #[test]
    fn addresses_have_a_name_and_a_path() {
        assert_eq!(split(":1.5/a/b"), Some((":1.5", "/a/b")));
        assert_eq!(split("nothing"), None);
    }

    #[test]
    fn the_smallest_picture_that_is_large_enough_is_chosen() {
        let pixmap = |side: i32| (side, side, vec![9; (side * side * 4) as usize]);
        let chosen = |sides: &[i32]| {
            picture(sides.iter().map(|side| pixmap(*side)).collect()).map(|picture| picture.width())
        };
        assert_eq!(chosen(&[16, 64, 32, 128]), Some(32));
        assert_eq!(chosen(&[16, 22]), Some(22));
        assert_eq!(chosen(&[]), None);
        assert!(picture(vec![(4, 4, vec![0; 3])]).is_none());
    }

    #[test]
    fn menus_are_read_without_hidden_entries_and_loose_lines() {
        let values = |pairs: &[(&str, Variant<'_>)]| -> HashMap<String, OwnedVariant> {
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap()))
                .collect()
        };
        let line = (1, values(&[("type", Variant::from("separator"))]), vec![]);
        let hidden = (2, values(&[("visible", Variant::from(false))]), vec![]);
        let quit = (
            3,
            values(&[
                ("label", Variant::from("_Quit")),
                ("toggle-type", Variant::from("checkmark")),
                ("toggle-state", Variant::from(1_i32)),
            ]),
            vec![],
        );
        assert_eq!(entry(line, 0), Some(Entry::Line));
        assert_eq!(entry(hidden, 0), None);
        let Some(Entry::Item { label, check, .. }) = entry(quit, 0) else {
            panic!("it is no item");
        };
        assert_eq!(label, "Quit");
        assert_eq!(check, Some(Check::Box(true)));
    }
}
