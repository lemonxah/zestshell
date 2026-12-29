use super::select::Area;
use super::still::Shape;
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::wl_output::{Transform, WlOutput};
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use smithay_client_toolkit::reexports::client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};
use smithay_client_toolkit::reexports::protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1;
use smithay_client_toolkit::reexports::protocols::ext::image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1;
use smithay_client_toolkit::reexports::protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use smithay_client_toolkit::reexports::protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use smithay_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1, FailureReason,
};
use smithay_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1, Options,
};
use smithay_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self, ExtImageCopyCaptureSessionV1,
};
use smithay_client_toolkit::reexports::protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self, Flags, ZwlrScreencopyFrameV1,
};
use smithay_client_toolkit::reexports::protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use std::sync::atomic::{AtomicU32, Ordering};

const SCREENCOPY_VERSION: u32 = 3;
const NO_PICTURE: &str = "the compositor gives no picture";
const NO_FORMAT: &str = "the compositor has no known picture format";

static NUMBER: AtomicU32 = AtomicU32::new(0);

pub struct Quiet;

impl<I: Proxy, D> Dispatch2<I, D> for Quiet {
    fn event(&self, _: &mut D, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<D>) {}
}

pub struct Number(u32);

pub enum News {
    Ready,
    Failed(String),
    Gone,
}

pub trait Copies:
    Dispatch<ExtImageCopyCaptureManagerV1, Quiet>
    + Dispatch<ExtOutputImageCaptureSourceManagerV1, Quiet>
    + Dispatch<ExtForeignToplevelImageCaptureSourceManagerV1, Quiet>
    + Dispatch<ExtImageCaptureSourceV1, Quiet>
    + Dispatch<ExtImageCopyCaptureSessionV1, Number>
    + Dispatch<ExtImageCopyCaptureFrameV1, Number>
    + Dispatch<ZwlrScreencopyManagerV1, Quiet>
    + Dispatch<ZwlrScreencopyFrameV1, Number>
    + 'static
{
    fn copy(&mut self, number: u32) -> Option<(&mut Copy, &Shm)>;
    fn copied(&mut self, number: u32, news: News);
}

enum Event {
    Session(ext_image_copy_capture_session_v1::Event),
    Frame(ext_image_copy_capture_frame_v1::Event),
    Screencopy(zwlr_screencopy_frame_v1::Event),
}

impl Number {
    fn pass<D: Copies>(&self, state: &mut D, event: Event, queue: &QueueHandle<D>) {
        let Some((copy, shm)) = state.copy(self.0) else {
            return;
        };
        let news = copy
            .hear(event, shm, queue)
            .unwrap_or_else(|error| Some(News::Failed(error)));
        if let Some(news) = news {
            state.copied(self.0, news);
        }
    }
}

impl<D: Copies> Dispatch2<ExtImageCopyCaptureSessionV1, D> for Number {
    fn event(
        &self,
        state: &mut D,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &Connection,
        queue: &QueueHandle<D>,
    ) {
        self.pass(state, Event::Session(event), queue);
    }
}

impl<D: Copies> Dispatch2<ExtImageCopyCaptureFrameV1, D> for Number {
    fn event(
        &self,
        state: &mut D,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _: &Connection,
        queue: &QueueHandle<D>,
    ) {
        self.pass(state, Event::Frame(event), queue);
    }
}

impl<D: Copies> Dispatch2<ZwlrScreencopyFrameV1, D> for Number {
    fn event(
        &self,
        state: &mut D,
        _: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &Connection,
        queue: &QueueHandle<D>,
    ) {
        self.pass(state, Event::Screencopy(event), queue);
    }
}

pub struct Memory {
    pool: SlotPool,
    buffer: Buffer,
    pub shape: Shape,
}

impl Memory {
    fn new(shape: Shape, shm: &Shm) -> Result<Self, String> {
        let mut pool = SlotPool::new(shape.bytes(), shm).map_err(|error| error.to_string())?;
        let side = |value: u32| i32::try_from(value).map_err(|error| error.to_string());
        let (width, height) = (side(shape.width)?, side(shape.height)?);
        let (buffer, _) = pool
            .create_buffer(width, height, side(shape.stride)?, shape.format)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            pool,
            buffer,
            shape,
        })
    }

    pub fn bytes(&mut self) -> &[u8] {
        self.buffer.canvas(&mut self.pool).unwrap_or_default()
    }
}

pub struct Picture {
    pub memory: Memory,
    pub turn: Transform,
    pub is_flipped: bool,
}

#[derive(Clone)]
pub enum Subject {
    Monitor {
        output: WlOutput,
        turn: Transform,
        region: Option<Area>,
    },
    Window(ExtForeignToplevelHandleV1),
}

struct Sessions {
    manager: ExtImageCopyCaptureManagerV1,
    monitors: ExtOutputImageCaptureSourceManagerV1,
    windows: Option<ExtForeignToplevelImageCaptureSourceManagerV1>,
}

enum Protocol {
    Sessions(Sessions),
    Screencopy(ZwlrScreencopyManagerV1),
}

pub struct Copier(Protocol);

impl Copier {
    pub fn new<D: Copies>(globals: &GlobalList, queue: &QueueHandle<D>) -> Option<Self> {
        let manager = globals.bind(queue, 1..=1, Quiet).ok();
        let monitors = globals.bind(queue, 1..=1, Quiet).ok();
        if let (Some(manager), Some(monitors)) = (manager, monitors) {
            return Some(Self(Protocol::Sessions(Sessions {
                manager,
                monitors,
                windows: globals.bind(queue, 1..=1, Quiet).ok(),
            })));
        }
        let screencopy = globals.bind(queue, 1..=SCREENCOPY_VERSION, Quiet).ok()?;
        Some(Self(Protocol::Screencopy(screencopy)))
    }

    pub fn takes_regions(&self) -> bool {
        matches!(self.0, Protocol::Screencopy(_))
    }

    pub fn takes_windows(&self) -> bool {
        matches!(&self.0, Protocol::Sessions(sessions) if sessions.windows.is_some())
    }

    pub fn start<D: Copies>(
        &self,
        subject: &Subject,
        has_pointer: bool,
        memory: Option<Memory>,
        waits_for_change: bool,
        queue: &QueueHandle<D>,
    ) -> Option<Copy> {
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let (way, turn) = match (&self.0, subject) {
            (Protocol::Sessions(sessions), subject) => {
                let source = match subject {
                    Subject::Monitor { output, .. } => {
                        sessions.monitors.create_source(output, queue, Quiet)
                    }
                    Subject::Window(window) => {
                        let windows = sessions.windows.as_ref()?;
                        windows.create_source(window, queue, Quiet)
                    }
                };
                let options = if has_pointer {
                    Options::PaintCursors
                } else {
                    Options::empty()
                };
                let manager = &sessions.manager;
                let session = manager.create_session(&source, options, queue, Number(number));
                source.destroy();
                let way = Way::Session {
                    session,
                    frame: None,
                    offer: Offer::default(),
                };
                (way, Transform::Normal)
            }
            (
                Protocol::Screencopy(manager),
                Subject::Monitor {
                    output,
                    turn,
                    region,
                },
            ) => {
                let pointer = i32::from(has_pointer);
                let frame = match region {
                    Some(area) => manager.capture_output_region(
                        pointer,
                        output,
                        area.x,
                        area.y,
                        area.width,
                        area.height,
                        queue,
                        Number(number),
                    ),
                    None => manager.capture_output(pointer, output, queue, Number(number)),
                };
                let way = Way::Screencopy {
                    frame,
                    waits_for_change,
                };
                (way, *turn)
            }
            (Protocol::Screencopy(_), Subject::Window(_)) => return None,
        };
        Some(Copy {
            number,
            way,
            shape: None,
            memory,
            turn,
            is_flipped: false,
            is_wanted: true,
        })
    }
}

#[derive(Debug, Default)]
struct Offer {
    size: Option<(u32, u32)>,
    formats: Vec<Format>,
    is_whole: bool,
}

impl Offer {
    fn open(&mut self) -> &mut Self {
        if self.is_whole {
            *self = Self::default();
        }
        self
    }

    fn shape(&self) -> Option<Shape> {
        let (width, height) = self.size.filter(|_| self.is_whole)?;
        let mut shapes = self
            .formats
            .iter()
            .filter_map(|format| Shape::packed(*format, width, height));
        shapes.next()
    }
}

enum Way {
    Session {
        session: ExtImageCopyCaptureSessionV1,
        frame: Option<ExtImageCopyCaptureFrameV1>,
        offer: Offer,
    },
    Screencopy {
        frame: ZwlrScreencopyFrameV1,
        waits_for_change: bool,
    },
}

pub struct Copy {
    number: u32,
    way: Way,
    shape: Option<Shape>,
    memory: Option<Memory>,
    turn: Transform,
    is_flipped: bool,
    is_wanted: bool,
}

impl Copy {
    pub fn is(&self, number: u32) -> bool {
        self.number == number
    }

    pub fn goes_on(&self) -> bool {
        matches!(self.way, Way::Session { .. })
    }

    pub fn again<D: Copies>(
        &mut self,
        memory: Option<Memory>,
        shm: &Shm,
        queue: &QueueHandle<D>,
    ) -> Result<(), String> {
        self.memory = memory;
        self.is_wanted = true;
        match &self.way {
            Way::Session { offer, .. } if offer.is_whole => self.request(shm, queue),
            _ => Ok(()),
        }
    }

    pub fn finish(&mut self) -> Option<Picture> {
        Some(Picture {
            memory: self.memory.take()?,
            turn: self.turn,
            is_flipped: self.is_flipped,
        })
    }

    fn hear<D: Copies>(
        &mut self,
        event: Event,
        shm: &Shm,
        queue: &QueueHandle<D>,
    ) -> Result<Option<News>, String> {
        match event {
            Event::Session(event) => self.hear_session(event, shm, queue),
            Event::Frame(event) => self.hear_frame(event, shm, queue),
            Event::Screencopy(event) => self.hear_screencopy(event, shm, queue),
        }
    }

    fn hear_session<D: Copies>(
        &mut self,
        event: ext_image_copy_capture_session_v1::Event,
        shm: &Shm,
        queue: &QueueHandle<D>,
    ) -> Result<Option<News>, String> {
        use ext_image_copy_capture_session_v1::Event;
        let Way::Session { offer, .. } = &mut self.way else {
            return Ok(None);
        };
        match event {
            Event::BufferSize { width, height } => offer.open().size = Some((width, height)),
            Event::ShmFormat {
                format: WEnum::Value(format),
            } => offer.open().formats.push(format),
            Event::Done => {
                offer.is_whole = true;
                self.shape = offer.shape();
                if self.is_wanted {
                    self.request(shm, queue)?;
                }
            }
            Event::Stopped => return Ok(Some(News::Gone)),
            _ => {}
        }
        Ok(None)
    }

    fn hear_frame<D: Copies>(
        &mut self,
        event: ext_image_copy_capture_frame_v1::Event,
        shm: &Shm,
        queue: &QueueHandle<D>,
    ) -> Result<Option<News>, String> {
        use ext_image_copy_capture_frame_v1::Event;
        match event {
            Event::Transform {
                transform: WEnum::Value(turn),
            } => self.turn = turn,
            Event::Ready => {
                self.end_frame();
                return Ok(Some(News::Ready));
            }
            Event::Failed { reason } => {
                self.end_frame();
                match reason {
                    WEnum::Value(FailureReason::Stopped) => return Ok(Some(News::Gone)),
                    WEnum::Value(FailureReason::BufferConstraints) => {
                        self.is_wanted = true;
                        let used = self.memory.as_ref().map(|memory| memory.shape);
                        if self.shape != used {
                            self.request(shm, queue)?;
                        }
                    }
                    _ => return Err(NO_PICTURE.into()),
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn hear_screencopy<D: Copies>(
        &mut self,
        event: zwlr_screencopy_frame_v1::Event,
        shm: &Shm,
        queue: &QueueHandle<D>,
    ) -> Result<Option<News>, String> {
        use zwlr_screencopy_frame_v1::Event;
        match event {
            Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } => {
                let shape = Shape {
                    format,
                    width,
                    height,
                    stride,
                };
                if self.shape.is_none() && shape.is_known() {
                    self.shape = Some(shape);
                }
                let is_last = |frame: &ZwlrScreencopyFrameV1| frame.version() < SCREENCOPY_VERSION;
                if matches!(&self.way, Way::Screencopy { frame, .. } if is_last(frame)) {
                    self.request(shm, queue)?;
                }
            }
            Event::BufferDone => self.request(shm, queue)?,
            Event::Flags {
                flags: WEnum::Value(flags),
            } => self.is_flipped = flags.contains(Flags::YInvert),
            Event::Ready { .. } => return Ok(Some(News::Ready)),
            Event::Failed => return Err(NO_PICTURE.into()),
            _ => {}
        }
        Ok(None)
    }

    fn request<D: Copies>(&mut self, shm: &Shm, queue: &QueueHandle<D>) -> Result<(), String> {
        let shape = self.shape.ok_or(NO_FORMAT)?;
        let known = self.memory.take().filter(|memory| memory.shape == shape);
        let memory = known.map_or_else(|| Memory::new(shape, shm), Ok)?;
        let buffer = memory.buffer.wl_buffer();
        match &mut self.way {
            Way::Session { session, frame, .. } => {
                let next = session.create_frame(queue, Number(self.number));
                next.attach_buffer(buffer);
                next.damage_buffer(0, 0, shape.width as i32, shape.height as i32);
                next.capture();
                *frame = Some(next);
            }
            Way::Screencopy {
                frame,
                waits_for_change,
            } => {
                if *waits_for_change && frame.version() >= 2 {
                    frame.copy_with_damage(buffer);
                } else {
                    frame.copy(buffer);
                }
            }
        }
        self.memory = Some(memory);
        self.is_wanted = false;
        Ok(())
    }

    fn end_frame(&mut self) {
        if let Way::Session { frame, .. } = &mut self.way
            && let Some(frame) = frame.take()
        {
            frame.destroy();
        }
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.end_frame();
        match &self.way {
            Way::Session { session, .. } => session.destroy(),
            Way::Screencopy { frame, .. } => frame.destroy(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offer_counts_when_it_is_whole_and_a_new_one_replaces_it() {
        let mut offer = Offer::default();
        offer.open().size = Some((30, 20));
        offer.open().formats = vec![Format::Nv12, Format::Bgr888, Format::Xrgb8888];
        assert_eq!(offer.shape(), None);
        offer.is_whole = true;
        let shape = offer.shape().unwrap();
        assert_eq!((shape.format, shape.stride), (Format::Bgr888, 92));
        offer.open().size = Some((40, 20));
        assert_eq!(offer.shape(), None);
        offer.open().formats.push(Format::Argb8888);
        offer.is_whole = true;
        let shape = offer.shape().unwrap();
        assert_eq!((shape.width, shape.stride), (40, 160));
    }
}
