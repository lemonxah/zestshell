use crate::config::Config;
use crate::covered::{Covered, Seen};
use crate::gl::{self, Canvas, Renderer, Shown};
use crate::headset;
use crate::scene::{Monitor, Picture, Plan, Sheet};
use crate::theme;
use crate::tiles::shared;
use smithay_client_toolkit::compositor::{
    CompositorHandler, CompositorState, FrameCallbackData, Region,
};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::channel::{self, Sender};
use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{
    EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction,
};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::wl_output::{Transform, WlOutput};
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::WlPointer;
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Proxy, QueueHandle};
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{
    CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zestshell_common::watch::Watch;
use zestshell_common::{memory, process};
use zestwall_engine::film::{Film, Playing};
use zestwall_engine::{Area, Effects, Tints};

pub const TAKE_OVER: &str = "--take-over";
const NAMESPACE: &str = "zestwall";
const FADE: Duration = Duration::from_millis(900);
const SETTLE: Duration = Duration::from_millis(150);
const HIDDEN: Duration = Duration::from_secs(1);
const TOGETHER: Duration = Duration::from_millis(3);
const GAME_CHECK: Duration = Duration::from_secs(5);
const USUAL_RATE: u32 = 60;

pub struct Plain;

impl<I: Proxy> Dispatch2<I, Desk> for Plain {
    fn event(&self, _: &mut Desk, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<Desk>) {}
}

enum Told {
    Film(u64),
    Headset(bool),
    Ready,
}

struct Pane {
    monitor: Monitor,
    layer: LayerSurface,
    viewport: WpViewport,
    sheet: Option<Sheet>,
    size: (u32, u32),
    canvas: Option<Canvas>,
    texture: Option<gl::Sheet>,
    film: Option<(usize, [f32; 4])>,
    shown: bool,
    dirty: bool,
    waits: Option<Instant>,
    due: Instant,
    covered: bool,
    resting: bool,
}

impl Pane {
    fn surface(&self) -> &WlSurface {
        self.layer.wl_surface()
    }

    fn is_still(&self) -> bool {
        self.covered || self.resting
    }

    fn is_seen(&self, now: Instant) -> bool {
        !self.is_still()
            && self
                .waits
                .is_none_or(|since| now.saturating_duration_since(since) < HIDDEN)
    }
}

struct Running {
    id: u64,
    film: Film,
    sheet: Option<gl::Sheet>,
    paused: bool,
}

struct Scene {
    panes: Vec<Pane>,
    films: Vec<Running>,
    effects: Option<Effects>,
    gas: Option<Area>,
    waves: Option<Area>,
    desk: Area,
    live: bool,
    advanced: Option<Instant>,
}

impl Scene {
    fn leader(&self, now: Instant) -> Option<usize> {
        let mut leader: Option<(usize, u32)> = None;
        for (at, pane) in self.panes.iter().enumerate() {
            let is_faster = leader.is_none_or(|(_, rate)| pane.monitor.rate > rate);
            if pane.canvas.is_some() && pane.is_seen(now) && is_faster {
                leader = Some((at, pane.monitor.rate));
            }
        }
        leader.map(|(at, _)| at)
    }
}

fn may_advance(since: Option<Duration>, leads: bool, turn: Duration) -> bool {
    let least = if leads { TOGETHER } else { turn * 3 / 2 };
    since.is_none_or(|since| since > least)
}

pub struct Desk {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    layers: LayerShell,
    shm: Shm,
    viewporter: WpViewporter,
    connection: Connection,
    queue: QueueHandle<Self>,
    handle: LoopHandle<'static, Self>,
    signal: LoopSignal,
    tell: Sender<Told>,
    pointer: Option<ThemedPointer>,
    file: PathBuf,
    config: Config,
    tints: Tints,
    lock: File,
    renderer: Option<Renderer>,
    no_graphics: bool,
    scene: Option<Scene>,
    next: Option<Scene>,
    old: Option<Scene>,
    settling: bool,
    timer: bool,
    covered: BTreeSet<String>,
    in_game: bool,
    in_vr: bool,
    resting: bool,
    follows_windows: bool,
    follows_headset: bool,
    checks_game: bool,
    announces: bool,
    leaving: bool,
    failed: Option<String>,
}

pub fn run(file: PathBuf, lock: File, takes_over: bool) -> Result<(), String> {
    fn text(error: impl std::fmt::Display) -> String {
        error.to_string()
    }
    let connection = Connection::connect_to_env().map_err(text)?;
    let (globals, queue) = registry_queue_init::<Desk>(&connection).map_err(text)?;
    let handle = queue.handle();
    let mut events: EventLoop<'static, Desk> = EventLoop::try_new().map_err(text)?;
    let watch = Watch::new(&[file.clone(), theme::file()]).map_err(text)?;
    let (tell, told) = channel::channel();
    let missing = |what: &str| format!("the compositor does not have {what}");
    let config = Config::load(&file).unwrap_or_else(|error| {
        eprintln!("zestwall: {error}");
        Config::default()
    });
    let mut desk = Desk {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        seats: SeatState::new(&globals, &handle),
        compositor: CompositorState::bind(&globals, &handle)
            .map_err(|_| missing("wl_compositor"))?,
        layers: LayerShell::bind(&globals, &handle).map_err(|_| missing("zwlr_layer_shell_v1"))?,
        shm: Shm::bind(&globals, &handle).map_err(|_| missing("wl_shm"))?,
        viewporter: globals
            .bind(&handle, 1..=1, Plain)
            .map_err(|_| missing("wp_viewporter"))?,
        connection: connection.clone(),
        queue: handle,
        handle: events.handle(),
        signal: events.get_signal(),
        tell,
        pointer: None,
        file,
        config,
        tints: theme::load(&theme::file()),
        lock,
        renderer: None,
        no_graphics: false,
        scene: None,
        next: None,
        old: None,
        settling: false,
        timer: false,
        covered: BTreeSet::new(),
        in_game: false,
        in_vr: false,
        resting: false,
        follows_windows: false,
        follows_headset: false,
        checks_game: false,
        announces: takes_over,
        leaving: false,
        failed: None,
    };
    let sources = events.handle();
    WaylandSource::new(connection, queue)
        .insert(sources.clone())
        .map_err(text)?;
    sources
        .insert_source(told, |event, (), desk| {
            if let channel::Event::Msg(told) = event {
                desk.hear(&told);
            }
        })
        .map_err(text)?;
    sources
        .insert_source(
            Generic::new(watch, Interest::READ, Mode::Level),
            |_, watch, desk| {
                if !watch.changed().is_empty() {
                    desk.reload();
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(text)?;
    desk.settle();
    events.run(None, &mut desk, |_| {}).map_err(text)?;
    desk.failed.map_or(Ok(()), Err)
}

impl Desk {
    fn monitors(&self) -> Vec<Monitor> {
        let mut monitors: Vec<Monitor> = self
            .outputs
            .outputs()
            .filter_map(|output| {
                let info = self.outputs.info(&output)?;
                let mode = info.modes.iter().find(|mode| mode.current)?;
                let (mut wide, mut high) = mode.dimensions;
                let turned = matches!(
                    info.transform,
                    Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
                );
                if turned {
                    std::mem::swap(&mut wide, &mut high);
                }
                let (x, y) = info.logical_position.unwrap_or(info.location);
                let (width, height) = info.logical_size.unwrap_or_else(|| {
                    let scale = info.scale_factor.max(1);
                    (wide / scale, high / scale)
                });
                if width < 1 || height < 1 || wide < 1 || high < 1 {
                    return None;
                }
                Some(Monitor {
                    name: info.name.clone().unwrap_or_default(),
                    area: Area::new(x as f32, y as f32, width as f32, height as f32),
                    pixels: (wide as u32, high as u32),
                    rate: match u32::try_from(mode.refresh_rate) {
                        Ok(rate) if rate > 0 => rate.div_ceil(1000),
                        _ => USUAL_RATE,
                    },
                    output: Some(output),
                })
            })
            .collect();
        monitors.sort_by(|one, other| one.name.cmp(&other.name));
        monitors
    }

    fn settle(&mut self) {
        if std::mem::replace(&mut self.settling, true) {
            return;
        }
        let timer = Timer::from_duration(SETTLE);
        let added = self.handle.insert_source(timer, |_, (), desk| {
            desk.settling = false;
            desk.arrange(false);
            TimeoutAction::Drop
        });
        if added.is_err() {
            self.settling = false;
        }
    }

    fn repaint(&mut self) {
        self.tints = theme::load(&theme::file());
        for scene in [&mut self.scene, &mut self.next].into_iter().flatten() {
            if let Some(effects) = &mut scene.effects {
                effects.paint(self.tints);
            }
        }
    }

    fn reload(&mut self) {
        self.repaint();
        match Config::load(&self.file) {
            Ok(config) if config != self.config => {
                self.config = config;
                self.arrange(true);
            }
            Ok(_) => {}
            Err(error) => eprintln!("zestwall: {error}"),
        }
    }

    fn arrange(&mut self, forced: bool) {
        if self.leaving {
            return;
        }
        let monitors = self.monitors();
        let shown = self.next.as_ref().or(self.scene.as_ref());
        let same = shown.is_some_and(|scene| {
            scene.panes.len() == monitors.len()
                && scene
                    .panes
                    .iter()
                    .zip(&monitors)
                    .all(|(pane, monitor)| pane.monitor == *monitor)
        });
        if monitors.is_empty() || (same && !forced) {
            return;
        }
        let plan = Plan::new(&self.config, &monitors, self.no_graphics);
        for problem in &plan.problems {
            eprintln!("zestwall: {problem}");
        }
        let live = !self.no_graphics && (!plan.reels.is_empty() || self.config.effects.is_active());
        if !live && self.renderer.is_some() && self.hand_over() {
            return;
        }
        let scene = self.build(plan, monitors, live);
        if let Some(dropped) = self.next.replace(scene) {
            self.discard(dropped, false);
        }
        if self.follows_windows {
            self.look_for_windows();
        } else if live && (self.config.pause_when_covered || self.config.pause_in_games) {
            self.follow_windows();
        }
        if live && self.config.pause_in_vr {
            self.follow_headset();
        }
        self.rest(self.covered.clone());
        memory::trim();
    }

    fn build(&mut self, plan: Plan, monitors: Vec<Monitor>, live: bool) -> Scene {
        let settings = self.config.effects.checked();
        let effects = (live && settings.is_active()).then(|| {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |since| since.as_millis() as u64);
            let mut effects = Effects::new(settings, plan.desk.size(), seed);
            effects.paint(self.tints);
            effects
        });
        let fastest = monitors.iter().map(|monitor| monitor.rate).max();
        let playing = Playing {
            fastest: self.config.frame_rate.min(fastest.unwrap_or(USUAL_RATE)),
            threads: 2,
            soft: false,
            needs_box: false,
        };
        let mut films = Vec::new();
        for (reel, cover) in &plan.reels {
            let (tell, id) = (self.tell.clone(), reel.id);
            let film = Film::play(reel, *cover, playing, move || {
                let _ = tell.send(Told::Film(id));
            });
            match film {
                Ok(film) => films.push(Running {
                    id,
                    film,
                    sheet: None,
                    paused: false,
                }),
                Err(error) => {
                    eprintln!("zestwall: a background does not move: {error}");
                }
            }
        }
        let panes = plan
            .sheets
            .into_iter()
            .zip(monitors)
            .map(|(sheet, monitor)| self.pane(sheet, monitor, live && settings.is_active()))
            .collect();
        Scene {
            panes,
            films,
            effects,
            gas: None,
            waves: None,
            desk: plan.desk,
            live,
            advanced: None,
        }
    }

    fn pane(&self, sheet: Sheet, monitor: Monitor, hears: bool) -> Pane {
        let surface = self.compositor.create_surface(&self.queue);
        let viewport = self.viewporter.get_viewport(&surface, &self.queue, Plain);
        if let Ok(region) = Region::new(&self.compositor) {
            surface.set_opaque_region(None);
            if !hears {
                surface.set_input_region(Some(region.wl_region()));
            }
        }
        let layer = self.layers.create_layer_surface(
            &self.queue,
            surface,
            Layer::Background,
            Some(NAMESPACE),
            monitor.output.as_ref(),
        );
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        let film = match &sheet {
            Sheet::Film { reel, part } => Some((*reel, *part)),
            Sheet::Picture(_) => None,
        };
        Pane {
            covered: self.covered.contains(&monitor.name),
            resting: self.resting,
            monitor,
            layer,
            viewport,
            sheet: Some(sheet),
            size: (0, 0),
            canvas: None,
            texture: None,
            film,
            shown: false,
            dirty: true,
            waits: None,
            due: Instant::now(),
        }
    }

    fn clear(&self, pane: &Pane) -> Result<(), String> {
        let mut pool = SlotPool::new(4, &self.shm).map_err(|error| error.to_string())?;
        let (buffer, canvas) = pool
            .create_buffer(1, 1, 4, Format::Argb8888)
            .map_err(|error| error.to_string())?;
        canvas.fill(0);
        let surface = pane.surface();
        buffer
            .attach_to(surface)
            .map_err(|error| error.to_string())?;
        surface.damage_buffer(0, 0, 1, 1);
        surface.commit();
        Ok(())
    }

    fn discard(&mut self, scene: Scene, at_once: bool) {
        for mut pane in scene.panes {
            if let Some(renderer) = &mut self.renderer {
                if let Some(canvas) = pane.canvas.take() {
                    renderer.remove(canvas);
                }
                if let Some(texture) = pane.texture.take() {
                    renderer.forget(texture);
                }
            }
            if at_once
                && pane.shown
                && let Err(error) = self.clear(&pane)
            {
                eprintln!("zestwall: the old background is not cleared: {error}");
            }
            pane.viewport.destroy();
        }
        if let Some(renderer) = &mut self.renderer {
            for sheet in scene.films.into_iter().filter_map(|film| film.sheet) {
                renderer.forget(sheet);
            }
        }
        memory::trim();
    }

    fn hand_over(&mut self) -> bool {
        let started = self
            .lock
            .try_clone()
            .and_then(|lock| Ok((process::own_program()?, lock)))
            .and_then(|(program, lock)| {
                Command::new(program)
                    .arg(TAKE_OVER)
                    .stdin(Stdio::from(lock))
                    .stdout(Stdio::piped())
                    .spawn()
            });
        match started {
            Ok(mut child) => {
                self.leaving = true;
                let tell = self.tell.clone();
                let output = child.stdout.take();
                std::thread::spawn(move || {
                    let mut byte = [0];
                    if output.is_some_and(|mut output| output.read_exact(&mut byte).is_ok()) {
                        std::thread::sleep(FADE);
                    }
                    let _ = tell.send(Told::Ready);
                });
                true
            }
            Err(error) => {
                eprintln!("zestwall: the graphics driver stays loaded: {error}");
                false
            }
        }
    }

    fn follow_windows(&mut self) {
        let Ok(events) = Covered::new() else {
            return;
        };
        let Ok(stream) = events.stream.try_clone() else {
            return;
        };
        self.follows_windows = true;
        let mut events = events;
        let source = Generic::new(stream, Interest::READ, Mode::Level);
        let added = self
            .handle
            .insert_source(source, move |_, _, desk| match events.changed() {
                Ok(true) => {
                    desk.look_for_windows();
                    Ok(PostAction::Continue)
                }
                Ok(false) => Ok(PostAction::Continue),
                Err(_) => Ok(PostAction::Remove),
            });
        if added.is_ok() {
            self.look_for_windows();
        }
    }

    fn look_for_windows(&mut self) {
        let Ok(seen) = Seen::now() else {
            return;
        };
        if self.config.pause_in_games && seen.has_game {
            self.check_game();
        }
        let covered = if self.config.pause_when_covered {
            seen.covered
        } else {
            BTreeSet::new()
        };
        self.in_game = self.config.pause_in_games && seen.has_fullscreen_game;
        self.rest(covered);
    }

    fn follow_headset(&mut self) {
        if self.follows_headset {
            return;
        }
        let tell = self.tell.clone();
        let started = headset::start(move |is_connected| {
            let _ = tell.send(Told::Headset(is_connected));
        });
        match started {
            Ok(()) => self.follows_headset = true,
            Err(error) => eprintln!("zestwall: VR headsets are not noticed: {error}"),
        }
    }

    fn rest(&mut self, covered: BTreeSet<String>) {
        let resting = self.in_game || (self.config.pause_in_vr && self.in_vr);
        if covered == self.covered && resting == self.resting {
            return;
        }
        for scene in [&mut self.scene, &mut self.next].into_iter().flatten() {
            if resting && let Some(effects) = &mut scene.effects {
                effects.leave();
            }
            for pane in &mut scene.panes {
                let was = pane.is_still();
                pane.covered = covered.contains(&pane.monitor.name);
                pane.resting = resting;
                pane.dirty |= was && !pane.covered;
            }
        }
        self.covered = covered;
        self.resting = resting;
        self.poke();
    }

    fn check_game(&mut self) {
        if self.checks_game {
            return;
        }
        let timer = Timer::from_duration(GAME_CHECK);
        self.checks_game = self
            .handle
            .insert_source(timer, |_, (), desk| {
                desk.checks_game = false;
                desk.look_for_windows();
                TimeoutAction::Drop
            })
            .is_ok();
    }

    fn hear(&mut self, told: &Told) {
        match told {
            Told::Ready => {
                for scene in [self.old.take(), self.scene.take()].into_iter().flatten() {
                    self.discard(scene, true);
                }
                let _ = self.connection.flush();
                self.signal.stop();
            }
            Told::Headset(is_connected) => {
                self.in_vr = *is_connected;
                self.rest(self.covered.clone());
            }
            Told::Film(id) => {
                let now = Instant::now();
                for scene in [&mut self.scene, &mut self.next].into_iter().flatten() {
                    let Some(at) = scene.films.iter().position(|film| film.id == *id) else {
                        continue;
                    };
                    let running = &mut scene.films[at];
                    if let Some(problem) = running.film.problem() {
                        eprintln!("zestwall: {problem}");
                    }
                    running.film.advance();
                    let mut seen = false;
                    for pane in &mut scene.panes {
                        if pane.film.is_some_and(|(reel, _)| reel == at) {
                            pane.dirty = true;
                            seen |= pane.is_seen(now);
                        }
                    }
                    if !seen && !running.paused {
                        running.paused = true;
                        running.film.pause(true);
                    }
                }
                self.poke();
            }
        }
    }

    fn poke(&mut self) {
        let now = Instant::now();
        let mut wake: Option<Instant> = None;
        for is_next in [false, true] {
            let mut scene = if is_next {
                self.next.take()
            } else {
                self.scene.take()
            };
            if let Some(scene) = &mut scene
                && scene.live
                && let Err(error) = self.draw(scene, now, &mut wake)
            {
                self.give_up(&error);
            }
            if is_next {
                self.next = scene;
            } else {
                self.scene = scene;
            }
        }
        self.change();
        if let Some(wake) = wake
            && !self.timer
        {
            let timer = Timer::from_deadline(wake);
            self.timer = self
                .handle
                .insert_source(timer, |_, (), desk| {
                    desk.timer = false;
                    desk.poke();
                    TimeoutAction::Drop
                })
                .is_ok();
        }
    }

    fn draw(
        &mut self,
        scene: &mut Scene,
        now: Instant,
        wake: &mut Option<Instant>,
    ) -> Result<(), String> {
        let Some(renderer) = &mut self.renderer else {
            return Ok(());
        };
        let pause = Duration::from_secs_f64(1.0 / f64::from(self.config.frame_rate.max(1)));
        let leader = scene.leader(now);
        let turn = leader.map_or(pause, |at| {
            let rate = scene.panes[at].monitor.rate.max(1);
            pause.max(Duration::from_secs(1) / rate)
        });
        let mut sprites = Vec::new();
        for at in 0..scene.panes.len() {
            let pane = &mut scene.panes[at];
            let moves = !pane.resting && scene.effects.as_ref().is_some_and(Effects::moves);
            if pane.canvas.is_none() || pane.waits.is_some() || pane.covered {
                continue;
            }
            if !(moves || pane.dirty) {
                continue;
            }
            if now + TOGETHER < pane.due {
                *wake = Some(wake.map_or(pane.due, |wake| wake.min(pane.due)));
                continue;
            }
            if let Some(effects) = &mut scene.effects
                && moves
                && may_advance(
                    scene
                        .advanced
                        .map(|last| now.saturating_duration_since(last)),
                    leader == Some(at),
                    turn,
                )
            {
                effects.advance(now);
                scene.advanced = Some(now);
                scene.waves = effects.wave_area();
                if let Some(size) = effects.grid().filter(|_| scene.waves.is_some()) {
                    effects.heights(&mut sprites);
                    renderer.water(size, &sprites)?;
                }
                if !effects.has_gas() {
                    scene.gas = None;
                } else if let Some(size) = effects.gas_grid().filter(|_| effects.has_new_gas()) {
                    scene.gas = effects.gas_area();
                    effects.gas_colours(&mut sprites);
                    renderer.gas(size, &sprites)?;
                }
                if !effects.moves() {
                    effects.rest();
                    scene.advanced = None;
                    for pane in &mut scene.panes {
                        pane.dirty = true;
                    }
                }
            }
            let pane = &mut scene.panes[at];
            let (sheet, part) = if let Some((reel, part)) = pane.film {
                let Some(running) = scene.films.get_mut(reel) else {
                    continue;
                };
                let Some(frame) = running.film.shown.clone() else {
                    continue;
                };
                if running
                    .sheet
                    .as_ref()
                    .is_none_or(|sheet| sheet.number != frame.number)
                {
                    renderer.film(&mut running.sheet, &frame.sharp, frame.number)?;
                }
                (running.sheet.as_ref(), part)
            } else {
                (pane.texture.as_ref(), [0.0, 0.0, 1.0, 1.0])
            };
            let (Some(sheet), Some(canvas)) = (sheet, &mut pane.canvas) else {
                continue;
            };
            let place = pane.monitor.area;
            let area = Area::new(
                place.x - scene.desk.x,
                place.y - scene.desk.y,
                place.width,
                place.height,
            );
            let mut spot = [0.0, 0.0, 1.0, 1.0];
            let mut waves = None;
            let mut gas = None;
            sprites.clear();
            if let Some(effects) = &scene.effects {
                if effects.has_drawings() {
                    renderer.load_drawings()?;
                }
                spot = effects.spot(area);
                waves = scene.waves.and_then(|waves| shared(waves, area));
                gas = scene
                    .gas
                    .and_then(|gas| shared(gas, area))
                    .map(|gas| (gas, effects.gas_spot(area)));
                effects.sprites(area, &mut sprites);
            }
            let shown = Shown {
                sheet,
                part,
                spot,
                size: [area.width, area.height],
                waves,
                gas,
                sprites: &sprites,
            };
            if !pane.dirty && canvas.is_same(&shown) {
                continue;
            }
            let surface = pane.layer.wl_surface();
            surface.frame(&self.queue, FrameCallbackData(surface.clone()));
            renderer.draw(canvas, &shown)?;
            pane.waits = Some(now);
            pane.due = if now.saturating_duration_since(pane.due) > pause {
                now + pause
            } else {
                pane.due + pause
            };
            pane.dirty = false;
            pane.shown = true;
        }
        let moves = scene.effects.as_ref().is_some_and(Effects::moves);
        let is_ready = |pane: &Pane| pane.canvas.is_some() && !pane.is_still();
        let nobody_draws = scene.panes.iter().all(|pane| pane.waits.is_none());
        if moves && nobody_draws && scene.panes.iter().any(is_ready) {
            let next = now + turn;
            *wake = Some(wake.map_or(next, |wake| wake.min(next)));
        }
        Ok(())
    }

    fn give_up(&mut self, error: &str) {
        eprintln!("zestwall: only pictures without effects are shown: {error}");
        self.no_graphics = true;
        let timer = Timer::immediate();
        let _ = self.handle.insert_source(timer, |_, (), desk| {
            desk.arrange(true);
            TimeoutAction::Drop
        });
    }

    fn change(&mut self) {
        if !self
            .next
            .as_ref()
            .is_some_and(|next| next.panes.iter().all(|pane| pane.shown || pane.covered))
        {
            return;
        }
        let old = std::mem::replace(&mut self.scene, self.next.take());
        if std::mem::take(&mut self.announces) {
            println!("ready");
        }
        let Some(old) = old else {
            memory::trim();
            return;
        };
        for film in &old.films {
            film.film.pause(true);
        }
        if let Some(older) = self.old.replace(old) {
            self.discard(older, true);
        }
        let timer = Timer::from_duration(FADE);
        let _ = self.handle.insert_source(timer, |_, (), desk| {
            if let Some(old) = desk.old.take() {
                desk.discard(old, true);
            }
            TimeoutAction::Drop
        });
    }

    fn find(&mut self, surface: &WlSurface) -> Option<(bool, usize)> {
        for (is_next, scene) in [(false, &self.scene), (true, &self.next)] {
            let at = scene.as_ref().and_then(|scene| {
                scene
                    .panes
                    .iter()
                    .position(|pane| pane.surface() == surface)
            });
            if let Some(at) = at {
                return Some((is_next, at));
            }
        }
        None
    }

    fn of(&mut self, is_next: bool) -> Option<&mut Scene> {
        if is_next {
            self.next.as_mut()
        } else {
            self.scene.as_mut()
        }
    }

    fn present(&mut self, is_next: bool, at: usize, size: (u32, u32)) -> Result<(), String> {
        let mut scene = if is_next {
            self.next.take()
        } else {
            self.scene.take()
        };
        let shown = match &mut scene {
            Some(scene) if scene.live => self.present_live(scene, at, size),
            Some(scene) => self.present_still(&mut scene.panes[at], size),
            None => Ok(()),
        };
        if is_next {
            self.next = scene;
        } else {
            self.scene = scene;
        }
        shown
    }

    fn present_live(
        &mut self,
        scene: &mut Scene,
        at: usize,
        size: (u32, u32),
    ) -> Result<(), String> {
        let pane = &mut scene.panes[at];
        pane.size = size;
        pane.dirty = true;
        pane.viewport.set_destination(size.0 as i32, size.1 as i32);
        let pixels = (pane.monitor.pixels.0 as i32, pane.monitor.pixels.1 as i32);
        if self.renderer.is_none() {
            self.renderer = Some(Renderer::new(&self.connection)?);
        }
        let Some(renderer) = &mut self.renderer else {
            return Ok(());
        };
        match &mut pane.canvas {
            Some(canvas) => renderer.resize(canvas, pixels),
            none => *none = Some(renderer.canvas(pane.layer.wl_surface(), pixels)?),
        }
        if let Some(Sheet::Picture(picture)) = pane.sheet.take() {
            let sheet = renderer.picture(picture.width, picture.height, &picture.pixels)?;
            pane.texture = Some(sheet);
        }
        Ok(())
    }

    fn present_still(&self, pane: &mut Pane, size: (u32, u32)) -> Result<(), String> {
        pane.viewport.set_destination(size.0 as i32, size.1 as i32);
        pane.size = size;
        let surface = pane.layer.wl_surface();
        let Some(Sheet::Picture(picture)) = pane.sheet.take() else {
            surface.commit();
            return Ok(());
        };
        let Picture {
            width,
            height,
            pixels,
        } = picture;
        let stride = width as i32 * 4;
        let mut pool = SlotPool::new(stride as usize * height as usize, &self.shm)
            .map_err(|error| error.to_string())?;
        let (buffer, canvas) = pool
            .create_buffer(width as i32, height as i32, stride, Format::Xrgb8888)
            .map_err(|error| error.to_string())?;
        for (place, pixel) in canvas
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(pixels.as_chunks::<3>().0)
        {
            place.copy_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
        surface.damage_buffer(0, 0, width as i32, height as i32);
        buffer
            .attach_to(surface)
            .map_err(|error| error.to_string())?;
        surface.commit();
        pane.shown = true;
        Ok(())
    }
}

impl CompositorHandler for Desk {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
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
        let Some((is_next, at)) = self.find(surface) else {
            return;
        };
        if let Some(scene) = self.of(is_next) {
            let pane = &mut scene.panes[at];
            pane.waits = None;
            if let Some((reel, _)) = pane.film
                && !pane.is_still()
                && let Some(running) = scene.films.get_mut(reel)
                && std::mem::take(&mut running.paused)
            {
                running.film.pause(false);
            }
        }
        self.poke();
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

impl OutputHandler for Desk {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.settle();
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.settle();
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.settle();
    }
}

impl LayerShellHandler for Desk {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let Some((is_next, at)) = self.find(layer.wl_surface()) else {
            return;
        };
        let Some(scene) = self.of(is_next) else {
            return;
        };
        let pane = scene.panes.remove(at);
        if let Some(renderer) = &mut self.renderer {
            if let Some(canvas) = pane.canvas {
                renderer.remove(canvas);
            }
            if let Some(texture) = pane.texture {
                renderer.forget(texture);
            }
        }
        pane.viewport.destroy();
        self.settle();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some((is_next, at)) = self.find(layer.wl_surface()) else {
            return;
        };
        if let Err(error) = self.present(is_next, at, configure.new_size) {
            self.give_up(&error);
        }
        self.poke();
    }
}

impl SeatHandler for Desk {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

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
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl PointerHandler for Desk {
    fn pointer_frame(
        &mut self,
        connection: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        let now = Instant::now();
        for event in events {
            if matches!(event.kind, PointerEventKind::Enter { .. })
                && let Some(pointer) = &self.pointer
            {
                let _ = pointer.set_cursor(connection, CursorIcon::Default);
            }
            let Some((is_next, at)) = self.find(&event.surface) else {
                continue;
            };
            let Some(scene) = self.of(is_next) else {
                continue;
            };
            if scene.panes[at].is_still() && !matches!(event.kind, PointerEventKind::Leave { .. }) {
                continue;
            }
            let place = scene.panes[at].monitor.area;
            let spot = [
                place.x - scene.desk.x + event.position.0 as f32,
                place.y - scene.desk.y + event.position.1 as f32,
            ];
            let Some(effects) = &mut scene.effects else {
                continue;
            };
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    effects.point(spot, now);
                }
                PointerEventKind::Press { .. } => effects.press(spot),
                PointerEventKind::Leave { .. } => effects.leave(),
                _ => {}
            }
        }
        self.poke();
    }
}

impl ShmHandler for Desk {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Desk {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(Desk);
smithay_client_toolkit::delegate_dispatch2!(Desk);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_advance_with_the_fastest_monitor() {
        let turn = Duration::from_micros(8333);
        let mut last = None;
        let mut count = 0;
        let mut draws: Vec<(u64, bool)> = (0..120).map(|at| (at * 8333, true)).collect();
        draws.extend((0..60).map(|at| (at * 16_667 + 5000, false)));
        draws.extend((0..60).map(|at| (at * 16_667 + 12_000, false)));
        draws.sort_unstable();
        for (at, leads) in draws {
            let now = Duration::from_micros(at);
            if may_advance(last.map(|last| now - last), leads, turn) {
                last = Some(now);
                count += 1;
            }
        }
        assert_eq!(count, 120);
        assert!(may_advance(Some(Duration::from_millis(17)), false, turn));
    }
}
