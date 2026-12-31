use crate::config::{Config, Edge};
use crate::desktop::{self, Desktop, Workspace};
use crate::dialog::{Confirm, Confirmation, Dialog};
use crate::events::{self, Days, Shown};
use crate::gamma::{self, Shade};
use crate::icons::{self, Icons};
use crate::launcher::{Action, Launcher, Mode, Question};
use crate::links::{Form, Links};
use crate::look::Look;
use crate::message::{Message, Panel, Press, Section, Session};
use crate::mixer::{Fold, Mixer};
use crate::notes::Notes;
use crate::papers::{self, Asker, Papers, Wish};
use crate::secret::Secret;
use crate::services::bluetooth::Bluetooth;
use crate::services::commands::{self, Output};
use crate::services::find;
use crate::services::headset;
use crate::services::join::Security;
use crate::services::light::{self, Light, Way};
use crate::services::media::Player;
use crate::services::network::{self, Network};
use crate::services::notes::{self as note_service, Note, Urgency};
use crate::services::polkit;
use crate::services::power::{Battery, Charge, Kind, Profiles, Warned};
use crate::services::sound::{self, Sound, Thing};
use crate::services::tray::{self, Item};
use crate::services::{Event, Order};
use crate::shortcuts::{self, Shortcuts};
use crate::spaces::{self, Keep};
use crate::system::System;
use crate::tiling;
use crate::timers::Timers;
use crate::walls::Walls;
use crate::work;
use serde::{Deserialize, Serialize};
use smithay_client_toolkit::seat::keyboard::Keysym;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use zeroize::Zeroizing;
use zestshell_common::apps::{self, App};
use zestshell_common::time::{Day, Time};
use zestshell_common::tr;
use zestshell_common::{files, hyprland, process, time, zestwm};
use zestshell_hue::Mode as Appearance;
use zestshell_ui::{Icon, Picture};

const SHOWN: Duration = Duration::from_millis(1400);
const NAMED: Duration = Duration::from_secs(4);
const FRAMES: Duration = Duration::from_millis(50);
const ACTIVE: Duration = Duration::from_secs(20);
const OWN: &str = files::NAME;
const LATE: i64 = 300;
const BELL: &str = "for one in 1 2 3; do pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga || break; done";
const OWN_BATTERY: &str = "battery";
pub const STEP: f32 = 0.05;

#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    pub panel: Panel,
    pub monitor: String,
    pub x: Option<i32>,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Osd {
    pub icon: Icon,
    pub title: String,
    pub part: Option<f32>,
    pub monitor: Option<String>,
    pub until: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Names {
    pub models: BTreeMap<String, String>,
    pub until: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub text: String,
    pub monitor: String,
    pub x: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    quiet: bool,
    click_to_focus: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub struct State {
    pub config: Config,
    pub look: Look,
    pub appearance: Appearance,
    pub desktop: Desktop,
    pub system: System,
    pub sound: Sound,
    pub mixer: Mixer,
    pub battery: Option<Battery>,
    pub profiles: Profiles,
    pub network: Network,
    pub bluetooth: Bluetooth,
    pub players: Vec<Player>,
    pub art: Option<(String, Option<Picture>)>,
    pub tray: Vec<Item>,
    pub tray_is_open: bool,
    pub menu: Option<tray::Menu>,
    pub menu_path: Vec<usize>,
    pub notes: Notes,
    pub outputs: BTreeMap<String, Output>,
    pub popup: Option<Popup>,
    pub osd: Option<Osd>,
    pub names: Option<Names>,
    pub tip: Option<Tip>,
    pub now: i64,
    pub other_clock: bool,
    pub clock_samples: Vec<String>,
    pub month: i32,
    pub picked_day: u32,
    pub days: Days,
    pub soon: Vec<Shown>,
    events: Vec<events::Event>,
    reminded: BTreeSet<(String, i64)>,
    pub section: Option<Section>,
    pub password: Option<(String, String)>,
    pub is_awake: bool,
    pub awake_programs: Vec<String>,
    pub active_until: Option<Instant>,
    pub cameras: Vec<String>,
    pub devices: Vec<Charge>,
    pub lights: Vec<Light>,
    pub has_gamma: bool,
    pub timers: Timers,
    pub recording: Option<i64>,
    pub is_dim: bool,
    pub launcher: Option<Launcher>,
    pub papers: Option<Papers>,
    pub shortcuts: Option<Shortcuts>,
    pub power: usize,
    pub icons: RefCell<Icons>,
    pub pinned: BTreeMap<String, App>,
    pub scale: f32,
    pub confirm: Option<Confirm>,
    pub login: Option<polkit::Login>,
    pub secret: Secret,
    pub links: Links,
    pub caps_lock: bool,
    pub user: u32,
    orders: UnboundedSender<Order>,
    asker: Option<UnixStream>,
    heard_sound: bool,
    saves: bool,
    night: Option<bool>,
    night_was_due: bool,
    warned: Warned,
    popups: u32,
    confirms: u32,
    pub capture: Option<(Instant, String)>,
}

fn kept_file() -> PathBuf {
    files::state().join("shell.json")
}

fn timers_file() -> PathBuf {
    files::state().join("timers.json")
}

fn notes_file() -> PathBuf {
    files::state().join("notifications.json")
}

fn report(done: Result<(), String>) {
    if let Err(error) = done {
        eprintln!("zestshell: {error}");
    }
}

impl State {
    pub fn bare(config: Config, look: Look, orders: UnboundedSender<Order>) -> Self {
        Self {
            look,
            appearance: Appearance::Dark,
            desktop: Desktop::default(),
            system: System::default(),
            sound: Sound::default(),
            mixer: Mixer::default(),
            battery: None,
            profiles: Profiles::default(),
            network: Network::default(),
            bluetooth: Bluetooth::default(),
            players: Vec::new(),
            art: None,
            tray: Vec::new(),
            tray_is_open: true,
            menu: None,
            menu_path: Vec::new(),
            notes: Notes::default(),
            outputs: BTreeMap::new(),
            popup: None,
            osd: None,
            names: None,
            tip: None,
            now: time::seconds(),
            other_clock: false,
            month: 0,
            picked_day: 0,
            days: Days::new(),
            soon: Vec::new(),
            events: Vec::new(),
            reminded: BTreeSet::new(),
            section: None,
            password: None,
            is_awake: false,
            awake_programs: Vec::new(),
            active_until: None,
            cameras: Vec::new(),
            devices: Vec::new(),
            lights: Vec::new(),
            has_gamma: false,
            timers: Timers::default(),
            recording: None,
            is_dim: false,
            launcher: None,
            papers: None,
            shortcuts: None,
            power: 0,
            icons: RefCell::default(),
            pinned: BTreeMap::new(),
            scale: 1.0,
            confirm: None,
            login: None,
            secret: Secret::default(),
            links: Links::default(),
            caps_lock: false,
            user: rustix::process::getuid().as_raw(),
            orders,
            asker: None,
            heard_sound: false,
            saves: false,
            night: None,
            night_was_due: false,
            warned: Warned::default(),
            popups: 0,
            confirms: 0,
            capture: None,
            clock_samples: config.clock.samples(),
            config,
        }
    }

    pub fn new(config: Config, look: Look, orders: UnboundedSender<Order>) -> Self {
        let kept: Kept = std::fs::read(kept_file())
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        let mut state = Self::bare(config, look, orders);
        state.appearance = work::mode();
        state.saves = true;
        state.notes.is_quiet = kept.quiet;
        if state.config.notifications.remember {
            let saved = std::fs::read_to_string(notes_file()).unwrap_or_default();
            let most = state.config.notifications.kept;
            state.notes.restore(&saved, most);
        }
        let timers = std::fs::read_to_string(timers_file()).unwrap_or_default();
        state.timers.restore(&timers);
        state.follow_night();
        state.use_icons();
        state.load_pinned();
        state.load_desktop(Keep::Screens);
        state.restore_click_to_focus(kept.click_to_focus);
        state
    }

    pub fn restore_click_to_focus(&mut self, click: bool) {
        if click && !self.desktop.click_to_focus && !zestwm::is_there() {
            report(desktop::set_click_to_focus(true));
            self.desktop.click_to_focus = true;
        }
    }

    pub fn use_icons(&mut self) {
        let name = self.config.icon_theme.clone().unwrap_or_else(icons::chosen);
        self.icons.borrow_mut().use_theme(&name);
    }

    fn load_pinned(&mut self) {
        self.pinned = self
            .config
            .apps
            .pinned
            .iter()
            .filter_map(|id| Some((id.clone(), apps::load(id)?)))
            .collect();
    }

    pub fn load_desktop(&mut self, keep: Keep) {
        let before = std::mem::take(&mut self.desktop.monitors);
        self.read_desktop();
        if self.desktop.is_there && spaces::arrange(&self.desktop, &self.config.workspaces, keep) {
            if keep == Keep::Numbers {
                spaces::reopen(&before, |monitor| monitor.active_workspace.id);
            }
            self.read_desktop();
        }
    }

    fn read_desktop(&mut self) {
        self.desktop.load_rules();
        if let Err(error) = self.desktop.load() {
            eprintln!("zestshell: Hyprland: {error}");
        }
    }

    pub fn reload(&mut self) {
        self.look = Look::now();
        self.appearance = work::mode();
        self.use_icons();
        self.icons.borrow_mut().reload();
        if let Some(papers) = &mut self.papers {
            papers.current = papers.shown_on(papers.monitor.as_deref());
        }
    }

    pub fn use_config(&mut self, config: Config) {
        if self.config == config {
            return;
        }
        self.config = config;
        self.clock_samples = self.config.clock.samples();
        self.use_icons();
        self.load_pinned();
        self.load_desktop(Keep::Screens);
        let commands = &self.config.commands;
        let still_runs = |name: &String| commands.get(name).is_some_and(|it| it.run.is_some());
        self.outputs.retain(|name, _| still_runs(name));
        self.use_command_batteries();
        self.order(Order::Commands(Box::new(self.config.clone())));
    }

    fn keep(&self) {
        if !self.saves {
            return;
        }
        let kept = Kept {
            quiet: self.notes.is_quiet,
            click_to_focus: self.desktop.click_to_focus,
        };
        if let Ok(text) = serde_json::to_string(&kept)
            && let Err(error) = files::replace(&kept_file(), &text)
        {
            eprintln!("zestshell: {error}");
        }
    }

    fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    fn keep_notes(&self) {
        if !self.saves {
            return;
        }
        if !self.config.notifications.remember {
            let _ = std::fs::remove_file(notes_file());
            return;
        }
        let text = self.notes.saved();
        if let Err(error) = files::replace_private(&notes_file(), &text) {
            eprintln!("zestshell: the list of notifications: {error}");
        }
    }

    fn keep_timers(&self) {
        if self.saves
            && let Err(error) = files::replace_private(&timers_file(), &self.timers.saved())
        {
            eprintln!("zestshell: the timers: {error}");
        }
    }

    pub fn add_timer(&mut self, title: &str, end: i64) -> Result<(), String> {
        self.now = time::seconds();
        self.timers.add(title, end, self.now)?;
        self.keep_timers();
        Ok(())
    }

    pub fn shown_month(&self) -> Day {
        Time::at(self.now).day().months_later(self.month)
    }

    fn show_month(&mut self, month: i32) {
        self.month = month;
        self.picked_day = if month == 0 {
            Time::at(self.now).day().day
        } else {
            1
        };
        self.load_month();
    }

    fn load_month(&mut self) {
        self.days = events::month(&self.events, self.shown_month());
    }

    fn follow_events(&mut self) {
        let minutes = self.config.calendars.remind_minutes;
        if self.events.is_empty() || minutes == 0 {
            self.soon.clear();
            return;
        }
        self.soon = events::soon(&self.events, self.now, i64::from(minutes) * 60);
        let is_now = |event: &Shown| event.start > self.now - LATE;
        self.soon.retain(is_now);
        let news: Vec<Shown> = self
            .soon
            .iter()
            .filter(|event| event.start > self.now)
            .filter(|event| !self.reminded.contains(&(event.id.clone(), event.start)))
            .cloned()
            .collect();
        self.reminded
            .retain(|(_, start)| *start > self.now - 86_400);
        for event in news {
            let minutes = (event.start - self.now + 59) / 60;
            let from = Time::at(event.start).format("%H:%M");
            let to = Time::at(event.end).format("%H:%M");
            let mut body = tr!("In {} min, {} – {}", minutes, from, to);
            if !event.place.is_empty() {
                body = format!("{body}\n{}", event.place);
            }
            let tag = format!("event {} {}", event.id, event.start);
            self.reminded.insert((event.id, event.start));
            self.say(&tag, "calendar-days", event.title, body, Urgency::Normal);
        }
    }

    fn ring_timers(&mut self) {
        let over = self.timers.over(self.now);
        if over.is_empty() {
            return;
        }
        self.keep_timers();
        for timer in over {
            let title = if timer.title.is_empty() {
                tr!("Timer").to_owned()
            } else {
                timer.title
            };
            let body = tr!(
                "The time is up ({})",
                crate::timers::clock(timer.end - timer.start)
            );
            let tag = format!("timer {}", timer.id);
            self.say(&tag, "timer", title, body, Urgency::Critical);
        }
        report(process::start(BELL));
    }

    pub fn stays_awake(&self) -> bool {
        self.is_awake
            || self.active_until.is_some()
            || (self.config.screens.programs_keep_awake && !self.awake_programs.is_empty())
    }

    pub fn may_sleep(&self) -> bool {
        let is_on_battery = self
            .battery
            .as_ref()
            .is_some_and(|battery| !battery.is_charging && !battery.is_full);
        is_on_battery || !self.config.sleep.only_on_battery
    }

    pub fn notes_monitor(&self) -> Option<&str> {
        let chosen = self.config.notifications.monitor.as_deref();
        let is_there = |name: &&str| self.desktop.monitor(name).is_some();
        chosen
            .filter(is_there)
            .or_else(|| self.desktop.focused().map(|monitor| monitor.name.as_str()))
    }

    pub fn why_quiet(&self) -> Option<&'static str> {
        let config = &self.config.notifications;
        let is_filled = || {
            self.notes_monitor()
                .is_some_and(|monitor| self.desktop.is_filled(monitor))
        };
        if self.notes.is_quiet {
            Some(tr!("Do not disturb is on"))
        } else if config.quiet_while_sharing && (self.desktop.casts > 0 || self.recording.is_some())
        {
            Some(tr!("Do not disturb is on while the screen is shared"))
        } else if config.quiet_in_fullscreen && is_filled() {
            Some(tr!("Do not disturb is on while an app fills the screen"))
        } else {
            None
        }
    }

    pub fn say(&mut self, tag: &str, icon: &str, title: String, body: String, urgency: Urgency) {
        let known = self
            .notes
            .history
            .iter()
            .find(|note| note.app == OWN && note.tag.as_deref() == Some(tag))
            .map(|note| note.id);
        let id = known.unwrap_or_else(|| self.notes.own_id());
        self.add_note(Note {
            id,
            app: OWN.into(),
            icon: icon.into(),
            title,
            body,
            urgency,
            milliseconds: -1,
            time: time::seconds(),
            tag: Some(tag.into()),
            ..Note::default()
        });
    }

    pub fn say_file(&mut self, note: Note, file: Option<PathBuf>) {
        let actions = [
            ("default", tr!("Open the file")),
            ("folder", tr!("Open the folder")),
        ];
        let actions = actions.map(|(key, label)| (key.to_owned(), label.to_owned()));
        let id = self.notes.own_id();
        self.add_note(Note {
            id,
            app: OWN.into(),
            actions: file.as_ref().map_or_else(Vec::new, |_| actions.to_vec()),
            milliseconds: -1,
            time: time::seconds(),
            file,
            ..note
        });
    }

    fn add_note(&mut self, note: Note) {
        let is_busy = self.why_quiet().is_some();
        let config = &self.config.notifications;
        self.notes.add(note, config, is_busy, Instant::now());
        self.keep_notes();
    }

    pub fn is_night(&self) -> bool {
        self.night.unwrap_or(self.night_was_due)
    }

    fn follow_night(&mut self) {
        let minute = Time::at(self.now).minute_of_day();
        let is_due = self.config.night.is_due(minute);
        if is_due != self.night_was_due {
            self.night_was_due = is_due;
            self.night = None;
        }
    }

    pub fn shade(&self, monitor: &str) -> Shade {
        let light = self
            .lights
            .iter()
            .find(|light| light.monitor == monitor && light.way == Way::Drawn);
        Shade {
            temperature: if self.is_night() {
                self.config.night.temperature as f32
            } else {
                gamma::PLAIN
            },
            light: light.map_or(1.0, |light| light.part),
        }
    }

    pub fn look_for_lights(&self, monitors: Vec<String>) {
        let asks = self.config.brightness.monitors;
        self.order(Order::Light(light::Order::Look(asks, monitors)));
    }

    pub fn is_hdr(&self, monitor: &str) -> bool {
        self.desktop.monitor(monitor).is_some_and(|it| it.is_hdr())
    }

    fn use_lights(&mut self, mut found: Vec<Light>) {
        if self.has_gamma {
            found.retain(|light| light.way != Way::Monitor || !self.is_hdr(&light.monitor));
            for monitor in &self.desktop.monitors {
                if found.iter().any(|light| light.monitor == monitor.name) {
                    continue;
                }
                let known = self
                    .lights
                    .iter()
                    .find(|light| light.monitor == monitor.name && light.way == Way::Drawn);
                found.push(Light {
                    monitor: monitor.name.clone(),
                    part: known.map_or(1.0, |light| light.part),
                    way: Way::Drawn,
                });
            }
        }
        let place = |light: &Light| {
            let same = |monitor: &desktop::Monitor| monitor.name == light.monitor;
            self.desktop.monitors.iter().position(same)
        };
        found.sort_by_key(place);
        self.lights = found;
    }

    fn set_light(&mut self, monitor: &str, part: f32) {
        let part = part.clamp(0.0, 1.0);
        if let Some(light) = self
            .lights
            .iter_mut()
            .find(|light| light.monitor == monitor)
        {
            light.part = part;
            if light.way != Way::Drawn {
                let order = light::Order::Set(monitor.to_owned(), part);
                self.order(Order::Light(order));
            }
        }
    }

    fn tell_battery(&mut self, id: &str, name: &str, icon: &str, part: f32, is_charging: bool) {
        let config = &self.config.batteries;
        let levels = (config.low, config.critical);
        if !self.warned.is_news(id, part, is_charging, levels) {
            return;
        }
        let percent = (part * 100.0).round();
        let is_own = id == OWN_BATTERY;
        let urgency = if is_own && percent <= f32::from(levels.1 as u16) {
            Urgency::Critical
        } else {
            Urgency::Normal
        };
        let title = tr!("{}: {}% left", name, percent);
        self.say(id, icon, title, tr!("The battery is low").into(), urgency);
    }

    fn use_command_batteries(&mut self) {
        let charges = commands::charges(&self.config, &self.outputs);
        self.use_devices(commands::is_command, charges);
    }

    fn use_devices(&mut self, are_told: impl Fn(&str) -> bool, mut devices: Vec<Charge>) {
        let others = self.devices.iter().filter(|device| !are_told(&device.id));
        devices.extend(others.cloned());
        let place = |id: &str| self.devices.iter().position(|known| known.id == id);
        devices.sort_by_key(|device| place(&device.id).unwrap_or(usize::MAX));
        for device in &devices {
            let icon = match device.kind {
                Kind::Mouse => "mouse",
                Kind::Keyboard => "keyboard",
                Kind::Headset => "headphones",
                Kind::Controller => "gamepad-2",
                Kind::Phone => "smartphone",
                Kind::Other => "battery-low",
            };
            self.tell_battery(
                &device.id,
                &device.name,
                icon,
                device.part.unwrap_or(1.0),
                device.is_charging,
            );
        }
        self.warned
            .keep(|id| id == OWN_BATTERY || devices.iter().any(|device| device.id == id));
        self.devices = devices;
    }

    pub fn is_open(&self, panel: Panel) -> bool {
        self.popup
            .as_ref()
            .is_some_and(|popup| popup.panel == panel)
    }

    pub fn problem(&mut self, text: String) {
        eprintln!("zestshell: {text}");
        self.show_osd(Icon::TriangleAlert, text, None);
        if let Some(osd) = &mut self.osd {
            osd.until += SHOWN * 2;
        }
    }

    pub fn show_osd(&mut self, icon: Icon, title: String, part: Option<f32>) {
        if self.config.osd.enabled {
            self.osd = Some(Osd {
                icon,
                title,
                part,
                monitor: None,
                until: Instant::now() + SHOWN,
            });
        }
    }

    pub fn tell_style(&mut self, before: &[Workspace]) {
        let Some((monitor, workspace)) = self.desktop.restyled(before) else {
            return;
        };
        let monitor = monitor.name.clone();
        if let Some((icon, title)) = tiling::message(workspace) {
            self.show_osd(icon, title, None);
            if let Some(osd) = &mut self.osd {
                osd.monitor = Some(monitor);
            }
        }
    }

    fn tile(
        &mut self,
        monitor: &str,
        set: fn(&str, i64) -> io::Result<()>,
        name: impl Fn(&Workspace) -> Option<&'static str>,
    ) {
        if let Some(workspace) = self.desktop.workspace_on(monitor)
            && let Some(name) = name(workspace)
            && let Err(error) = set(name, workspace.id)
        {
            self.problem(error.to_string());
        }
    }

    pub fn show_names(&mut self, models: BTreeMap<String, String>) {
        let until = Instant::now() + NAMED;
        self.names = Some(Names { models, until });
    }

    pub fn dialog(&self) -> Option<Dialog> {
        let confirm = self.confirm.as_ref().map(|_| Dialog::Confirm);
        let login = self.login.as_ref().map(|_| Dialog::Login);
        confirm.or(login).or_else(|| self.links.dialog())
    }

    fn hear_link(&mut self, event: Event) {
        let had_one = self.links.dialog().is_some();
        match event {
            Event::Pairing(pairing) => self.links.hear_pairing(pairing),
            Event::Secrets(asked) => {
                let order = self.links.hear_secrets(asked.map(|asked| *asked));
                self.order_link(order);
            }
            Event::Connected(outcome) => {
                if let Some(problem) = self.links.hear_outcome(outcome) {
                    self.problem(problem);
                }
            }
            _ => {}
        }
        if !had_one && self.links.dialog().is_some() {
            self.close();
            self.tip = None;
        }
    }

    fn order_link(&self, order: Option<Order>) {
        if let Some(order) = order {
            self.order(order);
        }
    }

    pub fn confirm(&mut self, about: Confirmation, asker: UnixStream) -> u32 {
        let about = about.translated();
        self.close();
        self.tip = None;
        self.confirms = self.confirms.wrapping_add(1);
        let new = Confirm::new(self.confirms, about, asker, Instant::now());
        if let Some(old) = self.confirm.replace(new) {
            old.answer(false);
        }
        self.confirms
    }

    pub fn asks_everywhere(&self) -> bool {
        let confirm = self.confirm.as_ref();
        confirm.is_some_and(|confirm| confirm.about.everywhere)
    }

    pub fn forget_confirm(&mut self, id: u32) {
        self.confirm.take_if(|confirm| confirm.id == id);
    }

    fn use_login(&mut self, login: Option<polkit::Login>) {
        let id = |login: &Option<polkit::Login>| login.as_ref().map(|login| login.id);
        if id(&login) != id(&self.login) {
            self.secret = Secret::default();
            if login.is_some() {
                self.close();
                self.tip = None;
            }
        }
        self.login = login;
    }

    pub fn decide(&mut self, is_yes: bool) {
        if let Some(confirm) = self.confirm.take() {
            confirm.answer(is_yes);
            return;
        }
        let Some(login) = &mut self.login else {
            let order = self.links.decide(is_yes);
            return self.order_link(order);
        };
        let id = login.id;
        let order = if !is_yes {
            self.secret = Secret::default();
            polkit::Order::Cancel(id)
        } else if login.is_stopped {
            polkit::Order::Again(id)
        } else {
            let is_ready = |prompt: &mut polkit::Prompt| {
                !self.secret.is_empty() || !polkit::is_a_password(prompt)
            };
            if login.prompt.take_if(is_ready).is_none() {
                return;
            }
            login.is_checking = true;
            polkit::Order::Answer(id, self.secret.take())
        };
        self.order(Order::Login(order));
    }

    pub fn open(&mut self, panel: Panel, monitor: Option<String>, x: Option<i32>) {
        self.close();
        if self.dialog().is_some() {
            return;
        }
        let Some(monitor) =
            monitor.or_else(|| self.desktop.focused().map(|monitor| monitor.name.clone()))
        else {
            return;
        };
        match panel {
            Panel::Papers => {
                let papers = papers::list(&self.config.wallpapers.places());
                let mut papers = Papers::new(papers, Walls::load().background());
                papers.load_pictures();
                self.papers = Some(papers);
            }
            Panel::Control => {
                if self.network.has_wifi {
                    self.order(Order::Network(network::Order::Scan));
                }
            }
            Panel::Calendar => self.show_month(0),
            Panel::Power => self.power = 0,
            Panel::Shortcuts => self.shortcuts = Some(Shortcuts::load()),
            Panel::Mixer => self.listen(),
            _ => {}
        }
        self.popups = self.popups.wrapping_add(1);
        self.tip = None;
        self.popup = Some(Popup {
            panel,
            monitor,
            x,
            id: self.popups,
        });
    }

    pub fn close(&mut self) {
        if self.is_open(Panel::Mixer) {
            self.mixer = Mixer::default();
            let order = sound::Order::Listen {
                to: None,
                all: false,
            };
            self.order(Order::Sound(order));
        }
        self.popup = None;
        if self.launcher.take().is_some() {
            self.order(Order::Find(find::Order::Stop));
        }
        self.papers = None;
        self.shortcuts = None;
        self.menu = None;
        self.menu_path.clear();
        self.section = None;
        self.password = None;
        if let Some(mut asker) = self.asker.take() {
            let _ = asker.write_all(b"n");
        }
        let side = crate::view::side(self, crate::view::LARGE_ICON);
        self.icons.borrow_mut().forget(side);
    }

    pub fn ask(&mut self, question: Question, asker: UnixStream) {
        self.open_launcher(Launcher::ask(question), None);
        let mut asker = asker;
        if self.popup.is_some() {
            self.asker = Some(asker);
        } else {
            let _ = asker.write_all(b"n");
        }
    }

    pub fn choose_paper(&mut self, wish: Wish, asker: UnixStream) -> Option<u32> {
        let mut asker = asker;
        self.open(Panel::Papers, None, None);
        let (Some(papers), Some(popup)) = (&mut self.papers, &self.popup) else {
            let _ = asker.write_all(b"ethe wallpaper picker cannot be opened now");
            return None;
        };
        let _ = asker.write_all(b"y");
        papers.serve(Asker::new(wish, asker));
        papers.load_pictures();
        Some(popup.id)
    }

    pub fn forget_paper(&mut self, id: u32) {
        let is_open = self.popup.as_ref().is_some_and(|popup| popup.id == id);
        let is_asked = self
            .papers
            .as_ref()
            .is_some_and(|papers| papers.asker.is_some());
        if is_open && is_asked {
            self.close();
        }
    }

    fn listen(&self) {
        self.order(Order::Sound(self.mixer.listens()));
    }

    fn mix(&mut self, order: sound::Order) {
        self.sound.change(&order);
        self.order(Order::Sound(order));
    }

    fn close_empty_notes(&mut self) {
        if self.is_open(Panel::Notes) && self.notes.history.is_empty() {
            self.close();
        }
    }

    pub fn pointer_left(&mut self) -> bool {
        let mut panels = [Panel::Notes, Panel::Control, Panel::System, Panel::Tiling].into_iter();
        let closes = panels.any(|panel| self.is_open(panel)) && self.password.is_none();
        if closes {
            self.close();
        }
        closes
    }

    fn open_launcher(&mut self, launcher: Launcher, monitor: Option<String>) {
        self.open(Panel::Launcher, monitor, None);
        if self.popup.is_some() {
            self.launcher = Some(launcher);
            self.look_for_items();
        }
    }

    fn look_for_items(&self) {
        let Some(launcher) = &self.launcher else {
            return;
        };
        let side = (crate::view::WIDE_ICON * self.scale).ceil() as u32;
        match launcher.mode {
            Mode::Files => {
                let places = self.config.launcher.places();
                self.order(Order::Find(find::Order::Open(places)));
                self.look_for_files();
            }
            Mode::Clipboard => {
                let images = launcher.images();
                self.order(Order::Find(find::Order::Pictures(images, side)));
            }
            _ => self.order(Order::Find(find::Order::Stop)),
        }
    }

    fn look_for_files(&self) {
        if let Some(launcher) = &self.launcher
            && launcher.mode == Mode::Files
        {
            let query = launcher.query.clone();
            self.order(Order::Find(find::Order::Search(query)));
        }
    }

    pub fn launch(&mut self, mode: Mode, monitor: Option<String>) {
        if let Some(launcher) = &mut self.launcher
            && launcher.mode != Mode::Ask
        {
            if launcher.mode == mode {
                self.close();
            } else {
                launcher.query.clear();
                launcher.fill(mode, &self.config.programs.terminal);
                self.look_for_items();
            }
            return;
        }
        let launcher = Launcher::open(mode, &self.config.programs.terminal);
        self.open_launcher(launcher, monitor);
    }

    pub fn hear(&mut self, event: Event) {
        match event {
            Event::Sound(sound) => {
                self.tell_sound(&sound);
                self.sound = sound;
            }
            Event::Levels(levels) => {
                if self.is_open(Panel::Mixer) {
                    self.mixer.levels = levels;
                }
            }
            Event::Battery(battery) => {
                if let Some(battery) = &battery {
                    let is_safe = battery.is_charging || battery.is_full;
                    let name = tr!("Battery");
                    self.tell_battery(OWN_BATTERY, name, "battery-low", battery.part, is_safe);
                }
                self.battery = battery;
            }
            Event::Devices(devices) => self.use_devices(|id| id.starts_with('/'), devices),
            Event::Headsets(headsets) => self.use_devices(headset::is_headset, headsets),
            Event::Lights(lights) => self.use_lights(lights),
            Event::Camera(programs) => self.cameras = programs,
            Event::Awake(programs) => self.awake_programs = programs,
            Event::Controller if !self.config.screens.controllers_keep_awake => {}
            Event::Active | Event::Controller => {
                self.active_until = Some(Instant::now() + ACTIVE);
            }
            Event::Profiles(profiles) => self.profiles = profiles,
            Event::Network(network) => self.network = network,
            Event::Bluetooth(bluetooth) => self.bluetooth = bluetooth,
            Event::Connected(_) | Event::Pairing(_) | Event::Secrets(_) => self.hear_link(event),
            Event::Media(players) => {
                let wanted = players.first().and_then(|player| player.art.as_ref());
                if self.art.as_ref().map(|(url, _)| url) != wanted {
                    self.art = None;
                }
                self.players = players;
                if self.players.is_empty() && self.is_open(Panel::Media) {
                    self.close();
                }
            }
            Event::Art(url, picture) => {
                let wanted = self.players.first().and_then(|player| player.art.as_ref());
                if wanted == Some(&url) {
                    self.art = Some((url, picture));
                }
            }
            Event::Found(query, files, is_all) => {
                if let Some(launcher) = &mut self.launcher
                    && launcher.mode == Mode::Files
                    && launcher.query == query
                {
                    launcher.use_files(files, is_all);
                }
            }
            Event::Copy(id, picture) => {
                if let Some(launcher) = &mut self.launcher {
                    launcher.pictures.insert(id, picture);
                }
            }
            Event::Events(events) => {
                self.events = events;
                self.load_month();
                self.follow_events();
            }
            Event::Tray(tray) => self.tray = tray,
            Event::Menu(menu) => {
                if let Some(popup) = &self.popup
                    && popup.panel == Panel::Menu
                {
                    if menu.entries.is_empty() {
                        self.close();
                    } else {
                        self.menu = Some(menu);
                        self.menu_path.clear();
                    }
                }
            }
            Event::Note(note) => self.add_note(*note),
            Event::NoteClosed(id) => {
                if self.notes.remove(id) {
                    self.keep_notes();
                }
            }
            Event::Command(name, output) => {
                self.outputs.insert(name, output);
                self.use_command_batteries();
            }
            Event::Login(login) => self.use_login(login.map(|login| *login)),
            Event::Lock => self.end(Session::Lock),
            Event::Problem(text) => self.problem(text),
        }
    }

    fn shows_volumes(&self) -> bool {
        self.is_open(Panel::Control) || self.is_open(Panel::Mixer)
    }

    fn tell_sound(&mut self, new: &Sound) {
        let is_first = !std::mem::replace(&mut self.heard_sound, true);
        if is_first || self.shows_volumes() {
            return;
        }
        let told = |device: Option<&sound::Device>| {
            device.map(|device| (device.name.clone(), device.volume, device.is_muted))
        };
        let (old_output, new_output) = (told(self.sound.speaker()), told(new.speaker()));
        let (old_input, new_input) = (told(self.sound.microphone()), told(new.microphone()));
        if let Some((name, volume, is_muted)) = &new_output
            && old_output.is_some()
            && old_output != new_output
        {
            let is_other = old_output.is_some_and(|(old, _, _)| old != *name);
            let title = match new.speaker() {
                Some(device) if is_other => device.title.clone(),
                _ if *is_muted => tr!("Muted").into(),
                _ => format!("{}%", (volume * 100.0).round()),
            };
            let part = if *is_muted { 0.0 } else { *volume };
            let icon = crate::view::volume_icon(new.speaker());
            self.show_osd(icon, title, Some(part));
        } else if let Some((_, _, is_muted)) = new_input
            && old_input.is_some_and(|(_, _, before)| before != is_muted)
        {
            let (icon, title) = if is_muted {
                (Icon::MicOff, tr!("Microphone off"))
            } else {
                (Icon::Mic, tr!("Microphone on"))
            };
            self.show_osd(icon, title.into(), None);
        }
    }

    pub fn slide(&mut self, message: &Message, part: f32) {
        let loud = (part * sound::LOUDEST * 100.0).round() / 100.0;
        let part = (part * 100.0).round() / 100.0;
        match message {
            Message::OutputVolume => {
                if let Some(device) = self.sound.speaker() {
                    self.turn(Thing::new(sound::Kind::Output, device.index), part);
                }
            }
            Message::InputVolume => {
                if let Some(device) = self.sound.microphone() {
                    self.turn(Thing::new(sound::Kind::Input, device.index), part);
                }
            }
            Message::AppVolume(index) => {
                self.turn(Thing::new(sound::Kind::Player, *index), part);
            }
            Message::Volume(thing) => self.turn(*thing, loud),
            Message::ChannelVolume(thing, at) => {
                self.mix(sound::Order::Channel(*thing, *at, loud));
            }
            Message::Brightness(monitor) => self.set_light(monitor, part),
            _ => {}
        }
    }

    pub fn handle(&mut self, message: Message, monitor: Option<&str>, x: Option<i32>) {
        match message {
            Message::Nothing
            | Message::OutputVolume
            | Message::InputVolume
            | Message::AppVolume(_)
            | Message::Volume(_)
            | Message::ChannelVolume(..)
            | Message::Brightness(_) => {}
            Message::Close => self.close(),
            Message::Toggle(Panel::Launcher) => {
                self.launch(Mode::Apps, monitor.map(str::to_owned));
            }
            Message::Toggle(panel) => {
                if self.is_open(panel) {
                    self.close();
                } else {
                    self.open(panel, monitor.map(str::to_owned), x);
                }
            }
            Message::Control(section) => {
                let is_same = self.section == section;
                if self.is_open(Panel::Control) && is_same {
                    self.close();
                } else {
                    if !self.is_open(Panel::Control) {
                        self.open(Panel::Control, monitor.map(str::to_owned), x);
                    }
                    self.section = None;
                    if let Some(section) = section {
                        self.handle(Message::Expand(section), monitor, x);
                    }
                }
            }
            Message::ShowTimers => {
                self.handle(Message::Toggle(Panel::Calendar), monitor, x);
            }
            Message::AddTimer(seconds) => {
                report(self.add_timer("", time::seconds() + seconds));
            }
            Message::StopTimer(id) => {
                if self.timers.stop(id) {
                    self.keep_timers();
                }
            }
            Message::StopRecording => work::start(&["record", "stop"]),
            Message::Launch(mode) => self.launch(mode, monitor.map(str::to_owned)),
            Message::Workspace(id) => report(desktop::go_to(id)),
            Message::Window(address) => report(desktop::show_or_hide(&address)),
            Message::NextWorkspace(monitor, step) => {
                let next = self.desktop.next(&monitor, &self.config.workspaces, step);
                if let Some(id) = next {
                    report(desktop::go_to(id));
                }
            }
            Message::NextLayout(monitor, step) => {
                self.tile(&monitor, zestwm::set_layout, |workspace| {
                    tiling::beside(&tiling::LAYOUTS, &workspace.layout, step)
                });
            }
            Message::NextMode(monitor) => {
                self.tile(&monitor, zestwm::set_mode, |workspace| {
                    tiling::beside(&tiling::MODES, &workspace.mode, 1)
                });
            }
            Message::TileLayout(monitor, layout) => {
                self.tile(&monitor, zestwm::set_layout, |_| Some(layout));
            }
            Message::TileMode(monitor, mode) => {
                self.tile(&monitor, zestwm::set_mode, |_| Some(mode));
            }
            Message::ClickToFocus => {
                let click = !self.desktop.click_to_focus;
                match desktop::set_click_to_focus(click) {
                    Ok(()) => {
                        self.desktop.click_to_focus = click;
                        if !zestwm::is_there() {
                            self.keep();
                        }
                    }
                    Err(error) => self.problem(error),
                }
            }
            Message::Appearance => {
                work::start(&["theme", self.appearance.other().name()]);
            }
            Message::KeepAwake => {
                self.is_awake = !self.is_awake;
            }
            Message::Night => self.night = Some(!self.is_night()),
            Message::BrightnessStep(monitor, steps) => {
                let known = self.lights.iter().find(|light| light.monitor == monitor);
                if let Some(light) = known {
                    let part = (light.part + steps as f32 * STEP).clamp(0.0, 1.0);
                    self.set_light(&monitor, part);
                    if !self.is_open(Panel::Control) {
                        let title = format!("{}%", (part * 100.0).round());
                        self.show_osd(Icon::Sun, title, Some(part));
                    }
                }
            }
            Message::Quiet => {
                self.notes.is_quiet = !self.notes.is_quiet;
                if self.notes.is_quiet {
                    self.notes.toasts.clear();
                }
                self.keep();
            }
            Message::ClockFormat => self.other_clock = !self.other_clock,
            Message::TrayOpen => self.tray_is_open = !self.tray_is_open,
            Message::Capture(command) => {
                self.close();
                let gone = Instant::now() + hyprland::time_to_fade() + FRAMES;
                self.capture = Some((gone, command));
            }
            Message::Start(command) => {
                self.close();
                self.run(&command);
            }
            Message::Press(name, press) => self.press(&name, press),
            Message::StartApp(id) => {
                self.close();
                match apps::load(&id) {
                    Some(app) => self.run(&app.command(&self.config.programs.terminal)),
                    None => self.run(&id),
                }
            }
            Message::Order(order) => self.give(order, monitor, x),
            Message::Profile => {
                let names = &self.profiles.names;
                let at = names.iter().position(|name| *name == self.profiles.active);
                if let Some(at) = at {
                    let next = names[(at + 1) % names.len()].clone();
                    self.order(Order::Profile(next));
                }
            }
            Message::OutputStep(steps) => self.step_output(steps),
            Message::InputStep(steps) => {
                if let Some(device) = self.sound.microphone() {
                    let volume = (device.volume + steps as f32 * STEP).clamp(0.0, 1.0);
                    self.slide(&Message::InputVolume, volume);
                }
            }
            Message::OutputMute => {
                if let Some(device) = self.sound.speaker() {
                    let thing = Thing::new(sound::Kind::Output, device.index);
                    self.order(Order::Sound(sound::Order::Mute(thing, !device.is_muted)));
                }
            }
            Message::InputMute => {
                if let Some(device) = self.sound.microphone() {
                    let thing = Thing::new(sound::Kind::Input, device.index);
                    self.order(Order::Sound(sound::Order::Mute(thing, !device.is_muted)));
                }
            }
            Message::MixerTab(tab) => {
                self.mixer.show(tab);
                self.listen();
            }
            Message::MixerFold(fold) => {
                self.mixer.turn(fold);
                if fold == Fold::Virtual {
                    self.listen();
                }
            }
            Message::Expand(section) => {
                self.password = None;
                self.section = (self.section != Some(section)).then_some(section);
                if self.section == Some(Section::Wifi) {
                    self.order(Order::Network(network::Order::Scan));
                }
            }
            Message::AskPassword(name) => self.password = Some((name, String::new())),
            Message::Join(name) => {
                self.close();
                self.tip = None;
                let is_known = |point: &&network::Point| Some(&point.name) == name.as_ref();
                let point = self.network.points.iter().find(is_known);
                let security = match point {
                    Some(point) if point.needs_login => Security::Enterprise,
                    Some(point) if !point.is_secure => Security::Open,
                    _ => Security::Personal,
                };
                let is_hidden = name.is_none();
                let form = Form::new(name);
                self.links.form = Some(if is_hidden { form } else { form.with(security) });
            }
            Message::Link(step) => self.links.take(step),
            Message::Month(step) => {
                self.show_month(if step == 0 { 0 } else { self.month + step });
            }
            Message::PickDay(day) => self.picked_day = day,
            Message::ClearNotes => {
                for id in self.notes.clear() {
                    self.tell_closed(id);
                }
                self.keep_notes();
                self.close_empty_notes();
            }
            Message::CloseNote(id, _) => {
                if self.notes.remove(id) {
                    self.tell_closed(id);
                    self.keep_notes();
                    self.close_empty_notes();
                }
            }
            Message::ActNote(id, key) => self.act_note(id, key),
            Message::OpenNote(id) => {
                let key = self.notes.find(id).and_then(|note| {
                    let default = note.actions.iter().find(|(key, _)| key == "default");
                    default.map(|(key, _)| key.clone())
                });
                match key {
                    Some(key) => self.act_note(id, key),
                    None => self.notes.hide(id),
                }
            }
            Message::SubMenu(path) => self.menu_path = path,
            Message::Row(place) => {
                if let Some(launcher) = &mut self.launcher {
                    launcher.choose(place);
                    launcher.sum = None;
                }
                self.accept(false);
            }
            Message::Rows(by) => {
                if let Some(launcher) = &mut self.launcher {
                    launcher.scroll(by);
                }
            }
            Message::Paper(place) => {
                if let Some(papers) = &mut self.papers {
                    papers.choose(place);
                }
                self.accept_paper();
            }
            Message::PaperRows(by) => {
                if let Some(papers) = &mut self.papers {
                    papers.scroll(by);
                    papers.load_pictures();
                }
            }
            Message::ShortcutRows(by) => {
                if let Some(shortcuts) = &mut self.shortcuts {
                    shortcuts.scroll(by);
                }
            }
            Message::PaperGroup(group) => {
                if let Some(papers) = &mut self.papers {
                    papers.use_group(group);
                    papers.load_pictures();
                }
            }
            Message::PapersFor(name) => {
                self.open(Panel::Papers, monitor.map(str::to_owned), x);
                if let Some(papers) = &mut self.papers {
                    let current = Walls::load().shown(Some(&name));
                    papers.ask_for(name, current);
                    papers.load_pictures();
                }
            }
            Message::PaperMonitor(monitor) => {
                if let Some(papers) = &mut self.papers {
                    let current = papers.shown_on(monitor.as_deref());
                    papers.show_on(monitor, current);
                }
            }
            Message::RandomPaper => match &mut self.papers {
                Some(papers) if papers.asker.is_some() => {
                    papers.choose_other(work::chance());
                    papers.load_pictures();
                    self.accept_paper();
                }
                _ => work::start(&["wallpaper", "random"]),
            },
            Message::Session(session) => self.end(session),
            Message::Decide(is_yes) => self.decide(is_yes),
            Message::Account(at) => {
                if let Some(login) = &self.login {
                    let order = polkit::Order::User(login.id, at);
                    self.secret = Secret::default();
                    self.order(Order::Login(order));
                }
            }
        }
    }

    fn turn(&mut self, thing: Thing, volume: f32) {
        let mut outputs = self.sound.outputs.iter();
        let is_output = thing.kind == sound::Kind::Output;
        if is_output && outputs.any(|one| one.index == thing.index && one.is_muted) {
            self.mix(sound::Order::Mute(thing, false));
        }
        self.mix(sound::Order::Volume(thing, volume));
    }

    fn step_output(&mut self, steps: i32) {
        let Some(device) = self.sound.speaker() else {
            return;
        };
        let thing = Thing::new(sound::Kind::Output, device.index);
        let is_muted = device.is_muted && steps <= 0;
        let volume = (device.volume + steps as f32 * STEP).clamp(0.0, 1.0);
        if device.is_muted != is_muted {
            self.mix(sound::Order::Mute(thing, is_muted));
        }
        self.mix(sound::Order::Volume(thing, volume));
        if !self.shows_volumes() {
            let icon = crate::view::volume_icon(self.sound.speaker());
            let title = if is_muted {
                tr!("Muted").into()
            } else {
                format!("{}%", (volume * 100.0).round())
            };
            self.show_osd(icon, title, Some(if is_muted { 0.0 } else { volume }));
        }
    }

    fn beside_bar(&self, monitor: Option<&str>, along: Option<i32>) -> (i32, i32) {
        let found = self
            .desktop
            .monitors
            .iter()
            .find(|found| monitor.is_none_or(|name| found.name == name));
        let Some(found) = found else {
            return (0, 0);
        };
        let along = along.unwrap_or(0);
        let thickness = self.config.bar.thickness() as i32;
        let (width, height) = found.size();
        let far = |side: i32| (side as f32 / found.scale.max(0.1)).round() as i32 - thickness;
        let (x, y) = match self.config.bar.place {
            Edge::Top => (along, thickness),
            Edge::Bottom => (along, far(height)),
            Edge::Left => (thickness, along),
            Edge::Right => (far(width), along),
        };
        (found.x + x, found.y + y)
    }

    fn give(&mut self, mut order: Order, monitor: Option<&str>, x: Option<i32>) {
        if let Order::Tray(tray::Order::OpenMenu(_, across, down)) = &mut order {
            (*across, *down) = self.beside_bar(monitor, x);
        }
        match &order {
            Order::Tray(tray::Order::OpenMenu(address, ..) | tray::Order::Click(address, ..)) => {
                let asks = matches!(order, Order::Tray(tray::Order::OpenMenu(..)));
                let item = self.tray.iter().find(|item| item.address == *address);
                let opens =
                    item.is_some_and(|item| item.menu.is_some() && (asks || item.only_menu));
                if opens {
                    self.open(Panel::Menu, monitor.map(str::to_owned), x);
                } else {
                    self.close();
                }
            }
            Order::Tray(tray::Order::Choose(..)) => self.close(),
            Order::Sound(order) => self.sound.change(order),
            _ => {}
        }
        self.order(order);
    }

    fn tell_closed(&self, id: u32) {
        self.order(Order::Note(note_service::Order::Close(
            id,
            note_service::Reason::Dismissed,
        )));
    }

    fn act_note(&mut self, id: u32, key: String) {
        let stays = self.notes.find(id).is_some_and(|note| note.stays);
        let file = self.notes.find(id).and_then(|note| note.file.as_deref());
        if let Some(file) = file {
            let place = if key == "folder" { file.parent() } else { None };
            let place = process::quote(&place.unwrap_or(file).to_string_lossy());
            report(process::start(&format!("xdg-open {place}")));
        } else {
            self.order(Order::Note(note_service::Order::Act(id, key)));
        }
        if !stays {
            self.notes.remove(id);
            self.tell_closed(id);
            self.keep_notes();
        }
        if self.is_open(Panel::Notes) {
            self.close();
        }
    }

    fn capture_due(&mut self, now: Instant) -> Option<String> {
        self.capture
            .take_if(|(gone, _)| *gone <= now)
            .map(|(_, command)| command)
    }

    pub fn shows_for_a_while(&self) -> bool {
        self.osd.is_some()
            || self.names.is_some()
            || self.confirm.is_some()
            || !self.notes.toasts.is_empty()
    }

    pub fn expire(&mut self, now: Instant) {
        if let Some(command) = self.capture_due(now) {
            self.run(&command);
        }
        for id in self.notes.expire(now) {
            self.order(Order::Note(note_service::Order::Close(
                id,
                note_service::Reason::Expired,
            )));
        }
        if self.osd.as_ref().is_some_and(|osd| osd.until <= now) {
            self.osd = None;
        }
        self.names.take_if(|names| names.until <= now);
        self.active_until.take_if(|until| *until <= now);
        self.now = time::seconds();
        self.ring_timers();
        self.follow_events();
        self.follow_night();
        if let Some(confirm) = self.confirm.take_if(|confirm| confirm.is_over(now)) {
            confirm.answer(false);
        }
    }

    fn run(&mut self, command: &str) {
        if let Err(error) = desktop::start(command) {
            self.problem(error);
        }
    }

    fn press(&mut self, name: &str, press: Press) {
        let Some(command) = self.config.commands.get(name) else {
            return;
        };
        let Some(wanted) = command.on(press) else {
            return;
        };
        let again = command
            .every
            .and_then(|_| work::command(&["refresh", name]));
        let wanted = match again {
            Some(again) => format!("sh -c {}; {again}", process::quote(wanted)),
            None => wanted.clone(),
        };
        if !press.is_wheel() {
            self.close();
        }
        self.run(&wanted);
    }

    fn end(&mut self, session: Session) {
        self.close();
        let command = match session {
            Session::Lock => self.config.programs.lock.clone(),
            Session::Leave => {
                let has_one = || !zestwm::is_there() && files::has_program("hyprshutdown");
                let usual = || has_one().then(|| "hyprshutdown".into());
                let Some(command) = self.config.programs.log_out.clone().or_else(usual) else {
                    if let Err(error) = desktop::leave() {
                        self.problem(error);
                    }
                    return;
                };
                command
            }
            Session::Sleep => "systemctl suspend".into(),
            Session::Restart => "systemctl reboot".into(),
            Session::Off => "systemctl poweroff".into(),
        };
        self.run(&command);
    }

    fn accept(&mut self, whole_query: bool) {
        let Some(launcher) = &mut self.launcher else {
            return;
        };
        if launcher.mode == Mode::Ask {
            let Some(answer) = launcher.answer(whole_query) else {
                return;
            };
            if let Some(mut asker) = self.asker.take() {
                let _ = asker.write_all(format!("y{answer}").as_bytes());
            }
            self.close();
            return;
        }
        let Some(action) = launcher.action() else {
            return;
        };
        launcher.count();
        self.close();
        match action {
            Action::Start(command) => self.run(&command),
            Action::Open(path) => {
                let place = path.parent().filter(|_| whole_query);
                let path = place.unwrap_or(&path).to_string_lossy().into_owned();
                self.run(&format!("xdg-open {}", process::quote(&path)));
            }
            Action::Window(address) => {
                if let Err(error) = desktop::focus_window(&address) {
                    self.problem(error);
                }
            }
            Action::Copied(id) => {
                let id = process::quote(&id);
                report(process::start(&format!(
                    "printf '%s\\t' {id} | cliphist decode | wl-copy"
                )));
            }
            Action::Copy(text) => {
                let text = process::quote(&text);
                report(process::start(&format!("wl-copy -- {text}")));
                self.show_osd(Icon::Clipboard, tr!("Copied").into(), None);
            }
            Action::Answer(_) => {}
        }
    }

    fn accept_paper(&mut self) {
        let Some(papers) = &mut self.papers else {
            return;
        };
        let Some(path) = papers.at(papers.chosen).map(|paper| paper.path.clone()) else {
            return;
        };
        papers.current = Some(path.clone());
        if let Some(is_told) = papers.tell(&path) {
            if !is_told {
                self.close();
            }
            return;
        }
        let path = path.to_string_lossy();
        match &papers.monitor {
            Some(monitor) => {
                work::start(&["wallpaper", "set", &path, "--monitor", monitor]);
            }
            None => work::start(&["wallpaper", "set", &path]),
        }
    }

    fn key_dialog(&mut self, key: Keysym, text: Option<&str>, held: Held) {
        if self.confirm.is_none() && self.login.is_none() {
            let order = self.links.key(key, text, held);
            return self.order_link(order);
        }
        match key {
            Keysym::Escape => return self.decide(false),
            Keysym::Return | Keysym::KP_Enter => {
                let is_yes = self.confirm.as_ref().is_none_or(|confirm| confirm.is_yes);
                return self.decide(is_yes);
            }
            _ => {}
        }
        if let Some(confirm) = &mut self.confirm {
            match key {
                Keysym::Left => confirm.is_yes = false,
                Keysym::Right => confirm.is_yes = true,
                Keysym::Tab | Keysym::ISO_Left_Tab => confirm.is_yes = !confirm.is_yes,
                _ => {}
            }
            return;
        }
        let Some(login) = self.login.as_ref().filter(|login| !login.is_checking) else {
            return;
        };
        if key == Keysym::Tab && login.users.len() > 1 {
            let next = (login.user + 1) % login.users.len();
            return self.handle(Message::Account(next), None, None);
        }
        edit_secret(&mut self.secret, key, text, held);
    }

    pub fn key(&mut self, key: Keysym, text: Option<&str>, held: Held) {
        if self.dialog().is_some() {
            return self.key_dialog(key, text, held);
        }
        let Some(popup) = &self.popup else {
            return;
        };
        if key == Keysym::Escape {
            if self.password.take().is_none() {
                self.close();
            }
            return;
        }
        let is_enter = matches!(key, Keysym::Return | Keysym::KP_Enter);
        match popup.panel {
            Panel::Launcher => self.key_launcher(key, text, held, is_enter),
            Panel::Papers => self.key_papers(key, text, held, is_enter),
            Panel::Shortcuts => self.key_shortcuts(key, text, held),
            Panel::Control => {
                if let Some((name, password)) = &mut self.password {
                    if is_enter {
                        let order =
                            network::Order::Connect(name.clone(), Some(std::mem::take(password)));
                        self.password = None;
                        self.order(Order::Network(order));
                    } else {
                        edit(password, key, text, held);
                    }
                }
            }
            Panel::Power => {
                let count = crate::view::SESSIONS.len();
                match key {
                    Keysym::Right | Keysym::Tab => self.power = (self.power + 1) % count,
                    Keysym::Left | Keysym::ISO_Left_Tab => {
                        self.power = (self.power + count - 1) % count;
                    }
                    _ if is_enter => self.end(crate::view::SESSIONS[self.power].0),
                    _ => {}
                }
            }
            Panel::Calendar => match key {
                Keysym::Left | Keysym::Page_Up => self.show_month(self.month - 1),
                Keysym::Right | Keysym::Page_Down => self.show_month(self.month + 1),
                Keysym::Home => self.show_month(0),
                _ => {}
            },
            _ => {}
        }
    }

    fn key_launcher(&mut self, key: Keysym, text: Option<&str>, held: Held, is_enter: bool) {
        let Some(launcher) = &mut self.launcher else {
            return;
        };
        match key {
            _ if is_enter => self.accept(held.ctrl),
            Keysym::Up => launcher.step_down(-1),
            Keysym::Down => launcher.step_down(1),
            Keysym::Left if launcher.columns() > 1 => launcher.step(-1),
            Keysym::Right if launcher.columns() > 1 => launcher.step(1),
            Keysym::p | Keysym::k if held.ctrl => launcher.step_down(-1),
            Keysym::n | Keysym::j if held.ctrl => launcher.step_down(1),
            Keysym::Page_Up => launcher.page(-1),
            Keysym::Page_Down => launcher.page(1),
            Keysym::Home => launcher.choose(0),
            Keysym::End => launcher.choose(usize::MAX),
            Keysym::Delete => {
                if let Some(address) = launcher.window() {
                    report(desktop::close_window(address));
                    launcher.remove();
                } else if let Some(id) = launcher.copy() {
                    let id = process::quote(id);
                    report(process::start(&format!(
                        "printf '%s\\t' {id} | cliphist delete"
                    )));
                    launcher.remove();
                }
            }
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                if launcher.mode == Mode::Ask {
                    launcher.step(if held.shift { -1 } else { 1 });
                } else {
                    let mode = launcher.mode.other(if held.shift { -1 } else { 1 });
                    launcher.fill(mode, &self.config.programs.terminal);
                    self.look_for_items();
                }
            }
            _ => {
                if edit(&mut launcher.query, key, text, held) {
                    if launcher.mode == Mode::Files {
                        self.look_for_files();
                    } else {
                        launcher.search();
                    }
                }
            }
        }
    }

    fn key_shortcuts(&mut self, key: Keysym, text: Option<&str>, held: Held) {
        let Some(shortcuts) = &mut self.shortcuts else {
            return;
        };
        let page = shortcuts::ROWS as i32 - 1;
        match key {
            Keysym::Up => shortcuts.scroll(-1),
            Keysym::Down => shortcuts.scroll(1),
            Keysym::Page_Up => shortcuts.scroll(-page),
            Keysym::Page_Down => shortcuts.scroll(page),
            Keysym::Home => shortcuts.scroll(i32::MIN),
            Keysym::End => shortcuts.scroll(i32::MAX),
            _ => {
                if edit(&mut shortcuts.query, key, text, held) {
                    shortcuts.search();
                }
            }
        }
    }

    fn key_papers(&mut self, key: Keysym, text: Option<&str>, held: Held, is_enter: bool) {
        let Some(papers) = &mut self.papers else {
            return;
        };
        let row = papers::COLUMNS as i32;
        match key {
            _ if is_enter => return self.accept_paper(),
            Keysym::Left => papers.step(-1),
            Keysym::Right => papers.step(1),
            Keysym::Up => papers.step(-row),
            Keysym::Down => papers.step(row),
            Keysym::Page_Up => papers.step(-row * papers::ROWS as i32),
            Keysym::Page_Down => papers.step(row * papers::ROWS as i32),
            Keysym::Home => papers.choose(0),
            Keysym::End => papers.choose(usize::MAX),
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                let count = papers.groups.len();
                let step = if held.shift { count - 1 } else { 1 };
                papers.use_group((papers.group + step) % count);
            }
            _ => {
                if edit(&mut papers.query, key, text, held) {
                    papers.search();
                }
            }
        }
        papers.load_pictures();
    }
}

fn without_last_word(text: &str) -> &str {
    let text = text.trim_end();
    text.rfind(char::is_whitespace)
        .map_or("", |at| &text[..=at])
}

pub fn edit_secret(secret: &mut Secret, key: Keysym, text: Option<&str>, held: Held) {
    match key {
        Keysym::BackSpace | Keysym::u | Keysym::w if held.ctrl => *secret = Secret::default(),
        Keysym::v if held.ctrl => {
            let copied = process::output("wl-paste", &["-n", "-t", "text"]);
            secret.add(&Zeroizing::new(copied.unwrap_or_default()));
        }
        Keysym::BackSpace => secret.remove_last(),
        _ if held.ctrl || held.alt => {}
        _ => secret.add(text.unwrap_or_default()),
    }
}

pub fn edit(line: &mut String, key: Keysym, text: Option<&str>, held: Held) -> bool {
    let before = line.len();
    match key {
        Keysym::BackSpace if held.ctrl => {
            line.truncate(without_last_word(line).len());
        }
        Keysym::w if held.ctrl => line.truncate(without_last_word(line).len()),
        Keysym::u if held.ctrl => line.clear(),
        Keysym::v if held.ctrl => {
            if let Ok(copied) = process::output("wl-paste", &["-n", "-t", "text"]) {
                line.extend(
                    copied
                        .chars()
                        .filter(|letter| !letter.is_control())
                        .take(4096),
                );
            }
        }
        Keysym::BackSpace => {
            line.pop();
        }
        _ if held.ctrl || held.alt => {}
        _ => {
            let text = text.unwrap_or_default();
            line.extend(text.chars().filter(|letter| !letter.is_control()));
        }
    }
    line.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Tab;

    #[test]
    fn the_form_fits_the_network_that_is_joined() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let point = |name: &str, is_secure, needs_login| network::Point {
            name: name.into(),
            is_secure,
            needs_login,
            ..network::Point::default()
        };
        state.network.points = vec![
            point("Office", true, true),
            point("Home", true, false),
            point("Cafe", false, false),
        ];
        for (name, security) in [
            ("Office", Security::Enterprise),
            ("Home", Security::Personal),
            ("Cafe", Security::Open),
            ("Elsewhere", Security::Personal),
        ] {
            state.handle(Message::Join(Some(name.into())), Some("DP-1"), None);
            let join = &state.links.form.as_ref().unwrap().join;
            assert_eq!((join.security, join.is_hidden), (security, false), "{name}");
        }
        state.handle(Message::Join(None), Some("DP-1"), None);
        assert!(state.links.form.as_ref().unwrap().join.is_hidden);
    }

    #[test]
    fn a_battery_of_the_bar_opens_and_closes_the_quick_settings() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        state.handle(Message::Control(None), Some("A"), None);
        assert!(state.is_open(Panel::Control) && state.section.is_none());
        state.handle(Message::Control(Some(Section::Vpn)), Some("A"), None);
        assert_eq!(state.section, Some(Section::Vpn));
        state.handle(Message::Control(None), Some("A"), None);
        assert!(state.is_open(Panel::Control) && state.section.is_none());
        state.handle(Message::Control(None), Some("A"), None);
        assert!(!state.is_open(Panel::Control));
    }

    #[test]
    fn some_panels_close_behind_the_pointer() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        for (panel, closes) in [
            (Panel::Notes, true),
            (Panel::Control, true),
            (Panel::System, true),
            (Panel::Calendar, false),
            (Panel::Menu, false),
            (Panel::Power, false),
            (Panel::Tiling, true),
            (Panel::Shortcuts, false),
            (Panel::Mixer, false),
        ] {
            state.open(panel, Some("A".into()), None);
            assert_eq!(state.pointer_left(), closes, "{panel:?}");
            assert_eq!(state.is_open(panel), !closes, "{panel:?}");
        }
        state.close();
        assert!(!state.pointer_left());
        state.open(Panel::Control, Some("A".into()), None);
        state.password = Some(("Cafe".into(), "sec".into()));
        assert!(!state.pointer_left() && state.password.is_some());
    }

    #[test]
    fn the_list_closes_when_its_last_notification_is_removed() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let note = |id| Note {
            id,
            ..Note::default()
        };
        let close = |id| Message::CloseNote(id, note_service::Reason::Dismissed);
        state.open(Panel::Notes, Some("A".into()), None);
        assert!(state.is_open(Panel::Notes));
        state.add_note(note(1));
        state.add_note(note(2));
        state.handle(close(1), Some("A"), None);
        assert!(state.is_open(Panel::Notes));
        state.handle(close(2), Some("A"), None);
        assert!(!state.is_open(Panel::Notes));
        state.add_note(note(3));
        state.add_note(note(4));
        state.open(Panel::Notes, Some("A".into()), None);
        state.handle(Message::ClearNotes, Some("A"), None);
        assert!(!state.is_open(Panel::Notes));
        state.add_note(note(5));
        state.open(Panel::System, Some("A".into()), None);
        state.handle(close(5), Some("A"), None);
        assert!(state.is_open(Panel::System));
    }

    #[test]
    fn the_output_of_a_command_that_is_gone_is_forgotten() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let config = |text: &str| Config::read(text).unwrap();
        let before = config("[commands.a]\nrun = \"x\"\n[commands.b]\nrun = \"x\"\n");
        let mut state = State::bare(before, Look::default(), orders);
        for name in ["a", "b"] {
            state.hear(Event::Command(name.into(), commands::read("1")));
        }
        state.use_config(config(
            "[commands.a]\nrun = \"y\"\n[commands.b]\nicon = \"sun\"\n",
        ));
        assert_eq!(state.outputs.keys().collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn batteries_of_headsets_are_listed_with_the_others() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let charge = |id: &str, name: &str| Charge {
            id: id.into(),
            name: name.into(),
            part: Some(0.5),
            ..Charge::default()
        };
        let names = |state: &State| -> Vec<String> {
            state
                .devices
                .iter()
                .map(|device| device.name.clone())
                .collect()
        };
        state.hear(Event::Devices(vec![charge("/upower/1", "Mouse")]));
        state.hear(Event::Headsets(vec![charge(
            "headset:/dev/hidraw4",
            "Audeze",
        )]));
        assert_eq!(names(&state), ["Mouse", "Audeze"]);
        state.hear(Event::Devices(vec![charge("/upower/2", "Keyboard")]));
        assert_eq!(names(&state), ["Audeze", "Keyboard"]);
        let both = vec![
            charge("/upower/1", "Another"),
            charge("/upower/2", "Keyboard"),
        ];
        state.hear(Event::Devices(both));
        assert_eq!(names(&state), ["Audeze", "Keyboard", "Another"]);
        state.hear(Event::Devices(vec![charge("/upower/2", "Keyboard")]));
        state.hear(Event::Headsets(Vec::new()));
        assert_eq!(names(&state), ["Keyboard"]);
        let text = "[commands.pad]\nrun = \"a\"\nbattery = \"Pad\"\n";
        state.use_config(Config::read(text).unwrap());
        let output = commands::read(r#"{"text":"40%","percentage":40}"#);
        state.hear(Event::Command("pad".into(), output.clone()));
        assert_eq!(names(&state), ["Keyboard", "Pad"]);
        state.hear(Event::Command("pad".into(), Output::default()));
        assert_eq!(names(&state), ["Keyboard"]);
        state.hear(Event::Command("pad".into(), output));
        state.use_config(Config::default());
        assert_eq!(names(&state), ["Keyboard"]);
    }

    #[test]
    fn levels_are_only_measured_for_the_open_tab_of_the_mixer() {
        let (orders, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let mut listens = |state: &mut State, message: Message| {
            state.handle(message, Some("A"), None);
            let mut last = None;
            while let Ok(order) = heard.try_recv() {
                if let Order::Sound(sound::Order::Listen { to, all }) = order {
                    last = Some((to, all));
                }
            }
            last
        };
        let mixer = Message::Toggle(Panel::Mixer);
        let player = Thing::new(sound::Kind::Player, 1);
        let other = Message::MixerFold(Fold::Choice(player));
        for (message, wanted) in [
            (mixer.clone(), Some((Some(sound::Kind::Player), false))),
            (
                Message::MixerFold(Fold::Virtual),
                Some((Some(sound::Kind::Player), true)),
            ),
            (other, None),
            (
                Message::MixerTab(Tab::Inputs),
                Some((Some(sound::Kind::Input), true)),
            ),
            (Message::MixerTab(Tab::Cards), Some((None, true))),
            (mixer.clone(), Some((None, false))),
            (Message::Toggle(Panel::Calendar), None),
            (mixer, Some((Some(sound::Kind::Player), false))),
            (Message::Toggle(Panel::Calendar), Some((None, false))),
        ] {
            assert_eq!(listens(&mut state, message.clone()), wanted, "{message:?}");
        }
        let levels = sound::Levels::from([(player, 0.5)]);
        state.hear(Event::Levels(levels));
        assert_eq!(state.mixer, Mixer::default());
    }

    #[test]
    fn a_louder_output_is_not_muted_any_more() {
        let (orders, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let muted = sound::Device {
            index: 7,
            is_muted: true,
            ..sound::Device::default()
        };
        state.sound.outputs = vec![muted.clone()];
        state.sound.inputs = vec![muted];
        for (kind, is_muted) in [(sound::Kind::Output, false), (sound::Kind::Input, true)] {
            let thing = Thing::new(kind, 7);
            state.slide(&Message::Volume(thing), 0.8);
            let device = state.sound.device(thing).unwrap();
            assert_eq!((device.volume, device.is_muted), (1.2, is_muted));
        }
        let mut mutes = 0;
        while let Ok(order) = heard.try_recv() {
            mutes += i32::from(matches!(order, Order::Sound(sound::Order::Mute(..))));
        }
        assert_eq!(mutes, 1);
    }

    #[test]
    fn a_tray_item_without_a_menu_shows_its_own_beside_the_bar() {
        let (orders, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let item = |address: &str, menu: Option<&str>, only_menu| tray::Item {
            address: address.into(),
            menu: menu.map(str::to_owned),
            only_menu,
            ..tray::Item::default()
        };
        state.tray = vec![
            item("wine", None, false),
            item("bare", None, true),
            item("steam", Some("/Menu"), false),
        ];
        state.desktop.monitors = vec![desktop::Monitor {
            name: "DP-3".into(),
            x: 1920,
            y: 100,
            width: 2560,
            height: 1440,
            scale: 1.0,
            ..desktop::Monitor::default()
        }];
        let ask = |address: &str| {
            Message::Order(Order::Tray(tray::Order::OpenMenu(address.into(), 0, 0)))
        };
        let mut place = |state: &mut State, address: &str| {
            state.handle(ask(address), Some("DP-3"), Some(700));
            match heard.try_recv() {
                Ok(Order::Tray(tray::Order::OpenMenu(_, x, y))) => (x, y),
                _ => panic!("the program was not asked"),
            }
        };
        let thickness = state.config.bar.thickness() as i32;
        assert_eq!(place(&mut state, "wine"), (2620, 100 + thickness));
        assert!(state.popup.is_none());
        place(&mut state, "steam");
        assert!(state.is_open(Panel::Menu));
        state.config.bar.place = Edge::Bottom;
        assert_eq!(place(&mut state, "wine"), (2620, 1540 - thickness));
        assert!(state.popup.is_none());
        let click = tray::Order::Click("bare".into(), 0, 0);
        state.handle(Message::Order(Order::Tray(click)), Some("DP-3"), Some(700));
        assert!(state.popup.is_none());
    }

    #[test]
    fn a_capture_waits_until_the_popup_is_gone() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        state.open(Panel::Control, Some("DP-1".into()), None);
        assert!(state.popup.is_some());
        let before = Instant::now();
        state.handle(Message::Capture("shot".into()), Some("DP-1"), None);
        assert!(state.popup.is_none());
        let gone = state.capture.clone().unwrap().0;
        assert!(gone >= before + FRAMES);
        assert_eq!(state.capture_due(before), None);
        assert_eq!(state.capture_due(gone), Some("shot".into()));
        assert_eq!(state.capture_due(gone), None);
    }

    #[test]
    fn the_picture_is_made_darker_on_a_monitor_with_hdr() {
        let (orders, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let monitor = |name: &str, preset: &str| desktop::Monitor {
            name: name.into(),
            color_management_preset: preset.into(),
            ..desktop::Monitor::default()
        };
        let light = |monitor: &str, way| Light {
            monitor: monitor.into(),
            part: 0.8,
            way,
        };
        let ways = |state: &State| state.lights.iter().map(|it| it.way).collect::<Vec<_>>();
        let lamps = || vec![light("DP-1", Way::Monitor), light("DP-3", Way::Monitor)];
        state.desktop.monitors = vec![monitor("DP-1", "srgb"), monitor("DP-3", "hdr")];

        state.use_lights(lamps());
        assert_eq!(ways(&state), [Way::Monitor, Way::Monitor]);

        state.has_gamma = true;
        state.use_lights(lamps());
        assert_eq!(ways(&state), [Way::Monitor, Way::Drawn]);
        state.set_light("DP-3", 0.4);
        assert!(heard.try_recv().is_err());
        assert_eq!(state.shade("DP-3").light, 0.4);
        state.set_light("DP-1", 0.4);
        assert!(heard.try_recv().is_ok());
        assert_eq!(state.shade("DP-1").light, 1.0);

        state.use_lights(lamps());
        assert_eq!(state.shade("DP-3").light, 0.4);

        state.desktop.monitors[1] = monitor("DP-3", "srgb");
        state.use_lights(lamps());
        assert_eq!(ways(&state), [Way::Monitor, Way::Monitor]);
        assert_eq!(state.shade("DP-3").light, 1.0);

        state.desktop.monitors[1] = monitor("DP-3", "hdredid");
        state.use_lights(vec![light("DP-3", Way::Lamp)]);
        assert_eq!(ways(&state), [Way::Drawn, Way::Lamp]);
    }

    #[test]
    fn a_program_gets_the_wallpaper_that_is_chosen_for_it() {
        use std::io::Read;
        let folder = tempfile::tempdir().unwrap();
        for name in ["one.png", "two.png"] {
            std::fs::write(folder.path().join(name), "").unwrap();
        }
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut config = Config::default();
        config.wallpapers.folders = vec![folder.path().display().to_string()];
        let mut state = State::bare(config, Look::default(), orders);
        let ask = |state: &mut State| {
            let (asker, answer) = UnixStream::pair().unwrap();
            let wish = Wish {
                monitor: Some("DP-1".into()),
                ..Wish::default()
            };
            (state.choose_paper(wish, asker), answer)
        };
        let read = |mut answer: UnixStream| {
            let mut text = String::new();
            answer.read_to_string(&mut text).unwrap();
            text
        };
        let (none, refused) = ask(&mut state);
        assert!(none.is_none() && read(refused).starts_with('e'));

        state.desktop.monitors = vec![desktop::Monitor {
            name: "DP-1".into(),
            focused: true,
            ..desktop::Monitor::default()
        }];
        let (first, replaced) = ask(&mut state);
        let (second, answer) = ask(&mut state);
        assert_eq!(read(replaced), "y");
        state.forget_paper(first.unwrap());
        assert!(state.is_open(Panel::Papers));
        let place = state.papers.as_ref().unwrap();
        let place = (0..2).find(|at| place.at(*at).unwrap().name() == "two");
        state.handle(Message::Paper(place.unwrap()), None, None);
        state.handle(Message::PaperMonitor(None), None, None);
        state.handle(Message::RandomPaper, None, None);
        assert!(state.is_open(Panel::Papers));
        state.close();
        let folder = folder.path().display();
        let told = format!("yDP-1\t{folder}/two.png\n\t{folder}/one.png\n");
        assert_eq!(read(answer), told);

        let (third, answer) = ask(&mut state);
        drop(answer);
        state.handle(Message::Paper(0), None, None);
        assert!(!state.is_open(Panel::Papers));
        assert_ne!(second, third);
        let (last, _answer) = ask(&mut state);
        state.forget_paper(last.unwrap());
        assert!(!state.is_open(Panel::Papers));
    }

    #[test]
    fn a_question_is_answered_once_and_keeps_popups_away() {
        use std::io::Read;
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let monitor = || Some("DP-1".to_owned());
        state.open(Panel::Control, monitor(), None);
        let ask = |state: &mut State| {
            let (asker, answer) = UnixStream::pair().unwrap();
            (state.confirm(Confirmation::default(), asker), answer)
        };
        let read = |mut answer: UnixStream| {
            let mut text = String::new();
            answer.read_to_string(&mut text).unwrap();
            text
        };
        let (_, first) = ask(&mut state);
        assert!(state.popup.is_none());
        state.open(Panel::Control, monitor(), None);
        assert!(state.popup.is_none());
        let (id, second) = ask(&mut state);
        assert_eq!(read(first), "n");
        state.forget_confirm(id - 1);
        assert_eq!(state.dialog(), Some(Dialog::Confirm));
        state.key(Keysym::Left, None, Held::default());
        state.key(Keysym::Tab, None, Held::default());
        state.key(Keysym::Return, None, Held::default());
        assert_eq!(read(second), "y");
        assert_eq!(state.dialog(), None);
        let (id, third) = ask(&mut state);
        state.forget_confirm(id);
        assert_eq!((state.dialog(), read(third).as_str()), (None, ""));
        let (_, last) = ask(&mut state);
        state.key(Keysym::Escape, None, Held::default());
        assert_eq!(read(last), "n");
    }

    #[test]
    fn a_password_is_sent_when_it_is_asked_for() {
        let (orders, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let users = vec![polkit::User::default(); 2];
        let mut login = polkit::Login {
            id: 7,
            users,
            ..polkit::Login::default()
        };
        let hear = |state: &mut State, login: &polkit::Login| {
            state.hear(Event::Login(Some(Box::new(login.clone()))));
        };
        let enter = |state: &mut State| state.key(Keysym::Return, None, Held::default());
        hear(&mut state, &login);
        state.key(Keysym::a, Some("a"), Held::default());
        enter(&mut state);
        assert!(heard.try_recv().is_err());
        login.prompt = Some(polkit::Prompt {
            text: "Password".into(),
            is_shown: false,
        });
        hear(&mut state, &login);
        state.key(Keysym::b, Some("b"), Held::default());
        enter(&mut state);
        enter(&mut state);
        let mut secret = Secret::default();
        secret.add("ab");
        let answer = Order::Login(polkit::Order::Answer(7, secret));
        assert_eq!(heard.try_recv().unwrap(), answer);
        assert!(heard.try_recv().is_err());
        hear(&mut state, &login);
        enter(&mut state);
        assert!(heard.try_recv().is_err());
        state.key(Keysym::Tab, None, Held::default());
        let other = Order::Login(polkit::Order::User(7, 1));
        assert_eq!(heard.try_recv().unwrap(), other);
        state.key(Keysym::Escape, None, Held::default());
        let cancel = Order::Login(polkit::Order::Cancel(7));
        assert_eq!(heard.try_recv().unwrap(), cancel);
        state.hear(Event::Login(None));
        assert_eq!(state.dialog(), None);
    }

    #[test]
    fn an_event_is_told_once_before_it_starts() {
        let (orders, _heard) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        state.now = 1_800_000_000;
        let start = jiff::Timestamp::from_second(state.now + 540).unwrap();
        let text = format!(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nSUMMARY:Tea\nDTSTART:{}\nDURATION:PT30M\nEND:VEVENT\nEND:VCALENDAR\n",
            start.strftime("%Y%m%dT%H%M%SZ")
        );
        let told = |state: &State| {
            let history = state.notes.history.iter();
            history.filter(|note| note.title == "Tea").count()
        };
        state.hear(Event::Events(events::read(&text)));
        assert_eq!((state.soon.len(), told(&state)), (1, 1));
        state.now += 60;
        state.follow_events();
        assert_eq!((state.soon.len(), told(&state)), (1, 1));
        state.now += 480 + LATE;
        state.follow_events();
        assert_eq!(state.soon.len(), 0);
        state.now -= 480 + LATE;
        state.config.calendars.remind_minutes = 0;
        state.follow_events();
        assert_eq!(state.soon.len(), 0);
    }

    #[test]
    fn a_line_is_edited_with_the_usual_keys() {
        let ctrl = Held {
            ctrl: true,
            ..Held::default()
        };
        let mut line = String::new();
        assert!(edit(&mut line, Keysym::a, Some("a"), Held::default()));
        assert!(edit(&mut line, Keysym::e, Some("é b"), Held::default()));
        assert!(!edit(&mut line, Keysym::a, Some("\u{1}"), ctrl));
        assert_eq!(line, "aé b");
        assert!(edit(&mut line, Keysym::BackSpace, None, ctrl));
        assert_eq!(line, "aé ");
        edit(&mut line, Keysym::BackSpace, None, Held::default());
        edit(&mut line, Keysym::BackSpace, None, Held::default());
        assert_eq!(line, "a");
        assert!(edit(&mut line, Keysym::u, None, ctrl));
        assert!(!edit(&mut line, Keysym::BackSpace, None, Held::default()));
    }
}
