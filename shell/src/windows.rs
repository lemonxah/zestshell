mod capture;

use crate::config::{self, Animations, Config, Corner, Edge};
use crate::dialog::Dialog;
use crate::launcher::Mode;
use crate::look::Look;
use crate::message::{Message, Panel, Session};
use crate::remote::{self, Request};
use crate::services::{self, Event, Order, media};
use crate::spaces::{self, Keep};
use crate::state::{Held, State, Tip};
use crate::system::Reader;
use crate::timers;
use crate::walls::{self, Recipe};
use crate::work;
use crate::view::{self, Place};
use crate::desktop;
use crate::gamma::Shade;
use smithay_client_toolkit::background_effect::{BackgroundEffectHandler, BackgroundEffectState};
use smithay_client_toolkit::compositor::{
    CompositorHandler, CompositorState, FrameCallbackData, Region,
};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::channel;
use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{
    EventLoop, Interest, LoopHandle, LoopSignal, Mode as Trigger, PostAction, RegistrationToken,
};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::wl_keyboard::WlKeyboard;
use smithay_client_toolkit::reexports::client::protocol::wl_output::{Transform, WlOutput};
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::WlPointer;
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Proxy, QueueHandle};
use smithay_client_toolkit::reexports::protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;
use smithay_client_toolkit::reexports::protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{self, ExtIdleNotificationV1};
use smithay_client_toolkit::reexports::protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use smithay_client_toolkit::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use smithay_client_toolkit::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{self, WpFractionalScaleV1};
use smithay_client_toolkit::reexports::protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use smithay_client_toolkit::reexports::protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use smithay_client_toolkit::reexports::protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1;
use smithay_client_toolkit::reexports::protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_v1::{self, ZwlrGammaControlV1};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers,
};
use smithay_client_toolkit::seat::pointer::{
    BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, CursorIcon, PointerEvent, PointerEventKind, PointerHandler,
    ThemeSpec, ThemedPointer,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zestshell_common::watch::Watch;
use zestshell_common::{hyprland, lang, memory, process, time, tr, zestwm};
use zestshell_hue::fonts::Face;
use zestshell_ui::{Board, Button, Canvas, Fling, Fonts, Rect, Size, Told};

mod access;
mod focus;

const EDGE: i32 = 8;
const TIP_AFTER: Duration = Duration::from_millis(550);
const AGAIN: Duration = Duration::from_secs(2);
const WHEEL: f64 = 15.0;
const FLING: Duration = Duration::from_millis(10);
const OSD_ABOVE: i32 = 90;
const DOT: Size = Size::new(1.0, 1.0);
const SHADE: &str = "zestshell-dim";
const FADE: Duration = Duration::from_millis(40);
const FADE_STEP: f32 = 0.04;
const WAVE: Duration = Duration::from_millis(90);

struct Plain;

impl<I: Proxy> Dispatch2<I, Shell> for Plain {
    fn event(&self, _: &mut Shell, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<Shell>) {}
}

struct Scaled(WlSurface);

impl Dispatch2<WpFractionalScaleV1, Shell> for Scaled {
    fn event(
        &self,
        shell: &mut Shell,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<Shell>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            shell.use_scale(&self.0, scale as f32 / 120.0);
        }
    }
}

#[derive(Clone, Copy)]
enum Rest {
    Dim,
    Lock,
    Off,
    Sleep,
}

struct Idle(Rest);

impl Dispatch2<ExtIdleNotificationV1, Shell> for Idle {
    fn event(
        &self,
        shell: &mut Shell,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &Connection,
        _: &QueueHandle<Shell>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => shell.rest(self.0, true),
            ext_idle_notification_v1::Event::Resumed => shell.rest(self.0, false),
            _ => {}
        }
    }
}

struct Gamma(String);

impl Dispatch2<ZwlrGammaControlV1, Shell> for Gamma {
    fn event(
        &self,
        shell: &mut Shell,
        control: &ZwlrGammaControlV1,
        event: zwlr_gamma_control_v1::Event,
        _: &Connection,
        _: &QueueHandle<Shell>,
    ) {
        let Some(lamp) = shell.lamps.get_mut(&self.0) else {
            return;
        };
        if lamp.control.as_ref() != Some(control) {
            return;
        }
        match event {
            zwlr_gamma_control_v1::Event::GammaSize { size } => lamp.size = size as usize,
            zwlr_gamma_control_v1::Event::Failed => {
                control.destroy();
                lamp.control = None;
                lamp.has_failed = true;
            }
            _ => {}
        }
        shell.light_up();
    }
}

#[derive(Default)]
struct Lamp {
    control: Option<ZwlrGammaControlV1>,
    size: usize,
    shown: Shade,
    has_failed: bool,
}

impl Lamp {
    fn show(&mut self, shade: Shade) {
        let Some(control) = self.control.as_ref().filter(|_| self.size > 1) else {
            return;
        };
        match shade.file(self.size) {
            Ok(file) => {
                control.set_gamma(file.as_fd());
                self.shown = shade;
            }
            Err(error) => {
                eprintln!("zestshell: gamma: {error}");
                self.has_failed = true;
            }
        }
    }

    fn put_out(&mut self) {
        if let Some(control) = self.control.take() {
            control.destroy();
        }
        self.size = 0;
        self.shown = Shade::default();
    }
}

fn side_of(edge: Edge) -> Anchor {
    match edge {
        Edge::Top => Anchor::TOP,
        Edge::Bottom => Anchor::BOTTOM,
        Edge::Left => Anchor::LEFT,
        Edge::Right => Anchor::RIGHT,
    }
}

fn anchor_of(corner: Corner) -> Anchor {
    let up = if corner.is_below() {
        Anchor::BOTTOM
    } else {
        Anchor::TOP
    };
    if corner.is_left() {
        up | Anchor::LEFT
    } else if corner.is_right() {
        up | Anchor::RIGHT
    } else {
        up
    }
}

fn margins_of(corner: Corner, apart: i32, aside: i32) -> (i32, i32, i32, i32) {
    let on = |is_there: bool, margin: i32| if is_there { margin } else { 0 };
    (
        on(!corner.is_below(), apart),
        on(corner.is_right(), aside),
        on(corner.is_below(), apart),
        on(corner.is_left(), aside),
    )
}

fn start_of(edge: Edge) -> Anchor {
    if edge.is_upright() {
        Anchor::TOP
    } else {
        Anchor::LEFT
    }
}

fn end_of(edge: Edge) -> Anchor {
    if edge.is_upright() {
        Anchor::BOTTOM
    } else {
        Anchor::RIGHT
    }
}

struct Window {
    place: Place,
    layer: LayerSurface,
    viewport: WpViewport,
    fraction: Option<WpFractionalScaleV1>,
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    board: Board<Message>,
    pool: Option<SlotPool>,
    scale: f32,
    room: (i32, i32),
    size: (u32, u32),
    is_configured: bool,
    waits: bool,
    turned: f64,
    fling: Fling,
    aside: i32,
    is_resized: bool,
}

impl Window {
    fn surface(&self) -> &WlSurface {
        self.layer.wl_surface()
    }

    fn destroy(self) {
        if let Some(effect) = self.effect {
            effect.destroy();
        }
        if let Some(fraction) = self.fraction {
            fraction.destroy();
        }
        self.viewport.destroy();
    }
}

enum Heard {
    Event(Event),
    Thumb(PathBuf),
    Thumbs,
    Captured(Box<crate::capture::file::Done>),
    Reader(access::Ask),
}

pub struct Shell {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    layers: LayerShell,
    shm: Shm,
    effects: BackgroundEffectState,
    viewporter: WpViewporter,
    fractions: Option<WpFractionalScaleManagerV1>,
    idle: Option<ZwpIdleInhibitManagerV1>,
    inhibitor: Option<ZwpIdleInhibitorV1>,
    notifier: Option<ExtIdleNotifierV1>,
    waiting: Vec<ExtIdleNotificationV1>,
    gammas: Option<ZwlrGammaControlManagerV1>,
    lamps: BTreeMap<String, Lamp>,
    captures: capture::Captures,
    is_fading: bool,
    has_wave: bool,
    lit: Vec<String>,
    lit_with_hdr: Vec<bool>,
    is_off: bool,
    queue: QueueHandle<Self>,
    handle: LoopHandle<'static, Self>,
    signal: LoopSignal,
    pointer: Option<ThemedPointer>,
    keyboard: Option<WlKeyboard>,
    held: Held,
    windows: Vec<Window>,
    fonts: Fonts,
    state: State,
    reader: Reader,
    is_stale: bool,
    dismissed: Option<String>,
    tip_timer: Option<RegistrationToken>,
    has_fling: bool,
    tip_for: Option<(String, i32)>,
    timer: Option<(RegistrationToken, Instant)>,
    last_read: Option<Instant>,
    recipe: Recipe,
    heard: channel::Sender<Heard>,
    makes_thumbs: bool,
    failed: Option<String>,
    access: access::Access,
    keys: focus::Keys,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn run() -> Result<(), String> {
    let listener = remote::listen()?;
    let file = config::file();
    let config = Config::load(&file).unwrap_or_else(|error| {
        eprintln!("zestshell: {error}");
        Config::default()
    });
    lang::choose(config.language.as_deref());
    let connection = Connection::connect_to_env().map_err(text)?;
    let (globals, queue) = registry_queue_init::<Shell>(&connection).map_err(text)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Shell> = EventLoop::try_new().map_err(text)?;
    let theme = zestshell_hue::theme_file();
    let watch = Watch::new(&[file, theme.clone(), walls::file()]).map_err(text)?;
    let missing = |what: &str| format!("the compositor does not have {what}");
    let (tell, told) = channel::channel();
    let (heard, hearing) = channel::channel();
    let (orders, services) = services::start(tell, &config);
    let look = Look::now();
    let recipe = Recipe::of(&config);
    let has_own = zestwm::theme().is_some_and(|theme| !theme.dynamic);
    if has_own || config.colours.from_wallpaper && !theme.exists() {
        work::start(&["theme", "follow"]);
    }
    let mut shell = Shell {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        compositor: CompositorState::bind(&globals, &handle)
            .map_err(|_| missing("wl_compositor"))?,
        layers: LayerShell::bind(&globals, &handle).map_err(|_| missing("zwlr_layer_shell_v1"))?,
        shm: Shm::bind(&globals, &handle).map_err(|_| missing("wl_shm"))?,
        effects: BackgroundEffectState::new(&globals, &handle),
        viewporter: globals
            .bind(&handle, 1..=1, Plain)
            .map_err(|_| missing("wp_viewporter"))?,
        fractions: globals.bind(&handle, 1..=1, Plain).ok(),
        idle: globals.bind(&handle, 1..=1, Plain).ok(),
        inhibitor: None,
        notifier: globals.bind(&handle, 1..=1, Plain).ok(),
        waiting: Vec::new(),
        gammas: globals.bind(&handle, 1..=1, Plain).ok(),
        lamps: BTreeMap::new(),
        captures: capture::Captures::new(&globals, &handle),
        is_fading: false,
        has_wave: false,
        lit: Vec::new(),
        lit_with_hdr: Vec::new(),
        is_off: false,
        queue: handle,
        handle: events.handle(),
        signal: events.get_signal(),
        pointer: None,
        keyboard: None,
        held: Held::default(),
        windows: Vec::new(),
        fonts: Fonts::new(&config.font),
        state: State::new(config, look, orders),
        reader: Reader::default(),
        is_stale: true,
        dismissed: None,
        tip_timer: None,
        has_fling: false,
        tip_for: None,
        timer: None,
        last_read: None,
        recipe,
        access: access::Access::new(&heard),
        heard,
        makes_thumbs: false,
        failed: None,
        keys: focus::Keys::default(),
    };
    let sources = events.handle();
    WaylandSource::new(connection, queue)
        .insert(sources.clone())
        .map_err(text)?;
    let told_heard = |event: channel::Event<Event>, (): &mut (), shell: &mut Shell| {
        if let channel::Event::Msg(event) = event {
            shell.hear(Heard::Event(event));
        }
    };
    sources.insert_source(told, told_heard).map_err(text)?;
    sources
        .insert_source(hearing, |event, (), shell| {
            if let channel::Event::Msg(heard) = event {
                shell.hear(heard);
            }
        })
        .map_err(text)?;
    sources
        .insert_source(
            Generic::new(watch, Interest::READ, Trigger::Level),
            |_, watch, shell| {
                if !watch.changed().is_empty() {
                    shell.reload();
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(text)?;
    sources
        .insert_source(
            Generic::new(listener, Interest::READ, Trigger::Level),
            |_, listener, shell| {
                shell.answer(listener);
                Ok(PostAction::Continue)
            },
        )
        .map_err(text)?;
    shell.state.has_gamma = shell.gammas.is_some();
    shell.follow_hyprland();
    shell.follow_recorder();
    shell.wait_for_idle();
    shell.tick();
    memory::trim();
    events.run(None, &mut shell, Shell::refresh).map_err(text)?;
    let _ = std::fs::remove_file(remote::path());
    let failed = shell.failed.take();
    drop(shell);
    drop(events);
    services.wait();
    failed.map_or(Ok(()), Err)
}

impl Shell {
    fn hear(&mut self, heard: Heard) {
        self.is_stale = true;
        match heard {
            Heard::Event(event) => {
                self.state.hear(event);
                self.schedule();
            }
            Heard::Thumb(path) => {
                if let Some(papers) = &mut self.state.papers {
                    papers.waits += 1;
                    papers.is_ready(&path);
                    papers.load_pictures();
                }
            }
            Heard::Thumbs => {
                self.makes_thumbs = false;
                if let Some(papers) = &mut self.state.papers {
                    papers.waits = 0;
                }
            }
            Heard::Captured(done) => {
                self.captured(*done);
                self.schedule();
            }
            Heard::Reader(ask) => self.hear_reader(ask),
        }
    }

    fn reload(&mut self) {
        match Config::load(&config::file()) {
            Ok(config) => {
                if config.font != self.state.config.font {
                    self.fonts = Fonts::new(&config.font);
                    for window in &mut self.windows {
                        window.board.soil();
                    }
                }
                let faces = work::changed_fonts(&self.state.config, &config);
                if !faces.is_empty() {
                    let names = faces.into_iter().map(Face::name);
                    work::start(&std::iter::once("fonts").chain(names).collect::<Vec<_>>());
                }
                if config.language != self.state.config.language {
                    lang::choose(config.language.as_deref());
                    self.is_stale = true;
                }
                self.reader.forget();
                let recipe = Recipe::of(&config);
                if recipe != self.recipe && config.colours.from_wallpaper {
                    work::start(&["theme", "follow"]);
                }
                self.recipe = recipe;
                let old = &self.state.config;
                let waits = config.lock.minutes != old.lock.minutes
                    || config.screens != old.screens
                    || config.sleep != old.sleep;
                let looks = config.brightness != old.brightness;
                let spill = |config: &Config| config.bar.dress(&self.state.look).spill();
                let moved = config.bar.place != old.bar.place
                    || config.bar.thickness() != old.bar.thickness()
                    || spill(&config) != spill(old);
                let (own, was) = (&config.notifications, &old.notifications);
                let is_elsewhere = own.place != was.place;
                self.state.use_config(config);
                if moved {
                    self.remove_bars();
                }
                if is_elsewhere {
                    self.remove(|place| matches!(place, Place::Toasts(_)));
                }
                if waits {
                    self.wait_for_idle();
                }
                if looks {
                    self.state.look_for_lights(self.lit.clone());
                }
            }
            Err(error) => self.state.problem(error),
        }
        self.state.reload();
        self.is_stale = true;
        self.schedule();
    }

    fn wear_again(&mut self) {
        let old = self.state.look;
        self.state.reload();
        let new = self.state.look;
        if (old.bar, old.notes) != (new.bar, new.notes) {
            self.remove_bars();
            self.remove(|place| matches!(place, Place::Toasts(_)));
        }
        self.is_stale = true;
        self.schedule();
    }

    fn remove_bars(&mut self) {
        self.state.close();
        self.hide_tip();
        self.forget_bars();
        if let Some(old) = self.inhibitor.take() {
            old.destroy();
        }
        self.remove(|place| matches!(place, Place::Bar(_)));
    }

    fn remove(&mut self, is_old: impl Fn(&Place) -> bool) {
        let windows = std::mem::take(&mut self.windows).into_iter();
        let (old, others): (Vec<Window>, _) = windows.partition(|window| is_old(&window.place));
        self.windows = others;
        old.into_iter().for_each(Window::destroy);
    }

    fn follow_hyprland(&mut self) {
        let Ok(stream) = hyprland::events() else {
            self.follow_later();
            return;
        };
        let mut lines = hyprland::Lines::default();
        let source = Generic::new(stream, Interest::READ, Trigger::Level);
        let added = self.handle.insert_source(source, move |_, stream, shell| {
            let mut stream: &UnixStream = stream;
            match lines.read(&mut stream) {
                Ok(events) => {
                    shell.hear_hyprland(&events);
                    Ok(PostAction::Continue)
                }
                Err(_) => {
                    shell.follow_later();
                    Ok(PostAction::Remove)
                }
            }
        });
        if added.is_err() {
            self.follow_later();
        }
    }

    fn follow_later(&mut self) {
        let _ = self
            .handle
            .insert_source(Timer::from_duration(AGAIN), |_, (), shell| {
                if hyprland::is_there() {
                    shell.follow_hyprland();
                    shell.state.load_desktop(Keep::Screens);
                    shell.is_stale = true;
                } else {
                    shell.follow_later();
                }
                TimeoutAction::Drop
            });
    }

    fn hear_hyprland(&mut self, events: &[(String, String)]) {
        let mut layout = false;
        let mut config = false;
        let mut monitors = false;
        let mut theme = false;
        let workspaces = self.state.desktop.workspaces.clone();
        for (name, data) in events {
            let changed = self.state.desktop.hear(name, data);
            layout |= changed.layout;
            config |= changed.config;
            monitors |= changed.monitors;
            theme |= changed.theme;
        }
        if theme {
            work::start(&["theme", "follow"]);
            self.wear_again();
        }
        if config {
            let click = self.state.desktop.click_to_focus;
            self.state.load_desktop(Keep::Numbers);
            self.state.restore_click_to_focus(click);
        } else if layout {
            if let Err(error) = self.state.desktop.load() {
                eprintln!("zestshell: Hyprland: {error}");
            }
            let is_fixed = self.state.config.workspaces.per_screen > 0;
            if monitors && is_fixed && spaces::has_stranger(&self.state.desktop) {
                self.state.load_desktop(Keep::Screens);
            }
        }
        if config || layout {
            self.state.tell_style(&workspaces);
            self.schedule();
        }
        self.is_stale = true;
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let before = self.state.now;
        self.is_stale |= self.state.shows_for_a_while();
        self.state.expire(now);
        let every = Duration::from_secs(self.state.config.system.every.max(1));
        let shows_system =
            self.state.config.has_part("system") || self.state.is_open(Panel::System);
        let is_due = self
            .last_read
            .is_none_or(|last| now.duration_since(last) + Duration::from_millis(50) >= every);
        if shows_system && is_due {
            let system = self.reader.read(&self.state.config.system);
            self.is_stale |= system != self.state.system;
            self.state.system = system;
            self.last_read = Some(now);
        }
        let seconds = time::seconds();
        let step = self.clock_step() as i64;
        if seconds / step != before / step {
            self.is_stale = true;
        }
        self.state.now = seconds;
        self.is_stale |= self.state.shows_for_a_while();
        self.timer = None;
        self.schedule();
    }

    fn clock_step(&self) -> u64 {
        let clock = &self.state.config.clock;
        let format = if self.state.other_clock {
            &clock.other_format
        } else {
            &clock.format
        };
        let has_seconds = ["%S", "%T", "%r", "%c", "%X", "%s"]
            .iter()
            .any(|part| format.contains(part));
        let counts = self.state.recording.is_some() || !self.state.timers.all.is_empty();
        if has_seconds || counts { 1 } else { 60 }
    }

    fn schedule(&mut self) {
        let now = Instant::now();
        let mut next = now + time::until_next(self.clock_step());
        if self.state.config.has_part("system") || self.state.is_open(Panel::System) {
            let every = Duration::from_secs(self.state.config.system.every.max(1));
            next = next.min(self.last_read.map_or(now, |last| last + every));
        }
        if !self.state.notes.is_held {
            next = next.min(self.state.notes.next().unwrap_or(next));
        }
        if let Some(osd) = &self.state.osd {
            next = next.min(osd.until);
        }
        if let Some(names) = &self.state.names {
            next = next.min(names.until);
        }
        next = next.min(self.state.active_until.unwrap_or(next));
        if let Some((gone, _)) = &self.state.capture {
            next = next.min(*gone);
        }
        if let Some(confirm) = &self.state.confirm {
            next = next.min(confirm.next(now).unwrap_or(next));
        }
        if self
            .timer
            .as_ref()
            .is_some_and(|(_, at)| *at <= next && *at > now)
        {
            return;
        }
        if let Some((old, _)) = self.timer.take() {
            self.handle.remove(old);
        }
        let added = self
            .handle
            .insert_source(Timer::from_deadline(next), |_, (), shell| {
                shell.tick();
                TimeoutAction::Drop
            });
        self.timer = added.ok().map(|token| (token, next));
    }

    fn answer(&mut self, listener: &UnixListener) {
        while let Ok((mut stream, _)) = listener.accept() {
            let answer = match remote::receive(&stream) {
                Ok(Request::Ask(question)) => {
                    self.state.ask(question, stream);
                    self.is_stale = true;
                    continue;
                }
                Ok(Request::Confirm(about)) => {
                    let watched = stream.try_clone();
                    let id = self.state.confirm(about, stream);
                    if let Ok(watched) = watched {
                        self.watch_asker(watched, move |state| state.forget_confirm(id));
                    }
                    self.after_message();
                    continue;
                }
                Ok(Request::Wallpaper(wish)) => {
                    let watched = stream.try_clone();
                    let id = self.state.choose_paper(wish, stream);
                    if let (Ok(watched), Some(id)) = (watched, id) {
                        self.watch_asker(watched, move |state| state.forget_paper(id));
                    }
                    self.after_message();
                    continue;
                }
                Ok(Request::Words(words)) => self.obey(&words),
                Err(error) => Err(error.to_string()),
            };
            let answer = match answer {
                Ok(answer) => format!("y{answer}"),
                Err(error) => format!("e{error}"),
            };
            let _ = stream.write_all(answer.as_bytes());
        }
    }

    fn watch_asker(&mut self, asker: UnixStream, forget: impl Fn(&mut State) + 'static) {
        let source = Generic::new(asker, Interest::READ, Trigger::Level);
        let watched = self.handle.insert_source(source, move |_, _, shell| {
            forget(&mut shell.state);
            shell.is_stale = true;
            Ok(PostAction::Remove)
        });
        if let Err(error) = watched {
            eprintln!("zestshell: a question: {error}");
        }
    }

    fn obey(&mut self, words: &[String]) -> Result<String, String> {
        self.is_stale = true;
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let state = &mut self.state;
        let message = match words.as_slice() {
            ["bar"] => return self.focus_bar(),
            ["launcher"] => Message::Launch(Mode::Apps),
            ["launcher", mode] => {
                Message::Launch(Mode::named(mode).ok_or(format!("{mode} is not known"))?)
            }
            ["wallpapers"] => Message::Toggle(Panel::Papers),
            ["wallpapers", "--monitor", name] => Message::PapersFor((*name).to_owned()),
            ["wallpapers", "--print", "--check"] => return Ok(String::new()),
            ["shortcuts"] => Message::Toggle(Panel::Shortcuts),
            ["control"] => Message::Toggle(Panel::Control),
            ["calendar"] => Message::Toggle(Panel::Calendar),
            ["notifications"] => Message::Toggle(Panel::Notes),
            ["system"] => Message::Toggle(Panel::System),
            ["mixer"] => Message::Toggle(Panel::Mixer),
            ["power"] => Message::Toggle(Panel::Power),
            ["lock"] => Message::Session(Session::Lock),
            ["close"] => Message::Close,
            ["quiet"] => Message::Quiet,
            ["focus-mode"] => Message::ClickToFocus,
            ["keep-awake"] => Message::KeepAwake,
            ["night"] => Message::Night,
            ["timer", "stop"] => {
                let first = state.timers.all.first().ok_or("there is no timer")?;
                Message::StopTimer(first.id)
            }
            ["timer", when, title @ ..] => {
                let end = timers::end(when, time::seconds())
                    .ok_or_else(|| format!("{when} is not a time such as 10m, 1h30 or 14:30"))?;
                state.add_timer(&title.join(" "), end)?;
                self.after_message();
                return Ok(String::new());
            }
            ["recording", words @ ..] => {
                self.hear_recorder(words)?;
                return Ok(String::new());
            }
            ["screenshot" | "choose-recording", ..] => {
                self.capture(&words)?;
                return Ok(String::new());
            }
            ["join"] => Message::Join(None),
            ["join", name] => Message::Join(Some((*name).to_owned())),
            ["brightness", step @ ("up" | "down")] => {
                let monitor = state.desktop.focused().ok_or("there is no monitor")?;
                let steps = if *step == "up" { 1 } else { -1 };
                Message::BrightnessStep(monitor.name.clone(), steps)
            }
            ["media", what] => {
                let order = match *what {
                    "play-pause" => media::Order::PlayPause,
                    "play" => media::Order::Play,
                    "pause" => media::Order::Pause,
                    "stop" => media::Order::Stop,
                    "next" => media::Order::Next,
                    "previous" => media::Order::Previous,
                    _ => return Err(format!("{what} is not known. See zestshell --help")),
                };
                let player = state.players.first().ok_or("nothing plays media")?;
                Message::Order(Order::Media(player.name.clone(), order))
            }
            ["volume", "up"] => Message::OutputStep(1),
            ["volume", "down"] => Message::OutputStep(-1),
            ["volume", "mute"] => Message::OutputMute,
            ["microphone", "up"] => Message::InputStep(1),
            ["microphone", "down"] => Message::InputStep(-1),
            ["microphone", "mute"] => Message::InputMute,
            ["workspace" | "move-to-workspace", place] => {
                let monitor = state.desktop.focused().ok_or("Hyprland is not there")?;
                let (name, config) = (&monitor.name, &state.config.workspaces);
                let id = match *place {
                    "next" => state.desktop.next(name, config, 1),
                    "previous" => state.desktop.next(name, config, -1),
                    place => {
                        let place = place
                            .parse()
                            .map_err(|_| format!("{place} is not a number"))?;
                        state.desktop.nth(name, config, place)
                    }
                };
                let id = id.ok_or("this monitor does not have this workspace")?;
                if words[0] == "workspace" {
                    desktop::go_to(id)?;
                } else {
                    desktop::move_window_to(id)?;
                }
                return Ok(String::new());
            }
            ["refresh"] => {
                self.reload();
                return Ok(String::new());
            }
            ["refresh", part] => {
                if !state.config.commands.contains_key(*part) {
                    return Err(format!("there is no part of your own named {part}"));
                }
                Message::Order(Order::Again((*part).to_owned()))
            }
            ["problem", problem] => {
                let problem = problem.trim().trim_start_matches("zestshell: ");
                state.problem(problem.to_owned());
                self.schedule();
                return Ok(String::new());
            }
            ["caps-lock", is_on] => {
                let title = match *is_on {
                    "on" => tr!("Caps lock on").to_owned(),
                    _ => tr!("Caps lock off").to_owned(),
                };
                state.show_osd(zestshell_ui::Icon::ArrowBigUpDash, title, None);
                self.schedule();
                return Ok(String::new());
            }
            ["names"] => {
                let outputs = self.outputs.outputs();
                let known = outputs.filter_map(|output| {
                    let info = self.outputs.info(&output)?;
                    Some((info.name?, info.model.trim().to_owned()))
                });
                let models = known.collect();
                self.state.show_names(models);
                self.schedule();
                return Ok(String::new());
            }
            ["quit"] => {
                self.signal.stop();
                return Ok(String::new());
            }
            _ => return Err(format!("{} is not known", words.join(" "))),
        };
        self.state.handle(message, None, None);
        self.after_message();
        Ok(String::new())
    }

    fn after_message(&mut self) {
        self.is_stale = true;
        if self.state.papers.is_some() && !self.makes_thumbs {
            self.make_thumbs();
        }
        if self.state.is_open(Panel::System) {
            self.last_read = None;
        }
        self.schedule();
    }

    fn make_thumbs(&mut self) {
        let has_all = self
            .state
            .papers
            .as_ref()
            .is_none_or(|papers| papers.papers.iter().all(|paper| paper.thumb().exists()));
        let Ok(program) = process::own_program() else {
            return;
        };
        if has_all {
            return;
        }
        let child = Command::new("nice")
            .arg(program)
            .arg("thumbnails")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else { return };
        let (Some(output), heard) = (child.stdout.take(), self.heard.clone()) else {
            return;
        };
        self.makes_thumbs = true;
        if let Some(papers) = &mut self.state.papers {
            papers.waits = 1;
        }
        let reading = std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    let _ = heard.send(Heard::Thumb(line.into()));
                }
                let _ = child.wait();
                let _ = heard.send(Heard::Thumbs);
            });
        if reading.is_err() {
            self.makes_thumbs = false;
        }
    }

    fn wait_for_idle(&mut self) {
        self.dim(false);
        self.turn_off(false);
        for old in self.waiting.drain(..) {
            old.destroy();
        }
        let (Some(notifier), Some(seat)) = (&self.notifier, self.seats.seats().next()) else {
            return;
        };
        let config = &self.state.config;
        let times = [
            (Rest::Dim, config.screens.dim_minutes),
            (Rest::Lock, config.lock.minutes),
            (Rest::Off, config.screens.off_minutes),
            (Rest::Sleep, config.sleep.minutes),
        ];
        for (rest, minutes) in times.into_iter().filter(|(_, minutes)| *minutes > 0) {
            let time = minutes * 60_000;
            let idle = notifier.get_idle_notification(time, &seat, &self.queue, Idle(rest));
            self.waiting.push(idle);
        }
    }

    fn rest(&mut self, rest: Rest, is_idle: bool) {
        match rest {
            Rest::Dim => self.dim(is_idle),
            Rest::Off => self.turn_off(is_idle),
            Rest::Lock if is_idle && !desktop::is_locked() => {
                self.hear(Heard::Event(Event::Lock));
            }
            Rest::Sleep if is_idle && self.state.may_sleep() => {
                self.state
                    .handle(Message::Session(Session::Sleep), None, None);
            }
            Rest::Lock | Rest::Sleep => {}
        }
    }

    fn dim(&mut self, is_dim: bool) {
        if self.state.is_dim == is_dim {
            return;
        }
        if is_dim && let Err(error) = desktop::shade_the_lock(SHADE) {
            eprintln!("zestshell: the lock screen is not dimmed: {error}");
        }
        self.state.is_dim = is_dim;
        self.is_stale = true;
    }

    fn turn_off(&mut self, is_off: bool) {
        if self.is_off == is_off {
            return;
        }
        match desktop::turn_screens(!is_off) {
            Ok(()) => self.is_off = is_off,
            Err(error) => self.state.problem(error),
        }
        self.is_stale = true;
    }

    fn keep_awake(&mut self) {
        if !self.state.stays_awake() {
            if let Some(old) = self.inhibitor.take() {
                old.destroy();
            }
        } else if self.inhibitor.is_none()
            && let Some(idle) = &self.idle
            && let Some(bar) = self
                .windows
                .iter()
                .find(|window| matches!(window.place, Place::Bar(_)))
        {
            self.inhibitor = Some(idle.create_inhibitor(bar.surface(), &self.queue, Plain));
        }
    }

    fn light_up(&mut self) {
        let Some(manager) = &self.gammas else {
            return;
        };
        let mut is_fading = false;
        for (name, output, ..) in self.monitors() {
            let lamp = self.lamps.entry(name.clone()).or_default();
            let goal = self.state.shade(&name);
            if lamp.has_failed {
                continue;
            }
            if lamp.shown == goal {
                if goal.is_plain() {
                    lamp.put_out();
                }
                continue;
            }
            if lamp.control.is_none() {
                let control = manager.get_gamma_control(&output, &self.queue, Gamma(name.clone()));
                lamp.control = Some(control);
            }
            is_fading |= lamp.size > 1;
        }
        if is_fading && !self.is_fading {
            let timer = Timer::from_duration(FADE);
            let added = self.handle.insert_source(timer, |_, (), shell| {
                shell.fade();
                TimeoutAction::Drop
            });
            self.is_fading = added.is_ok();
        }
    }

    fn fade(&mut self) {
        self.is_fading = false;
        for (name, lamp) in &mut self.lamps {
            let goal = self.state.shade(name);
            if !lamp.has_failed && lamp.shown != goal {
                lamp.show(lamp.shown.towards(goal, FADE_STEP));
            }
        }
        self.light_up();
    }

    fn follow_lights(&mut self) {
        let names: Vec<String> = self.monitors().into_iter().map(|(name, ..)| name).collect();
        self.lamps.retain(|name, lamp| {
            let stays = names.contains(name) && !lamp.has_failed;
            if !stays {
                lamp.put_out();
            }
            stays
        });
        let is_hdr = names.iter().map(|name| self.state.is_hdr(name)).collect();
        if names != self.lit || is_hdr != self.lit_with_hdr {
            self.state.look_for_lights(names.clone());
            self.lit = names;
            self.lit_with_hdr = is_hdr;
        }
    }

    fn monitors(&self) -> Vec<(String, WlOutput, (i32, i32), f32)> {
        self.outputs
            .outputs()
            .filter_map(|output| {
                let info = self.outputs.info(&output)?;
                let size = info.logical_size?;
                Some((info.name?, output, size, info.scale_factor.max(1) as f32))
            })
            .collect()
    }

    fn wanted(&self) -> Vec<Place> {
        let state = &self.state;
        let names: Vec<String> = self.monitors().into_iter().map(|(name, ..)| name).collect();
        let is_there = |name: &String| names.contains(name);
        let mut wanted: Vec<Place> = names
            .iter()
            .filter(|name| state.config.bar.is_on(name))
            .map(|name| Place::Bar(name.clone()))
            .collect();
        let main = state
            .desktop
            .focused()
            .map(|monitor| monitor.name.clone())
            .filter(is_there)
            .or_else(|| names.first().cloned());
        if state.popup.is_some() || self.bar_has_keys() {
            wanted.extend(names.iter().cloned().map(Place::Catcher));
        }
        if let Some(popup) = &state.popup {
            let monitor = Some(popup.monitor.clone())
                .filter(is_there)
                .or_else(|| main.clone());
            wanted.extend(
                monitor.map(|monitor| Place::Popup(popup.panel, monitor, popup.x, popup.id)),
            );
        }
        if let Some(dialog) = state.dialog() {
            let present = self.windows.iter().find_map(|window| match &window.place {
                Place::Dialog(_, name) => Some(name.clone()),
                _ => None,
            });
            let monitor = present.filter(is_there).or_else(|| main.clone());
            let others = names
                .iter()
                .filter(|name| state.asks_everywhere() && monitor.as_ref() != Some(*name));
            let all = monitor.iter().chain(others).cloned();
            wanted.extend(all.map(|monitor| Place::Dialog(dialog, monitor)));
        }
        if !state.notes.toasts.is_empty() {
            let present = self.windows.iter().find_map(|window| match &window.place {
                Place::Toasts(name) => Some(name.clone()),
                _ => None,
            });
            let monitor = state.config.notifications.monitor.clone().filter(is_there);
            wanted.extend(
                monitor
                    .or(present)
                    .or_else(|| main.clone())
                    .map(Place::Toasts),
            );
        }
        if let Some(osd) = &state.osd {
            let own = osd.monitor.clone().filter(is_there);
            let present = self.windows.iter().find_map(|window| match &window.place {
                Place::Osd(name) => Some(name.clone()),
                _ => None,
            });
            wanted.extend(own.or(present).or_else(|| main.clone()).map(Place::Osd));
        }
        if state.names.is_some() {
            wanted.extend(names.iter().cloned().map(Place::Name));
        }
        if let Some(tip) = &state.tip {
            wanted.push(Place::Tip(tip.monitor.clone(), tip.x));
        }
        if state.is_dim {
            wanted.extend(names.iter().cloned().map(Place::Shade));
        }
        wanted
    }

    fn sync(&mut self) {
        let wanted = self.wanted();
        let mut at = 0;
        let mut closed = false;
        while at < self.windows.len() {
            if wanted.contains(&self.windows[at].place) {
                at += 1;
            } else {
                let window = self.windows.remove(at);
                closed |= matches!(
                    window.place,
                    Place::Popup(..) | Place::Dialog(..) | Place::Toasts(_)
                );
                if matches!(window.place, Place::Bar(_))
                    && let Some(old) = self.inhibitor.take()
                {
                    old.destroy();
                }
                window.destroy();
            }
        }
        if closed {
            self.state.notes.is_held = false;
            self.fonts.forget_images();
            memory::trim();
        }
        for place in wanted {
            if !self.windows.iter().any(|window| window.place == place) {
                self.add(place);
            }
        }
    }

    fn add(&mut self, place: Place) {
        let monitor = place.monitor();
        let Some((_, output, room, scale)) = self
            .monitors()
            .into_iter()
            .find(|(name, ..)| name == monitor)
        else {
            return;
        };
        let (layer, name) = match &place {
            Place::Bar(_) => (Layer::Top, "zestshell-bar"),
            Place::Catcher(_) => (Layer::Overlay, "zestshell-catcher"),
            Place::Shade(_) => (Layer::Overlay, SHADE),
            Place::Popup(..) => (Layer::Overlay, "zestshell-popup"),
            Place::Dialog(..) => (Layer::Overlay, "zestshell-dialog"),
            Place::Toasts(_) => (Layer::Overlay, "zestshell-notifications"),
            Place::Osd(_) => (Layer::Overlay, "zestshell-osd"),
            Place::Name(_) => (Layer::Overlay, "zestshell-name"),
            Place::Tip(..) => (Layer::Overlay, "zestshell-tip"),
        };
        let surface = self.compositor.create_surface(&self.queue);
        let viewport = self.viewporter.get_viewport(&surface, &self.queue, Plain);
        let fraction = self.fractions.as_ref().map(|fractions| {
            fractions.get_fractional_scale(&surface, &self.queue, Scaled(surface.clone()))
        });
        let effect = (!place.is_whole())
            .then(|| {
                self.effects
                    .get_background_effect(&surface, &self.queue)
                    .ok()
            })
            .flatten();
        let layer = self.layers.create_layer_surface(
            &self.queue,
            surface,
            layer,
            Some(name),
            Some(&output),
        );
        let bar = &self.state.config.bar;
        let (edge, thickness) = (bar.place, bar.thickness());
        let bar_spill = bar.dress(&self.state.look).spill() as u32;
        let toast = self.state.config.notifications.place;
        let apart = self.apart();
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        match &place {
            Place::Bar(_) => {
                let upright = Anchor::TOP | Anchor::BOTTOM;
                let flat = Anchor::LEFT | Anchor::RIGHT;
                if edge.is_upright() {
                    layer.set_anchor(side_of(edge) | upright);
                    layer.set_size(thickness + bar_spill, 0);
                } else {
                    layer.set_anchor(side_of(edge) | flat);
                    layer.set_size(0, thickness + bar_spill);
                }
                layer.set_exclusive_zone(thickness as i32);
                layer.commit();
            }
            Place::Catcher(_) | Place::Shade(_) => {
                if matches!(place, Place::Shade(_)) {
                    layer.set_exclusive_zone(-1);
                }
                layer.set_anchor(Anchor::all());
                layer.set_size(0, 0);
                layer.commit();
            }
            Place::Popup(panel, _, x, _) => {
                let is_modal = panel.is_modal();
                layer.set_anchor(match (panel, x) {
                    _ if is_modal => Anchor::empty(),
                    (_, Some(_)) => side_of(edge) | start_of(edge),
                    (_, None) => side_of(edge) | end_of(edge),
                });
                layer.set_keyboard_interactivity(if is_modal {
                    KeyboardInteractivity::Exclusive
                } else {
                    KeyboardInteractivity::OnDemand
                });
            }
            Place::Dialog(dialog, _) => {
                layer.set_anchor(if *dialog == Dialog::Join {
                    Anchor::TOP
                } else {
                    Anchor::empty()
                });
                let has_one = self
                    .windows
                    .iter()
                    .any(|window| matches!(window.place, Place::Dialog(..)));
                layer.set_keyboard_interactivity(if has_one {
                    KeyboardInteractivity::OnDemand
                } else {
                    KeyboardInteractivity::Exclusive
                });
            }
            Place::Toasts(_) => layer.set_anchor(anchor_of(toast)),
            Place::Osd(_) => layer.set_anchor(Anchor::BOTTOM),
            Place::Name(_) => layer.set_anchor(Anchor::empty()),
            Place::Tip(..) => layer.set_anchor(side_of(edge) | start_of(edge)),
        }
        let look = &self.state.look;
        let mut board = Board::default();
        board.rim(look.text, look.background);
        self.windows.push(Window {
            place,
            layer,
            viewport,
            fraction,
            effect,
            board,
            pool: None,
            scale,
            room,
            size: (0, 0),
            is_configured: false,
            waits: false,
            turned: 0.0,
            fling: Fling::default(),
            aside: apart,
            is_resized: false,
        });
    }

    fn apart(&self) -> i32 {
        let dress = self.state.config.notifications.dress(&self.state.look);
        (EDGE - dress.spill() as i32).max(0)
    }

    fn fit(&mut self, at: usize) {
        let apart = self.apart();
        let toast = self.state.config.notifications.place;
        let window = &mut self.windows[at];
        let is_fixed = matches!(window.place, Place::Bar(_)) || window.place.is_whole();
        if is_fixed || !window.board.is_dirty() {
            return;
        }
        let bar = &self.state.config.bar;
        let (edge, thickness) = (bar.place, bar.thickness() as i32);
        let (width, height) = window.room;
        let (aside, above) = if edge.is_upright() {
            (thickness, 0)
        } else {
            (0, thickness)
        };
        let room = Size::new(
            (width - aside - 2 * EDGE).max(1) as f32,
            (height - above - 2 * EDGE).max(1) as f32,
        );
        let size = window.board.size(room, &mut self.fonts, window.scale);
        let size = (size.width as u32, size.height as u32);
        if size == window.size || size.0 == 0 || size.1 == 0 {
            return;
        }
        let along = |at: i32| {
            let (long, whole) = if edge.is_upright() {
                (size.1 as i32, height)
            } else {
                (size.0 as i32, width)
            };
            (at - long / 2).clamp(EDGE, (whole - long - EDGE).max(EDGE))
        };
        let margins = |apart: i32, at: i32| match edge {
            Edge::Top => (apart, EDGE, 0, at),
            Edge::Bottom => (0, EDGE, apart, at),
            Edge::Left => (at, 0, EDGE, apart),
            Edge::Right => (at, apart, EDGE, 0),
        };
        let layer = &window.layer;
        match &window.place {
            Place::Popup(panel, ..) if panel.is_modal() => {}
            Place::Popup(_, _, at, _) => {
                let (top, right, bottom, left) = margins(EDGE, at.map_or(EDGE, along));
                layer.set_margin(top, right, bottom, left);
            }
            Place::Toasts(_) => {
                let (top, right, bottom, left) = margins_of(toast, apart, window.aside);
                layer.set_margin(top, right, bottom, left);
            }
            Place::Osd(_) => layer.set_margin(0, 0, OSD_ABOVE, 0),
            Place::Tip(_, at) => {
                let (top, right, bottom, left) = margins(EDGE - 2, along(*at));
                layer.set_margin(top, right, bottom, left);
            }
            Place::Dialog(Dialog::Join, _) => {
                let top = (height - above - crate::view::TALLEST as i32) / 2;
                layer.set_margin(top.max(EDGE), 0, 0, 0);
            }
            Place::Bar(_)
            | Place::Catcher(_)
            | Place::Shade(_)
            | Place::Name(_)
            | Place::Dialog(..) => {}
        }
        layer.set_size(size.0, size.1);
        layer.commit();
        window.size = size;
        window.is_configured = false;
        window.is_resized = true;
    }

    fn move_toasts(&mut self) {
        let Some(at) = self
            .windows
            .iter()
            .position(|window| matches!(window.place, Place::Toasts(_)))
        else {
            return;
        };
        let toasts = &self.windows[at];
        let bar = &self.state.config.bar;
        let (edge, thickness) = (bar.place, bar.thickness() as i32);
        let apart = self.apart();
        let corner = self.state.config.notifications.place;
        let own = access::corner(toasts, bar, (corner, apart));
        let (width, tall) = (toasts.size.0 as i32, toasts.size.1 as i32);
        let taken = |side: Edge| if edge == side { thickness } else { 0 };
        let (from, to) = (taken(Edge::Left), toasts.room.0 - taken(Edge::Right));
        let covered = self.windows.iter().find_map(|window| {
            let Place::Popup(panel, monitor, at, _) = &window.place else {
                return None;
            };
            if panel.is_modal() {
                return None;
            }
            let (wide, high) = (window.size.0 as i32, window.size.1 as i32);
            let (whole, long) = if edge.is_upright() {
                (window.room.1, high)
            } else {
                (window.room.0, wide)
            };
            let from = at.map_or(whole - EDGE - long, |at| {
                (at - long / 2).clamp(EDGE, (whole - long - EDGE).max(EDGE))
            });
            let (left, top) = match edge {
                Edge::Top => (from, thickness + EDGE),
                Edge::Bottom => (from, window.room.1 - thickness - EDGE - high),
                Edge::Left => (thickness + EDGE, from),
                Edge::Right => (window.room.0 - thickness - EDGE - wide, from),
            };
            let is_beside = if corner.is_left() {
                left < from + apart + width
            } else {
                corner.is_right() && left + wide > to - apart - width
            };
            let is_under = monitor == toasts.place.monitor()
                && is_beside
                && top < own.1 + tall
                && top + high > own.1;
            let aside = if corner.is_left() {
                left + wide - from
            } else {
                to - left
            };
            is_under.then_some(aside + apart)
        });
        let aside = covered
            .filter(|aside| aside + width + apart <= to - from)
            .unwrap_or(apart);
        let toasts = &mut self.windows[at];
        if toasts.aside != aside {
            toasts.aside = aside;
            let (top, right, bottom, left) = margins_of(corner, apart, aside);
            toasts.layer.set_margin(top, right, bottom, left);
            toasts.layer.commit();
        }
    }

    fn draw(&mut self, at: usize) {
        let window = &mut self.windows[at];
        let is_whole = window.place.is_whole();
        let (size, scale) = if is_whole {
            (DOT, 1.0)
        } else {
            let size = Size::new(window.size.0 as f32, window.size.1 as f32);
            (size, window.scale)
        };
        let pixels = |side: f32| ((side * scale).round() as i32).max(1);
        let (width, height) = (pixels(size.width), pixels(size.height));
        let format = if self.shm.formats().contains(&Format::Abgr8888) {
            Format::Abgr8888
        } else {
            Format::Argb8888
        };
        if window.pool.is_none() {
            let bytes = width as usize * height as usize * 4;
            window.pool = SlotPool::new(bytes, &self.shm).ok();
        }
        let Some(pool) = &mut window.pool else {
            return;
        };
        let Ok((buffer, data)) = pool.create_buffer(width, height, width * 4, format) else {
            eprintln!("zestshell: there is no memory for a window");
            return;
        };
        let animations = self.state.config.animations;
        let now = (animations != Animations::Off).then(Instant::now);
        window.board.animate(now);
        if let Some(mut canvas) = Canvas::new(data, width as u32, height as u32, scale) {
            let ink = self.state.look.muted.fade(0.45);
            window.board.draw(&mut canvas, size, &mut self.fonts, ink);
        }
        if format == Format::Argb8888 {
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        let surface = window.layer.wl_surface();
        if let Ok(region) = Region::new(&self.compositor) {
            for (rect, radius) in window.board.glass() {
                add_rounded(&region, rect, radius);
            }
            if let Some(effect) = &window.effect {
                effect.set_blur_region(Some(region.wl_region()));
            }
            match window.place {
                Place::Bar(_) => {
                    let bar = &self.state.config.bar;
                    let spill = bar.dress(&self.state.look).spill() as i32;
                    let (wide, high) = (window.size.0 as i32, window.size.1 as i32);
                    if let Ok(own) = Region::new(&self.compositor) {
                        match bar.place {
                            Edge::Top => own.add(0, 0, wide, high - spill),
                            Edge::Bottom => own.add(0, spill, wide, high - spill),
                            Edge::Left => own.add(0, 0, wide - spill, high),
                            Edge::Right => own.add(spill, 0, wide - spill, high),
                        }
                        surface.set_input_region(Some(own.wl_region()));
                    }
                }
                Place::Toasts(_) => {
                    if let Ok(own) = Region::new(&self.compositor) {
                        for (rect, radius) in window.board.panes() {
                            add_rounded(&own, rect, radius);
                        }
                        surface.set_input_region(Some(own.wl_region()));
                    }
                }
                Place::Osd(_) | Place::Name(_) | Place::Tip(..) | Place::Shade(_) => {
                    if let Ok(nothing) = Region::new(&self.compositor) {
                        surface.set_input_region(Some(nothing.wl_region()));
                    }
                }
                _ => {}
            }
        }
        window
            .viewport
            .set_destination(window.size.0.max(1) as i32, window.size.1.max(1) as i32);
        surface.damage_buffer(0, 0, width, height);
        if !is_whole {
            surface.frame(&self.queue, FrameCallbackData(surface.clone()));
            window.waits = true;
        }
        if buffer.attach_to(surface).is_ok() {
            window.layer.commit();
        }
    }

    fn use_scale(&mut self, surface: &WlSurface, scale: f32) {
        if let Some(window) = self
            .windows
            .iter_mut()
            .find(|window| window.surface() == surface)
            && window.scale != scale
        {
            window.scale = scale;
            window.board.soil();
        }
        self.state.scale = self
            .windows
            .iter()
            .map(|window| window.scale)
            .fold(1.0, f32::max);
        self.is_stale = true;
    }

    fn dismiss(&mut self) {
        let Some(monitor) = self.dismissed.take() else {
            return;
        };
        if self.monitors().iter().any(|(name, ..)| *name == monitor) {
            self.state.decide(false);
        }
    }

    fn refresh(&mut self) {
        self.dismiss();
        let mut is_new = self.is_stale;
        while std::mem::take(&mut self.is_stale) {
            self.sync();
            self.keep_awake();
            self.light_up();
            for at in 0..self.windows.len() {
                let tree = view::build(&self.state, &self.windows[at].place);
                self.windows[at].board.show(tree);
            }
            self.share_keys();
        }
        for at in 0..self.windows.len() {
            self.fit(at);
            let window = &self.windows[at];
            is_new |= window.board.is_dirty();
            if window.is_configured && !window.waits && window.board.is_dirty() {
                self.draw(at);
            }
        }
        self.move_toasts();
        self.follow_waves();
        self.draw_capture();
        self.tell_reader(is_new);
    }

    fn follow_waves(&mut self) {
        let is_all = self.state.config.animations == Animations::All;
        let waves = |window: &Window| window.board.is_waving() && !window.waits;
        if self.has_wave || !is_all || !self.windows.iter().any(waves) {
            return;
        }
        let timer = Timer::from_duration(WAVE);
        let added = self.handle.insert_source(timer, move |_, (), shell| {
            shell.has_wave = false;
            for window in shell.windows.iter_mut().filter(|window| waves(window)) {
                window.board.soil();
            }
            TimeoutAction::Drop
        });
        self.has_wave = added.is_ok();
    }
}

fn add_rounded(region: &Region, rect: Rect, radius: f32) {
    let (left, top) = (rect.x.round() as i32, rect.y.round() as i32);
    let (width, height) = (rect.width.round() as i32, rect.height.round() as i32);
    let radius = (radius.round() as i32)
        .min(width / 2)
        .min(height / 2)
        .max(0);
    region.add(left, top + radius, width, height - 2 * radius);
    for line in 0..radius {
        let up = (radius - line) as f32 - 0.5;
        let across = ((radius * radius) as f32 - up * up).max(0.0).sqrt();
        let inset = radius - across.floor() as i32;
        region.add(left + inset, top + line, width - 2 * inset, 1);
        region.add(left + inset, top + height - 1 - line, width - 2 * inset, 1);
    }
}

impl Shell {
    fn perform(&mut self, at: usize, told: Vec<Told<Message>>) {
        if told.is_empty() {
            return;
        }
        self.hide_tip();
        for told in told {
            let window = &self.windows[at];
            let is_bar = matches!(window.place, Place::Bar(_));
            let monitor = window.place.monitor().to_owned();
            match told {
                Told::Slide(message, part) => self.state.slide(&message, part),
                Told::Focus(message) => self.choose(at, &message),
                Told::Do(message) => {
                    let is_upright = self.state.config.bar.place.is_upright();
                    let along = |x: f32, y: f32| if is_upright { y } else { x } as i32;
                    let at = window
                        .board
                        .place_of(&message)
                        .or_else(|| window.board.focus_place())
                        .map(|rect| along(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0))
                        .or(window.board.pointer().map(|(x, y)| along(x, y)))
                        .filter(|_| is_bar);
                    self.state.handle(message, Some(&monitor), at);
                }
            }
        }
        self.after_message();
    }

    fn hide_tip(&mut self) {
        if let Some(timer) = self.tip_timer.take() {
            self.handle.remove(timer);
        }
        self.is_stale |= self.state.tip.take().is_some();
        self.tip_for = None;
    }

    fn watch_tip(&mut self, at: usize) {
        let window = &self.windows[at];
        if !matches!(window.place, Place::Bar(_)) || self.state.popup.is_some() {
            return;
        }
        let is_upright = self.state.config.bar.place.is_upright();
        let found = window.board.tip().map(|(text, rect)| {
            let at = if is_upright {
                rect.y + rect.height / 2.0
            } else {
                rect.x + rect.width / 2.0
            };
            (text.to_owned(), at as i32)
        });
        if found == self.tip_for {
            return;
        }
        let monitor = window.place.monitor().to_owned();
        self.hide_tip();
        self.tip_for.clone_from(&found);
        let Some((text, x)) = found else { return };
        let tip = Tip { text, monitor, x };
        let timer = Timer::from_duration(TIP_AFTER);
        self.tip_timer = self
            .handle
            .insert_source(timer, move |_, (), shell| {
                shell.state.tip = Some(tip.clone());
                shell.tip_timer = None;
                shell.is_stale = true;
                TimeoutAction::Drop
            })
            .ok();
    }

    fn at_surface(&self, surface: &WlSurface) -> Option<usize> {
        self.windows
            .iter()
            .position(|window| window.surface() == surface)
    }

    fn point(&mut self, connection: &Connection, at: usize, x: f64, y: f64) {
        self.windows[at].is_resized = false;
        let told = self.windows[at].board.point(x as f32, y as f32);
        let icon = if self.windows[at].board.is_on_button() {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        };
        if let Some(pointer) = &self.pointer {
            let _ = pointer.set_cursor(connection, icon);
        }
        self.perform(at, told);
        self.watch_tip(at);
    }
}

impl PointerHandler for Shell {
    fn pointer_frame(
        &mut self,
        connection: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        let button = |code: u32| match code {
            BTN_LEFT => Some(Button::Left),
            BTN_RIGHT => Some(Button::Right),
            BTN_MIDDLE => Some(Button::Middle),
            _ => None,
        };
        for event in events {
            if self.point_capture(connection, event) {
                continue;
            }
            let Some(at) = self.at_surface(&event.surface) else {
                continue;
            };
            let (x, y) = event.position;
            let is_toast = matches!(self.windows[at].place, Place::Toasts(_));
            match &event.kind {
                PointerEventKind::Enter { .. } => {
                    if is_toast {
                        self.state.notes.hold(true, Instant::now());
                    }
                    self.point(connection, at, x, y);
                }
                PointerEventKind::Motion { .. } => self.point(connection, at, x, y),
                PointerEventKind::Leave { .. } => {
                    self.windows[at].board.leave();
                    self.windows[at].turned = 0.0;
                    self.windows[at].fling.stop();
                    self.hide_tip();
                    if is_toast {
                        self.state.notes.hold(false, Instant::now());
                        self.schedule();
                    }
                    let window = &self.windows[at];
                    let is_popup = matches!(window.place, Place::Popup(..));
                    if is_popup && !window.is_resized && self.state.pointer_left() {
                        self.after_message();
                    }
                }
                PointerEventKind::Press { button: code, .. } => {
                    self.leave_bar();
                    self.windows[at].fling.stop();
                    let window = &self.windows[at];
                    let (width, height) = window.size;
                    let is_outside = matches!(window.place, Place::Popup(..))
                        && (x < 0.0 || y < 0.0 || x >= f64::from(width) || y >= f64::from(height));
                    if is_outside || matches!(window.place, Place::Catcher(_)) {
                        self.state.close();
                        self.after_message();
                    } else if let Some(button) = button(*code) {
                        let told = self.windows[at].board.press(button);
                        self.perform(at, told);
                    }
                }
                PointerEventKind::Release { button: code, .. } => {
                    if let Some(button) = button(*code) {
                        let told = self.windows[at].board.release(button);
                        self.perform(at, told);
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let now = Instant::now();
                    let is_finger = vertical.value120 == 0 && vertical.discrete == 0;
                    let window = &mut self.windows[at];
                    if is_finger && vertical.stop {
                        window.board.let_go(now);
                        window.turned = 0.0;
                        if window.fling.let_go(now) {
                            self.follow_flings();
                        }
                        continue;
                    }
                    if is_finger && window.board.scroll(vertical.absolute as f32, now) {
                        continue;
                    }
                    if is_finger && window.board.flings_steps() {
                        window.fling.moved(0.0, vertical.absolute as f32, now);
                    } else {
                        window.fling.stop();
                    }
                    let steps = if vertical.value120 != 0 {
                        f64::from(vertical.value120) / 120.0
                    } else if vertical.discrete != 0 {
                        f64::from(vertical.discrete)
                    } else {
                        vertical.absolute / WHEEL
                    };
                    self.turn(at, steps);
                }
            }
        }
    }
}

impl Shell {
    fn turn(&mut self, at: usize, steps: f64) {
        self.windows[at].turned += steps;
        let whole = self.windows[at].turned.trunc();
        self.windows[at].turned -= whole;
        for _ in 0..(whole.abs() as usize).min(8) {
            if at < self.windows.len() {
                let told = self.windows[at].board.wheel(whole.signum() as f32);
                self.perform(at, told);
            }
        }
    }

    fn follow_flings(&mut self) {
        if self.has_fling {
            return;
        }
        let timer = Timer::from_duration(FLING);
        let added = self.handle.insert_source(timer, |_, (), shell| {
            let now = Instant::now();
            for at in 0..shell.windows.len() {
                let Some(window) = shell.windows.get_mut(at) else {
                    break;
                };
                let step = window.fling.step(now);
                if !window.board.flings_steps() {
                    window.fling.stop();
                } else if let Some((_, by)) = step {
                    shell.turn(at, f64::from(by) / WHEEL);
                }
            }
            if shell.windows.iter().any(|window| window.fling.is_going()) {
                TimeoutAction::ToDuration(FLING)
            } else {
                shell.has_fling = false;
                TimeoutAction::Drop
            }
        });
        self.has_fling = added.is_ok();
    }
}

impl KeyboardHandler for Shell {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.enter_keys(surface);
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
    ) {
        self.leave_keys(surface);
        self.held = Held::default();
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, false);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, true);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.held = Held {
            ctrl: modifiers.ctrl,
            shift: modifiers.shift,
            alt: modifiers.alt || modifiers.logo,
        };
        if self.state.caps_lock != modifiers.caps_lock {
            self.state.caps_lock = modifiers.caps_lock;
            self.is_stale |= self.state.dialog().is_some();
        }
    }
}

impl SeatHandler for Shell {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {
        self.wait_for_idle();
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        queue: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            let surface = self.compositor.create_surface(queue);
            self.pointer = self
                .seats
                .get_pointer_with_theme::<_, ()>(
                    queue,
                    &seat,
                    self.shm.wl_shm(),
                    surface,
                    ThemeSpec::default(),
                )
                .ok();
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let repeats = Box::new(|shell: &mut Shell, _: &WlKeyboard, event: KeyEvent| {
                shell.key(&event, true);
            });
            self.keyboard = self
                .seats
                .get_keyboard_with_repeat(queue, &seat, None, self.handle.clone(), repeats)
                .ok();
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer {
            self.pointer = None;
        }
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {
        self.wait_for_idle();
    }
}

impl CompositorHandler for Shell {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        scale: i32,
    ) {
        if self.fractions.is_none() {
            self.use_scale(surface, scale as f32);
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if let Some(at) = self.at_surface(surface) {
            self.windows[at].waits = false;
        }
        self.capture_shown(surface);
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl LayerShellHandler for Shell {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.capture_closed(layer.wl_surface());
        if let Some(at) = self.at_surface(layer.wl_surface()) {
            let window = self.windows.remove(at);
            match &window.place {
                Place::Popup(..) => self.state.close(),
                Place::Dialog(_, monitor) => self.dismissed = Some(monitor.clone()),
                _ => {}
            }
            window.destroy();
        }
        self.is_stale = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.capture_configured(layer, &configure);
        let Some(at) = self.at_surface(layer.wl_surface()) else {
            return;
        };
        let window = &mut self.windows[at];
        let (width, height) = configure.new_size;
        let is_fixed = matches!(window.place, Place::Bar(_)) || window.place.is_whole();
        if is_fixed || (width > 0 && height > 0) {
            window.size = (width, height);
        }
        window.is_configured = true;
        window.waits = false;
        window.board.soil();
    }
}

impl Shell {
    fn outputs_changed(&mut self) {
        let monitors = self.monitors();
        for window in &mut self.windows {
            let known = monitors
                .iter()
                .find(|(name, ..)| name == window.place.monitor());
            if let Some((_, _, room, _)) = known
                && *room != window.room
            {
                window.room = *room;
                window.board.soil();
            }
        }
        self.follow_lights();
        self.is_stale = true;
    }
}

impl OutputHandler for Shell {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.outputs_changed();
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.outputs_changed();
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.outputs_changed();
    }
}

impl BackgroundEffectHandler for Shell {
    fn background_effect_state(&mut self) -> &mut BackgroundEffectState {
        &mut self.effects
    }

    fn update_capabilities(&mut self) {}
}

impl ShmHandler for Shell {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Shell {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(Shell);
delegate_dispatch2!(Shell);
