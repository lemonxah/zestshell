use std::collections::VecDeque;
use std::time::{Duration, Instant};

const RECENT: Duration = Duration::from_millis(100);
const RESTED: Duration = Duration::from_millis(60);
const GLIDE: f32 = 0.325;
const SLOWEST: f32 = 40.0;
const FASTEST: f32 = 8000.0;
const LONGEST_STEP: f32 = 0.1;

#[derive(Debug, Default)]
pub struct Fling {
    moved: VecDeque<(Instant, f32, f32)>,
    going: Option<(Instant, f32, f32)>,
}

impl Fling {
    pub fn moved(&mut self, x: f32, y: f32, now: Instant) {
        self.going = None;
        self.moved.push_back((now, x, y));
        while let Some((first, ..)) = self.moved.front()
            && now.duration_since(*first) > RECENT
        {
            self.moved.pop_front();
        }
    }

    pub fn let_go(&mut self, now: Instant) -> bool {
        let moved = std::mem::take(&mut self.moved);
        let (Some((first, ..)), Some((last, ..))) = (moved.front(), moved.back()) else {
            return false;
        };
        let length = last.duration_since(*first).as_secs_f32();
        if length <= 0.0 || now.duration_since(*last) > RESTED {
            return false;
        }
        let sum = |pick: fn(&(Instant, f32, f32)) -> f32| {
            let way: f32 = moved.iter().skip(1).map(pick).sum();
            (way / length).clamp(-FASTEST, FASTEST)
        };
        let (x, y) = (sum(|moved| moved.1), sum(|moved| moved.2));
        if x.hypot(y) >= SLOWEST {
            self.going = Some((now, x, y));
        }
        self.is_going()
    }

    pub fn stop(&mut self) {
        self.moved.clear();
        self.going = None;
    }

    pub fn is_going(&self) -> bool {
        self.going.is_some()
    }

    pub fn step(&mut self, now: Instant) -> Option<(f32, f32)> {
        let (last, x, y) = self.going?;
        let passed = now.saturating_duration_since(last).as_secs_f32();
        let passed = passed.min(LONGEST_STEP);
        let left = (-passed / GLIDE).exp();
        let way = GLIDE * (1.0 - left);
        let (slower_x, slower_y) = (x * left, y * left);
        self.going = (slower_x.hypot(slower_y) >= SLOWEST).then_some((now, slower_x, slower_y));
        Some((x * way, y * way))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(8);

    fn swiped(by: f32, frames: u32) -> (Fling, Instant) {
        let mut fling = Fling::default();
        let mut now = Instant::now();
        for _ in 0..frames {
            now += FRAME;
            fling.moved(0.0, by, now);
        }
        (fling, now)
    }

    #[test]
    fn a_fast_scroll_goes_on_and_slows_down() {
        let (mut fling, mut now) = swiped(12.0, 10);
        assert!(fling.let_go(now));
        let (mut way, mut before, mut frames) = (0.0, f32::MAX, 0);
        while fling.is_going() {
            now += FRAME * 2;
            let (x, y) = fling.step(now).unwrap();
            assert!(x == 0.0 && y > 0.0 && y < before);
            (way, before, frames) = (way + y, y, frames + 1);
            assert!(frames < 400);
        }
        assert!(way > 300.0 && way < 600.0, "{way}");
        assert_eq!(fling.step(now), None);
    }

    #[test]
    fn a_slow_or_rested_scroll_stops_at_once() {
        let (mut slow, now) = swiped(0.2, 10);
        assert!(!slow.let_go(now));
        let (mut rested, now) = swiped(12.0, 10);
        assert!(!rested.let_go(now + Duration::from_millis(200)));
        let (mut single, now) = swiped(12.0, 1);
        assert!(!single.let_go(now));
        assert!(!Fling::default().let_go(now));
    }

    #[test]
    fn a_new_movement_or_a_stop_ends_the_fling() {
        let (mut fling, now) = swiped(-12.0, 10);
        assert!(fling.let_go(now));
        fling.moved(0.0, 3.0, now + FRAME);
        assert!(!fling.is_going());
        let (mut fling, now) = swiped(-12.0, 10);
        assert!(fling.let_go(now));
        fling.stop();
        assert_eq!(fling.step(now + FRAME), None);
    }

    #[test]
    fn a_fling_is_never_faster_than_the_limit() {
        let (mut fling, now) = swiped(900.0, 10);
        assert!(fling.let_go(now));
        let (_, y) = fling.step(now + FRAME).unwrap();
        assert!(y <= FASTEST * FRAME.as_secs_f32());
    }
}
