use tiny_skia::{Path, PathBuilder};

#[derive(Debug, Clone, Copy)]
enum Step {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

use Step::{Close, Cubic, Line, Move, Quad};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

impl Icon {
    pub const SIDE: f32 = 24.0;

    pub fn name(self) -> &'static str {
        NAMES[self as usize]
    }

    pub fn named(name: &str) -> Option<Self> {
        let at = NAMES.iter().position(|known| *known == name)?;
        Some(ALL[at])
    }

    pub(crate) fn outline(self) -> Option<Path> {
        let mut path = PathBuilder::new();
        for step in OUTLINES[self as usize] {
            match *step {
                Move(x, y) => path.move_to(x, y),
                Line(x, y) => path.line_to(x, y),
                Quad(a, b, x, y) => path.quad_to(a, b, x, y),
                Cubic(a, b, c, d, x, y) => path.cubic_to(a, b, c, d, x, y),
                Close => path.close(),
            }
        }
        path.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_have_outlines_inside_their_square() {
        assert_eq!(Icon::Volume2.name(), "volume-2");
        assert_eq!(Icon::named("cpu"), Some(Icon::Cpu));
        assert_eq!(Icon::named("nothing"), None);
        for icon in [Icon::Volume2, Icon::Bell, Icon::Wifi, Icon::Cpu] {
            let bounds = icon.outline().unwrap().bounds();
            assert!(bounds.left() >= 0.0 && bounds.right() <= Icon::SIDE);
        }
    }
}
