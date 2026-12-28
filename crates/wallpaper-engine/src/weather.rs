use crate::drawings::{self, shape};
use crate::effects::Falling;
use crate::geometry::{Area, Size};
use crate::random::Random;
use std::f32::consts::{PI, TAU};
use std::ops::Range;

pub const SPRITE_FLOATS: usize = 12;
const MARGIN: f32 = 60.0;
const MOST_GUSTS: usize = 12;
const MOST_FLAKES: f32 = 1500.0;
const GUST_LIFE: f32 = 0.9;
const GUST_REACH: f32 = 190.0;
const FASTEST_GUST: f32 = 1100.0;
const DISC: f32 = 2.0;
const STREAK: f32 = 3.0;
const GLOW: f32 = 4.0;
const CRYSTALS_SHARE: f32 = 0.22;
const WINGED_SEED: usize = drawings::SEEDS.end - 1;

const PLAIN: [[f32; 3]; 1] = [[1.0; 3]];
const AUTUMN: [[f32; 3]; 4] = [
    [1.0, 1.0, 1.0],
    [1.0, 0.90, 0.82],
    [0.94, 0.98, 0.84],
    [1.0, 0.95, 0.72],
];
const PINKS: [[f32; 3]; 3] = [[1.0, 0.90, 0.94], [1.0, 0.82, 0.89], [1.0, 0.96, 0.98]];
const GLOWS: [[f32; 3]; 3] = [[0.86, 1.0, 0.42], [1.0, 0.92, 0.45], [0.66, 1.0, 0.56]];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pub at: [f32; 2],
    pub size: f32,
    pub turn: f32,
    pub tilt: f32,
    pub alpha: f32,
    pub shape: f32,
    pub soft: f32,
    pub tint: [f32; 3],
    pub stretch: f32,
}

impl Sprite {
    fn floats(self, origin: [f32; 2]) -> [f32; SPRITE_FLOATS] {
        let [red, green, blue] = self.tint;
        [
            self.at[0] - origin[0],
            self.at[1] - origin[1],
            self.size,
            self.turn,
            self.tilt,
            self.alpha,
            self.shape,
            self.soft,
            red,
            green,
            blue,
            self.stretch,
        ]
    }
}

struct Flake {
    at: [f32; 2],
    speed: [f32; 2],
    near: f32,
    turn: f32,
    spin: f32,
    tilt: f32,
    tumble: f32,
    phase: f32,
    size: f32,
    shape: f32,
    tint: [f32; 3],
}

struct Gust {
    at: [f32; 2],
    push: [f32; 2],
    age: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turning {
    Free,
    Upright,
    Ahead,
}

struct Nature {
    count: f32,
    size: [f32; 2],
    fall: f32,
    drag: f32,
    sway: f32,
    catches: f32,
    turning: Turning,
}

fn nature(falling: Falling) -> Option<Nature> {
    let nature = |count, size, fall, drag, sway, catches| Nature {
        count,
        size,
        fall,
        drag,
        sway,
        catches,
        turning: match falling {
            Falling::Seeds | Falling::Bubbles => Turning::Upright,
            Falling::Butterflies => Turning::Ahead,
            _ => Turning::Free,
        },
    };
    match falling {
        Falling::None => None,
        Falling::Leaves => Some(nature(26.0, [20.0, 38.0], 62.0, 1.6, 46.0, 1.0)),
        Falling::Petals => Some(nature(44.0, [11.0, 20.0], 48.0, 2.0, 34.0, 1.1)),
        Falling::Roses => Some(nature(28.0, [15.0, 26.0], 54.0, 1.8, 38.0, 1.0)),
        Falling::Blossoms => Some(nature(26.0, [13.0, 24.0], 44.0, 1.9, 36.0, 1.0)),
        Falling::Bamboo => Some(nature(26.0, [22.0, 36.0], 58.0, 1.7, 42.0, 1.0)),
        Falling::Feathers => Some(nature(16.0, [24.0, 42.0], 30.0, 2.2, 62.0, 1.3)),
        Falling::Seeds => Some(nature(24.0, [18.0, 30.0], 22.0, 2.2, 44.0, 1.5)),
        Falling::Butterflies => Some(nature(9.0, [17.0, 28.0], 0.0, 1.5, 85.0, 0.6)),
        Falling::Bubbles => Some(nature(20.0, [12.0, 34.0], -34.0, 1.8, 26.0, 1.2)),
        Falling::Snow => Some(nature(130.0, [2.2, 6.5], 58.0, 2.4, 18.0, 0.9)),
        Falling::Rain => Some(nature(150.0, [9.0, 17.0], 1150.0, 9.0, 0.0, 0.35)),
        Falling::Fireflies => Some(nature(26.0, [9.0, 18.0], 0.0, 1.1, 30.0, 0.8)),
    }
}

fn drawn(falling: Falling) -> Option<Range<usize>> {
    match falling {
        Falling::Leaves => Some(drawings::LEAVES),
        Falling::Petals => Some(drawings::PETALS),
        Falling::Roses => Some(drawings::ROSES),
        Falling::Blossoms => Some(drawings::BLOSSOMS),
        Falling::Bamboo => Some(drawings::BAMBOO),
        Falling::Feathers => Some(drawings::FEATHERS),
        Falling::Seeds => Some(drawings::SEEDS),
        Falling::Butterflies => Some(drawings::BUTTERFLIES),
        Falling::Bubbles => Some(drawings::BUBBLES),
        Falling::Snow => Some(drawings::CRYSTALS),
        Falling::None | Falling::Rain | Falling::Fireflies => None,
    }
}

struct Look {
    shape: f32,
    size: f32,
    tumble: f32,
    tint: [f32; 3],
}

fn look(falling: Falling, random: &mut Random) -> Look {
    let is_drawn = falling != Falling::Snow || random.part() < CRYSTALS_SHARE;
    let drawing = drawn(falling)
        .filter(|_| is_drawn)
        .map(|all| all.start + (random.part() * all.len() as f32) as usize % all.len());
    let tumble = match falling {
        Falling::Butterflies => random.between(9.0, 15.0),
        Falling::Feathers => random.between(0.4, 1.1),
        Falling::Seeds if drawing == Some(WINGED_SEED) => random.between(9.0, 14.0),
        Falling::Seeds | Falling::Bubbles | Falling::Snow => 0.0,
        _ => random.between(0.7, 2.2),
    };
    Look {
        shape: match (drawing, falling) {
            (Some(drawing), _) => shape(drawing),
            (None, Falling::Rain) => STREAK,
            (None, Falling::Fireflies) => GLOW,
            (None, _) => DISC,
        },
        size: if falling == Falling::Snow && drawing.is_some() {
            2.3
        } else {
            1.0
        },
        tumble,
        tint: match falling {
            Falling::Leaves => pick(random, &AUTUMN),
            Falling::Petals => pick(random, &PINKS),
            Falling::Fireflies => pick(random, &GLOWS),
            Falling::Rain => [0.78, 0.87, 0.97],
            Falling::Snow | Falling::Bubbles => [1.0; 3],
            _ => pick(random, &PLAIN),
        },
    }
}

pub struct Weather {
    falling: Falling,
    nature: Nature,
    desk: Size,
    wind: f32,
    time: f32,
    flakes: Vec<Flake>,
    gusts: Vec<Gust>,
}

fn pick<const N: usize>(random: &mut Random, tints: &[[f32; 3]; N]) -> [f32; 3] {
    let tint = tints[(random.part() * N as f32) as usize % N];
    let light = random.between(0.86, 1.08);
    tint.map(|part| (part * light).min(1.0))
}

impl Weather {
    pub fn new(falling: Falling, desk: Size, amount: f32, wind: f32, seed: u64) -> Option<Self> {
        let nature = nature(falling)?;
        let mut random = Random::new(seed);
        let screens = desk.width * desk.height / (1920.0 * 1080.0);
        let count = (nature.count * screens * amount).clamp(1.0, MOST_FLAKES) as usize;
        let flakes = (0..count)
            .map(|_| {
                let near = random.between(0.45, 1.0);
                let look = look(falling, &mut random);
                let size = random.between(nature.size[0], nature.size[1]) * (0.55 + 0.45 * near);
                Flake {
                    at: [
                        random.between(0.0, desk.width),
                        random.between(0.0, desk.height),
                    ],
                    speed: [0.0, nature.fall * near],
                    near,
                    turn: match nature.turning {
                        Turning::Upright => 0.0,
                        Turning::Free | Turning::Ahead => random.between(0.0, TAU),
                    },
                    spin: match falling {
                        Falling::Feathers => random.between(-0.5, 0.5),
                        _ => random.between(-1.2, 1.2),
                    },
                    tilt: if look.tumble > 0.0 {
                        random.between(0.0, TAU)
                    } else {
                        0.0
                    },
                    tumble: look.tumble,
                    phase: random.between(0.0, TAU),
                    size: size * look.size,
                    shape: look.shape,
                    tint: look.tint,
                }
            })
            .collect();
        Some(Self {
            falling,
            nature,
            desk,
            wind,
            time: random.between(0.0, 1000.0),
            flakes,
            gusts: Vec::new(),
        })
    }

    pub fn has_drawings(&self) -> bool {
        drawn(self.falling).is_some()
    }

    pub fn blow(&mut self, at: [f32; 2], speed: [f32; 2]) {
        let fast = speed[0].hypot(speed[1]);
        if self.wind <= 0.0 || fast < 40.0 {
            return;
        }
        let part = (fast.min(FASTEST_GUST) / fast) * self.wind;
        let push = speed.map(|along| along * part);
        if let Some(last) = self.gusts.last_mut()
            && last.age < 0.05
        {
            last.at = at;
            last.push = push;
            return;
        }
        if self.gusts.len() == MOST_GUSTS {
            self.gusts.remove(0);
        }
        self.gusts.push(Gust { at, push, age: 0.0 });
    }

    fn breeze(&self) -> f32 {
        let time = self.time;
        let slow = (time * 0.13).sin() * 0.6 + (time * 0.37 + 1.3).sin() * 0.4;
        (24.0 + 46.0 * slow) * self.wind.min(1.0)
    }

    pub fn step(&mut self, seconds: f32) {
        self.time += seconds;
        for gust in &mut self.gusts {
            gust.age += seconds;
            for (at, push) in gust.at.iter_mut().zip(gust.push) {
                *at += push * 0.55 * seconds;
            }
        }
        self.gusts.retain(|gust| gust.age < GUST_LIFE);
        let breeze = self.breeze();
        let nature = &self.nature;
        let keep = (-nature.drag * seconds).exp();
        for flake in &mut self.flakes {
            let mut blown = [0.0_f32; 2];
            for gust in &self.gusts {
                let away = [flake.at[0] - gust.at[0], flake.at[1] - gust.at[1]];
                let far = (away[0] * away[0] + away[1] * away[1]) / (GUST_REACH * GUST_REACH);
                if far > 4.0 {
                    continue;
                }
                let part = (-far * 1.6).exp() * (1.0 - gust.age / GUST_LIFE) * nature.catches;
                let side = (away[0] * gust.push[1] - away[1] * gust.push[0]).signum() * 0.35;
                blown[0] += part * (gust.push[0] - side * gust.push[1]);
                blown[1] += part * (gust.push[1] + side * gust.push[0]);
            }
            let wander = self.time * (0.7 + flake.near) + flake.phase;
            let mut wanted = [
                breeze * flake.near + nature.sway * wander.sin(),
                nature.fall * flake.near + nature.sway * 0.35 * (wander * 1.7).cos(),
            ];
            if matches!(self.falling, Falling::Fireflies | Falling::Butterflies) {
                wanted = [
                    nature.sway * (wander * 0.6).sin() + breeze * 0.15,
                    nature.sway * (wander * 0.43 + 1.0).cos(),
                ];
            }
            let force = blown[0].hypot(blown[1]);
            let quick = 1.0 - (1.0 - keep) * (1.0 + force / 260.0).min(4.0);
            let quick = quick.max(0.0);
            for axis in 0..2 {
                let target = wanted[axis] + blown[axis];
                flake.speed[axis] = target + (flake.speed[axis] - target) * quick;
                flake.at[axis] += flake.speed[axis] * seconds;
            }
            let restless = 1.0 + force / 140.0;
            flake.turn = match nature.turning {
                Turning::Free => (flake.turn + flake.spin * restless * seconds) % TAU,
                Turning::Upright if flake.shape >= shape(drawings::BUBBLES.start) => 0.0,
                Turning::Upright => 0.28 * wander.sin() + (flake.speed[0] / 500.0).clamp(-0.7, 0.7),
                Turning::Ahead => {
                    let ahead = flake.speed[1].atan2(flake.speed[0]) + PI / 2.0;
                    let rest = (ahead - flake.turn + PI).rem_euclid(TAU) - PI;
                    (flake.turn + rest * (4.0 * seconds).min(1.0)) % TAU
                }
            };
            flake.tilt = (flake.tilt + flake.tumble * restless * seconds) % TAU;
            flake.phase = flake.phase.rem_euclid(TAU);
            let (width, height) = (self.desk.width, self.desk.height);
            let [x, y] = &mut flake.at;
            *x = (*x + MARGIN).rem_euclid(width + 2.0 * MARGIN) - MARGIN;
            if *y > height + MARGIN || *y < -4.0 * MARGIN {
                let far = (flake.phase * 7.31 + self.time * 1.37 + *x).sin().abs();
                *x = far * width;
                *y = if *y > 0.0 { -MARGIN } else { height + MARGIN };
            }
        }
    }

    pub fn sprites(&self) -> impl Iterator<Item = Sprite> {
        self.flakes.iter().map(|flake| {
            let shown = Sprite {
                at: flake.at,
                size: flake.size,
                turn: flake.turn,
                tilt: flake.tilt,
                alpha: 0.8 + 0.2 * flake.near,
                shape: flake.shape,
                soft: 1.0 - flake.near,
                tint: flake.tint,
                stretch: 1.0,
            };
            match self.falling {
                Falling::Snow => Sprite {
                    alpha: 0.35 + 0.6 * flake.near,
                    ..shown
                },
                Falling::Rain => Sprite {
                    turn: flake.speed[1].atan2(flake.speed[0]) - PI / 2.0,
                    alpha: 0.16 + 0.24 * flake.near,
                    stretch: 0.09,
                    ..shown
                },
                Falling::Fireflies => {
                    let pulse = (self.time * flake.tumble * 0.9 + flake.phase).sin();
                    Sprite {
                        alpha: (0.5 + 0.5 * pulse).powi(2) * 0.9 + 0.05,
                        ..shown
                    }
                }
                _ => shown,
            }
        })
    }
}

pub fn write(sprites: impl Iterator<Item = Sprite>, area: Area, bytes: &mut Vec<u8>) -> u32 {
    let mut count = 0;
    for sprite in sprites {
        let [x, y] = [sprite.at[0] - area.x, sprite.at[1] - area.y];
        let reach = sprite.size * 1.5;
        if x < -reach || y < -reach || x > area.width + reach || y > area.height + reach {
            continue;
        }
        for float in sprite.floats([area.x, area.y]) {
            bytes.extend_from_slice(&float.to_ne_bytes());
        }
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: Size = Size::new(1920.0, 1080.0);

    fn weather(falling: Falling) -> Weather {
        Weather::new(falling, DESK, 1.0, 1.0, 7).unwrap()
    }

    #[test]
    fn everything_stays_near_the_desk() {
        for falling in Falling::ALL {
            let Some(mut weather) = Weather::new(falling, DESK, 1.0, 1.0, 3) else {
                assert_eq!(falling, Falling::None);
                continue;
            };
            for step in 0..3000 {
                if step % 200 == 0 {
                    weather.blow([900.0, 500.0], [3000.0, -2500.0]);
                }
                weather.step(1.0 / 60.0);
            }
            for sprite in weather.sprites() {
                assert!(
                    (-90.0..=2010.0).contains(&sprite.at[0]),
                    "{falling:?} {sprite:?}"
                );
                assert!(
                    (-300.0..=1170.0).contains(&sprite.at[1]),
                    "{falling:?} {sprite:?}"
                );
                assert!((0.0..=1.0).contains(&sprite.alpha));
            }
        }
    }

    #[test]
    fn the_pointer_blows_leaves_away() {
        let mut calm = weather(Falling::Leaves);
        let mut windy = weather(Falling::Leaves);
        let start: Vec<_> = calm.sprites().map(|sprite| sprite.at).collect();
        let near = start
            .iter()
            .position(|at| (300.0..1500.0).contains(&at[0]) && (200.0..900.0).contains(&at[1]))
            .unwrap();
        for _ in 0..20 {
            windy.blow(start[near], [900.0, 0.0]);
            calm.step(1.0 / 60.0);
            windy.step(1.0 / 60.0);
        }
        let x = |weather: &Weather| weather.flakes[near].at[0];
        assert!(x(&windy) > x(&calm) + 30.0, "{} {}", x(&windy), x(&calm));
    }

    #[test]
    fn every_kind_uses_its_own_drawings() {
        for falling in Falling::ALL {
            let Some(weather) = Weather::new(falling, DESK, 4.0, 1.0, 11) else {
                continue;
            };
            let mut seen: Vec<usize> = weather
                .sprites()
                .filter(|sprite| sprite.shape >= shape(0))
                .map(|sprite| (sprite.shape - shape(0)) as usize)
                .collect();
            seen.sort_unstable();
            seen.dedup();
            let wanted: Vec<usize> = drawn(falling).into_iter().flatten().collect();
            assert_eq!(seen, wanted, "{falling:?}");
            assert_eq!(weather.has_drawings(), !wanted.is_empty());
        }
    }

    #[test]
    fn butterflies_look_ahead_and_bubbles_rise_upright() {
        let mut butterflies = weather(Falling::Butterflies);
        let mut bubbles = weather(Falling::Bubbles);
        for _ in 0..600 {
            butterflies.step(1.0 / 60.0);
            bubbles.step(1.0 / 60.0);
        }
        let ahead = butterflies.flakes.iter().filter(|flake| {
            let head = [flake.turn.sin(), -flake.turn.cos()];
            head[0] * flake.speed[0] + head[1] * flake.speed[1] > 0.0
        });
        assert!(ahead.count() * 5 >= butterflies.flakes.len() * 4);
        assert!(bubbles.flakes.iter().all(|flake| flake.turn == 0.0));
        let rises = bubbles.flakes.iter().map(|flake| flake.speed[1]);
        assert!(rises.sum::<f32>() < 0.0);
    }

    #[test]
    fn only_sprites_of_the_area_are_written() {
        let weather = weather(Falling::Snow);
        let mut bytes = Vec::new();
        let all = write(weather.sprites(), Area::of(DESK), &mut bytes);
        assert_eq!(all as usize, weather.flakes.len());
        assert_eq!(bytes.len(), all as usize * SPRITE_FLOATS * 4);
        let right = Area::new(960.0, 0.0, 960.0, 1080.0);
        let half = write(weather.sprites(), right, &mut bytes);
        assert_eq!(bytes.len(), (all + half) as usize * SPRITE_FLOATS * 4);
        assert!(half > 0 && half < all);
    }
}
