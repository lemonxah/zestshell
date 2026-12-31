use image::RgbImage;
use image::imageops::{self, FilterType};
use material_colors::blend;
use material_colors::color;
use material_colors::dynamic_color::Variant;
use material_colors::hct::Hct;
use material_colors::palette::{Palette as Part, TonalPalette};
use material_colors::quantize::{Quantizer, QuantizerCelebi};
use material_colors::score::Score;
use material_colors::theme::ThemeBuilder;
use serde::Deserialize;
use std::collections::BTreeMap;

pub type Rgb = [u8; 3];

const SAMPLE: u32 = 112;
const MOST_COLOURS: usize = 128;
const LEAST_AGREEMENT: f64 = 0.1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scheme {
    #[default]
    Vibrant,
    TonalSpot,
    Expressive,
    Fidelity,
    Content,
    Neutral,
    Monochrome,
    Rainbow,
    FruitSalad,
}

impl Scheme {
    pub const ALL: [Self; 9] = [
        Self::Vibrant,
        Self::TonalSpot,
        Self::Expressive,
        Self::Fidelity,
        Self::Content,
        Self::Neutral,
        Self::Monochrome,
        Self::Rainbow,
        Self::FruitSalad,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Vibrant => "vibrant",
            Self::TonalSpot => "tonal-spot",
            Self::Expressive => "expressive",
            Self::Fidelity => "fidelity",
            Self::Content => "content",
            Self::Neutral => "neutral",
            Self::Monochrome => "monochrome",
            Self::Rainbow => "rainbow",
            Self::FruitSalad => "fruit-salad",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scheme| scheme.name() == name)
    }

    fn variant(self) -> Variant {
        match self {
            Self::Vibrant => Variant::Vibrant,
            Self::TonalSpot => Variant::TonalSpot,
            Self::Expressive => Variant::Expressive,
            Self::Fidelity => Variant::Fidelity,
            Self::Content => Variant::Content,
            Self::Neutral => Variant::Neutral,
            Self::Monochrome => Variant::Monochrome,
            Self::Rainbow => Variant::Rainbow,
            Self::FruitSalad => Variant::FruitSalad,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shade {
    pub dark: Rgb,
    pub light: Rgb,
}

impl Shade {
    pub fn of(self, mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => self.dark,
            Mode::Light => self.light,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    source: Rgb,
    scheme: Scheme,
    shades: BTreeMap<String, Shade>,
}

fn plain(colour: color::Rgb) -> Rgb {
    [colour.red, colour.green, colour.blue]
}

fn rich([red, green, blue]: Rgb) -> color::Rgb {
    color::Rgb::new(red, green, blue)
}

fn saturation(colour: color::Rgb) -> f32 {
    let parts = plain(colour);
    let most = f32::from(*parts.iter().max().unwrap_or(&0));
    let least = f32::from(*parts.iter().min().unwrap_or(&0));
    if most > 0.0 {
        (most - least) / most
    } else {
        0.0
    }
}

pub fn hex(colour: Rgb) -> String {
    let [red, green, blue] = colour;
    format!("#{red:02x}{green:02x}{blue:02x}")
}

pub fn read_hex(text: &str) -> Option<Rgb> {
    let digits = text
        .trim()
        .strip_prefix('#')
        .filter(|digits| digits.len() == 6)?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some([red, green, blue])
}

pub fn source(picture: &RgbImage) -> Rgb {
    let small = imageops::resize(picture, SAMPLE, SAMPLE, FilterType::Triangle);
    let pixels: Vec<color::Rgb> = small.pixels().map(|pixel| rich(pixel.0)).collect();
    let found = QuantizerCelebi::quantize(&pixels, MOST_COLOURS);
    let ranked = Score::score(&found.color_to_count, None, None, None);
    let best = ranked
        .into_iter()
        .max_by(|one, other| saturation(*one).total_cmp(&saturation(*other)));
    best.map_or([66, 133, 244], plain)
}

pub fn average(colours: &[Rgb]) -> Option<Rgb> {
    let first = *colours.first()?;
    if colours.iter().all(|colour| *colour == first) {
        return Some(first);
    }
    let all: Vec<Hct> = colours
        .iter()
        .map(|colour| Hct::new(rich(*colour)))
        .collect();
    let mean = |part: fn(&Hct) -> f64| all.iter().map(part).sum::<f64>() / all.len() as f64;
    let chroma = mean(Hct::get_chroma);
    let across = mean(|colour| colour.get_chroma() * colour.get_hue().to_radians().cos());
    let up = mean(|colour| colour.get_chroma() * colour.get_hue().to_radians().sin());
    if across.hypot(up) < chroma * LEAST_AGREEMENT {
        return colours.iter().copied().max_by(|one, other| {
            let strength = |colour: Rgb| Hct::new(rich(colour)).get_chroma();
            strength(*one).total_cmp(&strength(*other))
        });
    }
    let hue = up.atan2(across).to_degrees().rem_euclid(360.0);
    let tone = mean(Hct::get_tone);
    Some(plain(Hct::from(hue, chroma, tone).into()))
}

impl Palette {
    pub fn new(source: Rgb, scheme: Scheme) -> Self {
        let theme = ThemeBuilder::with_source(rich(source))
            .variant(scheme.variant())
            .build();
        let (dark, light) = (theme.schemes.dark, theme.schemes.light);
        let mut shades = BTreeMap::new();
        macro_rules! take {
            ($($role:ident)*) => {
                $(shades.insert(
                    stringify!($role).to_owned(),
                    Shade { dark: plain(dark.$role), light: plain(light.$role) },
                );)*
            };
        }
        take!(
            primary on_primary primary_container on_primary_container inverse_primary
            primary_fixed primary_fixed_dim on_primary_fixed on_primary_fixed_variant
            secondary on_secondary secondary_container on_secondary_container
            secondary_fixed secondary_fixed_dim on_secondary_fixed on_secondary_fixed_variant
            tertiary on_tertiary tertiary_container on_tertiary_container
            tertiary_fixed tertiary_fixed_dim on_tertiary_fixed on_tertiary_fixed_variant
            error on_error error_container on_error_container
            surface_dim surface surface_tint surface_bright surface_container_lowest
            surface_container_low surface_container surface_container_high
            surface_container_highest on_surface on_surface_variant outline outline_variant
            inverse_surface inverse_on_surface surface_variant background on_background
            shadow scrim
        );
        shades.insert(
            "source_color".into(),
            Shade {
                dark: source,
                light: source,
            },
        );
        Self {
            source,
            scheme,
            shades,
        }
    }

    pub fn add(&mut self, name: &str, colour: Rgb, blend: bool) {
        let colour = rich(colour);
        let mixed = if blend {
            blend::harmonize(colour, rich(self.source))
        } else {
            colour
        };
        let tones = TonalPalette::by_variant(&mixed.into(), &self.scheme.variant(), &Part::Primary);
        for (role, dark, light) in [
            (name.to_owned(), tones.tone(80), tones.tone(40)),
            (format!("on_{name}"), tones.tone(20), tones.tone(100)),
            (format!("{name}_container"), tones.tone(30), tones.tone(90)),
            (
                format!("on_{name}_container"),
                tones.tone(90),
                tones.tone(10),
            ),
            (format!("{name}_source"), colour, colour),
            (format!("{name}_value"), colour, colour),
        ] {
            let shade = Shade {
                dark: plain(dark),
                light: plain(light),
            };
            self.shades.insert(role, shade);
        }
    }

    pub fn with_standard_colours(mut self) -> Self {
        for (name, colour) in [
            ("green", [0x5e, 0xf0, 0xbb]),
            ("yellow", [0xff, 0xd5, 0x80]),
            ("red", [0xff, 0x5c, 0x86]),
        ] {
            self.add(name, colour, true);
        }
        self
    }

    pub fn put(&mut self, name: &str, colour: Rgb) {
        let shade = Shade {
            dark: colour,
            light: colour,
        };
        self.shades.insert(name.to_owned(), shade);
    }

    pub fn source(&self) -> Rgb {
        self.source
    }

    pub fn shade(&self, name: &str) -> Option<Shade> {
        self.shades.get(name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_palette_is_built_from_the_source() {
        let palette = Palette::new([0x30, 0xad, 0xc6], Scheme::Vibrant).with_standard_colours();
        for (role, dark, light) in [
            ("primary", "#00d9fb", "#006879"),
            ("on_primary", "#003640", "#ffffff"),
            ("surface_container", "#162125", "#e3f0f4"),
            ("surface_container_lowest", "#051013", "#ffffff"),
            ("outline_variant", "#3a494e", "#b9c9ce"),
            ("secondary", "#a8cbe2", "#406376"),
            ("green", "#00dfc7", "#006b5f"),
            ("red", "#ffafd2", "#b60078"),
            ("on_yellow_container", "#ffe249", "#211b00"),
        ] {
            let shade = palette.shade(role).unwrap();
            assert_eq!(hex(shade.dark), dark, "{role}");
            assert_eq!(hex(shade.light), light, "{role}");
        }
        assert!(palette.shade("nothing").is_none());
    }

    #[test]
    fn the_strong_colour_of_a_picture_is_the_source() {
        let picture = RgbImage::from_fn(200, 100, |x, _| {
            image::Rgb(match x {
                0..150 => [120, 120, 124],
                150..180 => [30, 60, 200],
                _ => [150, 130, 110],
            })
        });
        let [red, _, blue] = source(&picture);
        assert!(blue > 150 && red < 90);
    }

    #[test]
    fn an_average_is_between_the_colours_and_not_dull() {
        let hct = |colour: Rgb| Hct::new(rich(colour));
        assert_eq!(average(&[]), None);
        let (red, orange) = ([0xe8, 0x2e, 0x03], [0xfa, 0x93, 0x24]);
        assert_eq!(average(&[red]), Some(red));
        assert_eq!(average(&[red, red, red]), Some(red));
        let middle = hct(average(&[red, orange]).unwrap());
        assert!(middle.get_hue() > hct(red).get_hue() + 5.0);
        assert!(middle.get_hue() < hct(orange).get_hue() - 5.0);
        let more_red = hct(average(&[red, red, orange]).unwrap());
        assert!(more_red.get_hue() < middle.get_hue());
        let different = [[0xb8, 0x4b, 0x22], [0x27, 0xb1, 0xdb], [0xeb, 0x2d, 0x96]];
        assert!(hct(average(&different).unwrap()).get_chroma() > 45.0);
    }

    #[test]
    fn a_grey_picture_does_not_choose_the_colour() {
        let (blue, grey) = ([0x20, 0x50, 0xe0], [0x80, 0x7e, 0x7c]);
        let hue = |colour: Rgb| Hct::new(rich(colour)).get_hue();
        assert!((hue(average(&[blue, grey]).unwrap()) - hue(blue)).abs() < 8.0);
    }

    #[test]
    fn opposite_colours_give_the_stronger_one() {
        let make = |hue: f64, chroma: f64| plain(Hct::from(hue, chroma, 50.0).into());
        let (strong, weak) = (make(30.0, 42.0), make(210.0, 38.0));
        assert_eq!(average(&[weak, strong]), Some(strong));
    }

    #[test]
    fn colours_are_read_and_written() {
        assert_eq!(read_hex("#0a0B0c"), Some([10, 11, 12]));
        assert_eq!(hex([10, 11, 12]), "#0a0b0c");
        for wrong in ["0a0b0c", "#0a0b", "#0a0b0g"] {
            assert_eq!(read_hex(wrong), None);
        }
    }
}
