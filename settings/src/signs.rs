use iced::Color;
use iced::widget::image::{Handle, Image};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use zestshell_common::lang;
use zestshell_ui::{Canvas, Colour, Icon, Rect};

const DENSITY: f32 = 2.0;
const STROKE: f32 = 2.0;
const MOST: usize = 256;
const RING: &str = "ring";
const TRACK: u8 = 64;

const TURNS: [&str; 3] = ["-right", "-down", "-left"];

type Key = (&'static str, u8, u32, [u8; 4]);

const PROGRAMS: [(&str, Icon); 9] = [
    ("shell", Icon::House),
    ("system", Icon::Settings),
    ("wallpaper", Icon::Images),
    ("zestlogin", Icon::LockKeyhole),
    ("login", Icon::LockKeyhole),
    ("lock", Icon::LockKeyhole),
    ("zestterm", Icon::Terminal),
    ("zestwm", Icon::AppWindow),
    ("bar", Icon::PanelTop),
];

const PAGES: [(&str, Icon); 55] = [
    ("bar on each screen", Icon::Monitor),
    ("bar parts", Icon::Terminal),
    ("colour picker", Icon::Pipette),
    ("status line", Icon::PanelBottom),
    ("default apps", Icon::Star),
    ("date", Icon::Clock),
    ("time", Icon::Clock),
    ("clock", Icon::Clock),
    ("wallpaper", Icon::Image),
    ("background", Icon::Image),
    ("effects", Icon::Sparkles),
    ("animations", Icon::Sparkles),
    ("bar", Icon::PanelTop),
    ("monitors", Icon::Monitor),
    ("displays", Icon::Monitor),
    ("screenshots", Icon::Camera),
    ("screens", Icon::Monitor),
    ("workspaces", Icon::LayoutGrid),
    ("windows", Icon::AppWindow),
    ("window rules", Icon::List),
    ("notifications", Icon::Bell),
    ("launcher", Icon::Search),
    ("calendar", Icon::Calendar),
    ("fonts", Icon::Type),
    ("text", Icon::Type),
    ("colours", Icon::Palette),
    ("appearance", Icon::Palette),
    ("look", Icon::Palette),
    ("theme", Icon::Palette),
    ("programs", Icon::LayoutGrid),
    ("apps", Icon::Rocket),
    ("sound", Icon::Volume2),
    ("network", Icon::Globe),
    ("wi-fi", Icon::Wifi),
    ("bluetooth", Icon::Bluetooth),
    ("power", Icon::Zap),
    ("battery", Icon::BatteryMedium),
    ("keyboard", Icon::Keyboard),
    ("mouse", Icon::MousePointer2),
    ("pointer", Icon::MousePointer2),
    ("pens", Icon::Pencil),
    ("shortcuts", Icon::Command),
    ("startup", Icon::Rocket),
    ("idle", Icon::Moon),
    ("night", Icon::Moon),
    ("light", Icon::Moon),
    ("sleep", Icon::Moon),
    ("lock", Icon::LockKeyhole),
    ("login", Icon::LockKeyhole),
    ("users", Icon::Users),
    ("privacy", Icon::Eye),
    ("language", Icon::Globe),
    ("behaviour", Icon::SlidersHorizontal),
    ("system", Icon::Cpu),
    ("about", Icon::Info),
];

pub fn of_program(id: &str) -> Icon {
    let known = PROGRAMS.iter().find(|(known, _)| *known == id);
    known.map_or(Icon::Settings, |(_, icon)| *icon)
}

pub fn of_page(title: &str) -> Icon {
    let mut names = lang::originals(title).iter().chain([&title]);
    names
        .find_map(|name| named(name))
        .unwrap_or(Icon::SlidersHorizontal)
}

fn named(title: &str) -> Option<Icon> {
    let title = title.to_lowercase();
    let starts = |word: &str| {
        title.match_indices(word).map(|(at, _)| at).find(|at| {
            let before = title[..*at].chars().next_back();
            before.is_none_or(|letter| !letter.is_alphanumeric())
        })
    };
    let found = PAGES
        .iter()
        .filter_map(|(word, icon)| Some((starts(word)?, *icon)));
    found.min_by_key(|(at, _)| *at).map(|(_, icon)| icon)
}

pub fn turned(name: &str) -> Option<(Icon, u8)> {
    let known = Icon::named(name).map(|icon| (icon, 0));
    known.or_else(|| {
        (1..).zip(TURNS).find_map(|(turns, end)| {
            let icon = Icon::named(name.strip_suffix(end)?)?;
            Some((icon, turns))
        })
    })
}

fn turn(pixels: &[u8], side: usize) -> Vec<u8> {
    let dots = pixels.as_chunks::<4>().0;
    let places = (0..side * side).map(|at| (at / side, at % side));
    let dots = places.flat_map(|(down, across)| dots[(side - 1 - across) * side + down]);
    dots.collect()
}

fn dots(side: u32, colour: [u8; 4], draw: impl FnOnce(&mut Canvas, Rect, Colour)) -> Vec<u8> {
    let [red, green, blue, alpha] = colour;
    let mut pixels = vec![0; side as usize * side as usize * 4];
    if let Some(mut canvas) = Canvas::new(&mut pixels, side, side, 1.0) {
        let whole = Rect::new(0.0, 0.0, side as f32, side as f32);
        draw(&mut canvas, whole, Colour::new(red, green, blue, 255));
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let ink = u32::from(pixel[3]) * u32::from(alpha) / 255;
        *pixel = [red, green, blue, ink as u8];
    }
    pixels
}

fn inked(side: u32, colour: [u8; 4], draw: impl FnOnce(&mut Canvas, Rect, Colour)) -> Handle {
    Handle::from_rgba(side, side, dots(side, colour, draw))
}

fn draw(icon: Icon, turns: u8, side: u32, colour: [u8; 4]) -> Handle {
    let mut pixels = dots(side, colour, |canvas, whole, colour| {
        canvas.icon(whole, icon, colour, STROKE);
    });
    for _ in 0..turns {
        pixels = turn(&pixels, side as usize);
    }
    Handle::from_rgba(side, side, pixels)
}

pub fn sign(icon: Icon, side: f32, colour: Color) -> Image<Handle> {
    turned_sign((icon, 0), side, colour)
}

pub fn turned_sign(icon: (Icon, u8), side: f32, colour: Color) -> Image<Handle> {
    Image::new(drawn(icon, side, colour))
        .width(side)
        .height(side)
}

fn kept(key: Key, draw: impl FnOnce() -> Handle) -> Handle {
    static DRAWN: Mutex<BTreeMap<Key, Handle>> = Mutex::new(BTreeMap::new());
    let mut known = DRAWN.lock().unwrap_or_else(PoisonError::into_inner);
    if known.len() >= MOST && !known.contains_key(&key) {
        known.clear();
    }
    known.entry(key).or_insert_with(draw).clone()
}

pub fn drawn((icon, turns): (Icon, u8), side: f32, colour: Color) -> Handle {
    let pixels = (side * DENSITY).ceil() as u32;
    let key = (icon.name(), turns, pixels, colour.into_rgba8());
    kept(key, || draw(icon, turns, pixels, key.3))
}

pub fn ring(part: f32, side: f32, width: f32, colour: Color) -> Image<Handle> {
    let percent = (part.clamp(0.0, 1.0) * 100.0).round() as u8;
    let pixels = (side * DENSITY).ceil() as u32;
    let key = (RING, percent, pixels, colour.into_rgba8());
    let ring = kept(key, || {
        inked(pixels, key.3, |canvas, whole, ink| {
            let track = Colour {
                alpha: TRACK,
                ..ink
            };
            let part = f32::from(percent) / 100.0;
            canvas.ring(whole, part, ink, track, width * DENSITY);
        })
    });
    Image::new(ring).width(side).height(side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_and_pages_have_icons() {
        assert_eq!(of_program("zestterm"), Icon::Terminal);
        assert_eq!(of_program("other"), Icon::Settings);
        for (title, icon) in [
            ("Monitors", Icon::Monitor),
            ("Wallpaper", Icon::Image),
            ("Bar", Icon::PanelTop),
            ("Bar parts", Icon::Terminal),
            ("Bar on each screen", Icon::Monitor),
            ("Title bars", Icon::PanelTop),
            ("Light and power", Icon::Moon),
            ("Keyboard and time", Icon::Keyboard),
            ("Time and language", Icon::Clock),
            ("Keyboard and mouse", Icon::Keyboard),
            ("Apps", Icon::Rocket),
            ("Your look", Icon::Palette),
            ("Sidebar", Icon::SlidersHorizontal),
            ("", Icon::SlidersHorizontal),
        ] {
            assert_eq!(of_page(title), icon, "{title}");
        }
    }

    #[test]
    fn an_icon_is_turned_clockwise() {
        assert_eq!(turned("monitor"), Some((Icon::Monitor, 0)));
        assert_eq!(turned("monitor-left"), Some((Icon::Monitor, 3)));
        assert_eq!(turned("chevron-left"), Some((Icon::ChevronLeft, 0)));
        assert_eq!(turned("nothing-left"), None);
        let dots: Vec<u8> = (0..4).flat_map(|dot| [dot; 4]).collect();
        let first: Vec<u8> = turn(&dots, 2).into_iter().step_by(4).collect();
        assert_eq!(first, [2, 0, 3, 1]);
    }

    #[test]
    fn an_icon_is_drawn_in_its_colour() {
        let Handle::Rgba { pixels, width, .. } = draw(Icon::Monitor, 0, 32, [200, 100, 0, 128])
        else {
            panic!("no pixels");
        };
        assert_eq!(width, 32);
        let inked = pixels.as_chunks::<4>().0.iter().filter(|dot| dot[3] > 0);
        let inked: Vec<_> = inked.collect();
        assert!(!inked.is_empty());
        assert!(inked.iter().all(|dot| dot[..3] == [200, 100, 0]));
        assert!(inked.iter().all(|dot| dot[3] <= 128));
    }
}
