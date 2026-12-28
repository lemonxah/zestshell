use crate::config::Config;
use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use std::collections::BTreeMap;
use std::path::PathBuf;
use zestwall_engine::film::Reel;
use zestwall_engine::picture::{self, Background};
use zestwall_engine::{Area, Size, covered, desk_size};

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub output: Option<WlOutput>,
    pub name: String,
    pub area: Area,
    pub pixels: (u32, u32),
    pub rate: u32,
}

impl Monitor {
    fn scale(&self) -> f32 {
        self.pixels.0 as f32 / self.area.width.max(1.0)
    }
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub enum Sheet {
    Picture(Picture),
    Film { reel: usize, part: [f32; 4] },
}

pub struct Plan {
    pub sheets: Vec<Sheet>,
    pub reels: Vec<(Reel, Size)>,
    pub desk: Area,
    pub problems: Vec<String>,
}

fn largest(monitors: &[Monitor]) -> Size {
    monitors
        .iter()
        .map(|monitor| monitor.area.size())
        .max_by(|one, other| (one.width * one.height).total_cmp(&(other.width * other.height)))
        .unwrap_or_default()
}

impl Plan {
    pub fn new(config: &Config, monitors: &[Monitor], still: bool) -> Self {
        let desk = desk_size(monitors.iter().map(|monitor| monitor.area));
        let main = largest(monitors);
        let scale = monitors.iter().map(Monitor::scale).fold(1.0, f32::max);
        let grown = |size: Size| Size::new(size.width * scale, size.height * scale);
        let mut wanted: BTreeMap<(PathBuf, bool), Vec<usize>> = BTreeMap::new();
        for (at, monitor) in monitors.iter().enumerate() {
            let own = config.own(&monitor.name);
            let is_own = own.is_some();
            if let Some(path) = own.or_else(|| config.every()) {
                wanted.entry((path, is_own)).or_default().push(at);
            }
        }
        let mut problems = Vec::new();
        let mut reels = Vec::new();
        let mut sheets: Vec<Option<Sheet>> = monitors.iter().map(|_| None).collect();
        for ((path, is_own), places) in wanted {
            let background = match picture::open(&path, grown(desk.size())) {
                Ok(background) => background,
                Err(error) => {
                    problems.push(format!("{}: {error}", path.display()));
                    continue;
                }
            };
            let (first, reel) = match background {
                Background::Still(picture) => (picture, None),
                Background::Moving(reel, first) => (first, (!still).then_some(reel)),
            };
            let size = picture::size(&first);
            let spreads = !is_own && config.fit.spreads(size, desk.size(), main);
            let part = |monitor: &Monitor| {
                let area = monitor.area;
                if spreads {
                    let inside =
                        Area::new(area.x - desk.x, area.y - desk.y, area.width, area.height);
                    covered(inside, desk.size(), size)
                } else {
                    covered(Area::of(area.size()), area.size(), size)
                }
            };
            if let Some(reel) = reel {
                let cover = if spreads {
                    grown(desk.size())
                } else {
                    let pixels = places.iter().map(|at| monitors[*at].pixels);
                    let most =
                        pixels.fold((0, 0), |most, one| (most.0.max(one.0), most.1.max(one.1)));
                    Size::new(most.0 as f32, most.1 as f32)
                };
                for at in places {
                    sheets[at] = Some(Sheet::Film {
                        reel: reels.len(),
                        part: part(&monitors[at]).part_of(size),
                    });
                }
                reels.push((reel, cover));
                continue;
            }
            for at in places {
                let monitor = &monitors[at];
                let (width, height) = monitor.pixels;
                let pixels = picture::cut(&first, part(monitor), width, height).into_raw();
                sheets[at] = Some(Sheet::Picture(Picture {
                    width,
                    height,
                    pixels,
                }));
            }
        }
        let plain = || {
            Sheet::Picture(Picture {
                width: 1,
                height: 1,
                pixels: config.plain().to_vec(),
            })
        };
        Self {
            sheets: sheets
                .into_iter()
                .map(|sheet| sheet.unwrap_or_else(plain))
                .collect(),
            reels,
            desk,
            problems,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn monitor(name: &str, x: f32, width: u32, height: u32) -> Monitor {
        Monitor {
            output: None,
            name: name.into(),
            area: Area::new(x, 0.0, width as f32, height as f32),
            pixels: (width, height),
            rate: 60,
        }
    }

    fn save(path: &Path, width: u32, height: u32, colour: impl Fn(u32) -> [u8; 3]) {
        let mut bytes = format!("P6 {width} {height} 255\n").into_bytes();
        for _ in 0..height {
            for x in 0..width {
                bytes.extend(colour(x));
            }
        }
        let mut bmp = Vec::new();
        let row = (width as usize * 3).next_multiple_of(4);
        let size = row * height as usize;
        bmp.extend(b"BM");
        bmp.extend((54 + size as u32).to_le_bytes());
        bmp.extend([0; 4]);
        bmp.extend(54_u32.to_le_bytes());
        bmp.extend(40_u32.to_le_bytes());
        bmp.extend(width.to_le_bytes());
        bmp.extend(height.to_le_bytes());
        bmp.extend(1_u16.to_le_bytes());
        bmp.extend(24_u16.to_le_bytes());
        bmp.extend([0; 24]);
        for _ in 0..height {
            let start = bmp.len();
            for x in 0..width {
                let [red, green, blue] = colour(x);
                bmp.extend([blue, green, red]);
            }
            bmp.resize(start + row, 0);
        }
        std::fs::write(path, bmp).unwrap();
    }

    fn colours(plan: &Plan) -> Vec<[u8; 3]> {
        plan.sheets
            .iter()
            .map(|sheet| match sheet {
                Sheet::Picture(picture) => {
                    let middle = (picture.height / 2 * picture.width + picture.width / 2) as usize;
                    [0, 1, 2].map(|part| picture.pixels[middle * 3 + part])
                }
                Sheet::Film { .. } => [1; 3],
            })
            .collect()
    }

    #[test]
    fn pictures_are_spread_repeated_and_chosen_by_monitor() {
        let folder = tempfile::tempdir().unwrap();
        let wide = folder.path().join("wide.bmp");
        let own = folder.path().join("own.bmp");
        save(&wide, 300, 100, |x| match x / 100 {
            0 => [255, 0, 0],
            1 => [0, 255, 0],
            _ => [0, 0, 255],
        });
        save(&own, 100, 100, |_| [9, 9, 9]);
        let monitors = [
            monitor("DP-2", -100.0, 100, 100),
            monitor("DP-3", 0.0, 100, 100),
            monitor("DP-1", 100.0, 100, 100),
        ];
        let mut config = Config {
            background: Some(wide.to_str().unwrap().into()),
            ..Config::default()
        };
        let see = |config: &Config| {
            let plan = Plan::new(config, &monitors, false);
            assert!(plan.problems.is_empty(), "{:?}", plan.problems);
            colours(&plan)
        };
        let spread = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];
        assert_eq!(see(&config), spread);
        config.fit = zestwall_engine::Fit::Repeat;
        assert_eq!(see(&config), [[0, 255, 0]; 3]);
        config
            .monitors
            .insert("DP-3".into(), own.to_str().unwrap().into());
        assert_eq!(see(&config), [[0, 255, 0], [9, 9, 9], [0, 255, 0]]);
    }

    #[test]
    fn a_missing_picture_leaves_the_plain_colour() {
        let config = Config {
            background: Some("/nowhere.png".into()),
            colour: "#010203".into(),
            ..Config::default()
        };
        let plan = Plan::new(&config, &[monitor("A", 0.0, 10, 10)], false);
        assert_eq!(plan.problems.len(), 1);
        let Sheet::Picture(picture) = &plan.sheets[0] else {
            panic!("a film");
        };
        assert_eq!(picture.pixels, [1, 2, 3]);
    }
}
