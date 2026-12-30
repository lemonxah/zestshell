mod canvas;
mod drawings;
pub mod effects;
pub mod film;
mod gas;
pub mod geometry;
pub mod picture;
mod random;
mod region;
mod sparks;
mod water;
mod weather;

pub use canvas::Canvas;
pub use drawings::{Level, levels as drawings};
pub use effects::{Effects, Falling, Settings, Tints, tints};
pub use geometry::{Area, Fit, Size, covered, desk_size};
pub use water::half;
pub use weather::{SPRITE_FLOATS, Sprite};

pub const SHADER: &str = include_str!("scene.wgsl");
pub const SCENE_FLOATS: usize = 20;
