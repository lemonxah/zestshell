use super::styles::{self, BAR, NOTES, PRESET, PREVIEW};
use crate::config::{Config, Edge};
use crate::desktop::{Monitor, Named, Workspace};
use crate::dress::Preset;
use crate::look::Look;
use crate::notes::Toast;
use crate::services::notes::{Note, Urgency};
use crate::state::State;
use crate::view::{View, bar, notes};
use crate::walls::Walls;
use image::RgbaImage;
use std::path::PathBuf;
use zestshell_common::{files, tr};
use zestshell_ui::scene::{self, Wallpaper};
use zestshell_ui::{Board, Canvas, Fonts, Length, Picture, Rect, Size, column};

const FOLDER: &str = "zestshell/drawn";
const LARGEST_SIDE: f64 = 4096.0;
const EDGE: f32 = 8.0;
const MONITOR: &str = "A";
const PARTS: [&str; 3] = ["launcher", "workspaces", "clock"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Bar(Preset),
    Note(Preset),
    Notes,
}

impl Subject {
    pub fn named(id: &str, option: Option<&str>) -> Option<Self> {
        let preset = || Preset::named(option?);
        match styles::split(id) {
            Some((BAR, PRESET)) => Some(Self::Bar(preset()?)),
            Some((NOTES, PRESET)) => Some(Self::Note(preset()?)),
            _ => (id == PREVIEW && option.is_none()).then_some(Self::Notes),
        }
    }

    pub fn of(self) -> &'static str {
        match self {
            Self::Bar(_) => BAR,
            Self::Note(_) | Self::Notes => NOTES,
        }
    }

    pub fn preset(self) -> Option<Preset> {
        match self {
            Self::Bar(preset) | Self::Note(preset) => Some(preset),
            Self::Notes => None,
        }
    }
}

pub struct Studio {
    fonts: Fonts,
    family: String,
    wallpaper: Wallpaper,
}

impl Default for Studio {
    fn default() -> Self {
        let family = Config::default().font;
        Self {
            fonts: Fonts::new(&family),
            family,
            wallpaper: Wallpaper::default(),
        }
    }
}

fn sample(mut config: Config, look: Look, subject: Subject) -> State {
    if let Subject::Bar(_) = subject {
        let [left, centre, right] = PARTS.map(|part| vec![part.to_owned()]);
        (config.bar.left, config.bar.centre, config.bar.right) = (left, centre, right);
        config.bar.hidden.clear();
        config.bar.same.clear();
    }
    let (orders, _) = tokio::sync::mpsc::unbounded_channel();
    let mut state = State::bare(config, look, orders);
    let named = |id: i64| Named {
        id,
        name: id.to_string(),
    };
    state.desktop.monitors = vec![Monitor {
        name: MONITOR.into(),
        scale: 1.0,
        active_workspace: named(1),
        focused: true,
        ..Monitor::default()
    }];
    let workspaces = (1..=3).map(|id| Workspace {
        id,
        name: id.to_string(),
        monitor: MONITOR.into(),
        ..Workspace::default()
    });
    state.desktop.workspaces = workspaces.collect();
    let plain = Note {
        id: 1,
        app: files::NAME.into(),
        icon: "camera".into(),
        title: tr!("Screenshot copied").into(),
        body: "1920 × 1080".into(),
        time: state.now,
        ..Note::default()
    };
    let critical = Note {
        id: 2,
        icon: "battery-low".into(),
        title: tr!("The battery is low").into(),
        body: "9 %".into(),
        urgency: Urgency::Critical,
        ..plain.clone()
    };
    let count = if subject == Subject::Notes { 2 } else { 1 };
    let notes = [plain, critical].into_iter().take(count);
    let toasts = notes.map(|note| Toast { note, until: None });
    state.notes.toasts = toasts.collect();
    state
}

fn over(below: &mut RgbaImage, above: &[u8]) {
    let pixels = below.as_chunks_mut::<4>().0.iter_mut();
    for (pixel, own) in pixels.zip(above.as_chunks::<4>().0) {
        let rest = u16::from(255 - own[3]);
        for (part, own) in pixel.iter_mut().zip(own) {
            let under = (u16::from(*part) * rest + 127) / 255;
            *part = (u16::from(*own) + under).min(255) as u8;
        }
    }
}

impl Studio {
    fn wear(&mut self, family: &str) {
        if self.family != family {
            family.clone_into(&mut self.family);
            self.fonts = Fonts::new(family);
        }
    }

    fn put(
        &mut self,
        ground: &mut RgbaImage,
        view: View,
        area: Rect,
        scale: f32,
        look: &Look,
    ) -> Option<()> {
        let (wide, high) = ground.dimensions();
        let size = Size::new(wide as f32 / scale, high as f32 / scale);
        let view = view
            .width(Length::Px(area.width))
            .height(Length::Px(area.height));
        let view = column([view]).edges(area.y, 0.0, 0.0, area.x);
        let mut layer = vec![0; wide as usize * high as usize * 4];
        let mut board = Board::default();
        board.show(view);
        let mut canvas = Canvas::new(&mut layer, wide, high, scale)?;
        board.draw(&mut canvas, size, &mut self.fonts, look.text);
        let blurred = scene::blurred(ground, scale);
        let mut below = Canvas::new(ground.as_flat_samples_mut().samples, wide, high, scale)?;
        for (rect, radius) in board.glass() {
            let side = |side: f32| (side * scale).round().max(0.0) as u32;
            let (x, y) = (side(rect.x), side(rect.y));
            let room = (
                side(rect.width).min(wide.saturating_sub(x)),
                side(rect.height).min(high.saturating_sub(y)),
            );
            if room.0 == 0 || room.1 == 0 {
                continue;
            }
            let part = image::imageops::crop_imm(&blurred, x, y, room.0, room.1).to_image();
            let part = Picture::from_rgba(room.0, room.1, part.into_raw())?;
            below.picture(rect, radius, &part, true);
        }
        over(ground, &layer);
        Some(())
    }

    pub fn draw(
        &mut self,
        config: &Config,
        look: Look,
        subject: Subject,
        size: (f64, f64),
        scale: f64,
    ) -> Option<RgbaImage> {
        let side = |side: f64| (side * scale).round().clamp(1.0, LARGEST_SIDE) as u32;
        let (wide, high) = (side(size.0), side(size.1));
        let colours = [look.accent, look.second];
        let wallpaper = Walls::load().background();
        let mut ground = self
            .wallpaper
            .behind(wallpaper.as_deref(), colours, (wide, high))?;
        self.wear(&config.font);
        let state = sample(config.clone(), look, subject);
        let (width, height) = (size.0 as f32, size.1 as f32);
        let scale = scale as f32;
        if let Subject::Bar(_) = subject {
            let own = &state.config.bar;
            let thick = own.thickness() as f32 + own.dress(&look).spill();
            let area = match own.place {
                Edge::Top => Rect::new(0.0, 0.0, width, thick),
                Edge::Bottom => Rect::new(0.0, height - thick, width, thick),
                Edge::Left => Rect::new(0.0, 0.0, thick, height),
                Edge::Right => Rect::new(width - thick, 0.0, thick, height),
            };
            self.put(&mut ground, bar::bar(&state, MONITOR), area, scale, &look)?;
            return Some(ground);
        }
        let own = &state.config.notifications;
        let mut board = Board::default();
        board.show(notes::toasts(&state));
        let room = Size::new(4096.0, 4096.0);
        let needed = board.size(room, &mut self.fonts, scale);
        let apart = (EDGE - own.dress(&look).spill()).max(0.0);
        let around = 2.0 * apart;
        let by = ((width - around) / needed.width).min((height - around) / needed.height);
        let by = by.clamp(0.1, 1.0);
        let (width, height) = (width / by, height / by);
        let middle = (width - needed.width) / 2.0;
        let area = if subject == Subject::Notes {
            let x = if own.place.is_left() {
                apart
            } else if own.place.is_right() {
                width - apart - needed.width
            } else {
                middle
            };
            let y = if own.place.is_below() {
                height - apart - needed.height
            } else {
                apart
            };
            Rect::new(x, y, needed.width, needed.height)
        } else {
            let y = (height - needed.height) / 2.0;
            Rect::new(middle, y, needed.width, needed.height)
        };
        self.put(&mut ground, notes::toasts(&state), area, scale * by, &look)?;
        Some(ground)
    }
}

pub fn kept(picture: &RgbaImage) -> Result<PathBuf, String> {
    scene::kept(&files::runtime().join(FOLDER), picture)
}
