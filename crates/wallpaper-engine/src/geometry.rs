use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn of(size: Size) -> Self {
        Self::new(0.0, 0.0, size.width, size.height)
    }

    pub const fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn part_of(self, whole: Size) -> [f32; 4] {
        [
            self.x / whole.width,
            self.y / whole.height,
            self.width / whole.width,
            self.height / whole.height,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Auto,
    Spread,
    Repeat,
}

impl Fit {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Spread, Self::Repeat];

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Spread => "spread",
            Self::Repeat => "repeat",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|fit| fit.name() == name)
    }

    pub fn spreads(self, picture: Size, desk: Size, monitor: Size) -> bool {
        let shape = |size: Size| (size.width.max(1.0) / size.height.max(1.0)).ln();
        let far = |other: Size| (shape(picture) - shape(other)).abs();
        match self {
            Self::Auto => far(desk) < far(monitor),
            Self::Spread => true,
            Self::Repeat => false,
        }
    }
}

pub fn desk_size(monitors: impl IntoIterator<Item = Area>) -> Area {
    let mut edges: Option<[f32; 4]> = None;
    for monitor in monitors {
        let [left, top, right, bottom] = edges.unwrap_or([
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ]);
        edges = Some([
            left.min(monitor.x),
            top.min(monitor.y),
            right.max(monitor.x + monitor.width),
            bottom.max(monitor.y + monitor.height),
        ]);
    }
    edges.map_or_else(Area::default, |[left, top, right, bottom]| {
        Area::new(left, top, right - left, bottom - top)
    })
}

pub fn covered(area: Area, window: Size, picture: Size) -> Area {
    let scale = (window.width / picture.width).max(window.height / picture.height);
    let left = (picture.width - window.width / scale) / 2.0;
    let top = (picture.height - window.height / scale) / 2.0;
    Area::new(
        left + area.x / scale,
        top + area.y / scale,
        area.width / scale,
        area.height / scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_as_wide_as_the_desk_is_spread() {
        let desk = Size::new(6400.0, 1440.0);
        let monitor = Size::new(2560.0, 1440.0);
        for (width, height, spread) in [
            (6400.0, 1440.0, true),
            (4096.0, 1024.0, true),
            (3440.0, 1440.0, false),
            (3840.0, 2160.0, false),
            (1000.0, 2000.0, false),
        ] {
            let picture = Size::new(width, height);
            assert_eq!(Fit::Auto.spreads(picture, desk, monitor), spread, "{width}");
            assert!(Fit::Spread.spreads(picture, desk, monitor));
            assert!(!Fit::Repeat.spreads(picture, desk, monitor));
        }
    }

    #[test]
    fn neighbouring_monitors_show_neighbouring_parts() {
        let left = Area::new(-1920.0, 0.0, 1920.0, 1080.0);
        let right = Area::new(0.0, 0.0, 2560.0, 1440.0);
        let desk = desk_size([left, right]);
        assert_eq!(desk, Area::new(-1920.0, 0.0, 4480.0, 1440.0));
        let picture = Size::new(2240.0, 720.0);
        let part = |monitor: Area| {
            let inside = Area {
                x: monitor.x - desk.x,
                y: monitor.y - desk.y,
                ..monitor
            };
            covered(inside, desk.size(), picture)
        };
        let (left, right) = (part(left), part(right));
        assert_eq!(left.x + left.width, right.x);
        assert_eq!(right.x + right.width, picture.width);
        assert_eq!((left.height, right.height), (540.0, 720.0));
    }

    #[test]
    fn a_wide_picture_is_cut_evenly() {
        let window = Size::new(1000.0, 1000.0);
        let part = covered(Area::of(window), window, Size::new(4000.0, 2000.0));
        assert_eq!(part, Area::new(1000.0, 0.0, 2000.0, 2000.0));
    }

    #[test]
    fn no_monitors_have_no_desk() {
        assert_eq!(desk_size([]), Area::default());
    }
}
