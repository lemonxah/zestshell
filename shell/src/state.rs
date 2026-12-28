use crate::config::Config;
use crate::desktop::{self, Desktop};
use crate::icons::{self, Icons};
use crate::launcher::{Action, Launcher, Mode, Question};
use crate::look::Look;
use crate::message::{Message, Panel, Section, Session};
use crate::notes::Notes;
use crate::papers::{self, Papers};
use crate::services::bluetooth::Bluetooth;
use crate::services::commands::Output;
use crate::services::media::Player;
use crate::services::network::{self, Network};
use crate::services::notes as note_service;
use crate::services::power::{Battery, Profiles};
use crate::services::sound::{self, Sound};
use crate::services::tray::{self, Item};
use crate::services::{Event, Order};
use crate::spaces::{self, Keep};
use crate::system::System;
use crate::walls::Walls;
use crate::work;
use serde::{Deserialize, Serialize};
use smithay_client_toolkit::seat::keyboard::Keysym;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use zestshell_common::apps::{self, App};
use zestshell_common::{files, hyprland, process, time};
use zestshell_hue::Mode as Appearance;
use zestshell_ui::{Icon, Picture};

const SHOWN: Duration = Duration::from_millis(1400);
const FRAMES: Duration = Duration::from_millis(50);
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
    pub tip: Option<Tip>,
    pub now: i64,
    pub other_clock: bool,
    pub clock_samples: Vec<String>,
    pub month: i32,
    pub section: Option<Section>,
    pub password: Option<(String, String)>,
    pub is_awake: bool,
    pub is_dim: bool,
    pub launcher: Option<Launcher>,
    pub papers: Option<Papers>,
    pub power: usize,
    pub icons: RefCell<Icons>,
    pub pinned: BTreeMap<String, App>,
    pub scale: f32,
    pub shapes_changed: bool,
    orders: UnboundedSender<Order>,
    asker: Option<UnixStream>,
    heard_sound: bool,
    popups: u32,
    pub capture: Option<(Instant, String)>,
}

fn kept_file() -> PathBuf {
    files::state().join("shell.json")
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
            tip: None,
            now: time::seconds(),
            other_clock: false,
            month: 0,
            section: None,
            password: None,
            is_awake: false,
            is_dim: false,
            launcher: None,
            papers: None,
            power: 0,
            icons: RefCell::default(),
            pinned: BTreeMap::new(),
            scale: 1.0,
            shapes_changed: false,
            orders,
            asker: None,
            heard_sound: false,
            popups: 0,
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
        state.notes.is_quiet = kept.quiet;
        state.use_icons();
        state.load_pinned();
        state.load_desktop(Keep::Screens);
        if kept.click_to_focus && !state.desktop.click_to_focus {
            report(desktop::set_click_to_focus(true));
            state.desktop.click_to_focus = true;
        }
        state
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
        self.look = Look::load(&zestshell_hue::theme_file());
        self.appearance = work::mode();
        self.use_icons();
        self.icons.borrow_mut().reload();
        if let Some(papers) = &mut self.papers {
            papers.current = Walls::load().background();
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
        self.order(Order::Commands(Box::new(self.config.clone())));
    }

    fn keep(&self) {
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
                until: Instant::now() + SHOWN,
            });
        }
    }

    pub fn open(&mut self, panel: Panel, monitor: Option<String>, x: Option<i32>) {
        self.close();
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
            Panel::Calendar => self.month = 0,
            Panel::Power => self.power = 0,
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
        self.popup = None;
        self.launcher = None;
        self.papers = None;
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
        self.asker = Some(asker);
    }

    fn open_launcher(&mut self, launcher: Launcher, monitor: Option<String>) {
        self.open(Panel::Launcher, monitor, None);
        if self.popup.is_some() {
            self.launcher = Some(launcher);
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
            Event::Battery(battery) => self.battery = battery,
            Event::Profiles(profiles) => self.profiles = profiles,
            Event::Network(network) => self.network = network,
            Event::Bluetooth(bluetooth) => self.bluetooth = bluetooth,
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
            Event::Note(note) => {
                self.notes
                    .add(*note, &self.config.notifications, Instant::now());
            }
            Event::NoteClosed(id) => {
                self.notes.remove(id);
            }
            Event::Command(name, output) => {
                self.outputs.insert(name, output);
            }
            Event::Lock => self.end(Session::Lock),
            Event::Problem(text) => self.problem(text),
        }
    }

    fn tell_sound(&mut self, new: &Sound) {
        if !std::mem::replace(&mut self.heard_sound, true) || self.is_open(Panel::Control) {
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
                _ if *is_muted => "Muted".into(),
                _ => format!("{}%", (volume * 100.0).round()),
            };
            let part = if *is_muted { 0.0 } else { *volume };
            let icon = crate::view::volume_icon(new.speaker());
            self.show_osd(icon, title, Some(part));
        } else if let Some((_, _, is_muted)) = new_input
            && old_input.is_some_and(|(_, _, before)| before != is_muted)
        {
            let (icon, title) = if is_muted {
                (Icon::MicOff, "Microphone off")
            } else {
                (Icon::Mic, "Microphone on")
            };
            self.show_osd(icon, title.into(), None);
        }
    }

    pub fn slide(&mut self, message: &Message, part: f32) {
        let part = (part * 100.0).round() / 100.0;
        match message {
            Message::OutputVolume => {
                if let Some(at) = self.sound.output {
                    self.sound.outputs[at].volume = part;
                    if self.sound.outputs[at].is_muted {
                        self.order(Order::Sound(sound::Order::OutputMute(false)));
                    }
                }
                self.order(Order::Sound(sound::Order::OutputVolume(part)));
            }
            Message::InputVolume => {
                if let Some(at) = self.sound.input {
                    self.sound.inputs[at].volume = part;
                }
                self.order(Order::Sound(sound::Order::InputVolume(part)));
            }
            Message::AppVolume(index) => {
                if let Some(stream) = self.sound.apps.iter_mut().find(|app| app.index == *index) {
                    stream.volume = part;
                }
                self.order(Order::Sound(sound::Order::AppVolume(*index, part)));
            }
            _ => {}
        }
    }

    pub fn handle(&mut self, message: Message, monitor: Option<&str>, x: Option<i32>) {
        match message {
            Message::Nothing
            | Message::OutputVolume
            | Message::InputVolume
            | Message::AppVolume(_) => {}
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
            Message::Launch(mode) => self.launch(mode, monitor.map(str::to_owned)),
            Message::Workspace(id) => report(desktop::go_to(id)),
            Message::NextWorkspace(monitor, step) => {
                let next = self.desktop.next(&monitor, &self.config.workspaces, step);
                if let Some(id) = next {
                    report(desktop::go_to(id));
                }
            }
            Message::ClickToFocus => {
                let click = !self.desktop.click_to_focus;
                match desktop::set_click_to_focus(click) {
                    Ok(()) => {
                        self.desktop.click_to_focus = click;
                        self.keep();
                    }
                    Err(error) => self.problem(error),
                }
            }
            Message::Appearance => {
                work::start(&["theme", self.appearance.other().name()]);
            }
            Message::KeepAwake => {
                self.is_awake = !self.is_awake;
                self.shapes_changed = true;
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
                    self.order(Order::Sound(sound::Order::OutputMute(!device.is_muted)));
                }
            }
            Message::InputMute => {
                if let Some(device) = self.sound.microphone() {
                    self.order(Order::Sound(sound::Order::InputMute(!device.is_muted)));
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
            Message::Month(step) => {
                self.month = if step == 0 { 0 } else { self.month + step };
            }
            Message::ClearNotes => {
                for id in self.notes.clear() {
                    self.tell_closed(id);
                }
            }
            Message::CloseNote(id, _) => {
                if self.notes.remove(id) {
                    self.tell_closed(id);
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
            Message::PaperGroup(group) => {
                if let Some(papers) = &mut self.papers {
                    papers.use_group(group);
                    papers.load_pictures();
                }
            }
            Message::PaperMonitor(monitor) => {
                if let Some(papers) = &mut self.papers {
                    papers.monitor = monitor;
                }
            }
            Message::RandomPaper => work::start(&["wallpaper", "random"]),
            Message::Session(session) => self.end(session),
        }
    }

    fn step_output(&mut self, steps: i32) {
        let Some(at) = self.sound.output else {
            return;
        };
        let device = &mut self.sound.outputs[at];
        if device.is_muted && steps > 0 {
            device.is_muted = false;
            self.order(Order::Sound(sound::Order::OutputMute(false)));
        }
        let device = &mut self.sound.outputs[at];
        device.volume = (device.volume + steps as f32 * STEP).clamp(0.0, 1.0);
        let (volume, is_muted) = (device.volume, device.is_muted);
        self.order(Order::Sound(sound::Order::OutputVolume(volume)));
        if !self.is_open(Panel::Control) {
            let icon = crate::view::volume_icon(self.sound.speaker());
            let title = if is_muted {
                "Muted".into()
            } else {
                format!("{}%", (volume * 100.0).round())
            };
            self.show_osd(icon, title, Some(if is_muted { 0.0 } else { volume }));
        }
    }

    fn give(&mut self, order: Order, monitor: Option<&str>, x: Option<i32>) {
        match &order {
            Order::Tray(tray::Order::OpenMenu(address) | tray::Order::Click(address, ..)) => {
                let item = self.tray.iter().find(|item| item.address == *address);
                let opens = matches!(order, Order::Tray(tray::Order::OpenMenu(_)))
                    || item.is_some_and(|item| item.only_menu);
                if opens {
                    self.open(Panel::Menu, monitor.map(str::to_owned), x);
                } else {
                    self.close();
                }
            }
            Order::Tray(tray::Order::Choose(..)) => self.close(),
            Order::Sound(sound::Order::AppMute(index, mute)) => {
                if let Some(app) = self.sound.apps.iter_mut().find(|app| app.index == *index) {
                    app.is_muted = *mute;
                }
            }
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
        self.order(Order::Note(note_service::Order::Act(id, key)));
        if !stays {
            self.notes.remove(id);
            self.tell_closed(id);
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
    }

    fn run(&mut self, command: &str) {
        if let Err(error) = desktop::start(command) {
            self.problem(error);
        }
    }

    fn end(&mut self, session: Session) {
        self.close();
        let command = match session {
            Session::Lock => self.config.programs.lock.clone(),
            Session::Leave => {
                let usual = || files::has_program("hyprshutdown").then(|| "hyprshutdown".into());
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
                self.show_osd(Icon::Clipboard, "Copied".into(), None);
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
        let path = path.to_string_lossy().into_owned();
        match papers.monitor.clone() {
            Some(monitor) => {
                work::start(&["wallpaper", "set", &path, "--monitor", &monitor]);
            }
            None => {
                papers.current = Some(PathBuf::from(&path));
                work::start(&["wallpaper", "set", &path]);
            }
        }
    }

    pub fn key(&mut self, key: Keysym, text: Option<&str>, held: Held) {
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
                Keysym::Left | Keysym::Page_Up => self.month -= 1,
                Keysym::Right | Keysym::Page_Down => self.month += 1,
                Keysym::Home => self.month = 0,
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
            Keysym::Up => launcher.step(-1),
            Keysym::Down => launcher.step(1),
            Keysym::p | Keysym::k if held.ctrl => launcher.step(-1),
            Keysym::n | Keysym::j if held.ctrl => launcher.step(1),
            Keysym::Page_Up => launcher.step(-(crate::launcher::ROWS as i32)),
            Keysym::Page_Down => launcher.step(crate::launcher::ROWS as i32),
            Keysym::Home => launcher.choose(0),
            Keysym::End => launcher.choose(usize::MAX),
            Keysym::Delete => {
                if let Some(address) = launcher.window() {
                    report(desktop::close_window(address));
                    launcher.remove();
                }
            }
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                if launcher.mode == Mode::Ask {
                    launcher.step(if held.shift { -1 } else { 1 });
                } else {
                    let mode = launcher.mode.other(if held.shift { -1 } else { 1 });
                    launcher.fill(mode, &self.config.programs.terminal);
                }
            }
            _ => {
                if edit(&mut launcher.query, key, text, held) {
                    launcher.search();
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

fn edit(line: &mut String, key: Keysym, text: Option<&str>, held: Held) -> bool {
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
