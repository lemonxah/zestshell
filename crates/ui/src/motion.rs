use crate::colour::{Colour, Fill};
use crate::node::Rect;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const STIFFNESS: f32 = 700.0;
const DAMPING: f32 = 0.9;
const STEP: f32 = 0.004;
const NEAR: f32 = 0.3;
const SLOW: f32 = 12.0;
const EASE: f32 = 22.0;
const DONE: f32 = 0.01;
const FIRST: Duration = Duration::from_millis(8);
const LONGEST: Duration = Duration::from_millis(48);
const RISE: f32 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Glides,
    Appears,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    fn still(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    fn follow(&mut self, goal: f32, seconds: f32) -> bool {
        let friction = 2.0 * DAMPING * STIFFNESS.sqrt();
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(STEP);
            self.speed += ((goal - self.at) * STIFFNESS - self.speed * friction) * step;
            self.at += self.speed * step;
            left -= step;
        }
        let is_there = (goal - self.at).abs() < NEAR && self.speed.abs() < SLOW;
        if is_there {
            *self = Self::still(goal);
        }
        !is_there
    }
}

struct Moving {
    parts: [Spring; 4],
    alpha: f32,
    is_seen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shift {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub alpha: f32,
}

impl Shift {
    pub const NONE: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
        alpha: 1.0,
    };

    pub fn moved(&self, rect: Rect) -> Rect {
        Rect {
            x: rect.x + self.x,
            y: rect.y + self.y,
            ..rect
        }
    }

    pub fn whole(&self, rect: Rect) -> Rect {
        Rect {
            width: (rect.width + self.width).max(0.0),
            height: (rect.height + self.height).max(0.0),
            ..self.moved(rect)
        }
    }

    pub fn then(&self, inner: &Self) -> Self {
        Self {
            x: self.x + inner.x,
            y: self.y + inner.y,
            width: inner.width,
            height: inner.height,
            alpha: self.alpha * inner.alpha,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tone {
    pub kind: u8,
    pub fill: Option<Fill>,
    pub ink: Colour,
    pub part: f32,
}

fn eased(from: f32, to: f32, by: f32) -> f32 {
    if (to - from).abs() < DONE {
        to
    } else {
        from + (to - from) * by
    }
}

fn mixed(from: Option<Fill>, to: Option<Fill>, by: f32) -> Option<Fill> {
    match (from, to) {
        (None, None) => None,
        (Some(from), Some(to)) => Some(from.mix(to, by)),
        (None, Some(to)) => Some(to.fade(0.0).mix(to, by)),
        (Some(from), None) => Some(from.mix(from.fade(0.0), by)),
    }
}

#[derive(Default)]
pub(crate) struct Moves {
    first: Option<Instant>,
    now: Option<Instant>,
    last: Option<Instant>,
    moving: HashMap<String, Moving>,
    hovers: Vec<(Rect, f32)>,
    tones: Vec<(Tone, Tone, f32)>,
    is_known: bool,
    is_busy: bool,
}

impl Moves {
    pub fn set(&mut self, now: Option<Instant>) {
        self.now = now;
        self.first = self.first.or(now);
    }

    pub fn age(&self) -> Option<f32> {
        let since = self.now?.saturating_duration_since(self.first?);
        Some(since.as_secs_f32())
    }

    pub fn is_on(&self) -> bool {
        self.now.is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.is_busy
    }

    pub fn begin(&mut self) -> f32 {
        let was_busy = std::mem::take(&mut self.is_busy);
        for moving in self.moving.values_mut() {
            moving.is_seen = false;
        }
        let Some(now) = self.now else {
            return 0.0;
        };
        let since = self
            .last
            .filter(|_| was_busy)
            .map_or(FIRST, |last| now.saturating_duration_since(last));
        self.last = Some(now);
        since.min(LONGEST).as_secs_f32()
    }

    pub fn end(&mut self) {
        self.moving.retain(|_, moving| moving.is_seen);
        self.is_known = true;
    }

    pub fn shift(&mut self, key: &str, kind: Motion, goal: Rect, seconds: f32) -> Shift {
        if !self.is_on() {
            return Shift::NONE;
        }
        let goals = [goal.x, goal.y, goal.width, goal.height];
        let is_known = self.is_known;
        let moving = self.moving.entry(key.to_owned()).or_insert_with(|| {
            let mut parts = goals.map(Spring::still);
            let appears = kind == Motion::Appears && is_known;
            if appears {
                parts[1].at += RISE;
            }
            Moving {
                parts,
                alpha: if appears { 0.0 } else { 1.0 },
                is_seen: true,
            }
        });
        moving.is_seen = true;
        for (part, goal) in moving.parts.iter_mut().zip(goals) {
            if part.at != goal || part.speed != 0.0 {
                self.is_busy |= part.follow(goal, seconds);
            }
        }
        if moving.alpha < 1.0 {
            moving.alpha = eased(moving.alpha, 1.0, 1.0 - (-EASE * seconds).exp());
            self.is_busy |= moving.alpha < 1.0;
        }
        let [x, y, width, height] = moving.parts.map(|part| part.at);
        Shift {
            x: x - goal.x,
            y: y - goal.y,
            width: width - goal.width,
            height: height - goal.height,
            alpha: moving.alpha,
        }
    }

    pub fn hover(&mut self, hovered: Option<Rect>, seconds: f32) {
        if !self.is_on() {
            self.hovers = hovered.map(|rect| (rect, 1.0)).into_iter().collect();
            return;
        }
        if let Some(hovered) = hovered
            && !self.hovers.iter().any(|(rect, _)| *rect == hovered)
        {
            self.hovers.push((hovered, 0.0));
        }
        let by = 1.0 - (-EASE * seconds).exp();
        for (rect, amount) in &mut self.hovers {
            let goal = if hovered == Some(*rect) { 1.0 } else { 0.0 };
            *amount = eased(*amount, goal, by);
            self.is_busy |= *amount != goal;
        }
        self.hovers
            .retain(|(rect, amount)| *amount > 0.0 || hovered == Some(*rect));
    }

    pub fn hovered(&self, rect: Rect) -> f32 {
        self.hovers
            .iter()
            .find(|(known, _)| *known == rect)
            .map_or(0.0, |(_, amount)| *amount)
    }

    pub fn tones(&mut self, wanted: Vec<Tone>, keeps_parts: bool, seconds: f32) -> Vec<Tone> {
        let is_same = self.is_on()
            && wanted.len() == self.tones.len()
            && wanted
                .iter()
                .zip(&self.tones)
                .all(|(new, (old, ..))| new.kind == old.kind);
        if !is_same {
            self.tones = wanted.iter().map(|tone| (*tone, *tone, 1.0)).collect();
            return wanted;
        }
        let by = 1.0 - (-EASE * seconds).exp();
        for (new, (goal, shown, done)) in wanted.into_iter().zip(&mut self.tones) {
            if new != *goal {
                *goal = new;
                *done = 0.0;
            }
            if keeps_parts {
                shown.part = goal.part;
            }
            if *done >= 1.0 {
                continue;
            }
            *done = eased(*done, 1.0, by);
            if *done >= 1.0 {
                *shown = *goal;
                continue;
            }
            self.is_busy = true;
            shown.fill = mixed(shown.fill, goal.fill, by);
            shown.ink = shown.ink.mix(goal.ink, by);
            shown.part += (goal.part - shown.part) * by;
        }
        self.tones.iter().map(|(_, shown, _)| *shown).collect()
    }
}

pub(crate) fn wave(at: f32, bar: usize) -> f32 {
    const SPEEDS: [f32; 4] = [7.1, 9.7, 8.3, 11.3];
    let phase = bar as f32 * 1.9;
    let speed = SPEEDS[bar % SPEEDS.len()];
    let one = (at * speed + phase).sin();
    let other = (at * speed * 0.43 + phase * 2.3).sin();
    0.55 + 0.27 * one + 0.18 * other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_ends_exactly_at_its_goal() {
        let mut spring = Spring::still(0.0);
        let mut steps = 0;
        while spring.follow(100.0, 0.016) {
            steps += 1;
            assert!(spring.at < 104.0 && steps < 60);
        }
        assert_eq!((spring.at, spring.speed), (100.0, 0.0));
        assert!(steps > 5);
    }

    #[test]
    fn long_pauses_do_not_break_a_spring() {
        let mut spring = Spring::still(0.0);
        for _ in 0..40 {
            spring.follow(500.0, LONGEST.as_secs_f32());
            assert!(spring.at.is_finite() && spring.at < 520.0);
        }
        assert_eq!(spring.at, 500.0);
    }

    #[test]
    fn waves_stay_inside() {
        for step in 0..2000 {
            for bar in 0..4 {
                let height = wave(step as f32 * 0.05, bar);
                assert!((0.09..=1.01).contains(&height), "{height}");
            }
        }
    }
}
