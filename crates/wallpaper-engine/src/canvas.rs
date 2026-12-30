use crate::drawings::{CELL, COLUMNS, FIRST, Level, levels};
use crate::effects::Effects;
use crate::geometry::Area;
use crate::weather::Sprite;
use image::RgbaImage;

const BEND: f32 = 90.0;
const THIN: f32 = 0.002;

pub struct Canvas {
    drawings: Vec<Level>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self { drawings: levels() }
    }
}

struct Spot {
    area: Area,
    unit: f32,
}

impl Spot {
    fn place(&self, column: u32, row: u32) -> [f32; 2] {
        [
            self.area.x + (column as f32 + 0.5) * self.unit,
            self.area.y + (row as f32 + 0.5) * self.unit,
        ]
    }

    fn pixels(&self, part: Area, picture: &RgbaImage) -> [u32; 4] {
        let along = |from: f32, long: f32, start: f32, count: u32| {
            let low = ((from - start) / self.unit).floor().max(0.0) as u32;
            let high = ((from + long - start) / self.unit).ceil().max(0.0) as u32;
            [low.min(count), high.min(count)]
        };
        let [left, right] = along(part.x, part.width, self.area.x, picture.width());
        let [top, bottom] = along(part.y, part.height, self.area.y, picture.height());
        [left, top, right, bottom]
    }
}

fn smooth(from: f32, to: f32, at: f32) -> f32 {
    let part = ((at - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

fn lay(place: &mut image::Rgba<u8>, colour: [f32; 3], alpha: f32, cover: f32) {
    for (under, over) in place.0[..3].iter_mut().zip(colour) {
        let mixed = over * alpha * 255.0 + f32::from(*under) * (1.0 - cover);
        *under = mixed.clamp(0.0, 255.0) as u8;
    }
}

impl Canvas {
    pub fn draw(&self, effects: &Effects, area: Area, under: &RgbaImage) -> RgbaImage {
        let mut picture = under.clone();
        let spot = Spot {
            area,
            unit: area.width / under.width().max(1) as f32,
        };
        waves(effects, &spot, under, &mut picture);
        gas(effects, &spot, &mut picture);
        for sprite in effects.all_sprites() {
            self.sprite(sprite, &spot, &mut picture);
        }
        picture
    }

    fn drawn(&self, sprite: Sprite, at: [f32; 2], unit: f32) -> ([f32; 3], f32) {
        let wide = (sprite.size * 2.0 / unit).max(1.0);
        let level = (CELL as f32 / wide).log2() + sprite.soft * 0.6;
        let last = self.drawings.len() - 1;
        let level = &self.drawings[(level.max(0.0).round() as usize).min(last)];
        let cell = level.size.0 as f32 / COLUMNS as f32;
        let number = (sprite.shape - FIRST as f32).round().max(0.0) as u32;
        let corner = [number % COLUMNS, number / COLUMNS];
        let along = |axis: usize| {
            let inside = ((at[axis] * 0.5 + 0.5) * cell).clamp(0.0, cell - 1.0);
            (corner[axis] as f32 * cell + inside) as usize
        };
        let from = (along(1) * level.size.0 as usize + along(0)) * 4;
        let Some(seen) = level.pixels.get(from..from + 4) else {
            return ([0.0; 3], 0.0);
        };
        let part = |at: usize| f32::from(seen[at]) / 255.0;
        let light = 0.91 + 0.13 * (sprite.tilt + at[0] * 0.7).cos();
        let cover = part(3);
        let colour = [0, 1, 2].map(|at| part(at) / cover.max(0.004) * sprite.tint[at] * light);
        (colour, cover)
    }

    fn sprite(&self, sprite: Sprite, spot: &Spot, picture: &mut RgbaImage) {
        let is_drawn = sprite.shape > FIRST as f32 - 0.5;
        let mut wide = sprite.stretch;
        if is_drawn {
            let turned = sprite.tilt.cos();
            wide *= turned.abs().max(0.16) * if turned < 0.0 { -1.0 } else { 1.0 };
        }
        let reach = sprite.size * 1.42;
        let part = Area::new(
            sprite.at[0] - reach,
            sprite.at[1] - reach,
            2.0 * reach,
            2.0 * reach,
        );
        let [left, top, right, bottom] = spot.pixels(part, picture);
        let (sine, cosine) = sprite.turn.sin_cos();
        for row in top..bottom {
            for column in left..right {
                let place = spot.place(column, row);
                let away = [place[0] - sprite.at[0], place[1] - sprite.at[1]];
                let at = [
                    (cosine * away[0] + sine * away[1]) / (wide * sprite.size),
                    (cosine * away[1] - sine * away[0]) / sprite.size,
                ];
                if at.iter().any(|along| along.abs() > 1.0) {
                    continue;
                }
                let far = at[0].hypot(at[1]);
                let mut solid = 1.0;
                let mut colour = sprite.tint;
                let alpha = if is_drawn {
                    let (drawn, cover) = self.drawn(sprite, at, spot.unit);
                    colour = drawn;
                    cover
                } else if sprite.shape < 2.5 {
                    smooth(1.0, 0.15 + 0.5 * (1.0 - sprite.soft), far)
                } else if sprite.shape < 3.5 {
                    smooth(1.0, 0.2, at[0].abs())
                        * smooth(-1.0, 0.7, at[1])
                        * smooth(1.0, 0.9, at[1])
                } else {
                    let fade = (1.0 - far).max(0.0);
                    let white = smooth(0.22, 0.0, far);
                    for (part, light) in colour.iter_mut().zip([1.0, 1.0, 0.92]) {
                        *part += (light - *part) * white;
                    }
                    solid = 0.0;
                    fade * fade * 0.55 + smooth(0.20, 0.06, far)
                };
                let alpha = alpha.clamp(0.0, 1.0) * sprite.alpha;
                if alpha > THIN {
                    let place = picture.get_pixel_mut(column, row);
                    lay(place, colour, alpha, alpha * solid);
                }
            }
        }
    }
}

fn waves(effects: &Effects, spot: &Spot, under: &RgbaImage, picture: &mut RgbaImage) {
    let Some(seen) = effects.wave_area() else {
        return;
    };
    let [left, top, right, bottom] = spot.pixels(seen, picture);
    for row in top..bottom {
        for column in left..right {
            let slope = effects.slope(spot.place(column, row));
            if slope[0].abs() + slope[1].abs() < THIN {
                continue;
            }
            let bent = |at: u32, slope: f32, count: u32| {
                let at = at as f32 + slope * BEND / spot.unit;
                at.round().clamp(0.0, count.saturating_sub(1) as f32) as u32
            };
            let from = under.get_pixel(
                bent(column, slope[0], under.width()),
                bent(row, slope[1], under.height()),
            );
            let light = slope[0] * -0.55 + slope[1] * -0.83;
            let shine = light * 0.55 + (light * 2.2).max(0.0).powi(3) * 0.8;
            let place = picture.get_pixel_mut(column, row);
            for (at, glow) in [0.75, 0.9, 1.0].into_iter().enumerate() {
                let colour = f32::from(from.0[at]) / 255.0;
                let lit = colour * (1.0 + shine * 0.9) + glow * shine.max(0.0) * 0.22;
                place.0[at] = (lit.clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
}

fn gas(effects: &Effects, spot: &Spot, picture: &mut RgbaImage) {
    let Some(seen) = effects.gas_area() else {
        return;
    };
    let [left, top, right, bottom] = spot.pixels(seen, picture);
    for row in top..bottom {
        for column in left..right {
            let [red, green, blue, cover] = effects.gas_colour(spot.place(column, row));
            if cover > THIN {
                let place = picture.get_pixel_mut(column, row);
                lay(place, [red, green, blue], 1.0, cover.min(1.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{Falling, Settings};
    use crate::geometry::Size;
    use image::Rgba;
    use std::time::{Duration, Instant};

    const DESK: Size = Size::new(800.0, 400.0);

    fn grey() -> RgbaImage {
        RgbaImage::from_pixel(400, 200, Rgba([90, 90, 90, 255]))
    }

    fn changed(settings: Settings, points: &[[f32; 2]]) -> Vec<(u32, u32)> {
        let mut effects = Effects::new(settings, DESK, 3);
        let mut now = Instant::now();
        for at in points {
            now += Duration::from_millis(10);
            effects.point(*at, now);
            effects.advance(now);
        }
        let under = grey();
        let drawn = Canvas::default().draw(&effects, Area::of(DESK), &under);
        assert_eq!(drawn.dimensions(), under.dimensions());
        let all = drawn.enumerate_pixels();
        all.filter(|(_, _, pixel)| **pixel != Rgba([90, 90, 90, 255]))
            .map(|(column, row, _)| (column, row))
            .collect()
    }

    #[test]
    fn nothing_is_drawn_without_effects() {
        let way = [[100.0, 100.0], [160.0, 100.0]];
        assert!(changed(Settings::default(), &way).is_empty());
    }

    #[test]
    fn each_trail_is_drawn_where_the_pointer_was() {
        let way: Vec<[f32; 2]> = (0..12)
            .map(|step| [300.0 + 10.0 * step as f32, 200.0])
            .collect();
        let none = Settings::default();
        for settings in [
            Settings {
                ripples: true,
                ..none
            },
            Settings { gas: true, ..none },
            Settings {
                particles: true,
                ..none
            },
        ] {
            let changed = changed(settings, &way);
            assert!(changed.len() > 40, "{settings:?} {}", changed.len());
            for (column, row) in changed {
                assert!((90..270).contains(&column), "{settings:?} {column}");
                assert!((40..160).contains(&row), "{settings:?} {row}");
            }
        }
    }

    #[test]
    fn everything_that_falls_is_drawn() {
        for falling in Falling::ALL {
            let settings = Settings {
                falling,
                amount: 4.0,
                ..Settings::default()
            };
            let is_drawn = !changed(settings, &[[0.0; 2]; 40]).is_empty();
            assert_eq!(is_drawn, falling != Falling::None, "{falling:?}");
        }
    }
}
