use super::{Heard, Plain, Shell};
use crate::capture::copy::{Copier, Copies, Copy, News, Subject};
use crate::capture::file::{self, Done, Job};
use crate::capture::marks::{COLOURS, Mark, Tool};
use crate::capture::record::{self, Running};
use crate::capture::select::{self, Area, Choice, Grip};
use crate::capture::still::{DEPTH, Sheet, Stamp, Still};
use crate::capture::{self, Goal, NO_PROTOCOL, What, Window};
use crate::desktop;
use crate::look::Look;
use crate::message::Message;
use crate::services::notes::{Note, Urgency};
use crate::state::Held;
use crate::view::capture::{self as view, Press, Tools};
use crate::work;
use smithay_client_toolkit::compositor::FrameCallbackData;
use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{Interest, Mode as Trigger, PostAction};
use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::wl_output::{Transform, WlOutput};
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};
use smithay_client_toolkit::seat::pointer::{BTN_LEFT, CursorIcon, PointerEvent, PointerEventKind};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::SlotPool;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zestshell_common::{files, memory, process, time};
use zestshell_common::{lang, tr};
use zestshell_ui::{Board, Button, Fonts, Rect, Size, Told};

const PATIENCE: Duration = Duration::from_secs(2);
const GAP: f32 = 10.0;
const REACH: f32 = 9.0;
const EDGE: f32 = 6.0;
const KNOB: f32 = 11.0;
const LINE: f32 = 2.0;
const FAST: i32 = 10;
const HINT: &str = "Click a window or drag an area. Enter takes the marked part, Escape cancels";
const SHUTTER: &str = "pw-play /usr/share/sounds/freedesktop/stereo/screen-capture.oga";

impl Copies for Shell {
    fn copy(&mut self, number: u32) -> Option<(&mut Copy, &Shm)> {
        let taking = self.captures.taking.as_mut()?;
        let mut copies = taking
            .shots
            .iter_mut()
            .filter_map(|shot| shot.copy.as_mut());
        let copy = copies.find(|copy| copy.is(number))?;
        Some((copy, &self.shm))
    }

    fn copied(&mut self, number: u32, news: News) {
        let Some(taking) = &mut self.captures.taking else {
            return;
        };
        let is_it = |shot: &&mut Shot| shot.copy.as_ref().is_some_and(|copy| copy.is(number));
        let Some(shot) = taking.shots.iter_mut().find(is_it) else {
            return;
        };
        let picture = shot.copy.take().and_then(|mut copy| copy.finish());
        match news {
            News::Ready => {
                shot.still = picture.and_then(|mut picture| {
                    let shape = picture.memory.shape;
                    let bytes = picture.memory.bytes();
                    Still::read(bytes, &shape, picture.turn, picture.is_flipped)
                });
            }
            News::Failed(error) => eprintln!("zestshell: {}: {error}", shot.monitor),
            News::Gone => eprintln!("zestshell: {}: the monitor is gone", shot.monitor),
        }
        self.use_shots(false);
    }
}

struct Shot {
    monitor: String,
    output: WlOutput,
    windows: Vec<Window>,
    copy: Option<Copy>,
    still: Option<Still>,
}

struct Taking {
    what: What,
    goal: Goal,
    window: Option<Area>,
    shots: Vec<Shot>,
}

pub(super) struct Captures {
    copier: Option<Copier>,
    taking: Option<Taking>,
    count: u32,
    overlay: Option<Overlay>,
    watched: Option<i32>,
}

impl Captures {
    pub(super) fn new(globals: &GlobalList, queue: &QueueHandle<Shell>) -> Self {
        Self {
            copier: Copier::new(globals, queue),
            taking: None,
            count: 0,
            overlay: None,
            watched: None,
        }
    }
}

struct Pane {
    monitor: String,
    layer: LayerSurface,
    viewport: WpViewport,
    still: Still,
    dark: Vec<u8>,
    drawn: Option<Still>,
    marks: Vec<Mark>,
    choice: Choice,
    windows: Vec<Window>,
    pool: Option<SlotPool>,
    size: (u32, u32),
    board: Board<Press>,
    bar: Option<Area>,
    touched: Option<Area>,
    is_configured: bool,
    waits: bool,
    is_dirty: bool,
}

struct Taken {
    monitor: String,
    area: Area,
    window: Option<String>,
    still: Still,
}

struct Overlay {
    goal: Goal,
    panes: Vec<Pane>,
    at: usize,
    tool: Option<Tool>,
    colour: usize,
    sketch: Option<Mark>,
    is_pressed: bool,
}

fn asked(words: &[&str]) -> Result<(What, Goal), String> {
    match words {
        ["screenshot"] => Ok((What::Region, Goal::Picture)),
        ["screenshot", what] => {
            let what = What::named(what).ok_or_else(|| format!("{what} is not known"))?;
            Ok((what, Goal::Picture))
        }
        ["choose-recording", sound] => {
            let sound = *sound == "sound";
            Ok((What::Region, Goal::Film { sound }))
        }
        _ => Err(format!("{} is not known", words.join(" "))),
    }
}

impl Pane {
    fn ratio(&self) -> f32 {
        self.still.width as f32 / self.size.0.max(1) as f32
    }

    fn pixel(&self, (x, y): (f64, f64)) -> (i32, i32) {
        let up = f64::from(self.still.height) / f64::from(self.size.1.max(1));
        let across = f64::from(self.still.width) / f64::from(self.size.0.max(1));
        ((x * across).round() as i32, (y * up).round() as i32)
    }

    fn on_bar(&self, at: (i32, i32)) -> bool {
        self.bar.is_some_and(|bar| bar.holds(at))
    }

    fn near_bar(&self, at: (i32, i32)) -> bool {
        let edge = (EDGE * self.ratio()).round() as i32;
        self.bar.is_some_and(|bar| bar.grown(edge).holds(at))
    }

    fn point_bar(&mut self, at: (i32, i32)) {
        let ratio = self.ratio();
        if let Some(bar) = self.bar.filter(|bar| bar.holds(at)) {
            let along = |from: i32, to: i32| (to - from) as f32 / ratio;
            self.board.point(along(bar.x, at.0), along(bar.y, at.1));
        } else {
            self.board.leave();
        }
        self.is_dirty |= self.board.is_dirty();
    }

    fn draw_marks(&mut self, fonts: &mut Fonts) {
        let ratio = self.ratio();
        let mut drawn = (!self.marks.is_empty()).then(|| self.still.clone());
        if let Some(drawn) = &mut drawn {
            for mark in &self.marks {
                mark.draw(&mut drawn.sheet(), ratio, false, fonts);
            }
        }
        self.drawn = drawn;
        self.is_dirty = true;
    }

    fn add_mark(&mut self, mark: Mark, fonts: &mut Fonts) {
        let ratio = self.ratio();
        let drawn = self.drawn.get_or_insert_with(|| self.still.clone());
        mark.draw(&mut drawn.sheet(), ratio, false, fonts);
        self.marks.push(mark);
        self.is_dirty = true;
    }

    fn draw(&mut self, paint: &Paint<'_>, shm: &Shm, fonts: &mut Fonts) -> Option<(i32, i32)> {
        let room = self.still.room();
        let format = if shm.formats().contains(&Format::Abgr8888) {
            Format::Abgr8888
        } else {
            Format::Argb8888
        };
        let mut pool = match self.pool.take() {
            Some(pool) => pool,
            None => SlotPool::new(self.still.pixels.len(), shm).ok()?,
        };
        let (buffer, pixels) = pool
            .create_buffer(room.0, room.1, room.0 * DEPTH as i32, format)
            .ok()?;
        let mut sheet = Sheet { size: room, pixels };
        let touched = paint.draw(self, &mut sheet, fonts);
        if format == Format::Argb8888 {
            for pixel in pixels.as_chunks_mut::<DEPTH>().0 {
                pixel.swap(0, 2);
            }
        }
        let whole = Area::new(0, 0, room.0, room.1);
        let now = touched.unwrap_or_default();
        let changed = match self.touched.replace(now) {
            Some(before) => before.with(&now).inside(room).unwrap_or_default(),
            None => whole,
        };
        let surface = self.layer.wl_surface();
        surface.damage_buffer(changed.x, changed.y, changed.width, changed.height);
        buffer.attach_to(surface).ok()?;
        self.pool = Some(pool);
        Some((self.size.0 as i32, self.size.1 as i32))
    }

    fn destroy(self) {
        self.viewport.destroy();
    }
}

fn around(area: Area, room: (i32, i32)) -> [Area; 4] {
    [
        Area::new(0, 0, room.0, area.y),
        Area::new(0, area.y, area.x, area.height),
        Area::new(
            area.right(),
            area.y,
            (room.0 - area.right()).max(0),
            area.height,
        ),
        Area::new(0, area.bottom(), room.0, (room.1 - area.bottom()).max(0)),
    ]
}

fn outline(sheet: &mut Sheet<'_>, area: Area, ratio: f32, has_handles: bool, look: &Look) {
    let whole = |area: Area| {
        Rect::new(
            area.x as f32,
            area.y as f32,
            area.width as f32,
            area.height as f32,
        )
    };
    let Some(mut canvas) = sheet.canvas(1.0) else {
        return;
    };
    let width = (LINE * ratio).round().max(1.0);
    canvas.border(whole(area.grown(width as i32)), 0.0, look.accent, width);
    if !has_handles {
        return;
    }
    let knob = (KNOB * ratio).round() as i32;
    let reach = (REACH * ratio).round() as i32;
    for side in select::handles(&area, reach) {
        let (x, y) = select::handle(&area, side);
        let place = whole(Area::new(x - knob / 2, y - knob / 2, knob, knob));
        canvas.fill(place, knob as f32 / 2.0, look.accent.into());
        canvas.border(place, knob as f32 / 2.0, look.on_accent, width);
    }
}

struct Paint<'a> {
    look: &'a Look,
    tools: Tools,
    shown: Option<Area>,
    has_hint: bool,
    sketch: Option<&'a Mark>,
}

impl Paint<'_> {
    fn label(&self, view: zestshell_ui::Node<Press>, ratio: f32, fonts: &mut Fonts) -> Stamp {
        let mut board = Board::default();
        board.show(view);
        Stamp::of(&mut board, Size::new(900.0, 100.0), ratio, fonts)
    }

    fn draw(&self, pane: &mut Pane, sheet: &mut Sheet<'_>, fonts: &mut Fonts) -> Option<Area> {
        let (room, ratio) = (sheet.size, pane.ratio());
        let gap = (GAP * ratio).round() as i32;
        let is_set = pane.choice.area.is_some();
        pane.bar = None;
        let Some(area) = self.shown else {
            sheet.copy(&pane.dark, Area::new(0, 0, room.0, room.1));
            return self.hint(sheet, ratio, fonts);
        };
        let still = pane.drawn.as_ref().unwrap_or(&pane.still);
        sheet.copy(&still.pixels, area);
        if let Some(mark) = self.sketch {
            mark.draw(sheet, ratio, true, fonts);
        }
        for part in around(area, room) {
            sheet.copy(&pane.dark, part);
        }
        outline(sheet, area, ratio, is_set, self.look);
        let mut touched = area.grown((KNOB * ratio).round() as i32);
        if is_set && !pane.choice.is_new() {
            pane.board.show(view::tools(&self.tools, self.look));
            let stamp = Stamp::of(&mut pane.board, Size::new(2000.0, 200.0), ratio, fonts);
            let bar = select::beside(stamp.size, &area, room, gap);
            sheet.lay(&stamp, (bar.x, bar.y));
            pane.bar = Some(bar);
            touched = touched.with(&bar);
        }
        let size = self.label(view::size(area.width, area.height, self.look), ratio, fonts);
        let place = select::label(size.size, &area, pane.bar, room, gap);
        sheet.lay(&size, (place.x, place.y));
        touched = touched.with(&place);
        if let Some(bar) = pane.bar
            && let Some((words, rect)) = pane.board.tip()
        {
            let middle = bar.x + ((rect.x + rect.width / 2.0) * ratio) as i32;
            let tip = self.label(view::words(words, self.look), ratio, fonts);
            let (wide, high) = tip.size;
            let x = (middle - wide / 2).min(room.0 - wide).max(0);
            let below = bar.bottom() + gap / 2;
            let y = if below + high <= room.1 {
                below
            } else {
                bar.y - gap / 2 - high
            };
            sheet.lay(&tip, (x, y));
            touched = touched.with(&Area::new(x, y, wide, high));
        }
        match self.hint(sheet, ratio, fonts) {
            Some(hint) => Some(touched.with(&hint)),
            None => Some(touched),
        }
    }

    fn hint(&self, sheet: &mut Sheet<'_>, ratio: f32, fonts: &mut Fonts) -> Option<Area> {
        if !self.has_hint {
            return None;
        }
        let hint = self.label(view::words(lang::tr(HINT), self.look), ratio, fonts);
        let place = Area::new(
            (sheet.size.0 - hint.size.0) / 2,
            sheet.size.1 - hint.size.1 - (40.0 * ratio) as i32,
            hint.size.0,
            hint.size.1,
        );
        sheet.lay(&hint, (place.x, place.y));
        Some(place)
    }
}

impl Overlay {
    fn pane_of(&self, surface: &WlSurface) -> Option<usize> {
        self.panes
            .iter()
            .position(|pane| pane.layer.wl_surface() == surface)
    }

    fn has_area(&self) -> bool {
        self.panes.iter().any(|pane| pane.choice.area.is_some())
    }

    fn shown(&self, at: usize) -> Option<Area> {
        let choice = &self.panes[at].choice;
        if self.has_area() {
            choice.area
        } else {
            choice.shown()
        }
    }

    fn soil(&mut self) {
        for pane in &mut self.panes {
            pane.is_dirty = true;
        }
    }

    fn use_pane(&mut self, at: usize) {
        self.at = at;
        for (other, pane) in self.panes.iter_mut().enumerate() {
            if other != at {
                pane.choice.clear();
            }
        }
    }

    fn end_sketch(&mut self, fonts: &mut Fonts) {
        if let Some(mark) = self.sketch.take() {
            let pane = &mut self.panes[self.at];
            if mark.is_something() {
                pane.add_mark(mark, fonts);
            }
            pane.is_dirty = true;
        }
    }

    fn undo(&mut self, fonts: &mut Fonts) {
        if self.sketch.take().is_none() {
            self.panes[self.at].marks.pop();
        }
        self.panes[self.at].draw_marks(fonts);
    }

    fn is_typing(&self) -> bool {
        self.sketch.as_ref().is_some_and(Mark::is_text)
    }

    fn inside(&self, (x, y): (i32, i32)) -> (f32, f32) {
        let area = self.panes[self.at].choice.area.unwrap_or_default();
        (
            x.clamp(area.x, area.right()) as f32,
            y.clamp(area.y, area.bottom()) as f32,
        )
    }

    fn draws_at(&self, at: usize, place: (i32, i32)) -> Option<Tool> {
        let choice = &self.panes[at].choice;
        let is_inside = choice.area.is_some_and(|area| area.holds(place));
        self.tool
            .filter(|_| is_inside && choice.grip() == Some(Grip::Whole))
    }

    fn point(&mut self, at: usize, place: (i32, i32)) {
        let before = self.shown(at);
        if self.sketch.is_some() && !self.is_typing() && self.is_pressed {
            let to = self.inside(place);
            if let Some(mark) = &mut self.sketch {
                mark.follow(to);
            }
            self.panes[self.at].is_dirty = true;
        } else {
            self.panes[at].choice.point(place.0, place.1);
            self.panes[at].point_bar(place);
        }
        if !self.has_area() {
            self.at = at;
        }
        let is_new = self.shown(at) != before;
        self.panes[at].is_dirty |= is_new;
    }

    fn press(&mut self, at: usize, place: (i32, i32), fonts: &mut Fonts) {
        let was_typing = self.is_typing();
        self.end_sketch(fonts);
        self.is_pressed = true;
        if self.panes[at].near_bar(place) {
            self.panes[at].board.press(Button::Left);
            return;
        }
        if let Some(tool) = self.draws_at(at, place) {
            if tool == Tool::Text && was_typing {
                return;
            }
            let start = self.inside(place);
            self.sketch = Some(Mark::new(tool, COLOURS[self.colour], start));
        } else if self.tool.is_none() || self.panes[at].choice.grip().is_some() {
            self.use_pane(at);
            self.panes[at].choice.press();
        }
        self.soil();
    }

    fn release(&mut self, at: usize, fonts: &mut Fonts) -> Option<Press> {
        self.is_pressed = false;
        self.soil();
        if self.sketch.is_some() {
            if !self.is_typing() {
                self.end_sketch(fonts);
            }
            return None;
        }
        self.panes[at].choice.release();
        match self.panes[at].board.release(Button::Left).pop() {
            Some(Told::Do(press)) => Some(press),
            _ => None,
        }
    }

    fn hear(&mut self, at: usize, event: &PointerEvent, fonts: &mut Fonts) -> Option<Press> {
        let place = self.panes[at].pixel(event.position);
        match event.kind {
            PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                self.point(at, place);
            }
            PointerEventKind::Leave { .. } => {
                let pane = &mut self.panes[at];
                pane.choice.leave();
                pane.board.leave();
                self.is_pressed = false;
                self.soil();
            }
            PointerEventKind::Press {
                button: BTN_LEFT, ..
            } => {
                self.point(at, place);
                self.press(at, place, fonts);
            }
            PointerEventKind::Release {
                button: BTN_LEFT, ..
            } => return self.release(at, fonts),
            _ => {}
        }
        None
    }

    fn cursor(&self, at: usize, place: (i32, i32)) -> CursorIcon {
        let pane = &self.panes[at];
        if pane.on_bar(place) && !pane.choice.is_dragging() {
            return if pane.board.is_on_button() {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            };
        }
        match self.draws_at(at, place) {
            Some(Tool::Text) => return CursorIcon::Text,
            Some(_) => return CursorIcon::Crosshair,
            None => {}
        }
        match pane.choice.grip() {
            Some(Grip::Whole) => CursorIcon::Move,
            Some(Grip::Side(0, _)) => CursorIcon::NsResize,
            Some(Grip::Side(_, 0)) => CursorIcon::EwResize,
            Some(Grip::Side(across, up)) if across == up => CursorIcon::NwseResize,
            Some(Grip::Side(..)) => CursorIcon::NeswResize,
            None => CursorIcon::Crosshair,
        }
    }

    fn type_letter(&mut self, event: &KeyEvent, held: Held, fonts: &mut Fonts) {
        let Some(mark) = &mut self.sketch else {
            return;
        };
        match event.keysym {
            Keysym::Escape => self.sketch = None,
            Keysym::Return | Keysym::KP_Enter => self.end_sketch(fonts),
            Keysym::BackSpace => {
                mark.words.pop();
            }
            _ if held.ctrl || held.alt => {}
            _ => {
                let letters = event.utf8.as_deref().unwrap_or_default().chars();
                mark.words
                    .extend(letters.filter(|letter| !letter.is_control()));
            }
        }
        self.panes[self.at].is_dirty = true;
    }

    fn key(&mut self, event: &KeyEvent, held: Held, fonts: &mut Fonts) -> Option<Press> {
        let key = event.keysym;
        let is_z = matches!(key, Keysym::z | Keysym::Z) && held.ctrl;
        if self.is_typing() && !is_z {
            self.type_letter(event, held, fonts);
            return None;
        }
        let done = match self.goal {
            Goal::Picture => Press::Copy,
            Goal::Film { .. } => Press::Record,
        };
        match key {
            Keysym::Escape => return Some(Press::Cancel),
            Keysym::Return | Keysym::KP_Enter | Keysym::space => return Some(done),
            Keysym::c | Keysym::C if held.ctrl => return Some(done),
            Keysym::s | Keysym::S if held.ctrl => return Some(Press::Save),
            _ if is_z => return Some(Press::Undo),
            _ => {}
        }
        let (across, up) = match key {
            Keysym::Left => (-1, 0),
            Keysym::Right => (1, 0),
            Keysym::Up => (0, -1),
            Keysym::Down => (0, 1),
            _ => return None,
        };
        let step = if held.ctrl { FAST } else { 1 };
        let choice = &mut self.panes[self.at].choice;
        if held.shift {
            choice.grow(across * step, up * step);
        } else {
            choice.nudge(across * step, up * step);
        }
        self.soil();
        None
    }

    fn cut(&mut self) -> Option<Taken> {
        let pane = &mut self.panes[self.at];
        let whole = Area::new(0, 0, pane.still.width as i32, pane.still.height as i32);
        let area = pane.choice.accept().unwrap_or(whole);
        let still = pane.drawn.as_ref().unwrap_or(&pane.still).cut(area)?;
        let window = pane.windows.iter().find(|window| window.area == area);
        Some(Taken {
            monitor: pane.monitor.clone(),
            area,
            window: window.and_then(|window| window.identifier.clone()),
            still,
        })
    }
}

impl Shell {
    pub(super) fn capture(&mut self, words: &[&str]) -> Result<(), String> {
        let (what, goal) = asked(words)?;
        if self.captures.overlay.is_some() || self.captures.taking.is_some() {
            return Err("a screenshot or a recording is being chosen already".into());
        }
        if self.state.dialog().is_some() || desktop::is_locked() {
            return Err(
                "this is not possible while the screen is locked or a question is open".into(),
            );
        }
        let Some(copier) = &self.captures.copier else {
            self.no_picture(NO_PROTOCOL.into());
            return Err(NO_PROTOCOL.into());
        };
        let main = self.state.desktop.focused().map(|one| one.name.clone());
        let mut shots = Vec::new();
        let mut window = None;
        for (name, output, ..) in self.monitors() {
            let is_main = main.as_ref().is_none_or(|main| *main == name);
            if what != What::Region && !is_main {
                continue;
            }
            let known = self.state.desktop.monitor(&name);
            let (mut windows, mut turn) = (Vec::new(), Transform::Normal);
            if let Some(monitor) = known {
                let (room, ratio) = (monitor.size(), monitor.scale.max(0.1));
                match what {
                    What::Region => windows = capture::windows(monitor, room, ratio),
                    What::Window => {
                        let focused = capture::focused_window(monitor, room, ratio);
                        window = focused.map(|window| window.area);
                    }
                    What::Monitor => {}
                }
            }
            if let Some(info) = self.outputs.info(&output) {
                turn = info.transform;
            }
            let subject = Subject::Monitor {
                output: output.clone(),
                turn,
                region: None,
            };
            shots.push(Shot {
                monitor: name,
                output,
                windows,
                copy: copier.start(&subject, false, None, false, &self.queue),
                still: None,
            });
        }
        if what == What::Window && window.is_none() {
            return Err("no window has the focus".into());
        }
        if shots.is_empty() {
            return Err("there is no monitor".into());
        }
        self.captures.taking = Some(Taking {
            what,
            goal,
            window,
            shots,
        });
        self.captures.count = self.captures.count.wrapping_add(1);
        let count = self.captures.count;
        let timer = Timer::from_duration(PATIENCE);
        let _ = self.handle.insert_source(timer, move |_, (), shell| {
            if shell.captures.count == count {
                shell.use_shots(true);
            }
            TimeoutAction::Drop
        });
        Ok(())
    }

    fn use_shots(&mut self, is_late: bool) {
        let is_done =
            |taking: &mut Taking| is_late || taking.shots.iter().all(|shot| shot.copy.is_none());
        let Some(taking) = self.captures.taking.take_if(is_done) else {
            return;
        };
        self.is_stale = true;
        let (goal, window) = (taking.goal, taking.window);
        let mut shots = taking.shots;
        shots.retain(|shot| shot.still.is_some());
        if shots.is_empty() {
            self.no_picture(tr!("The compositor gives no picture").into());
            return;
        }
        if taking.what == What::Region {
            self.open_overlay(goal, shots);
            return;
        }
        let still = shots.pop().and_then(|shot| shot.still);
        let still = match window {
            Some(area) => still.and_then(|still| still.cut(area)),
            None => still,
        };
        match still {
            Some(still) => self.deliver(still, true, true),
            None => self.no_picture(tr!("The window is not on the screen").into()),
        }
    }

    fn open_overlay(&mut self, goal: Goal, shots: Vec<Shot>) {
        self.state.close();
        self.hide_tip();
        let panes = shots.into_iter().filter_map(|shot| {
            let still = shot.still?;
            let surface = self.compositor.create_surface(&self.queue);
            let viewport = self.viewporter.get_viewport(&surface, &self.queue, Plain);
            let layer = self.layers.create_layer_surface(
                &self.queue,
                surface,
                Layer::Overlay,
                Some("zestshell-capture"),
                Some(&shot.output),
            );
            layer.set_anchor(Anchor::all());
            layer.set_size(0, 0);
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            layer.commit();
            let scale = self.state.desktop.monitor(&shot.monitor);
            let reach = REACH * scale.map_or(1.0, |monitor| monitor.scale);
            let areas = shot.windows.iter().map(|window| window.area).collect();
            Some(Pane {
                monitor: shot.monitor,
                layer,
                viewport,
                dark: still.dark(),
                choice: Choice::new(still.room(), areas, reach.round() as i32),
                windows: shot.windows,
                still,
                drawn: None,
                marks: Vec::new(),
                pool: None,
                size: (0, 0),
                board: Board::default(),
                bar: None,
                touched: None,
                is_configured: false,
                waits: false,
                is_dirty: true,
            })
        });
        let panes: Vec<Pane> = panes.collect();
        let main = self.state.desktop.focused().map(|one| one.name.as_str());
        let mut names = panes.iter().map(|pane| Some(pane.monitor.as_str()));
        self.is_stale = true;
        self.captures.overlay = Some(Overlay {
            goal,
            at: names.position(|name| name == main).unwrap_or(0),
            panes,
            tool: None,
            colour: 0,
            sketch: None,
            is_pressed: false,
        });
    }

    fn close_overlay(&mut self) {
        if let Some(overlay) = self.captures.overlay.take() {
            self.is_stale = true;
            overlay.panes.into_iter().for_each(Pane::destroy);
            self.fonts.forget_images();
            memory::trim();
        }
    }

    pub(super) fn point_capture(&mut self, connection: &Connection, event: &PointerEvent) -> bool {
        let Some(overlay) = &mut self.captures.overlay else {
            return false;
        };
        let Some(at) = overlay.pane_of(&event.surface) else {
            return false;
        };
        let press = overlay.hear(at, event, &mut self.fonts);
        let place = overlay.panes[at].pixel(event.position);
        let icon = overlay.cursor(at, place);
        if let Some(pointer) = &self.pointer
            && !matches!(event.kind, PointerEventKind::Leave { .. })
        {
            let _ = pointer.set_cursor(connection, icon);
        }
        if let Some(press) = press {
            self.press_capture(press);
        }
        true
    }

    pub(super) fn key_capture(&mut self, event: &KeyEvent) -> bool {
        if self.state.dialog().is_some() {
            return false;
        }
        let Some(overlay) = &mut self.captures.overlay else {
            return false;
        };
        if let Some(press) = overlay.key(event, self.held, &mut self.fonts) {
            self.press_capture(press);
        }
        true
    }

    fn press_capture(&mut self, press: Press) {
        let Some(overlay) = &mut self.captures.overlay else {
            return;
        };
        let fonts = &mut self.fonts;
        match press {
            Press::Tool(tool) => {
                overlay.end_sketch(fonts);
                overlay.tool = (overlay.tool != Some(tool)).then_some(tool);
            }
            Press::Colour(colour) => overlay.colour = colour,
            Press::Undo => overlay.undo(fonts),
            Press::Sound => {
                if let Goal::Film { sound } = &mut overlay.goal {
                    *sound = !*sound;
                }
            }
            Press::Cancel => return self.close_overlay(),
            Press::Copy | Press::Save if overlay.goal == Goal::Picture => {
                overlay.end_sketch(fonts);
                let cut = overlay.cut();
                self.close_overlay();
                if let Some(taken) = cut {
                    let copies = press == Press::Copy;
                    self.deliver(taken.still, copies, !copies);
                }
                return;
            }
            Press::Record => {
                if let Goal::Film { sound } = overlay.goal {
                    let cut = overlay.cut();
                    self.close_overlay();
                    if let Some(taken) = cut {
                        self.record(taken, sound);
                    }
                }
                return;
            }
            Press::Copy | Press::Save => return,
        }
        overlay.soil();
    }

    fn record(&mut self, taken: Taken, sound: bool) {
        let job = record::Job {
            monitor: taken.monitor,
            area: Some(taken.area),
            window: taken.window,
            sound,
        };
        let job = job.words();
        let words = ["record", "start"].into_iter();
        let words: Vec<&str> = words.chain(job.iter().map(String::as_str)).collect();
        if let Some(command) = work::command(&words) {
            self.state.handle(Message::Capture(command), None, None);
            self.after_message();
        }
    }

    fn deliver(&self, still: Still, copies: bool, saves: bool) {
        let folder = files::expand(&self.state.config.captures.pictures);
        let job = Job {
            still,
            copies,
            folder: saves.then_some(folder),
        };
        let heard = self.heard.clone();
        std::thread::spawn(move || {
            let _ = heard.send(Heard::Captured(Box::new(file::deliver(job))));
        });
    }

    fn no_picture(&mut self, reason: String) {
        let title = tr!("There is no screenshot").to_owned();
        let icon = "triangle-alert";
        self.state
            .say("screenshot", icon, title, reason, Urgency::Normal);
        self.after_message();
    }

    pub(super) fn captured(&mut self, done: Done) {
        let title = match (&done.file, done.is_copied) {
            (Some(_), true) => tr!("Screenshot copied and saved"),
            (Some(_), false) => tr!("Screenshot saved"),
            (None, true) => tr!("Screenshot copied"),
            (None, false) => return self.no_picture(done.problems.join("\n")),
        };
        let size = format!("{} × {}", done.size.0, done.size.1);
        let file = done.file.as_deref().map(short);
        let lines = file.into_iter().chain([size]).chain(done.problems);
        let note = Note {
            icon: "camera".into(),
            title: title.into(),
            body: lines.collect::<Vec<_>>().join("\n"),
            picture: done.picture,
            ..Note::default()
        };
        self.state.say_file(note, done.file);
        if self.state.config.captures.sound
            && let Err(error) = process::start(SHUTTER)
        {
            eprintln!("zestshell: {error}");
        }
    }

    pub(super) fn capture_configured(
        &mut self,
        layer: &LayerSurface,
        configure: &LayerSurfaceConfigure,
    ) -> bool {
        let Some(overlay) = &mut self.captures.overlay else {
            return false;
        };
        let Some(at) = overlay.pane_of(layer.wl_surface()) else {
            return false;
        };
        let pane = &mut overlay.panes[at];
        pane.size = configure.new_size;
        pane.touched = None;
        pane.is_configured = true;
        pane.waits = false;
        pane.is_dirty = true;
        true
    }

    pub(super) fn capture_closed(&mut self, surface: &WlSurface) -> bool {
        let is_own = |overlay: &Overlay| overlay.pane_of(surface).is_some();
        let is_own = self.captures.overlay.as_ref().is_some_and(is_own);
        if is_own {
            self.close_overlay();
        }
        is_own
    }

    pub(super) fn capture_shown(&mut self, surface: &WlSurface) {
        if let Some(overlay) = &mut self.captures.overlay
            && let Some(at) = overlay.pane_of(surface)
        {
            overlay.panes[at].waits = false;
        }
    }

    pub(super) fn capture_words(&self) -> Option<(&'static str, &'static str)> {
        let overlay = self.captures.overlay.as_ref()?;
        let title = match overlay.goal {
            Goal::Picture => tr!("Screenshot"),
            Goal::Film { .. } => tr!("Recording"),
        };
        Some((title, lang::tr(HINT)))
    }

    pub(super) fn draw_capture(&mut self) {
        let Some(mut overlay) = self.captures.overlay.take() else {
            return;
        };
        let has_area = overlay.has_area();
        for at in 0..overlay.panes.len() {
            let shown = overlay.shown(at);
            let pane = &mut overlay.panes[at];
            if !pane.is_configured || pane.waits || !pane.is_dirty || pane.size.0 == 0 {
                continue;
            }
            let paint = Paint {
                look: &self.state.look,
                tools: Tools {
                    goal: overlay.goal,
                    tool: overlay.tool,
                    colour: overlay.colour,
                    has_marks: !pane.marks.is_empty(),
                },
                shown,
                has_hint: !has_area,
                sketch: overlay.sketch.as_ref().filter(|_| at == overlay.at),
            };
            let Some((width, height)) = pane.draw(&paint, &self.shm, &mut self.fonts) else {
                eprintln!("zestshell: there is no memory for a window");
                self.captures.overlay = Some(overlay);
                return self.close_overlay();
            };
            pane.viewport.set_destination(width, height);
            let surface = pane.layer.wl_surface();
            surface.frame(&self.queue, FrameCallbackData(surface.clone()));
            pane.layer.commit();
            pane.waits = true;
            pane.is_dirty = false;
        }
        self.captures.overlay = Some(overlay);
    }
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

fn short(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Shell {
    pub(super) fn hear_recorder(&mut self, words: &[&str]) -> Result<(), String> {
        match words {
            ["on"] => {
                self.state.recording = Some(time::seconds());
                self.follow_recorder();
            }
            ["off"] => self.state.recording = None,
            ["saved", file, reason] => {
                let title = if reason.is_empty() {
                    tr!("The recording is saved")
                } else {
                    tr!("The recording ended early")
                };
                self.tell_recording(title, reason, Some(PathBuf::from(file)));
            }
            ["failed", reason] => self.tell_recording(tr!("The recording failed"), reason, None),
            _ => return Err(format!("recording {} is not known", words.join(" "))),
        }
        self.after_message();
        Ok(())
    }

    fn tell_recording(&mut self, title: &str, reason: &str, file: Option<PathBuf>) {
        let name = file.as_deref().map(short);
        let reason = Some(sentence(reason)).filter(|reason| !reason.is_empty());
        let lines: Vec<String> = name.into_iter().chain(reason).collect();
        let note = Note {
            icon: "video".into(),
            title: title.into(),
            body: lines.join("\n"),
            ..Note::default()
        };
        self.state.say_file(note, file);
    }

    pub(super) fn follow_recorder(&mut self) {
        let Some(running) = record::running() else {
            return;
        };
        self.state.recording = running.since.or(self.state.recording);
        if self.captures.watched == Some(running.pid) {
            return;
        }
        let Some(recorder) = running.watched() else {
            return;
        };
        let pid = running.pid;
        let source = Generic::new(recorder, Interest::READ, Trigger::Level);
        let added = self.handle.insert_source(source, move |_, _, shell| {
            shell.recorder_ended(&running);
            Ok(PostAction::Remove)
        });
        if added.is_ok() {
            self.captures.watched = Some(pid);
        }
    }

    fn recorder_ended(&mut self, running: &Running) {
        self.captures.watched = None;
        if record::forget(running.pid) {
            self.state.recording = None;
            let reason = tr!("The recorder ended by itself. The file has the part until then");
            let title = tr!("The recording stopped");
            self.tell_recording(title, reason, Some(running.file.clone()));
            self.after_message();
        }
    }
}
