use crate::geometry::{Area, Size};
use crate::region::{Region, joined};
use crate::water::{half, smooth};

const CELL: f32 = 12.0;
const MOST_COLUMNS: f32 = 640.0;
const ROUNDS: usize = 18;
const CURL: f32 = 11.0;
const RISE: f32 = 1.6;
const DRAG: f32 = 0.8;
const THINNING: f32 = 0.42;
const VANISHING: f32 = 0.03;
const THIN: f32 = 0.004;
const THICKEST: f32 = 3.0;
const COVER: f32 = 0.8;
const SPREAD: usize = 12;
const EDGE: usize = 3;

type Cell = [f32; 4];

pub struct Gas {
    pub columns: usize,
    pub rows: usize,
    pub cell: f32,
    now: Vec<Cell>,
    next: Vec<Cell>,
    pressure: [Vec<f32>; 2],
    scratch: Vec<f32>,
    busy: Option<Region>,
}

fn colour(first: f32, second: f32, tints: [[f32; 3]; 2]) -> [f32; 4] {
    let thick = first + second;
    if thick <= 0.0 {
        return [0.0; 4];
    }
    let cover = COVER * (1.0 - (-thick).exp());
    let light = |part: usize| (tints[0][part] * first + tints[1][part] * second) / thick * cover;
    [light(0), light(1), light(2), cover]
}

impl Gas {
    pub fn new(size: Size) -> Self {
        let cell = CELL.max(size.width / MOST_COLUMNS);
        let columns = (size.width / cell).ceil().max(4.0) as usize;
        let rows = (size.height / cell).ceil().max(4.0) as usize;
        let count = columns * rows;
        Self {
            columns,
            rows,
            cell,
            now: vec![[0.0; 4]; count],
            next: vec![[0.0; 4]; count],
            pressure: [vec![0.0; count], vec![0.0; count]],
            scratch: vec![0.0; count],
            busy: None,
        }
    }

    pub fn moves(&self) -> bool {
        self.busy.is_some()
    }

    pub fn puff(
        &mut self,
        at: [f32; 2],
        radius: f32,
        smoke: [f32; 2],
        push: impl Fn([f32; 2]) -> [f32; 2],
    ) {
        let middle = at.map(|along| along / self.cell - 0.5);
        let reach = (radius / self.cell).max(1.5);
        let along = |middle: f32, count: usize| {
            let low = (middle - reach).floor().max(1.0) as usize;
            let high = ((middle + reach).ceil().max(0.0) as usize).min(count - 2);
            low..=high
        };
        for row in along(middle[1], self.rows) {
            for column in along(middle[0], self.columns) {
                let away = [column as f32 - middle[0], row as f32 - middle[1]];
                let away = away.map(|along| along / reach);
                let far = away[0] * away[0] + away[1] * away[1];
                if far >= 1.0 {
                    continue;
                }
                let part = (1.0 - far) * (1.0 - far);
                let push = push(away).map(|along| along / self.cell);
                let cell = &mut self.now[row * self.columns + column];
                for axis in 0..2 {
                    cell[axis] += (push[axis] - cell[axis]) * part * 0.6;
                    cell[axis + 2] = (cell[axis + 2] + smoke[axis] * part).min(THICKEST);
                }
                self.busy = Some(joined(self.busy, Region::cell(column, row)));
            }
        }
    }

    pub fn flow(&self, at: [f32; 2]) -> [f32; 2] {
        if self.busy.is_none() {
            return [0.0; 2];
        }
        let place = |along: f32, count: usize| {
            (along / self.cell - 0.5)
                .round()
                .clamp(0.0, count as f32 - 1.0) as usize
        };
        let cell = self.now[place(at[1], self.rows) * self.columns + place(at[0], self.columns)];
        [cell[0] * self.cell, cell[1] * self.cell]
    }

    pub fn step(&mut self, seconds: f32) {
        let Some(busy) = self.busy else {
            return;
        };
        let region = busy.grown(SPREAD, self.columns, self.rows);
        self.swirl(region, seconds);
        self.level(region);
        self.carry(region, seconds);
    }

    fn swirl(&mut self, region: Region, seconds: f32) {
        let width = self.columns;
        for row in region.rows() {
            for at in row * width + region.left..row * width + region.right {
                self.scratch[at] = 0.5
                    * (self.now[at + 1][1] - self.now[at - 1][1] - self.now[at + width][0]
                        + self.now[at - width][0]);
            }
        }
        let inner = region.inner();
        for row in inner.rows() {
            for at in row * width + inner.left..row * width + inner.right {
                let spin = |at: usize| self.scratch[at].abs();
                let slope = [
                    spin(at + 1) - spin(at - 1),
                    spin(at + width) - spin(at - width),
                ];
                let steep = slope[0].hypot(slope[1]) + 0.001;
                let force = CURL * self.scratch[at] * seconds / steep;
                let cell = &mut self.now[at];
                cell[0] += force * slope[1];
                cell[1] -= force * slope[0] + RISE * (cell[2] + cell[3]) * seconds;
            }
        }
    }

    fn level(&mut self, region: Region) {
        let width = self.columns;
        let count = region.right - region.left;
        for row in region.rows() {
            for at in row * width + region.left..row * width + region.right {
                self.scratch[at] = 0.5
                    * (self.now[at + 1][0] - self.now[at - 1][0] + self.now[at + width][1]
                        - self.now[at - width][1]);
            }
        }
        let [from, to] = &mut self.pressure;
        for _ in 0..ROUNDS {
            for row in region.rows() {
                let start = row * width + region.left;
                let above = &from[start - width..][..count];
                let below = &from[start + width..][..count];
                let before = &from[start - 1..][..count];
                let after = &from[start + 1..][..count];
                let spread = &self.scratch[start..][..count];
                let next = &mut to[start..][..count];
                for at in 0..count {
                    let beside = above[at] + below[at] + before[at] + after[at];
                    next[at] = (beside - spread[at]) * 0.25;
                }
            }
            std::mem::swap(from, to);
        }
        for row in region.rows() {
            for at in row * width + region.left..row * width + region.right {
                let cell = &mut self.now[at];
                cell[0] -= 0.5 * (from[at + 1] - from[at - 1]);
                cell[1] -= 0.5 * (from[at + width] - from[at - width]);
            }
        }
    }

    fn carry(&mut self, region: Region, seconds: f32) {
        let width = self.columns;
        let most = [width as f32 - 1.001, self.rows as f32 - 1.001];
        let slow = (-DRAG * seconds).exp();
        let thin = (-THINNING * seconds).exp();
        let less = VANISHING * seconds;
        let mut thickest = 0.0_f32;
        let mut busy = None;
        for row in region.rows() {
            for column in region.columns() {
                let at = row * width + column;
                let [across, down, ..] = self.now[at];
                let x = (column as f32 - across * seconds).clamp(0.0, most[0]);
                let y = (row as f32 - down * seconds).clamp(0.0, most[1]);
                let (left, top) = (x as usize, y as usize);
                let (right, low) = (x - left as f32, y - top as f32);
                let corner = top * width + left;
                let parts = [
                    (self.now[corner], (1.0 - right) * (1.0 - low)),
                    (self.now[corner + 1], right * (1.0 - low)),
                    (self.now[corner + width], (1.0 - right) * low),
                    (self.now[corner + width + 1], right * low),
                ];
                let mut cell = [0.0_f32; 4];
                for (from, part) in parts {
                    for (sum, value) in cell.iter_mut().zip(from) {
                        *sum += value * part;
                    }
                }
                cell[0] *= slow;
                cell[1] *= slow;
                cell[2] = (cell[2] * thin - less).max(0.0);
                cell[3] = (cell[3] * thin - less).max(0.0);
                let thick = cell[2] + cell[3];
                if thick > 0.0 {
                    thickest = thickest.max(thick);
                    busy = Some(joined(busy, Region::cell(column, row)));
                }
                self.next[at] = cell;
            }
        }
        std::mem::swap(&mut self.now, &mut self.next);
        self.busy = busy.filter(|_| thickest >= THIN);
        let kept = self
            .busy
            .map(|busy| busy.grown(SPREAD, self.columns, self.rows));
        region.clear(&mut self.now, width, kept);
        region.clear(&mut self.next, width, kept);
        for pressure in &mut self.pressure {
            region.clear(pressure, width, kept);
        }
    }

    pub fn seen(&self) -> Option<Area> {
        let busy = self.busy?.grown(EDGE, self.columns, self.rows);
        Some(busy.area(self.cell))
    }

    pub fn colours(&self, tints: [[f32; 3]; 2], bytes: &mut Vec<u8>) {
        bytes.clear();
        bytes.resize(self.now.len() * 8, 0);
        let Some(busy) = self.busy else {
            return;
        };
        for row in busy.rows() {
            let cells = row * self.columns + busy.left..row * self.columns + busy.right;
            let places = &mut bytes[cells.start * 8..cells.end * 8];
            for ([_, _, first, second], place) in self.now[cells]
                .iter()
                .zip(places.as_chunks_mut::<8>().0.iter_mut())
            {
                if first + second <= 0.0 {
                    continue;
                }
                let values = colour(*first, *second, tints);
                for (part, value) in place.as_chunks_mut::<2>().0.iter_mut().zip(values) {
                    *part = half(value).to_ne_bytes();
                }
            }
        }
    }

    pub fn colour(&self, at: [f32; 2], tints: [[f32; 3]; 2]) -> [f32; 4] {
        let at = at.map(|along| along / self.cell);
        let thick =
            |part: usize| smooth(at, [self.columns, self.rows], |cell| self.now[cell][part]);
        colour(thick(2), thick(3), tints)
    }

    #[cfg(test)]
    fn smoke(&self) -> (f32, [f32; 2]) {
        let mut sum = 0.0;
        let mut middle = [0.0; 2];
        for (at, cell) in self.now.iter().enumerate() {
            let thick = cell[2] + cell[3];
            sum += thick;
            middle[0] += thick * (at % self.columns) as f32 * self.cell;
            middle[1] += thick * (at / self.columns) as f32 * self.cell;
        }
        (sum, middle.map(|along| along / sum.max(0.001)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    #[test]
    fn gas_moves_with_the_push_and_vanishes() {
        let mut gas = Gas::new(Size::new(960.0, 540.0));
        gas.step(FRAME);
        assert!(!gas.moves());
        gas.puff([300.0, 270.0], 50.0, [0.8, 0.4], |_| [600.0, 0.0]);
        let (_, start) = gas.smoke();
        for _ in 0..40 {
            gas.step(FRAME);
        }
        let (_, later) = gas.smoke();
        assert!(later[0] > start[0] + 30.0, "{start:?} {later:?}");
        let mut steps = 0;
        while gas.moves() {
            gas.step(FRAME);
            steps += 1;
            assert!(steps < 1500);
        }
        assert_eq!(gas.smoke().0, 0.0);
        assert_eq!(gas.flow([300.0, 270.0]), [0.0; 2]);
    }

    #[test]
    fn a_restless_pointer_keeps_the_gas_within_bounds() {
        let mut gas = Gas::new(Size::new(600.0, 400.0));
        for step in 0..600 {
            let way = if step % 2 == 0 { 9000.0 } else { -9000.0 };
            let at = [(step * 37 % 600) as f32, (step * 91 % 400) as f32];
            gas.puff(at, 60.0, [2.0, 2.0], |_| [way, -way]);
            gas.step(0.05);
        }
        for cell in &gas.now {
            assert!(cell.iter().all(|part| part.is_finite()), "{cell:?}");
            assert!(cell[2] <= THICKEST && cell[3] <= THICKEST, "{cell:?}");
            assert!(cell[0].hypot(cell[1]) < 3000.0, "{cell:?}");
        }
    }

    #[test]
    fn gas_has_the_colours_it_is_given() {
        let mut gas = Gas::new(Size::new(600.0, 400.0));
        gas.puff([300.0, 200.0], 80.0, [3.0, 0.0], |_| [0.0; 2]);
        let mut bytes = Vec::new();
        gas.colours([[1.0, 0.5, 0.0], [0.0, 0.0, 1.0]], &mut bytes);
        assert_eq!(bytes.len(), gas.columns * gas.rows * 8);
        let at = (gas.rows / 2 * gas.columns + gas.columns / 2) * 8;
        let part = |at: usize| u16::from_ne_bytes([bytes[at], bytes[at + 1]]);
        assert!(part(at) > 0x3000);
        assert_eq!(part(at), part(at + 6));
        assert_eq!(part(at + 2) + 0x0400, part(at));
        assert_eq!(part(at + 4), 0);
        assert_eq!(&bytes[..8], &[0; 8]);
    }

    #[test]
    fn puffs_outside_are_ignored() {
        let mut gas = Gas::new(Size::new(400.0, 400.0));
        for at in [[-500.0, 10.0], [10.0, 9000.0], [f32::MAX, 0.0]] {
            gas.puff(at, 30.0, [1.0, 1.0], |_| [10.0, 0.0]);
        }
        assert!(!gas.moves());
    }
}
