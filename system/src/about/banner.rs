use crate::{effects, monitors};
use image::RgbaImage;
use std::path::PathBuf;
use zestshell_common::{files, tables};
use zestshell_ui::scene::{self, Wallpaper, blurred};
use zestshell_ui::{Canvas, Colour, Fill, Fonts, LOGO, Picture, Rect};

const FOLDER: &str = "zestshell-system/drawn";
const LARGEST_SIDE: f64 = 4096.0;
const FONT: &str = "sans-serif";
const EDGE: f32 = 28.0;
const BETWEEN: f32 = 36.0;
const NAME: (f32, u16) = (88.0, 800);
const LINE: (f32, u16) = (17.0, 600);
const NAME_HIGH: f32 = 104.0;
const LINE_HIGH: f32 = 26.0;
const LEAST: f32 = 0.35;
const ROUND: f32 = 0.478;
const TONES: [Colour; 3] = [
    Colour::new(0x9d, 0xbf, 0xd6, 255),
    Colour::new(0xee, 0xbf, 0xbd, 255),
    Colour::new(0xaf, 0xcb, 0xb8, 255),
];
const LIGHTS: [(f32, f32, usize, f32); 4] = [
    (0.10, 0.20, 0, 0.55),
    (0.42, 1.00, 1, 0.45),
    (0.72, 0.05, 2, 0.45),
    (0.98, 0.85, 0, 0.50),
];

fn colour(name: &str) -> Option<Colour> {
    let text = tables::read(&files::config().join("theme.toml")).ok()?;
    let table: toml::Table = text.parse().ok()?;
    Colour::read(table.get(name)?.as_str()?)
}

fn wallpaper() -> Option<PathBuf> {
    let known = effects::picture(&monitors::wallpapers())?;
    Some(known.as_str()?.into())
}

pub fn kept(picture: &RgbaImage) -> Result<PathBuf, String> {
    scene::kept(&files::runtime().join(FOLDER), picture)
}

pub fn draw(name: &str, versions: &[String], size: (f64, f64), scale: f64) -> Option<RgbaImage> {
    let side = |side: f64| (side * scale).round().clamp(1.0, LARGEST_SIDE) as u32;
    let (wide, high) = (side(size.0), side(size.1));
    let (width, height) = (size.0 as f32, size.1 as f32);
    let scale = scale as f32;
    let back = colour("background").unwrap_or(Colour::new(0x10, 0x12, 0x16, 255));
    let ink = colour("text").unwrap_or(Colour::new(0xe8, 0xea, 0xee, 255));
    let muted = colour("text-muted").unwrap_or(ink);
    let picture = wallpaper();
    let ground = Wallpaper::default().behind(picture.as_deref(), [back, back], (wide, high))?;
    let mut pixels = blurred(&blurred(&ground, scale * 2.0), scale * 3.0).into_raw();
    let mut canvas = Canvas::new(&mut pixels, wide, high, scale)?;
    let whole = Rect::new(0.0, 0.0, width, height);
    canvas.fill(whole, 0.0, Fill::Across(back.fade(0.92), back.fade(0.6)));
    for (x, y, tone, strength) in LIGHTS {
        let place = Rect::new(width * x - 1.0, height * y - 1.0, 2.0, 2.0);
        let tone = TONES[tone].fade(strength);
        canvas.fill(place, 1.0, tone.into());
        canvas.glow(place, 1.0, tone, height * 1.1);
    }
    let tall = height - 2.0 * EDGE;
    let mut fonts = Fonts::new(FONT);
    let words = versions.join("   ");
    let long = [(name, NAME), (words.as_str(), LINE)]
        .map(|(text, (size, weight))| fonts.width(text, (size, weight)));
    let long = long[0].max(long[1]);
    let needed = tall + BETWEEN + long;
    let by = ((width - 2.0 * EDGE) / needed).clamp(LEAST, 1.0);
    let logo_side = tall * by;
    let from = ((width - needed * by) / 2.0).max(EDGE);
    let logo = Picture::read(LOGO, (logo_side * scale).ceil() as u32)?;
    let place = Rect::new(from, (height - logo_side) / 2.0, logo_side, logo_side);
    let round = logo_side * ROUND;
    let middle = (place.x + logo_side / 2.0, place.y + logo_side / 2.0);
    let halo = Rect::new(middle.0 - round, middle.1 - round, 2.0 * round, 2.0 * round);
    canvas.glow(halo, round, TONES[0].fade(0.5), logo_side * 0.35);
    canvas.picture(place, 0.0, &logo, false);
    let left = from + logo_side + BETWEEN * by;
    let top = (height - (NAME_HIGH + LINE_HIGH) * by) / 2.0;
    let sized = |(size, weight): (f32, u16)| (size * by * scale, weight);
    let at = |y: f32| (left * scale, y * scale);
    let mut canvas = Canvas::new(&mut pixels, wide, high, 1.0)?;
    let tall = NAME_HIGH * by * scale;
    fonts.write(&mut canvas, name, sized(NAME), ink, at(top), tall);
    let below = top + NAME_HIGH * by;
    let tall = LINE_HIGH * by * scale;
    fonts.write(&mut canvas, &words, sized(LINE), muted, at(below), tall);
    RgbaImage::from_raw(wide, high, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_has_the_logo_and_fits_narrow_windows() {
        let versions = ["zestwm 1.0".to_owned(), "zestshell 1.0".to_owned()];
        for (size, scale) in [((960.0, 250.0), 1.0), ((320.0, 250.0), 2.0)] {
            let picture = draw("Zest", &versions, size, scale).unwrap();
            let wanted = (size.0 * scale) as u32;
            assert_eq!(picture.width(), wanted);
            let tone = |pixel: &image::Rgba<u8>| pixel.0 == [0x9d, 0xbf, 0xd6, 255];
            let count = picture.pixels().filter(|pixel| tone(pixel)).count();
            assert!(count > 1000, "{count}");
        }
    }
}
