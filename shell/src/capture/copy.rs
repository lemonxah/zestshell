use super::still::Shape;
use smithay_client_toolkit::reexports::client::{Proxy, WEnum};
use smithay_client_toolkit::reexports::protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    Event, Flags, ZwlrScreencopyFrameV1,
};
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};

pub const VERSION: u32 = 3;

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

pub struct Copy {
    frame: ZwlrScreencopyFrameV1,
    shape: Option<Shape>,
    memory: Option<Memory>,
    waits_for_change: bool,
    is_flipped: bool,
}

impl Copy {
    pub fn new(
        frame: ZwlrScreencopyFrameV1,
        memory: Option<Memory>,
        waits_for_change: bool,
    ) -> Self {
        Self {
            frame,
            shape: None,
            memory,
            waits_for_change,
            is_flipped: false,
        }
    }

    pub fn is_of(&self, frame: &ZwlrScreencopyFrameV1) -> bool {
        self.frame == *frame
    }

    pub fn hear(&mut self, event: Event, shm: &Shm) -> Result<bool, String> {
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
                if self.frame.version() < VERSION {
                    self.start(shm)?;
                }
            }
            Event::BufferDone => self.start(shm)?,
            Event::Flags {
                flags: WEnum::Value(flags),
            } => self.is_flipped = flags.contains(Flags::YInvert),
            Event::Ready { .. } => return Ok(true),
            Event::Failed => return Err("the compositor gives no picture".into()),
            _ => {}
        }
        Ok(false)
    }

    fn start(&mut self, shm: &Shm) -> Result<(), String> {
        let shape = self
            .shape
            .ok_or("the compositor has no known picture format")?;
        let known = self.memory.take().filter(|memory| memory.shape == shape);
        let memory = known.map_or_else(|| Memory::new(shape, shm), Ok)?;
        let buffer = memory.buffer.wl_buffer();
        if self.waits_for_change && self.frame.version() >= 2 {
            self.frame.copy_with_damage(buffer);
        } else {
            self.frame.copy(buffer);
        }
        self.memory = Some(memory);
        Ok(())
    }

    pub fn finish(mut self) -> Option<(Memory, bool)> {
        let is_flipped = self.is_flipped;
        self.memory.take().map(|memory| (memory, is_flipped))
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.frame.destroy();
    }
}
