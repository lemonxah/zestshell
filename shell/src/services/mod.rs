pub mod bluetooth;
pub mod commands;
pub mod media;
pub mod network;
pub mod notes;
pub mod polkit;
pub mod power;
pub mod settings;
pub mod sleep;
pub mod sound;
pub mod tray;

use crate::config::Config;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use zbus::Connection;

const STACK: usize = 1 << 20;
pub const AGAIN: Duration = Duration::from_secs(5);
pub const SOON: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub enum Event {
    Sound(sound::Sound),
    Battery(Option<power::Battery>),
    Profiles(power::Profiles),
    Network(network::Network),
    Bluetooth(bluetooth::Bluetooth),
    Media(Vec<media::Player>),
    Art(String, Option<zestshell_ui::Picture>),
    Tray(Vec<tray::Item>),
    Menu(tray::Menu),
    Note(Box<notes::Note>),
    NoteClosed(u32),
    Command(String, commands::Output),
    Login(Option<Box<polkit::Login>>),
    Lock,
    Problem(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Sound(sound::Order),
    Profile(String),
    Network(network::Order),
    Bluetooth(bluetooth::Order),
    Media(String, media::Order),
    Tray(tray::Order),
    Note(notes::Order),
    Login(polkit::Order),
    Commands(Box<Config>),
}

#[derive(Clone)]
pub struct Tell(Sender<Event>);

impl Tell {
    pub fn tell(&self, event: Event) {
        let _ = self.0.send(event);
    }
}

fn is_change(signal: &zbus::Message) -> bool {
    signal.header().interface().is_some_and(|name| {
        matches!(
            name.as_str(),
            "org.freedesktop.DBus.Properties" | "org.freedesktop.DBus.ObjectManager"
        )
    })
}

async fn until(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

pub fn start(events: Sender<Event>, config: &Config) -> UnboundedSender<Order> {
    let (sender, receiver) = unbounded_channel();
    let config = config.clone();
    let tell = Tell(events);
    let started = std::thread::Builder::new()
        .name("services".into())
        .stack_size(STACK)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            match runtime {
                Ok(runtime) => {
                    let local = tokio::task::LocalSet::new();
                    local.block_on(&runtime, serve(tell, receiver, config));
                }
                Err(error) => eprintln!("zestshell: the services do not start: {error}"),
            }
        });
    if let Err(error) = started {
        eprintln!("zestshell: the services do not start: {error}");
    }
    sender
}

async fn bus(name: &str, made: zbus::Result<Connection>) -> Option<Connection> {
    made.map_err(|error| eprintln!("zestshell: the {name} bus: {error}"))
        .ok()
}

async fn serve(tell: Tell, mut orders: UnboundedReceiver<Order>, config: Config) {
    let (sound, sounds) = unbounded_channel();
    let (media, medias) = unbounded_channel();
    let (tray, trays) = unbounded_channel();
    let (notes, note_orders) = unbounded_channel();
    let (network, networks) = unbounded_channel();
    let (bluetooth, bluetooths) = unbounded_channel();
    let (profile, profiles) = unbounded_channel();
    let (sleep, sleeps) = unbounded_channel();
    let (login, logins) = unbounded_channel();
    tokio::task::spawn_local(sound::run(tell.clone(), sounds));
    if let Some(session) = bus("session", Connection::session().await).await {
        tokio::task::spawn_local(notes::run(tell.clone(), session.clone(), note_orders));
        tokio::task::spawn_local(tray::run(tell.clone(), session.clone(), trays));
        tokio::task::spawn_local(media::run(tell.clone(), session.clone(), medias));
        tokio::task::spawn_local(settings::run(session));
    }
    if let Some(session) = bus("session", Connection::session().await).await {
        tokio::task::spawn_local(settings::run_lock(session));
    }
    if let Some(system) = bus("system", Connection::system().await).await {
        tokio::task::spawn_local(power::battery(tell.clone(), system.clone()));
        tokio::task::spawn_local(power::profiles(tell.clone(), system.clone(), profiles));
        tokio::task::spawn_local(network::run(tell.clone(), system.clone(), networks));
        tokio::task::spawn_local(bluetooth::run(tell.clone(), system.clone(), bluetooths));
        tokio::task::spawn_local(sleep::run(tell.clone(), system.clone(), sleeps));
        tokio::task::spawn_local(polkit::run(tell.clone(), system, logins));
    }
    let mut commands = commands::Commands::new(tell.clone());
    commands.start(&config);
    let _ = sleep.send(config.lock.before_sleep);
    let _ = login.send(polkit::Order::Use(config.polkit.enabled));
    while let Some(order) = orders.recv().await {
        let sent = match order {
            Order::Sound(order) => sound.send(order).is_ok(),
            Order::Profile(name) => profile.send(name).is_ok(),
            Order::Network(order) => network.send(order).is_ok(),
            Order::Bluetooth(order) => bluetooth.send(order).is_ok(),
            Order::Media(player, order) => media.send((player, order)).is_ok(),
            Order::Tray(order) => tray.send(order).is_ok(),
            Order::Note(order) => notes.send(order).is_ok(),
            Order::Login(order) => login.send(order).is_ok(),
            Order::Commands(config) => {
                commands.start(&config);
                let _ = sleep.send(config.lock.before_sleep);
                let _ = login.send(polkit::Order::Use(config.polkit.enabled));
                true
            }
        };
        if !sent {
            tell.tell(Event::Problem("this service is not there".into()));
        }
    }
}
