use super::commands::plain;
use super::{Event, Tell};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::as_variant::optional;
use zbus::fdo::RequestNameFlags;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, Type};
use zestshell_common::time;
use zestshell_ui::Picture;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const SIDE: u32 = 96;
const LONGEST: usize = 2000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub icon: String,
    pub entry: Option<String>,
    pub title: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub urgency: Urgency,
    pub picture: Option<Picture>,
    pub part: Option<f32>,
    pub milliseconds: i32,
    pub is_transient: bool,
    pub stays: bool,
    pub time: i64,
    pub tag: Option<String>,
    pub file: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Act(u32, String),
    Close(u32, Reason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Expired = 1,
    Dismissed = 2,
    Closed = 3,
}

#[derive(Deserialize, Type)]
struct Image {
    width: i32,
    height: i32,
    stride: i32,
    _alpha: bool,
    bits: i32,
    channels: i32,
    data: Vec<u8>,
}

#[derive(Default, Deserialize, Type)]
#[zbus(signature = "dict")]
#[serde(default)]
struct Hints {
    #[serde(with = "optional")]
    urgency: Option<u8>,
    #[serde(with = "optional", rename = "image-data")]
    image_data: Option<Image>,
    #[serde(with = "optional", rename = "image_data")]
    old_image_data: Option<Image>,
    #[serde(with = "optional", rename = "icon_data")]
    icon_data: Option<Image>,
    #[serde(with = "optional", rename = "image-path")]
    image_path: Option<String>,
    #[serde(with = "optional", rename = "desktop-entry")]
    entry: Option<String>,
    #[serde(with = "optional")]
    transient: Option<bool>,
    #[serde(with = "optional")]
    resident: Option<bool>,
    #[serde(with = "optional")]
    value: Option<i32>,
    #[serde(with = "optional", rename = "x-canonical-private-synchronous")]
    synchronous: Option<String>,
    #[serde(with = "optional", rename = "x-dunst-stack-tag")]
    tag: Option<String>,
}

impl Image {
    fn picture(self) -> Option<Picture> {
        let (width, height) = (
            usize::try_from(self.width).ok()?,
            usize::try_from(self.height).ok()?,
        );
        let stride = usize::try_from(self.stride).ok()?;
        let channels = usize::try_from(self.channels).ok()?;
        let fits = self.bits == 8
            && (3..=4).contains(&channels)
            && (1..=4096).contains(&width)
            && (1..=4096).contains(&height)
            && stride >= width * channels
            && self.data.len() >= stride * (height - 1) + width * channels;
        if !fits {
            return None;
        }
        let step = (width.max(height) as f32 / SIDE as f32).max(1.0);
        let (wide, high) = (
            ((width as f32 / step) as usize).max(1),
            ((height as f32 / step) as usize).max(1),
        );
        let mut pixels = Vec::with_capacity(wide * high * 4);
        for y in 0..high {
            for x in 0..wide {
                let (from_x, to_x) = (x * width / wide, ((x + 1) * width / wide).max(1));
                let (from_y, to_y) = (y * height / high, ((y + 1) * height / high).max(1));
                let mut sum = [0_u32; 4];
                let mut count = 0;
                for line in from_y..to_y.max(from_y + 1) {
                    for column in from_x..to_x.max(from_x + 1) {
                        let at = line * stride + column * channels;
                        for (total, part) in sum.iter_mut().zip(&self.data[at..at + channels]) {
                            *total += u32::from(*part);
                        }
                        count += 1;
                    }
                }
                let mut pixel = sum.map(|total| (total / count) as u8);
                if channels == 3 {
                    pixel[3] = 255;
                }
                pixels.extend(pixel);
            }
        }
        Picture::from_rgba(wide as u32, high as u32, pixels)
    }
}

struct Server {
    tell: Tell,
    last: AtomicU32,
    tags: std::sync::Mutex<HashMap<(String, String), u32>>,
}

fn short(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

fn pairs(actions: Vec<String>) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut actions = actions.into_iter();
    while let (Some(key), Some(label)) = (actions.next(), actions.next()) {
        pairs.push((key, label));
    }
    pairs
}

fn file(path: &str) -> Option<Picture> {
    let path = path.strip_prefix("file://").unwrap_or(path);
    path.starts_with('/')
        .then(|| Picture::load(Path::new(path), SIDE))?
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: Hints,
        expire_timeout: i32,
    ) -> u32 {
        let tag = hints.synchronous.or(hints.tag);
        let known = tag.as_ref().and_then(|tag| {
            let tags = self.tags.lock().ok()?;
            tags.get(&(app_name.clone(), tag.clone())).copied()
        });
        let id = if replaces_id > 0 {
            replaces_id
        } else {
            known.unwrap_or_else(|| {
                let next = self.last.fetch_add(1, Ordering::Relaxed);
                next.max(1)
            })
        };
        if let Some(tag) = &tag
            && let Ok(mut tags) = self.tags.lock()
        {
            if tags.len() > 64 {
                tags.clear();
            }
            tags.insert((app_name.clone(), tag.clone()), id);
        }
        let picture = hints
            .image_data
            .or(hints.old_image_data)
            .and_then(Image::picture)
            .or_else(|| hints.image_path.as_deref().and_then(file))
            .or_else(|| file(&app_icon))
            .or_else(|| hints.icon_data.and_then(Image::picture));
        let icon = hints
            .image_path
            .filter(|path| !path.contains('/'))
            .unwrap_or(app_icon);
        self.tell.tell(Event::Note(Box::new(Note {
            id,
            app: app_name,
            icon,
            entry: hints.entry,
            title: short(plain(&summary).trim()),
            body: short(plain(&body).trim()),
            actions: pairs(actions),
            urgency: match hints.urgency {
                Some(0) => Urgency::Low,
                Some(2) => Urgency::Critical,
                _ => Urgency::Normal,
            },
            picture,
            part: hints
                .value
                .map(|value| (value as f32 / 100.0).clamp(0.0, 1.0)),
            milliseconds: expire_timeout,
            is_transient: hints.transient.unwrap_or(false),
            stays: hints.resident.unwrap_or(false),
            time: time::seconds(),
            tag,
            file: None,
        })));
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.tell.tell(Event::NoteClosed(id));
        Self::notification_closed(&emitter, id, Reason::Closed as u32).await?;
        Ok(())
    }

    fn get_capabilities(&self) -> Vec<&'static str> {
        vec![
            "actions",
            "body",
            "icon-static",
            "persistence",
            "x-canonical-private-synchronous",
        ]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("zestshell", "zest", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

pub async fn run(tell: Tell, bus: Connection, mut orders: UnboundedReceiver<Order>) {
    let server = Server {
        tell,
        last: AtomicU32::new(1),
        tags: std::sync::Mutex::default(),
    };
    let ready = async {
        bus.object_server().at(PATH, server).await?;
        bus.request_name_with_flags(NAME, RequestNameFlags::REPLACE_EXISTING)
            .await?;
        SignalEmitter::new(&bus, PATH)
    };
    let emitter = match ready.await {
        Ok(emitter) => emitter,
        Err(error) => {
            eprintln!("zestshell: notifications: {error}");
            return;
        }
    };
    while let Some(order) = orders.recv().await {
        let sent = match order {
            Order::Act(id, key) => Server::action_invoked(&emitter, id, &key).await,
            Order::Close(id, reason) => {
                Server::notification_closed(&emitter, id, reason as u32).await
            }
        };
        if let Err(error) = sent {
            eprintln!("zestshell: notifications: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: i32, height: i32, channels: i32) -> Image {
        Image {
            width,
            height,
            stride: width * channels,
            _alpha: channels == 4,
            bits: 8,
            channels,
            data: vec![200; (width * height * channels) as usize],
        }
    }

    #[test]
    fn pictures_are_made_small() {
        let picture = image(400, 200, 3).picture().unwrap();
        assert_eq!((picture.width(), picture.height()), (96, 48));
        let picture = image(10, 20, 4).picture().unwrap();
        assert_eq!((picture.width(), picture.height()), (10, 20));
    }

    #[test]
    fn pictures_with_wrong_sizes_are_refused() {
        for broken in [
            Image {
                data: vec![0; 10],
                ..image(10, 10, 3)
            },
            Image {
                stride: 1,
                ..image(10, 10, 3)
            },
            Image {
                width: -1,
                ..image(10, 10, 3)
            },
            Image {
                channels: 1,
                ..image(10, 10, 3)
            },
        ] {
            assert!(broken.picture().is_none());
        }
    }

    #[test]
    fn actions_come_in_pairs() {
        let words = ["default", "Open", "x"].map(str::to_owned).to_vec();
        assert_eq!(pairs(words), [("default".to_owned(), "Open".to_owned())]);
    }
}
