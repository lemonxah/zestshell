use crate::style::RADIUS;
use iced::widget::image::Handle;
use iced::{Point, Rectangle, Size};
use image::{RgbaImage, imageops};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use zestwall_engine::{Area, Canvas, Effects, Fit, Settings, Tints, covered, desk_size};

const UNIT: f32 = 2.5;
const PAUSE: Duration = Duration::from_millis(33);
const SEED: u64 = 7;

#[derive(Default)]
pub struct Show {
    pub pictures: BTreeMap<String, (Handle, Fit)>,
    pub settings: Settings,
    pub tints: Option<Tints>,
}

#[derive(PartialEq)]
struct Key {
    handle: Handle,
    size: (u32, u32),
    part: [i32; 4],
}

#[derive(Default)]
pub struct Stage {
    canvas: Option<Canvas>,
    effects: Option<Effects>,
    bases: BTreeMap<String, (Key, RgbaImage)>,
    shown: BTreeMap<String, Handle>,
    next: Option<Instant>,
    is_asleep: bool,
}

pub fn area(area: Rectangle) -> Area {
    Area::new(area.x, area.y, area.width, area.height)
}

fn units(area: Rectangle) -> Area {
    Area::new(
        area.x * UNIT,
        area.y * UNIT,
        area.width * UNIT,
        area.height * UNIT,
    )
}

pub fn cut(fit: Fit, whole: zestwall_engine::Size, own: Area, desk: Area) -> Area {
    if fit.spreads(whole, desk.size(), own.size()) {
        let inside = Area::new(own.x - desk.x, own.y - desk.y, own.width, own.height);
        covered(inside, desk.size(), whole)
    } else {
        covered(Area::of(own.size()), own.size(), whole)
    }
}

pub fn pixels(handle: &Handle) -> Option<RgbaImage> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return None;
    };
    RgbaImage::from_raw(*width, *height, pixels.to_vec())
}

pub fn round(picture: &mut RgbaImage, radius: f32) {
    let (width, height) = picture.dimensions();
    let corner = radius.ceil() as u32;
    let far = |at: u32, count: u32| {
        let at = at as f32 + 0.5;
        let inside = at.min(count as f32 - at);
        (radius - inside).max(0.0)
    };
    for row in (0..height).filter(|row| *row < corner || *row + corner >= height) {
        for column in (0..width).filter(|column| *column < corner || *column + corner >= width) {
            let away = far(column, width).hypot(far(row, height));
            let cover = (radius + 0.5 - away).clamp(0.0, 1.0);
            let pixel = picture.get_pixel_mut(column, row);
            pixel.0[3] = (f32::from(pixel.0[3]) * cover) as u8;
        }
    }
}

fn handle(mut picture: RgbaImage) -> Handle {
    round(&mut picture, RADIUS);
    Handle::from_rgba(picture.width(), picture.height(), picture.into_raw())
}

impl Stage {
    fn base(&mut self, name: &str, place: Rectangle, desk: Area, show: &Show) -> bool {
        let Some((picture, fit)) = show.pictures.get(name) else {
            return self.bases.remove(name).is_some();
        };
        let Handle::Rgba { width, height, .. } = picture else {
            return false;
        };
        let whole = zestwall_engine::Size::new(*width as f32, *height as f32);
        let own = area(place);
        let part = cut(*fit, whole, own, desk);
        let part = [part.x, part.y, part.width, part.height].map(|side| side.round() as i32);
        let size = (
            place.width.round().max(1.0) as u32,
            place.height.round().max(1.0) as u32,
        );
        let key = Key {
            handle: picture.clone(),
            size,
            part,
        };
        if self.bases.get(name).is_some_and(|(known, _)| *known == key) {
            return false;
        }
        let Some(all) = pixels(picture) else {
            return false;
        };
        let [x, y, wide, high] = part.map(|side| side.max(0) as u32);
        let cut = imageops::crop_imm(&all, x, y, wide.max(1), high.max(1)).to_image();
        let small = imageops::resize(&cut, size.0, size.1, imageops::FilterType::Triangle);
        self.bases.insert(name.to_owned(), (key, small));
        true
    }

    pub fn refresh(
        &mut self,
        show: &Show,
        places: &[(String, Rectangle)],
        room: Size,
        now: Instant,
    ) -> Option<Instant> {
        let desk = desk_size(places.iter().map(|(_, place)| area(*place)));
        let mut is_new = false;
        for (name, place) in places {
            is_new |= self.base(name, *place, desk, show);
        }
        self.bases
            .retain(|name, _| show.pictures.contains_key(name));
        let wide = zestwall_engine::Size::new(room.width * UNIT, room.height * UNIT);
        let is_wanted = show.settings.is_active() && !self.bases.is_empty();
        let is_known = self.effects.as_ref().is_some_and(|effects| {
            effects.settings == show.settings.checked() && effects.desk() == wide
        });
        if !is_wanted {
            is_new |= self.effects.take().is_some();
        } else if !is_known {
            self.effects = Some(Effects::new(show.settings, wide, SEED));
            is_new = true;
        }
        let Some(effects) = &mut self.effects else {
            if is_new || self.shown.len() != self.bases.len() {
                let bases = self.bases.iter();
                self.shown = bases
                    .map(|(name, (_, base))| (name.clone(), handle(base.clone())))
                    .collect();
            }
            self.next = None;
            return None;
        };
        if let Some(tints) = show.tints {
            effects.paint(tints);
        }
        let is_due = self.next.is_none_or(|next| now >= next);
        let moves = !self.is_asleep && effects.moves();
        if is_new || (moves && is_due) {
            if moves {
                effects.advance(now);
            }
            let canvas = self.canvas.get_or_insert_default();
            let draw = |(name, place): &(String, Rectangle)| {
                let (_, base) = self.bases.get(name)?;
                let picture = canvas.draw(effects, units(*place), base);
                Some((name.clone(), handle(picture)))
            };
            self.shown = places.iter().filter_map(draw).collect();
            self.next = Some(now + PAUSE);
        }
        if !moves {
            effects.rest();
            self.next = None;
        }
        self.next
    }

    pub fn point(&mut self, at: Option<Point>, now: Instant) {
        let Some(effects) = &mut self.effects else {
            return;
        };
        match at {
            Some(at) => effects.point([at.x * UNIT, at.y * UNIT], now),
            None => effects.leave(),
        }
    }

    pub fn press(&mut self, at: Point) {
        if let Some(effects) = &mut self.effects {
            effects.press([at.x * UNIT, at.y * UNIT]);
        }
    }

    pub fn sleep(&mut self, is_asleep: bool) {
        self.is_asleep = is_asleep;
    }

    pub fn has_effects(&self) -> bool {
        self.effects.is_some()
    }

    pub fn picture(&self, name: &str) -> Option<&Handle> {
        self.shown.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zestwall_engine::Falling;

    const ROOM: Size = Size::new(300.0, 100.0);

    fn places() -> Vec<(String, Rectangle)> {
        let place = |x| Rectangle::new(Point::new(x, 0.0), Size::new(150.0, 100.0));
        vec![("A-1".into(), place(0.0)), ("B-1".into(), place(150.0))]
    }

    fn show(fit: Fit, settings: Settings) -> Show {
        let colour = |x: u32, _| image::Rgba([if x < 300 { 200 } else { 20 }, 0, 0, 255]);
        let picture = RgbaImage::from_fn(600, 200, colour);
        let picture = Handle::from_rgba(600, 200, picture.into_raw());
        let pictures = places()
            .into_iter()
            .map(|(name, _)| (name, (picture.clone(), fit)));
        Show {
            pictures: pictures.collect(),
            settings,
            tints: None,
        }
    }

    fn red(stage: &Stage, name: &str, column: u32) -> u8 {
        let picture = pixels(stage.picture(name).unwrap()).unwrap();
        assert_eq!(picture.dimensions(), (150, 100));
        picture.get_pixel(column, 50).0[0]
    }

    #[test]
    fn a_picture_spreads_or_is_on_each_monitor() {
        let now = Instant::now();
        let mut stage = Stage::default();
        let spread = show(Fit::Spread, Settings::default());
        assert_eq!(stage.refresh(&spread, &places(), ROOM, now), None);
        assert_eq!(
            (red(&stage, "A-1", 10), red(&stage, "A-1", 140)),
            (200, 200)
        );
        assert_eq!((red(&stage, "B-1", 10), red(&stage, "B-1", 140)), (20, 20));
        let first = stage.picture("A-1").unwrap().id();
        stage.refresh(&spread, &places(), ROOM, now);
        assert_eq!(stage.picture("A-1").unwrap().id(), first);
        let repeat = show(Fit::Repeat, Settings::default());
        stage.refresh(&repeat, &places(), ROOM, now);
        assert_eq!((red(&stage, "A-1", 10), red(&stage, "A-1", 140)), (200, 20));
        assert_eq!((red(&stage, "B-1", 10), red(&stage, "B-1", 140)), (200, 20));
    }

    #[test]
    fn corners_are_round() {
        let mut stage = Stage::default();
        let show = show(Fit::Repeat, Settings::default());
        stage.refresh(&show, &places(), ROOM, Instant::now());
        let picture = pixels(stage.picture("A-1").unwrap()).unwrap();
        for corner in [(0, 0), (149, 0), (0, 99), (149, 99)] {
            assert_eq!(picture.get_pixel(corner.0, corner.1).0[3], 0);
        }
        assert_eq!(picture.get_pixel(75, 0).0[3], 255);
        assert_eq!(picture.get_pixel(0, 50).0[3], 255);
    }

    #[test]
    fn effects_move_until_the_window_is_left() {
        let settings = Settings {
            falling: Falling::Snow,
            ..Settings::default()
        };
        let show = show(Fit::Repeat, settings);
        let mut stage = Stage::default();
        let now = Instant::now();
        let next = stage.refresh(&show, &places(), ROOM, now).unwrap();
        assert_eq!(next, now + PAUSE);
        let first = stage.picture("A-1").unwrap().id();
        assert_eq!(stage.refresh(&show, &places(), ROOM, now), Some(next));
        assert_eq!(stage.picture("A-1").unwrap().id(), first);
        assert!(stage.refresh(&show, &places(), ROOM, next).is_some());
        assert_ne!(stage.picture("A-1").unwrap().id(), first);
        stage.sleep(true);
        assert_eq!(stage.refresh(&show, &places(), ROOM, next + PAUSE), None);
    }

    #[test]
    fn the_pointer_leaves_a_trail_that_ends() {
        let settings = Settings {
            gas: true,
            ..Settings::default()
        };
        let show = show(Fit::Repeat, settings);
        let mut stage = Stage::default();
        let mut now = Instant::now();
        assert_eq!(stage.refresh(&show, &places(), ROOM, now), None);
        for step in 0..10 {
            now += Duration::from_millis(10);
            stage.point(Some(Point::new(40.0 + 5.0 * step as f32, 50.0)), now);
        }
        assert!(stage.refresh(&show, &places(), ROOM, now).is_some());
        let mut frames = 0;
        while let Some(next) = stage.refresh(&show, &places(), ROOM, now) {
            now = next;
            frames += 1;
            assert!(frames < 2000);
        }
    }
}
