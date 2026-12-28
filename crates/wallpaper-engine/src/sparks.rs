use crate::gas::Gas;
use crate::random::Random;
use crate::weather::Sprite;
use std::f32::consts::TAU;

const MOST: usize = 700;
const APART: f32 = 10.0;
const RISE: f32 = 16.0;
const DISC: f32 = 2.0;
const GLOW: f32 = 4.0;

struct Spark {
    at: [f32; 2],
    speed: [f32; 2],
    age: f32,
    life: f32,
    size: f32,
    phase: f32,
    shape: f32,
    tint: usize,
}

pub struct Sparks {
    sparks: Vec<Spark>,
    random: Random,
    amount: f32,
    owed: f32,
}

impl Sparks {
    pub fn new(amount: f32, seed: u64) -> Self {
        Self {
            sparks: Vec::new(),
            random: Random::new(seed),
            amount,
            owed: 0.0,
        }
    }

    pub fn moves(&self) -> bool {
        !self.sparks.is_empty()
    }

    fn throw(&mut self, at: [f32; 2], push: [f32; 2], force: f32) {
        if self.sparks.len() >= MOST {
            return;
        }
        let random = &mut self.random;
        let way = random.between(0.0, TAU);
        let force = random.between(0.15, 1.0) * force;
        let share = random.between(0.04, 0.32);
        let is_disc = random.part() < 0.35;
        let size = if is_disc {
            random.between(1.7, 3.8)
        } else {
            random.between(7.0, 17.0)
        };
        self.sparks.push(Spark {
            at: [
                at[0] + random.between(-7.0, 7.0),
                at[1] + random.between(-7.0, 7.0),
            ],
            speed: [
                push[0] * share + way.cos() * force,
                push[1] * share + way.sin() * force,
            ],
            age: 0.0,
            life: random.between(0.8, 2.6),
            size,
            phase: random.between(0.0, TAU),
            shape: if is_disc { DISC } else { GLOW },
            tint: (random.part() * 3.0) as usize % 3,
        });
    }

    pub fn trail(&mut self, from: [f32; 2], way: [f32; 2], speed: [f32; 2]) {
        let far = way[0].hypot(way[1]);
        self.owed = (self.owed + far / APART * self.amount).min(60.0);
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            let part = self.random.part();
            let at = [from[0] + way[0] * part, from[1] + way[1] * part];
            self.throw(at, speed.map(|along| along.clamp(-1600.0, 1600.0)), 55.0);
        }
    }

    pub fn burst(&mut self, at: [f32; 2]) {
        for _ in 0..(26.0 * self.amount) as usize {
            self.throw(at, [0.0; 2], 260.0);
        }
    }

    pub fn step(&mut self, seconds: f32, gas: Option<&Gas>) {
        let keep = (-2.2 * seconds).exp();
        for spark in &mut self.sparks {
            spark.age += seconds;
            let flow = gas.map_or([0.0; 2], |gas| gas.flow(spark.at));
            let wander = spark.phase + spark.age * 2.6;
            let wanted = [
                flow[0] + 14.0 * wander.sin(),
                flow[1] + 9.0 * (wander * 1.3).cos() - RISE,
            ];
            for ((at, speed), wanted) in spark.at.iter_mut().zip(&mut spark.speed).zip(wanted) {
                *speed = wanted + (*speed - wanted) * keep;
                *at += *speed * seconds;
            }
        }
        self.sparks.retain(|spark| spark.age < spark.life);
    }

    pub fn sprites(&self, tints: [[f32; 3]; 3]) -> impl Iterator<Item = Sprite> {
        self.sparks.iter().map(move |spark| {
            let left = 1.0 - spark.age / spark.life;
            let twinkle = 0.78 + 0.22 * (spark.phase + spark.age * 9.0).sin();
            Sprite {
                at: spark.at,
                size: spark.size * (0.45 + 0.55 * left),
                turn: 0.0,
                tilt: 0.0,
                alpha: (spark.age * 12.0).min(1.0) * left.powf(0.8) * twinkle,
                shape: spark.shape,
                soft: 0.4,
                tint: tints[spark.tint],
                stretch: 1.0,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINTS: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    #[test]
    fn sparks_follow_the_way_of_the_pointer_and_go_out() {
        let mut sparks = Sparks::new(1.0, 5);
        assert!(!sparks.moves());
        sparks.trail([100.0, 100.0], [400.0, 0.0], [2000.0, 0.0]);
        let count = sparks.sprites(TINTS).count();
        assert!((35..=45).contains(&count), "{count}");
        for sprite in sparks.sprites(TINTS) {
            assert!((90.0..=510.0).contains(&sprite.at[0]), "{sprite:?}");
            assert!((90.0..=110.0).contains(&sprite.at[1]), "{sprite:?}");
        }
        for _ in 0..200 {
            sparks.step(1.0 / 60.0, None);
            for sprite in sparks.sprites(TINTS) {
                assert!((0.0..=1.0).contains(&sprite.alpha), "{sprite:?}");
                assert!(TINTS.contains(&sprite.tint));
            }
        }
        assert!(!sparks.moves());
    }

    #[test]
    fn the_amount_and_the_limit_are_kept() {
        let mut none = Sparks::new(0.0, 5);
        none.trail([0.0; 2], [900.0, 0.0], [900.0, 0.0]);
        none.burst([0.0; 2]);
        assert!(!none.moves());
        let mut many = Sparks::new(4.0, 5);
        for _ in 0..200 {
            many.trail([0.0; 2], [900.0, 0.0], [900.0, 0.0]);
            many.burst([0.0; 2]);
        }
        assert_eq!(many.sprites(TINTS).count(), MOST);
    }
}
