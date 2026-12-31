pub mod awake;
mod bars;
pub mod bluetooth;
pub mod calendars;
pub mod camera;
pub mod commands;
mod drawn;
pub mod find;
pub mod headset;
pub mod join;
pub mod light;
mod lists;
pub mod media;
pub mod network;
pub mod notes;
pub mod pads;
mod pages;
pub mod pairing;
mod parts;
pub mod plugin;
pub mod polkit;
pub mod power;
pub mod secrets;
pub mod settings;
pub mod sleep;
pub mod sound;
mod styles;
pub mod tray;
mod trial;
pub mod vpn;

use crate::config::Config;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use std::io;
use std::os::fd::OwnedFd;
use std::sync::mpsc;
use std::time::Duration;
use tokio::io::unix::AsyncFd;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use zbus::Connection;
use zbus::message::Header;

const STACK: usize = 1 << 20;
pub const AGAIN: Duration = Duration::from_secs(5);
pub const SOON: Duration = Duration::from_millis(500);
const LEAVING: Duration = Duration::from_millis(400);

#[derive(Debug, Clone)]
pub enum Event {
    Sound(sound::Sound),
    Levels(sound::Levels),
    Battery(Option<power::Battery>),
    Devices(Vec<power::Charge>),
    Headsets(Vec<power::Charge>),
    Lights(Vec<light::Light>),
    Camera(Vec<String>),
    Events(Vec<crate::events::Event>),
    Awake(Vec<String>),
    Active,
    Controller,
    Profiles(power::Profiles),
    Network(network::Network),
    Bluetooth(bluetooth::Bluetooth),
    Connected(network::Outcome),
    Pairing(Option<pairing::Pairing>),
    Secrets(Option<Box<secrets::Asked>>),
    Media(Vec<media::Player>),
    Art(String, Option<zestshell_ui::Picture>),
    Found(String, Vec<find::Found>, bool),
    Copy(String, zestshell_ui::Picture),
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
    Secrets(secrets::Order),
    Media(String, media::Order),
    Tray(tray::Order),
    Note(notes::Order),
    Login(polkit::Order),
    Light(light::Order),
    Find(find::Order),
    Commands(Box<Config>),
    Again(String),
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

#[allow(unsafe_code)]
fn followed(file: OwnedFd) -> io::Result<AsyncFd<OwnedFd>> {
    Ok(unsafe { AsyncFd::register(file) }?)
}

async fn owner(bus: &Connection, name: &'static str) -> Option<String> {
    let names = zbus::fdo::DBusProxy::new(bus).await.ok()?;
    let owner = names.get_name_owner(name.try_into().ok()?).await.ok()?;
    Some(owner.as_str().to_owned())
}

async fn is_from(name: &'static str, bus: &Connection, header: &Header<'_>) -> bool {
    let owner = owner(bus, name).await;
    owner.is_some() && header.sender().map(|sender| sender.as_str()) == owner.as_deref()
}

fn words(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(words), _) if !words.is_empty() => words.clone(),
        other => other.to_string(),
    }
}

async fn until(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

pub struct Running(mpsc::Receiver<()>);

impl Running {
    pub fn wait(&self) {
        let _ = self.0.recv_timeout(LEAVING * 2);
    }
}

pub fn start(events: Sender<Event>, config: &Config) -> (UnboundedSender<Order>, Running) {
    let (sender, receiver) = unbounded_channel();
    let (runs, running) = mpsc::channel();
    let config = config.clone();
    let tell = Tell(events);
    let started = std::thread::Builder::new()
        .name("services".into())
        .stack_size(STACK)
        .spawn(move || {
            let _runs: mpsc::Sender<()> = runs;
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
    (sender, Running(running))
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
    let (light, lights) = unbounded_channel();
    let (find, finds) = unbounded_channel();
    let (calendar, sources) = unbounded_channel();
    let (secret, secrets) = unbounded_channel();
    let mut leaving = None;
    tokio::task::spawn_local(sound::run(tell.clone(), sounds));
    tokio::task::spawn_local(light::run(tell.clone(), lights));
    tokio::task::spawn_local(find::run(tell.clone(), finds));
    tokio::task::spawn_local(calendars::run(tell.clone(), sources));
    tokio::task::spawn_local(pads::run(tell.clone()));
    tokio::task::spawn_local(camera::run(tell.clone()));
    headset::start(tell.clone());
    let board = trial::Board::default();
    if let Some(session) = bus("session", Connection::session().await).await {
        tokio::task::spawn_local(notes::run(tell.clone(), session.clone(), note_orders));
        tokio::task::spawn_local(tray::run(tell.clone(), session.clone(), trays));
        tokio::task::spawn_local(media::run(tell.clone(), session.clone(), medias));
        tokio::task::spawn_local(awake::run(tell.clone(), session.clone()));
        tokio::task::spawn_local(settings::run(session, board.clone()));
    }
    if let Some(session) = bus("session", Connection::session().await).await {
        tokio::task::spawn_local(settings::run_lock(session));
    }
    if let Some(system) = bus("system", Connection::system().await).await {
        tokio::task::spawn_local(power::battery(tell.clone(), system.clone()));
        tokio::task::spawn_local(power::devices(tell.clone(), system.clone()));
        tokio::task::spawn_local(power::profiles(tell.clone(), system.clone(), profiles));
        tokio::task::spawn_local(network::run(tell.clone(), system.clone(), networks));
        tokio::task::spawn_local(secrets::run(tell.clone(), system.clone(), secrets));
        let bluetooth = bluetooth::run(tell.clone(), system.clone(), bluetooths);
        leaving = Some(tokio::task::spawn_local(bluetooth));
        tokio::task::spawn_local(sleep::run(tell.clone(), system.clone(), sleeps));
        tokio::task::spawn_local(polkit::run(tell.clone(), system, logins));
    }
    let mut commands = commands::Commands::new(tell.clone(), board);
    commands.start(&config);
    let _ = calendar.send(config.calendars.sources.clone());
    let _ = sleep.send(config.lock.before_sleep);
    let _ = login.send(polkit::Order::Use(config.polkit.enabled));
    while let Some(order) = orders.recv().await {
        let sent = match order {
            Order::Sound(order) => sound.send(order).is_ok(),
            Order::Profile(name) => profile.send(name).is_ok(),
            Order::Network(order) => network.send(order).is_ok(),
            Order::Bluetooth(order) => bluetooth.send(order).is_ok(),
            Order::Secrets(order) => secret.send(order).is_ok(),
            Order::Media(player, order) => media.send((player, order)).is_ok(),
            Order::Tray(order) => tray.send(order).is_ok(),
            Order::Note(order) => notes.send(order).is_ok(),
            Order::Login(order) => login.send(order).is_ok(),
            Order::Light(order) => light.send(order).is_ok(),
            Order::Find(order) => find.send(order).is_ok(),
            Order::Commands(config) => {
                commands.start(&config);
                let _ = calendar.send(config.calendars.sources.clone());
                let _ = sleep.send(config.lock.before_sleep);
                let _ = login.send(polkit::Order::Use(config.polkit.enabled));
                true
            }
            Order::Again(name) => {
                commands.again(&name);
                true
            }
        };
        if !sent {
            tell.tell(Event::Problem("this service is not there".into()));
        }
    }
    drop(bluetooth);
    if let Some(leaving) = leaving {
        let _ = tokio::time::timeout(LEAVING, leaving).await;
    }
}
