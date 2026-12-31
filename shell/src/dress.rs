use crate::look::Look;
use serde::Deserialize;
use zestshell_ui::{Colour, Fill, Node};

pub const CORNERS: (f32, f32) = (0.0, 40.0);
pub const BORDERS: (f32, f32) = (0.0, 6.0);
pub const GLOWS: (f32, f32) = (0.0, 30.0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    #[default]
    Theme,
    Glass,
    Flat,
    Transparent,
    Neon,
    Outline,
    Gradient,
    Round,
}

impl Preset {
    pub const ALL: [(Self, &'static str, &'static str, &'static str); 8] = [
        (
            Self::Theme,
            "theme",
            "As the theme",
            "Changes with the theme.",
        ),
        (Self::Glass, "glass", "Glass", "See-through with blur."),
        (Self::Flat, "flat", "Flat", "Opaque, without a border."),
        (
            Self::Transparent,
            "transparent",
            "Transparent",
            "Without a background of its own.",
        ),
        (Self::Neon, "neon", "Neon", "A glowing border."),
        (Self::Outline, "outline", "Outline", "Mostly a border."),
        (
            Self::Gradient,
            "gradient",
            "Gradient",
            "Between the two accent colours.",
        ),
        (Self::Round, "round", "Round", "Round ends."),
    ];

    pub fn name(self) -> &'static str {
        let own = Self::ALL.iter().find(|(preset, ..)| *preset == self);
        own.map_or("", |(_, name, ..)| name)
    }

    pub fn named(name: &str) -> Option<Self> {
        let own = Self::ALL.iter().find(|(_, known, ..)| *known == name);
        own.map(|(preset, ..)| *preset)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Wear {
    pub preset: Preset,
    pub colour: Option<String>,
    pub second_colour: Option<String>,
    pub text_colour: Option<String>,
    pub border_colour: Option<String>,
    pub opacity: Option<f32>,
    pub corners: Option<f32>,
    pub border: Option<f32>,
    pub glow: Option<f32>,
    pub blur: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wearer {
    Bar,
    Surface,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dress {
    pub back: Colour,
    pub end: Option<Colour>,
    pub opacity: f32,
    pub corners: f32,
    pub border: f32,
    pub line: Colour,
    pub glow: f32,
    pub halo: Colour,
    pub blur: bool,
    pub ink: Colour,
    pub is_upright: bool,
}

fn colour(text: Option<&String>) -> Option<Colour> {
    text.and_then(|text| Colour::read(text))
}

impl Wear {
    pub fn check(&self) -> Result<(), String> {
        for (name, own) in [
            ("colour", &self.colour),
            ("second-colour", &self.second_colour),
            ("text-colour", &self.text_colour),
            ("border-colour", &self.border_colour),
        ] {
            if own.is_some() && colour(own.as_ref()).is_none() {
                return Err(format!("{name} is not a colour such as #102030"));
            }
        }
        for (name, own, (least, most)) in [
            ("opacity", self.opacity, (0.0, 1.0)),
            ("corners", self.corners, CORNERS),
            ("border", self.border, BORDERS),
            ("glow", self.glow, GLOWS),
        ] {
            if own.is_some_and(|own| !(least..=most).contains(&own)) {
                return Err(format!("{name} is not between {least} and {most}"));
            }
        }
        Ok(())
    }

    pub fn dress(&self, look: &Look, of: Wearer) -> Dress {
        let is_bar = of != Wearer::Note;
        let glass = Dress {
            back: look.background,
            end: None,
            opacity: if is_bar {
                0.78
            } else {
                f32::from(look.glass().alpha) / 255.0
            },
            corners: if is_bar { 14.0 } else { 18.0 },
            border: if of == Wearer::Surface { 0.0 } else { 1.0 },
            line: if is_bar {
                look.background.mix(look.border, 0.55)
            } else {
                look.background.mix(look.accent, 0.45)
            },
            glow: 0.0,
            halo: look.accent,
            blur: true,
            ink: look.text,
            is_upright: false,
        };
        let preset = match self.preset {
            Preset::Theme if is_bar => look.bar,
            Preset::Theme => look.notes,
            own => own,
        };
        let own = match preset {
            Preset::Theme | Preset::Glass => glass,
            Preset::Flat => Dress {
                back: look.surface,
                opacity: 1.0,
                corners: 8.0,
                border: 0.0,
                blur: false,
                ..glass
            },
            Preset::Transparent => Dress {
                opacity: if is_bar { 0.0 } else { 0.4 },
                border: 0.0,
                blur: !is_bar,
                ..glass
            },
            Preset::Neon => Dress {
                opacity: 0.82,
                border: 2.0,
                line: look.accent,
                glow: if is_bar { 10.0 } else { 16.0 },
                ink: look.text.mix(look.accent, 0.35),
                ..glass
            },
            Preset::Outline => Dress {
                opacity: 0.35,
                border: 2.0,
                line: look.muted,
                ..glass
            },
            Preset::Gradient => Dress {
                back: look.background.mix(look.accent, 0.38),
                end: Some(look.background.mix(look.second, 0.38)),
                opacity: 0.88,
                border: 0.0,
                ..glass
            },
            Preset::Round => Dress {
                back: look.surface,
                opacity: 0.9,
                corners: 28.0,
                border: 0.0,
                ..glass
            },
        };
        let back = colour(self.colour.as_ref());
        let line = colour(self.border_colour.as_ref());
        Dress {
            back: back.unwrap_or(own.back),
            end: colour(self.second_colour.as_ref()).or(own.end),
            opacity: self.opacity.unwrap_or(own.opacity),
            corners: self.corners.unwrap_or(own.corners),
            border: self.border.unwrap_or(own.border),
            line: line.unwrap_or(own.line),
            glow: self.glow.unwrap_or(own.glow),
            halo: line.unwrap_or(own.halo),
            blur: self.blur.unwrap_or(own.blur),
            ink: colour(self.text_colour.as_ref()).unwrap_or(own.ink),
            is_upright: false,
        }
    }
}

impl Dress {
    pub fn fill(&self) -> Fill {
        let own = self.back.fade(self.opacity);
        match self.end {
            Some(end) if self.is_upright => Fill::Down(own, end.fade(self.opacity)),
            Some(end) => Fill::Across(own, end.fade(self.opacity)),
            None => own.into(),
        }
    }

    pub fn halo(&self) -> Colour {
        let opaque = Colour {
            alpha: 255,
            ..self.halo
        };
        opaque.fade(0.6)
    }

    pub fn spill(&self) -> f32 {
        self.glow.ceil()
    }

    pub fn worn(&self, look: &Look) -> Look {
        if self.ink == look.text {
            return *look;
        }
        Look {
            text: self.ink,
            muted: self.ink.mix(self.back, 0.3),
            ..*look
        }
    }

    pub fn alarming(self, colour: Colour) -> Self {
        Self {
            line: colour,
            halo: colour,
            border: self.border.max(1.0),
            ..self
        }
    }

    pub fn on<M>(&self, node: Node<M>) -> Node<M> {
        let node = node
            .radius(self.corners)
            .fill(self.fill())
            .glow(self.halo(), self.glow)
            .pane(self.blur);
        if self.border > 0.0 {
            node.border(self.line, self.border)
        } else {
            node
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_is_changed_by_own_settings() {
        let look = Look::default();
        let wear = |text: &str| toml::from_str::<Wear>(text).unwrap();
        let glass = Wear::default().dress(&look, Wearer::Bar);
        assert_eq!(
            (glass.opacity, glass.corners, glass.border),
            (0.78, 14.0, 1.0)
        );
        assert_eq!(glass.fill(), look.background.fade(0.78).into());
        assert_eq!(glass.worn(&look), look);
        let neon = wear("preset = \"neon\"").dress(&look, Wearer::Bar);
        assert!(neon.glow > 0.0 && neon.worn(&look).text != look.text);
        let own = "preset = \"neon\"\nglow = 0\ncorners = 3\ntext-colour = \"#010203\"\nborder-colour = \"#ff0000\"\nblur = false\n";
        let own = wear(own).dress(&look, Wearer::Bar);
        assert_eq!((own.glow, own.corners, own.blur), (0.0, 3.0, false));
        assert_eq!(own.opacity, neon.opacity);
        assert_eq!(own.line, Colour::new(255, 0, 0, 255));
        assert_eq!(own.worn(&look).text, Colour::new(1, 2, 3, 255));
        let gradient = wear("preset = \"gradient\"\ncolour = \"#ff0000\"");
        let gradient = gradient.dress(&look, Wearer::Note);
        assert!(matches!(gradient.fill(), Fill::Across(one, two) if one != two));
        let alarm = Wear::default()
            .dress(&look, Wearer::Note)
            .alarming(look.danger);
        assert_eq!((alarm.line, alarm.border), (look.danger, 1.0));
    }

    #[test]
    fn a_theme_chooses_the_preset() {
        let theme = zestshell_common::zestwm::Theme {
            shell: zestshell_common::zestwm::Styles {
                bar: Some("neon".into()),
                notifications: Some("paper".into()),
            },
            ..Default::default()
        };
        let look = Look::default().styled(Some(&theme));
        let worn = |preset, of| {
            let wear = Wear {
                preset,
                ..Wear::default()
            };
            wear.dress(&look, of)
        };
        for (of, wanted) in [(Wearer::Bar, Preset::Neon), (Wearer::Note, Preset::Glass)] {
            assert_eq!(worn(Preset::Theme, of), worn(wanted, of));
        }
        assert_ne!(
            worn(Preset::Flat, Wearer::Bar),
            worn(Preset::Theme, Wearer::Bar)
        );
    }

    #[test]
    fn wrong_values_are_told() {
        for (text, word) in [
            ("colour = \"red\"", "colour"),
            ("corners = 90", "corners"),
            ("opacity = 1.5", "opacity"),
            ("glow = -1", "glow"),
        ] {
            let error = toml::from_str::<Wear>(text).unwrap().check().unwrap_err();
            assert!(error.starts_with(word), "{error}");
        }
        assert!(toml::from_str::<Wear>("preset = \"paper\"").is_err());
        for (preset, name, ..) in Preset::ALL {
            assert_eq!((Preset::named(name), preset.name()), (Some(preset), name));
        }
    }
}
