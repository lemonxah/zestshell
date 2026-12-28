use crate::config::{self, Config};
use crate::launcher::Mode;
use crate::look::Look;
use crate::message::{Message, Panel, Session};
use crate::remote::{self, Request};
use crate::services::{self, Event};
use crate::spaces::{self, Keep};
use crate::state::{Held, State, Tip};
use crate::system::Reader;
use crate::walls::{self, Recipe};
use crate::work;
use crate::view::{self, Place};
use crate::desktop;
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
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zestshell_common::watch::Watch;
use zestshell_common::{hyprland, memory, process, time};
use zestshell_hue::fonts::Face;
use zestshell_ui::{Board, Button, Canvas, Fonts, Rect, Size, Told};

const EDGE: i32 = 8;
const TIP_AFTER: Duration = Duration::from_millis(550);
const AGAIN: Duration = Duration::from_secs(2);
const WHEEL: f64 = 15.0;
const OSD_ABOVE: i32 = 90;
const DOT: Size = Size::new(1.0, 1.0);
const SHADE: &str = "zestshell-dim";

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
    aside: i32,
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
    tip_timer: Option<RegistrationToken>,
    tip_for: Option<(String, i32)>,
    timer: Option<(RegistrationToken, Instant)>,
    last_read: Option<Instant>,
    recipe: Recipe,
    heard: channel::Sender<Heard>,
    makes_thumbs: bool,
    failed: Option<String>,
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
    let connection = Connection::connect_to_env().map_err(text)?;
    let (globals, queue) = registry_queue_init::<Shell>(&connection).map_err(text)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Shell> = EventLoop::try_new().map_err(text)?;
    let theme = zestshell_hue::theme_file();
    let watch = Watch::new(&[file, theme.clone(), walls::file()]).map_err(text)?;
    let missing = |what: &str| format!("the compositor does not have {what}");
    let (tell, told) = channel::channel();
    let (heard, hearing) = channel::channel();
    let orders = services::start(tell, &config);
    let look = Look::load(&theme);
    let recipe = Recipe::of(&config);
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
        tip_timer: None,
        tip_for: None,
        timer: None,
        last_read: None,
        recipe,
        heard,
        makes_thumbs: false,
        failed: None,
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
    shell.follow_hyprland();
    shell.wait_for_idle();
    shell.tick();
    memory::trim();
    events.run(None, &mut shell, Shell::refresh).map_err(text)?;
    let _ = std::fs::remove_file(remote::path());
    shell.failed.map_or(Ok(()), Err)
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
                self.reader.forget();
                let recipe = Recipe::of(&config);
                if recipe != self.recipe && config.colours.from_wallpaper {
                    work::start(&["theme", "follow"]);
                }
                self.recipe = recipe;
                let old = &self.state.config;
                let waits =
                    config.lock.minutes != old.lock.minutes || config.screens != old.screens;
                self.state.use_config(config);
                if waits {
                    self.wait_for_idle();
                }
            }
            Err(error) => self.state.problem(error),
        }
        self.state.reload();
        self.is_stale = true;
        self.schedule();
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
        for (name, data) in events {
            let changed = self.state.desktop.hear(name, data);
            layout |= changed.layout;
            config |= changed.config;
            monitors |= changed.monitors;
        }
        if config {
            let click = self.state.desktop.click_to_focus;
            self.state.load_desktop(Keep::Numbers);
            if click && !self.state.desktop.click_to_focus {
                self.state.desktop.click_to_focus = desktop::set_click_to_focus(true).is_ok();
            }
        } else if layout {
            if let Err(error) = self.state.desktop.load() {
                eprintln!("zestshell: Hyprland: {error}");
            }
            let is_fixed = self.state.config.workspaces.per_screen > 0;
            if monitors && is_fixed && spaces::has_stranger(&self.state.desktop) {
                self.state.load_desktop(Keep::Screens);
            }
        }
        self.is_stale = true;
    }

    fn tick(&mut self) {
        let now = Instant::now();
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
        if seconds / step != self.state.now / step {
            self.is_stale = true;
        }
        self.state.now = seconds;
        self.is_stale |= self.state.osd.is_some()
            || self.state.confirm.is_some()
            || !self.state.notes.toasts.is_empty();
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
        if has_seconds { 1 } else { 60 }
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
                        self.watch_asker(watched, id);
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

    fn watch_asker(&mut self, asker: UnixStream, id: u32) {
        let source = Generic::new(asker, Interest::READ, Trigger::Level);
        let watched = self.handle.insert_source(source, move |_, _, shell| {
            shell.state.forget_confirm(id);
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
            ["launcher"] => Message::Launch(Mode::Apps),
            ["launcher", mode] => {
                Message::Launch(Mode::named(mode).ok_or(format!("{mode} is not known"))?)
            }
            ["wallpapers"] => Message::Toggle(Panel::Papers),
            ["control"] => Message::Toggle(Panel::Control),
            ["calendar"] => Message::Toggle(Panel::Calendar),
            ["notifications"] => Message::Toggle(Panel::Notes),
            ["system"] => Message::Toggle(Panel::System),
            ["power"] => Message::Toggle(Panel::Power),
            ["lock"] => Message::Session(Session::Lock),
            ["close"] => Message::Close,
            ["quiet"] => Message::Quiet,
            ["focus-mode"] => Message::ClickToFocus,
            ["keep-awake"] => Message::KeepAwake,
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
            ["problem", problem] => {
                let problem = problem.trim().trim_start_matches("zestshell: ");
                state.problem(problem.to_owned());
                self.schedule();
                return Ok(String::new());
            }
            ["caps-lock", is_on] => {
                let title = format!("Caps lock {is_on}");
                state.show_osd(zestshell_ui::Icon::ArrowBigUpDash, title, None);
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
        if std::mem::take(&mut self.state.shapes_changed) {
            self.keep_awake();
        }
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
            Rest::Lock => {}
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
        if let Some(old) = self.inhibitor.take() {
            old.destroy();
        }
        if self.state.is_awake
            && let Some(idle) = &self.idle
            && let Some(bar) = self
                .windows
                .iter()
                .find(|window| matches!(window.place, Place::Bar(_)))
        {
            self.inhibitor = Some(idle.create_inhibitor(bar.surface(), &self.queue, Plain));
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
        if let Some(popup) = &state.popup {
            wanted.extend(names.iter().cloned().map(Place::Catcher));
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
            wanted.extend(monitor.map(|monitor| Place::Dialog(dialog, monitor)));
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
        if state.osd.is_some() {
            let present = self.windows.iter().find_map(|window| match &window.place {
                Place::Osd(name) => Some(name.clone()),
                _ => None,
            });
            wanted.extend(present.or_else(|| main.clone()).map(Place::Osd));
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
                let was_bar = matches!(window.place, Place::Bar(_));
                window.destroy();
                if was_bar {
                    self.keep_awake();
                }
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
        let bar = self.state.config.bar.height;
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        match &place {
            Place::Bar(_) => {
                layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
                layer.set_size(0, bar);
                layer.set_exclusive_zone(bar as i32);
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
                let is_modal = matches!(panel, Panel::Launcher | Panel::Papers | Panel::Power);
                layer.set_anchor(match (panel, x) {
                    _ if is_modal => Anchor::empty(),
                    (_, Some(_)) => Anchor::TOP | Anchor::LEFT,
                    (Panel::System, None) => Anchor::TOP | Anchor::LEFT,
                    _ => Anchor::TOP | Anchor::RIGHT,
                });
                layer.set_keyboard_interactivity(if is_modal {
                    KeyboardInteractivity::Exclusive
                } else {
                    KeyboardInteractivity::OnDemand
                });
            }
            Place::Dialog(..) => {
                layer.set_anchor(Anchor::empty());
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            }
            Place::Toasts(_) => layer.set_anchor(Anchor::TOP | Anchor::RIGHT),
            Place::Osd(_) => layer.set_anchor(Anchor::BOTTOM),
            Place::Tip(..) => layer.set_anchor(Anchor::TOP | Anchor::LEFT),
        }
        self.windows.push(Window {
            place,
            layer,
            viewport,
            fraction,
            effect,
            board: Board::default(),
            pool: None,
            scale,
            room,
            size: (0, 0),
            is_configured: false,
            waits: false,
            turned: 0.0,
            aside: EDGE,
        });
    }

    fn fit(&mut self, at: usize) {
        let window = &mut self.windows[at];
        let is_fixed = matches!(window.place, Place::Bar(_)) || window.place.is_whole();
        if is_fixed || !window.board.is_dirty() {
            return;
        }
        let bar = self.state.config.bar.height as i32;
        let (width, height) = window.room;
        let room = Size::new(
            (width - 2 * EDGE).max(1) as f32,
            (height - bar - 2 * EDGE).max(1) as f32,
        );
        let size = window.board.size(room, &mut self.fonts, window.scale);
        let size = (size.width as u32, size.height as u32);
        if size == window.size || size.0 == 0 || size.1 == 0 {
            return;
        }
        let left = |x: i32| {
            let wide = size.0 as i32;
            (x - wide / 2).clamp(EDGE, (width - wide - EDGE).max(EDGE))
        };
        let layer = &window.layer;
        match &window.place {
            Place::Popup(Panel::Launcher | Panel::Papers | Panel::Power, ..) => {}
            Place::Popup(_, _, x, _) => {
                layer.set_margin(EDGE, EDGE, 0, x.map_or(EDGE, left));
            }
            Place::Toasts(_) => layer.set_margin(EDGE, window.aside, 0, 0),
            Place::Osd(_) => layer.set_margin(0, 0, OSD_ABOVE, 0),
            Place::Tip(_, x) => layer.set_margin(EDGE - 2, 0, 0, left(*x)),
            Place::Bar(_) | Place::Catcher(_) | Place::Shade(_) | Place::Dialog(..) => {}
        }
        layer.set_size(size.0, size.1);
        layer.commit();
        window.size = size;
        window.is_configured = false;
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
        let (room, width) = (toasts.room.0, toasts.size.0 as i32);
        let covered = self.windows.iter().find_map(|window| {
            let Place::Popup(panel, monitor, x, _) = &window.place else {
                return None;
            };
            let wide = window.size.0 as i32;
            let left = match (panel, x) {
                (Panel::Launcher | Panel::Papers | Panel::Power, _) => return None,
                (Panel::System, None) => EDGE,
                (_, None) => room - EDGE - wide,
                (_, Some(x)) => (x - wide / 2).clamp(EDGE, (room - wide - EDGE).max(EDGE)),
            };
            let is_under = monitor == toasts.place.monitor() && left + wide > room - EDGE - width;
            is_under.then_some(room - left + EDGE)
        });
        let aside = covered
            .filter(|aside| aside + width + EDGE <= room)
            .unwrap_or(EDGE);
        let toasts = &mut self.windows[at];
        if toasts.aside != aside {
            toasts.aside = aside;
            toasts.layer.set_margin(EDGE, aside, 0, 0);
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
                add_rounded(&region, *rect, *radius);
            }
            if let Some(effect) = &window.effect {
                effect.set_blur_region(Some(region.wl_region()));
            }
            match window.place {
                Place::Toasts(_) => surface.set_input_region(Some(region.wl_region())),
                Place::Osd(_) | Place::Tip(..) | Place::Shade(_) => {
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

    fn refresh(&mut self) {
        if std::mem::take(&mut self.is_stale) {
            self.sync();
            for at in 0..self.windows.len() {
                let tree = view::build(&self.state, &self.windows[at].place);
                self.windows[at].board.show(tree);
            }
        }
        for at in 0..self.windows.len() {
            self.fit(at);
            let window = &self.windows[at];
            if window.is_configured && !window.waits && window.board.is_dirty() {
                self.draw(at);
            }
        }
        self.move_toasts();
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
                Told::Do(message) => {
                    let x = window
                        .board
                        .place_of(&message)
                        .filter(|_| is_bar)
                        .map(|rect| (rect.x + rect.width / 2.0) as i32)
                        .or(window
                            .board
                            .pointer()
                            .filter(|_| is_bar)
                            .map(|(x, _)| x as i32));
                    self.state.handle(message, Some(&monitor), x);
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
        let found = window
            .board
            .tip()
            .map(|(text, rect)| (text.to_owned(), (rect.x + rect.width / 2.0) as i32));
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
                    self.hide_tip();
                    if is_toast {
                        self.state.notes.hold(false, Instant::now());
                        self.schedule();
                    }
                }
                PointerEventKind::Press { button: code, .. } => {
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
                    let steps = if vertical.value120 != 0 {
                        f64::from(vertical.value120) / 120.0
                    } else if vertical.discrete != 0 {
                        f64::from(vertical.discrete)
                    } else {
                        vertical.absolute / WHEEL
                    };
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
            }
        }
    }
}

impl KeyboardHandler for Shell {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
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
        self.key(&event);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event);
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
            self.is_stale |= self.state.login.is_some();
        }
    }
}

impl Shell {
    fn key(&mut self, event: &KeyEvent) {
        self.state
            .key(event.keysym, event.utf8.as_deref(), self.held);
        self.after_message();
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
                shell.key(&event);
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
        if let Some(at) = self.at_surface(layer.wl_surface()) {
            let window = self.windows.remove(at);
            if matches!(window.place, Place::Popup(..)) {
                self.state.close();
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
