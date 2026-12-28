use crate::geometry::Area;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl Region {
    pub const fn cell(column: usize, row: usize) -> Self {
        Self {
            left: column,
            top: row,
            right: column + 1,
            bottom: row + 1,
        }
    }

    pub fn join(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub fn grown(self, by: usize, columns: usize, rows: usize) -> Self {
        Self {
            left: self.left.saturating_sub(by).max(1),
            top: self.top.saturating_sub(by).max(1),
            right: (self.right + by).min(columns - 1),
            bottom: (self.bottom + by).min(rows - 1),
        }
    }

    pub fn inner(self) -> Self {
        Self {
            left: self.left + 1,
            top: self.top + 1,
            right: self.right.saturating_sub(1).max(self.left + 1),
            bottom: self.bottom.saturating_sub(1).max(self.top + 1),
        }
    }

    pub fn rows(self) -> Range<usize> {
        self.top..self.bottom
    }

    pub fn columns(self) -> Range<usize> {
        self.left..self.right
    }

    pub fn area(self, cell: f32) -> Area {
        let along = |cells: usize| cells as f32 * cell;
        Area::new(
            along(self.left),
            along(self.top),
            along(self.right - self.left),
            along(self.bottom - self.top),
        )
    }

    pub fn clear<T: Copy + Default>(self, grid: &mut [T], width: usize, kept: Option<Self>) {
        for row in self.rows() {
            let line = &mut grid[row * width..(row + 1) * width];
            match kept.filter(|kept| kept.rows().contains(&row)) {
                Some(kept) => {
                    line[self.left..kept.left.clamp(self.left, self.right)].fill(T::default());
                    line[kept.right.clamp(self.left, self.right)..self.right].fill(T::default());
                }
                None => line[self.columns()].fill(T::default()),
            }
        }
    }
}

pub fn joined(region: Option<Region>, other: Region) -> Region {
    region.map_or(other, |region| region.join(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_grows_within_the_grid() {
        let region = Region::cell(3, 2).join(Region::cell(6, 4));
        assert_eq!((region.columns(), region.rows()), (3..7, 2..5));
        let grown = region.grown(4, 10, 40);
        assert_eq!((grown.columns(), grown.rows()), (1..9, 1..9));
        assert_eq!(
            (grown.inner().columns(), grown.inner().rows()),
            (2..8, 2..8)
        );
        assert_eq!(region.area(10.0), Area::new(30.0, 20.0, 40.0, 30.0));
    }

    #[test]
    fn what_is_not_kept_is_cleared() {
        let all = Region::cell(1, 1).join(Region::cell(4, 3));
        let mut grid = [1; 30];
        all.clear(&mut grid, 6, Some(Region::cell(2, 2)));
        let left: usize = grid.iter().sum();
        assert_eq!(left, 30 - 12 + 1);
        assert_eq!((grid[2 * 6 + 2], grid[2 * 6 + 3], grid[0]), (1, 0, 1));
        all.clear(&mut grid, 6, None);
        assert_eq!(grid.iter().sum::<usize>(), 18);
        let mut grid = [1; 30];
        all.clear(&mut grid, 6, Some(all.grown(3, 6, 5)));
        assert_eq!(grid, [1; 30]);
    }
}
