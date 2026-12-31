pub mod appearance;
pub mod fonts;
pub mod icons;
mod palette;
mod template;
mod theme;

pub use palette::{Mode, Palette, Rgb, Scheme, Shade, average, hex, read_hex, source};
pub use template::{List, render};
pub use theme::{THEME, palette_of, theme_file};
