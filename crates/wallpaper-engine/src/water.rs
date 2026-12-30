use crate::geometry::{Area, Size};
use crate::region::{Region, joined};

const CELL: f32 = 8.0;
const MOST_COLUMNS: f32 = 1024.0;
const SPEED: f32 = 0.22;
const LOSS: f32 = 0.9925;
const STILL: f32 = 0.0015;
const DEEPEST: f32 = 1.5;
const SPREAD: usize = 2;
const EDGE: usize = 5;
pub const PAUSE: f32 = 1.0 / 120.0;

pub struct Water {
    pub columns: usize,
    pub rows: usize,
    pub cell: f32,
    now: Vec<f32>,
    next: Vec<f32>,
    busy: Option<Region>,
}

pub fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 112;
    if exponent <= 0 {
        return sign;
    }
    if exponent >= 31 {
        return sign | 0x7bff;
    }
    sign | ((exponent as u16) << 10) | ((bits >> 13) & 0x3ff) as u16
}

pub fn smooth(at: [f32; 2], size: [usize; 2], value: impl Fn(usize) -> f32) -> f32 {
    let along = |at: f32, count: usize| {
        let at = (at - 0.5).clamp(0.0, count.saturating_sub(1) as f32);
        let low = at as usize;
        (low, (low + 1).min(count.saturating_sub(1)), at - at.floor())
    };
    let (left, right, across) = along(at[0], size[0]);
    let (top, bottom, down) = along(at[1], size[1]);
    let line = |row: usize| {
        let (one, other) = (value(row * size[0] + left), value(row * size[0] + right));
        one + (other - one) * across
    };
    let (one, other) = (line(top), line(bottom));
    one + (other - one) * down
}

impl Water {
    pub fn new(size: Size) -> Self {
        let cell = CELL.max(size.width / MOST_COLUMNS);
        let columns = (size.width / cell).ceil().max(4.0) as usize;
        let rows = (size.height / cell).ceil().max(4.0) as usize;
        Self {
            columns,
            rows,
            cell,
            now: vec![0.0; columns * rows],
            next: vec![0.0; columns * rows],
            busy: None,
        }
    }

    pub fn moves(&self) -> bool {
        self.busy.is_some()
    }

    pub fn press(&mut self, at: [f32; 2], radius: f32, depth: f32) {
        let middle = [at[0] / self.cell - 0.5, at[1] / self.cell - 0.5];
        let reach = (radius / self.cell).max(1.0);
        let along = |middle: f32, count: usize| {
            let low = (middle - reach).floor().max(1.0) as usize;
            let high = ((middle + reach).ceil().max(0.0) as usize).min(count - 2);
            low..=high
        };
        for row in along(middle[1], self.rows) {
            for column in along(middle[0], self.columns) {
                let away = (column as f32 - middle[0]).hypot(row as f32 - middle[1]) / reach;
                if away < 1.0 {
                    let dent = depth * (1.0 + (away * std::f32::consts::PI).cos()) / 2.0;
                    let spot = &mut self.now[row * self.columns + column];
                    *spot = (*spot - dent).max(-DEEPEST);
                    self.busy = Some(joined(self.busy, Region::cell(column, row)));
                }
            }
        }
    }

    pub fn step(&mut self) {
        let Some(busy) = self.busy else {
            return;
        };
        let width = self.columns;
        let region = busy.grown(SPREAD, width, self.rows);
        let count = region.right - region.left;
        let mut busy = None;
        for row in region.rows() {
            let start = row * width + region.left;
            let line = |from: usize| &self.now[from..][..count];
            let (above, here, below) = (line(start - width), line(start), line(start + width));
            let (before, after) = (line(start - 1), line(start + 1));
            let (above_before, above_after) = (line(start - width - 1), line(start - width + 1));
            let (below_before, below_after) = (line(start + width - 1), line(start + width + 1));
            let next = &mut self.next[start..][..count];
            let mut highest = 0.0_f32;
            for at in 0..count {
                let beside = above[at] + below[at] + before[at] + after[at];
                let corners =
                    above_before[at] + above_after[at] + below_before[at] + below_after[at];
                let bend = (4.0 * beside + corners - 20.0 * here[at]) / 6.0;
                let height = (2.0 * here[at] - next[at] + SPEED * bend) * LOSS;
                next[at] = height;
                highest = highest.max(height.abs());
            }
            if highest >= STILL {
                let is_high = |height: &f32| height.abs() >= STILL;
                let first = next.iter().position(is_high).unwrap_or(0);
                let last = next.iter().rposition(is_high).unwrap_or(count - 1);
                let ends = Region::cell(region.left + first, row)
                    .join(Region::cell(region.left + last, row));
                busy = Some(joined(busy, ends));
            }
        }
        std::mem::swap(&mut self.now, &mut self.next);
        self.busy = busy;
        let kept = busy.map(|busy| busy.grown(SPREAD, width, self.rows));
        region.clear(&mut self.now, width, kept);
        region.clear(&mut self.next, width, kept);
    }

    pub fn seen(&self) -> Option<Area> {
        let busy = self.busy?.grown(EDGE, self.columns, self.rows);
        Some(busy.area(self.cell))
    }

    pub fn heights(&self, bytes: &mut Vec<u8>) {
        bytes.clear();
        bytes.resize(self.now.len() * 2, 0);
        let Some(busy) = self.busy else {
            return;
        };
        let busy = busy.grown(SPREAD, self.columns, self.rows);
        for row in busy.rows() {
            let cells = row * self.columns + busy.left..row * self.columns + busy.right;
            let places = &mut bytes[cells.start * 2..cells.end * 2];
            for (height, place) in self.now[cells]
                .iter()
                .zip(places.as_chunks_mut::<2>().0.iter_mut())
            {
                *place = half(*height).to_ne_bytes();
            }
        }
    }

    pub fn slope(&self, at: [f32; 2]) -> [f32; 2] {
        let height = |x: f32, y: f32| {
            smooth(
                [x / self.cell, y / self.cell],
                [self.columns, self.rows],
                |cell| self.now[cell],
            )
        };
        let [x, y] = at;
        [
            height(x + self.cell, y) - height(x - self.cell, y),
            height(x, y + self.cell) - height(x, y - self.cell),
        ]
    }

    #[cfg(test)]
    fn height(&self, column: usize, row: usize) -> f32 {
        self.now[row * self.columns + column]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_numbers_are_right() {
        for (value, wanted) in [
            (0.0, 0),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (0.5, 0x3800),
            (1e9, 0x7bff),
            (1e-9, 0),
        ] {
            assert_eq!(half(value), wanted, "{value}");
        }
    }

    #[test]
    fn a_wave_runs_outwards_and_the_water_comes_to_rest() {
        let mut water = Water::new(Size::new(1600.0, 800.0));
        assert_eq!((water.columns, water.rows), (200, 100));
        water.press([800.0, 400.0], 30.0, 0.6);
        assert!(water.moves());
        assert!(water.height(100, 50) < -0.3);
        assert_eq!(water.height(130, 50), 0.0);
        let mut reached = 0.0_f32;
        for _ in 0..120 {
            water.step();
            reached = reached.max(water.height(130, 50).abs());
        }
        assert!(reached > 0.01, "{reached}");
        let mut steps = 0;
        while water.moves() {
            water.step();
            steps += 1;
            assert!(steps < 5000);
        }
        assert_eq!(water.height(100, 50), 0.0);
    }

    #[test]
    fn many_waves_stay_small() {
        let mut water = Water::new(Size::new(800.0, 800.0));
        for step in 0..2000 {
            water.press(
                [(step * 37 % 800) as f32, (step * 91 % 800) as f32],
                40.0,
                0.5,
            );
            water.step();
        }
        let highest = water.now.iter().fold(0.0_f32, |most, h| most.max(h.abs()));
        assert!(highest.is_finite() && highest < 20.0, "{highest}");
    }

    #[test]
    fn a_wide_desk_has_a_limited_number_of_cells() {
        let water = Water::new(Size::new(20_000.0, 3000.0));
        assert!(water.columns <= 1025);
        let mut bytes = Vec::new();
        water.heights(&mut bytes);
        assert_eq!(bytes.len(), water.columns * water.rows * 2);
    }

    #[test]
    fn presses_outside_are_ignored() {
        let mut water = Water::new(Size::new(400.0, 400.0));
        for at in [[-500.0, 10.0], [10.0, 9000.0], [f32::MAX, 0.0]] {
            water.press(at, 30.0, 0.5);
        }
        assert!(!water.moves());
    }
}
