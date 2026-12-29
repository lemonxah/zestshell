use super::copy::{Copy, Memory, VERSION};
use super::record::{self, Encoder, Film, Job, Running};
use super::select::Area;
use super::{NO_PROTOCOL, file};
use crate::config::{self, Config};
use crate::remote;
use rustix::event::{PollFd, PollFlags, Timespec};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputInfo, OutputState};
use smithay_client_toolkit::reexports::client::backend::WaylandError;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::wl_output::{Transform, WlOutput};
use smithay_client_toolkit::reexports::client::{Connection, EventQueue, QueueHandle};
use smithay_client_toolkit::reexports::protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self, ZwlrScreencopyFrameV1,
};
use smithay_client_toolkit::reexports::protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::{
    self, ZwlrScreencopyManagerV1,
};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::signal::unix::{SignalKind, signal};
use zestshell_common::files;
use zestshell_common::time::{self, Time};

pub const STARTED: &str = "started";
const PIPE: usize = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(20);
const LONGEST_END: Duration = Duration::from_secs(20);

struct Reel {
    registry: RegistryState,
    outputs: OutputState,
    shm: Shm,
    copy: Option<Copy>,
    told: Option<Result<(), String>>,
    watched: Option<(WlOutput, Layout)>,
    ending: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    room: (i32, i32),
    logical: (i32, i32),
    turn: Transform,
}

struct Frame;
struct Manager;

impl Dispatch2<ZwlrScreencopyManagerV1, Reel> for Manager {
    fn event(
        &self,
        _: &mut Reel,
        _: &ZwlrScreencopyManagerV1,
        _: zwlr_screencopy_manager_v1::Event,
        _: &Connection,
        _: &QueueHandle<Reel>,
    ) {
    }
}

impl Dispatch2<ZwlrScreencopyFrameV1, Reel> for Frame {
    fn event(
        &self,
        reel: &mut Reel,
        frame: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &Connection,
        _: &QueueHandle<Reel>,
    ) {
        let Some(copy) = reel.copy.as_mut().filter(|copy| copy.is_of(frame)) else {
            return;
        };
        match copy.hear(event, &reel.shm) {
            Ok(false) => {}
            Ok(true) => reel.told = Some(Ok(())),
            Err(error) => reel.told = Some(Err(error)),
        }
    }
}

impl OutputHandler for Reel {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        let now = self.outputs.info(&output).as_ref().and_then(layout);
        if let Some((watched, before)) = &self.watched
            && *watched == output
            && now != Some(*before)
        {
            self.ending = Some("the size of the monitor changed");
        }
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        let mut watched = self.watched.iter();
        if watched.any(|(watched, _)| *watched == output) {
            self.ending = Some("the monitor is gone");
        }
    }
}

impl ShmHandler for Reel {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Reel {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState];
}

delegate_registry!(Reel);
delegate_dispatch2!(Reel);

fn heard<T>(done: Result<T, WaylandError>) -> Result<(), String> {
    match done {
        Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
        Err(error) => Err(format!("the compositor: {error}")),
        Ok(_) => Ok(()),
    }
}

struct Camera {
    connection: Connection,
    queue: EventQueue<Reel>,
    reel: Reel,
    manager: ZwlrScreencopyManagerV1,
    output: WlOutput,
    region: Option<Area>,
}

impl Camera {
    fn ask(&mut self, memory: Option<Memory>, waits_for_change: bool) {
        let (handle, output) = (self.queue.handle(), &self.output);
        let frame = match self.region {
            Some(area) => self.manager.capture_output_region(
                1,
                output,
                area.x,
                area.y,
                area.width,
                area.height,
                &handle,
                Frame,
            ),
            None => self.manager.capture_output(1, output, &handle, Frame),
        };
        self.reel.told = None;
        self.reel.copy = Some(Copy::new(frame, memory, waits_for_change));
    }

    fn wait(&mut self, time: Duration) -> Result<(), String> {
        let told = |error: &dyn std::fmt::Display| format!("the compositor: {error}");
        self.queue
            .dispatch_pending(&mut self.reel)
            .map_err(|error| told(&error))?;
        heard(self.connection.flush())?;
        let Some(guard) = self.queue.prepare_read() else {
            return Ok(());
        };
        let time = Timespec {
            tv_sec: time.as_secs() as _,
            tv_nsec: time.subsec_nanos().into(),
        };
        let mut wanted = [PollFd::from_borrowed_fd(
            guard.connection_fd(),
            PollFlags::IN,
        )];
        let count = rustix::event::poll(&mut wanted, Some(&time)).unwrap_or(0);
        let is_there = count > 0 && !wanted[0].revents().is_empty();
        if is_there {
            heard(guard.read())?;
            self.queue
                .dispatch_pending(&mut self.reel)
                .map_err(|error| told(&error))?;
        }
        Ok(())
    }

    fn taken(&mut self) -> Option<Result<(Memory, bool), String>> {
        let told = self.reel.told.take()?;
        let copy = self.reel.copy.take()?;
        Some(told.and_then(|()| {
            copy.finish()
                .ok_or_else(|| "there is no picture".to_owned())
        }))
    }

    fn first(&mut self, memory: Option<Memory>) -> Result<(Memory, bool), String> {
        self.ask(memory, false);
        let end = Instant::now() + PATIENCE;
        while Instant::now() < end {
            self.wait(STEP)?;
            if let Some(taken) = self.taken() {
                return taken;
            }
        }
        Err("the compositor gives no picture".into())
    }
}

fn layout(info: &OutputInfo) -> Option<Layout> {
    let mode = info.modes.iter().find(|mode| mode.current)?.dimensions;
    let room = if super::still::is_sideways(info.transform) {
        (mode.1, mode.0)
    } else {
        mode
    };
    let scale = info.scale_factor.max(1);
    let logical = info
        .logical_size
        .unwrap_or((room.0 / scale, room.1 / scale));
    Some(Layout {
        room,
        logical,
        turn: info.transform,
    })
}

fn open(job: &Job) -> Result<(Camera, Area, Transform), String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let connection = Connection::connect_to_env().map_err(|error| text(&error))?;
    let (globals, mut queue) =
        registry_queue_init::<Reel>(&connection).map_err(|error| text(&error))?;
    let handle = queue.handle();
    let manager = globals
        .bind(&handle, 1..=VERSION, Manager)
        .map_err(|_| NO_PROTOCOL)?;
    let mut reel = Reel {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        shm: Shm::bind(&globals, &handle).map_err(|error| text(&error))?,
        copy: None,
        told: None,
        watched: None,
        ending: None,
    };
    for _ in 0..2 {
        queue.roundtrip(&mut reel).map_err(|error| text(&error))?;
    }
    let found = reel.outputs.outputs().find_map(|output| {
        let info = reel.outputs.info(&output)?;
        (info.name.as_deref() == Some(job.monitor.as_str())).then_some((output, info))
    });
    let (output, info) = found.ok_or_else(|| format!("there is no monitor {}", job.monitor))?;
    let layout = layout(&info).ok_or("the size of the monitor is not known")?;
    let part = record::part(job.area, layout.room, layout.logical);
    reel.watched = Some((output.clone(), layout));
    let camera = Camera {
        connection,
        queue,
        reel,
        manager,
        output,
        region: part.region,
    };
    Ok((camera, part.crop, layout.turn))
}

fn watch_signals() -> Result<Arc<AtomicBool>, String> {
    let ends = Arc::new(AtomicBool::new(false));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let kinds = [
        SignalKind::terminate(),
        SignalKind::interrupt(),
        SignalKind::hangup(),
    ];
    let guard = runtime.enter();
    let [terminate, interrupt, hangup] = kinds.map(signal);
    let told = |error: std::io::Error| error.to_string();
    let mut terminate = terminate.map_err(told)?;
    let mut interrupt = interrupt.map_err(told)?;
    let mut hangup = hangup.map_err(told)?;
    drop(guard);
    let heard = ends.clone();
    std::thread::spawn(move || {
        runtime.block_on(async {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
                _ = hangup.recv() => {}
            }
        });
        heard.store(true, Ordering::Relaxed);
    });
    Ok(ends)
}

struct Writer {
    child: Child,
    input: Option<ChildStdin>,
    problems: Option<JoinHandle<String>>,
}

impl Writer {
    fn start(film: &Film<'_>, path: &Path) -> Result<Self, String> {
        let arguments = film
            .arguments(path)
            .ok_or("the picture format is unknown")?;
        let mut child = Command::new("ffmpeg")
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("ffmpeg: {error}"))?;
        let input = child.stdin.take();
        let problems = child.stderr.take().map(|mut output| {
            std::thread::spawn(move || {
                let mut text = Vec::new();
                let _ = output.read_to_end(&mut text);
                String::from_utf8_lossy(&text).into_owned()
            })
        });
        Ok(Self {
            child,
            input,
            problems,
        })
    }

    fn write(&mut self, memory: &mut Memory) -> std::io::Result<()> {
        let shape = memory.shape;
        let input = self.input.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
        let (line, stride) = (shape.width as usize * shape.depth(), shape.stride as usize);
        let bytes = memory.bytes();
        if line == stride {
            return input.write_all(bytes);
        }
        for part in bytes.chunks_exact(stride) {
            input.write_all(&part[..line])?;
        }
        Ok(())
    }

    fn grow(&self) {
        if let Some(input) = &self.input {
            let _ = rustix::pipe::fcntl_setpipe_size(input, PIPE);
        }
    }

    fn end(mut self) -> Result<(), String> {
        drop(self.input.take());
        let end = Instant::now() + LONGEST_END;
        let mut is_ended = false;
        while Instant::now() < end && !is_ended {
            is_ended = !matches!(self.child.try_wait(), Ok(None));
            if !is_ended {
                std::thread::sleep(STEP);
            }
        }
        if !is_ended {
            let _ = self.child.kill();
        }
        let status = self.child.wait().map_err(|error| error.to_string())?;
        let problems = self
            .problems
            .take()
            .and_then(|reading| reading.join().ok())
            .unwrap_or_default();
        if status.success() {
            Ok(())
        } else {
            Err(record::last_line(&problems))
        }
    }
}

pub fn due(time: Duration, rate: u32) -> u64 {
    (time.as_nanos() * u128::from(rate) / 1_000_000_000) as u64 + 1
}

fn when(frame: u64, rate: u32) -> Duration {
    Duration::from_nanos((u128::from(frame) * 1_000_000_000).div_ceil(u128::from(rate)) as u64)
}

fn follow(
    camera: &mut Camera,
    writer: &mut Writer,
    mut shown: Memory,
    rate: u32,
    ends: &AtomicBool,
) -> Result<(), String> {
    let start = Instant::now();
    let mut spare = None;
    let mut written = 1;
    let mut fails_since: Option<Instant> = None;
    while !ends.load(Ordering::Relaxed) {
        while written < due(start.elapsed(), rate) && !ends.load(Ordering::Relaxed) {
            if writer.write(&mut shown).is_err() {
                return Err(String::new());
            }
            written += 1;
        }
        if camera.reel.copy.is_none() {
            camera.ask(spare.take(), true);
        }
        let next = when(written, rate);
        while start.elapsed() < next && !ends.load(Ordering::Relaxed) {
            camera.wait(next.saturating_sub(start.elapsed()))?;
            if let Some(reason) = camera.reel.ending {
                return Err(reason.into());
            }
            match camera.taken() {
                Some(Ok((memory, _))) => {
                    if memory.shape != shown.shape {
                        return Err("the size of the monitor changed".into());
                    }
                    spare = Some(std::mem::replace(&mut shown, memory));
                    fails_since = None;
                }
                Some(Err(error)) => {
                    let since = *fails_since.get_or_insert_with(Instant::now);
                    if since.elapsed() > PATIENCE {
                        return Err(error);
                    }
                }
                None => {}
            }
        }
    }
    Ok(())
}

fn tell(words: &[&str]) {
    let _ = remote::tell(words);
}

fn title(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn run(job: &Job) -> Result<(), String> {
    let ends = watch_signals()?;
    let config = Config::load(&config::file()).unwrap_or_default().captures;
    let (mut camera, crop, turn) = open(job)?;
    let (memory, is_flipped) = camera.first(None)?;
    let shape = memory.shape;
    let crop = record::fitted(crop, shape.upright(turn));
    let size = (crop.width, crop.height);
    let encoders = Encoder::all(record::cards());
    let encoder = record::choose(encoders, |encoder| {
        record::works(encoder, size, config.frames)
    })?;
    let film = Film {
        shape,
        turn,
        is_flipped,
        crop,
        rate: config.frames,
        sound: job.sound,
        encoder: &encoder,
    };
    let folder = files::expand(&config.videos);
    let (_, path) = file::create(&folder, &file::name("Recording", &Time::now()), "mp4")?;
    let done = film_to(&path, &film, &mut camera, memory, &ends);
    record::forget(std::process::id() as i32);
    if done.is_err() && path.metadata().is_ok_and(|about| about.len() == 0) {
        let _ = std::fs::remove_file(&path);
    }
    done
}

fn film_to(
    path: &Path,
    film: &Film<'_>,
    camera: &mut Camera,
    memory: Memory,
    ends: &AtomicBool,
) -> Result<(), String> {
    let mut running = Running {
        pid: std::process::id() as i32,
        since: None,
        file: path.to_owned(),
    };
    running.write()?;
    let mut writer = Writer::start(film, path)?;
    let (mut memory, _) = camera.first(Some(memory))?;
    if writer.write(&mut memory).is_err() {
        return Err(writer.end().err().unwrap_or_else(|| "ffmpeg ended".into()));
    }
    writer.grow();
    running.since = Some(time::seconds());
    running.write()?;
    tell(&["recording", "on"]);
    let _ = writeln!(std::io::stdout(), "{STARTED}");
    let followed = follow(camera, &mut writer, memory, film.rate, ends);
    tell(&["recording", "off"]);
    let ended = writer.end();
    record::forget(running.pid);
    let is_there = path.metadata().is_ok_and(|about| about.len() > 0);
    let reason = match (followed, ended) {
        (_, Err(error)) if !ends.load(Ordering::Relaxed) => error,
        (Err(error), _) => error,
        _ => String::new(),
    };
    if is_there {
        tell(&["recording", "saved", &title(path), &reason]);
        Ok(())
    } else {
        tell(&["recording", "failed", &reason]);
        Err(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_follow_the_clock() {
        for rate in [1, 24, 30, 60, 120] {
            assert_eq!(due(Duration::ZERO, rate), 1);
            assert_eq!(due(Duration::from_secs(3), rate), u64::from(rate) * 3 + 1);
            for frame in [1, 2, 7, 1000] {
                let at = when(frame, rate);
                assert_eq!(due(at, rate), frame + 1, "{rate} {frame}");
                assert_eq!(due(at - Duration::from_nanos(1), rate), frame);
            }
        }
    }
}
