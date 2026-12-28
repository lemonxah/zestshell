use zestwall_engine::{Area, SPRITE_FLOATS};

const TILE: i32 = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tiles {
    size: (i32, i32),
    columns: usize,
    marked: Vec<bool>,
}

impl Tiles {
    pub fn new(size: (i32, i32)) -> Self {
        let along = |side: i32| (side.max(1) as usize).div_ceil(TILE as usize);
        Self {
            size,
            columns: along(size.0),
            marked: vec![false; along(size.0) * along(size.1)],
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.marked.contains(&true)
    }

    pub fn mark(&mut self, area: Area, scale: f32) {
        let rows = self.marked.len() / self.columns;
        let along = |from: f32, length: f32, most: usize| {
            let low = ((from * scale - 1.0) / TILE as f32).floor().max(0.0) as usize;
            let high = ((from + length) * scale + 1.0) / TILE as f32;
            low..(high.ceil().max(0.0) as usize).min(most)
        };
        let columns = along(area.x, area.width, self.columns);
        if columns.is_empty() {
            return;
        }
        for row in along(area.y, area.height, rows) {
            self.marked[row * self.columns..][columns.clone()].fill(true);
        }
    }

    pub fn mark_sprites(&mut self, sprites: &[u8], scale: f32) {
        for sprite in sprites.as_chunks::<{ SPRITE_FLOATS * 4 }>().0 {
            let float = |at: usize| {
                let bytes = &sprite[at * 4..at * 4 + 4];
                f32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            };
            let reach = float(2) * float(11).hypot(1.0);
            let area = Area::new(float(0) - reach, float(1) - reach, 2.0 * reach, 2.0 * reach);
            self.mark(area, scale);
        }
    }

    pub fn with(&self, other: &Self) -> Option<Self> {
        (self.size == other.size).then(|| Self {
            marked: self
                .marked
                .iter()
                .zip(&other.marked)
                .map(|(one, other)| *one || *other)
                .collect(),
            ..*self
        })
    }

    pub fn pieces(&self) -> Vec<[i32; 4]> {
        let mut pieces: Vec<[i32; 4]> = Vec::new();
        let mut above = 0..0;
        for (row, tiles) in self.marked.chunks(self.columns).enumerate() {
            let from = pieces.len();
            let mut column = 0;
            while let Some(start) = tiles[column..].iter().position(|marked| *marked) {
                let start = column + start;
                let count = tiles[start..].iter().take_while(|marked| **marked).count();
                column = start + count;
                let left = start as i32 * TILE;
                let top = row as i32 * TILE;
                let width = (count as i32 * TILE).min(self.size.0 - left);
                let height = TILE.min(self.size.1 - top);
                pieces.push([left, top, width, height]);
            }
            let is_same = above.len() == pieces.len() - from
                && !above.is_empty()
                && pieces[above.clone()]
                    .iter()
                    .zip(&pieces[from..])
                    .all(|(one, other)| (one[0], one[2]) == (other[0], other[2]));
            if is_same {
                let height = pieces[from][3];
                pieces.truncate(from);
                for piece in &mut pieces[above.clone()] {
                    piece[3] += height;
                }
            } else {
                above = from..pieces.len();
            }
        }
        pieces
    }
}

pub fn shared(area: Area, monitor: Area) -> Option<Area> {
    let left = area.x.max(monitor.x);
    let top = area.y.max(monitor.y);
    let right = (area.x + area.width).min(monitor.x + monitor.width);
    let bottom = (area.y + area.height).min(monitor.y + monitor.height);
    (left < right && top < bottom).then(|| {
        Area::new(
            left - monitor.x,
            top - monitor.y,
            right - left,
            bottom - top,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(pieces: &[[i32; 4]]) -> i32 {
        pieces.iter().map(|piece| piece[2] * piece[3]).sum()
    }

    #[test]
    fn marked_places_become_pieces() {
        let mut tiles = Tiles::new((200, 140));
        assert!(tiles.is_empty() && tiles.pieces().is_empty());
        tiles.mark(Area::new(80.0, 20.0, 10.0, 10.0), 1.0);
        assert_eq!(tiles.pieces(), [[64, 0, 64, 64]]);
        tiles.mark(Area::new(20.0, 20.0, 5.0, 5.0), 4.0);
        assert_eq!(tiles.pieces(), [[64, 0, 64, 128]]);
        tiles.mark(Area::new(180.0, 120.0, 500.0, 500.0), 1.0);
        assert_eq!(
            tiles.pieces(),
            [[64, 0, 64, 64], [64, 64, 136, 64], [128, 128, 72, 12]]
        );
        for outside in [[-90.0, 20.0], [20.0, -90.0], [400.0, 20.0], [20.0, 400.0]] {
            let mut tiles = Tiles::new((200, 140));
            tiles.mark(Area::new(outside[0], outside[1], 40.0, 40.0), 1.0);
            assert!(tiles.is_empty(), "{outside:?}");
        }
        tiles.mark(Area::new(0.0, 0.0, 200.0, 140.0), 1.0);
        assert_eq!(tiles.pieces(), [[0, 0, 200, 140]]);
    }

    #[test]
    fn pieces_never_overlap() {
        let mut tiles = Tiles::new((1000, 700));
        for at in 0..60 {
            let place = [(at * 379 % 1000) as f32, (at * 211 % 700) as f32];
            tiles.mark(Area::new(place[0], place[1], 30.0, 30.0), 1.0);
        }
        let pieces = tiles.pieces();
        let mut again = vec![0; 1000 * 700];
        for [left, top, width, height] in &pieces {
            for row in *top..top + height {
                for column in *left..left + width {
                    again[(row * 1000 + column) as usize] += 1;
                }
            }
        }
        assert!(again.iter().all(|times| *times <= 1));
        assert_eq!(again.iter().sum::<i32>(), count(&pieces));
    }

    #[test]
    fn a_whole_sprite_is_marked() {
        let mut sprite = [0.0_f32; SPRITE_FLOATS];
        (sprite[0], sprite[1], sprite[2], sprite[11]) = (64.0, 64.0, 40.0, 1.0);
        let bytes: Vec<u8> = sprite.iter().flat_map(|part| part.to_ne_bytes()).collect();
        let mut tiles = Tiles::new((320, 320));
        tiles.mark_sprites(&bytes, 1.0);
        assert_eq!(tiles.pieces(), [[0, 0, 128, 128]]);
    }

    #[test]
    fn tiles_are_joined() {
        let mut one = Tiles::new((128, 64));
        let mut other = one.clone();
        one.mark(Area::new(5.0, 5.0, 5.0, 5.0), 1.0);
        other.mark(Area::new(80.0, 5.0, 5.0, 5.0), 1.0);
        assert_eq!(one.with(&other).unwrap().pieces(), [[0, 0, 128, 64]]);
        assert_eq!(one.with(&Tiles::new((128, 128))), None);
    }

    #[test]
    fn the_shared_part_is_relative_to_the_monitor() {
        let monitor = Area::new(100.0, 0.0, 200.0, 100.0);
        let part = shared(Area::new(50.0, 50.0, 100.0, 100.0), monitor);
        assert_eq!(part, Some(Area::new(0.0, 50.0, 50.0, 50.0)));
        assert_eq!(shared(Area::new(0.0, 0.0, 100.0, 100.0), monitor), None);
    }
}
