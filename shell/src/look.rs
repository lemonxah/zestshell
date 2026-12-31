use crate::dress::Preset;
use std::path::Path;
use zestshell_common::zestwm;
use zestshell_ui::{Colour, Fill};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub background: Colour,
    pub surface: Colour,
    pub raised: Colour,
    pub text: Colour,
    pub muted: Colour,
    pub accent: Colour,
    pub second: Colour,
    pub on_accent: Colour,
    pub border: Colour,
    pub success: Colour,
    pub warning: Colour,
    pub danger: Colour,
    pub bar: Preset,
    pub notes: Preset,
}

const fn opaque(red: u8, green: u8, blue: u8) -> Colour {
    Colour::new(red, green, blue, 255)
}

impl Default for Look {
    fn default() -> Self {
        Self {
            background: opaque(0x10, 0x12, 0x16),
            surface: opaque(0x1a, 0x1d, 0x23),
            raised: opaque(0x28, 0x2c, 0x34),
            text: opaque(0xe8, 0xea, 0xee),
            muted: opaque(0xb0, 0xb6, 0xc2),
            accent: opaque(0x8c, 0xc4, 0xff),
            second: opaque(0xc3, 0xb1, 0xff),
            on_accent: opaque(0x06, 0x23, 0x3d),
            border: opaque(0x45, 0x4b, 0x57),
            success: opaque(0x8f, 0xe0, 0xa6),
            warning: opaque(0xff, 0xc4, 0x6b),
            danger: opaque(0xff, 0xa8, 0xa3),
            bar: Preset::Glass,
            notes: Preset::Glass,
        }
    }
}

impl Look {
    pub fn read(text: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(text).map_err(|error| error.to_string())?;
        let mut look = Self::default();
        for (name, place) in [
            ("background", &mut look.background),
            ("surface", &mut look.surface),
            ("surface-raised", &mut look.raised),
            ("text", &mut look.text),
            ("text-muted", &mut look.muted),
            ("accent", &mut look.accent),
            ("accent-text", &mut look.on_accent),
            ("border", &mut look.border),
            ("success", &mut look.success),
            ("warning", &mut look.warning),
            ("danger", &mut look.danger),
        ] {
            if let Some(value) = table.get(name) {
                *place = value
                    .as_str()
                    .and_then(Colour::read)
                    .ok_or_else(|| format!("{name} is not a colour"))?;
            }
        }
        look.second = match table.get("accent-second") {
            Some(value) => value
                .as_str()
                .and_then(Colour::read)
                .ok_or("accent-second is not a colour")?,
            None if table.contains_key("accent") => look.accent.mix(look.text, 0.45),
            None => look.second,
        };
        Ok(look)
    }

    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        Self::read(&text).unwrap_or_else(|error| {
            eprintln!("zestshell: {}: {error}", path.display());
            Self::default()
        })
    }

    pub fn now() -> Self {
        Self::load(&zestshell_hue::theme_file()).styled(zestwm::theme().as_ref())
    }

    pub fn styled(self, theme: Option<&zestwm::Theme>) -> Self {
        let own = theme.map(|theme| &theme.shell);
        let named = |name: Option<&String>| {
            let preset = name.and_then(|name| Preset::named(name));
            preset.filter(|preset| *preset != Preset::Theme)
        };
        Self {
            bar: named(own.and_then(|own| own.bar.as_ref())).unwrap_or(self.bar),
            notes: named(own.and_then(|own| own.notifications.as_ref())).unwrap_or(self.notes),
            ..self
        }
    }

    pub fn glow(&self) -> Fill {
        Fill::Across(self.accent, self.second)
    }

    pub fn well(&self) -> Colour {
        self.raised.fade(0.55)
    }

    pub fn glass(&self) -> Colour {
        self.background
            .fade(if self.is_light() { 0.94 } else { 0.86 })
    }

    fn is_light(&self) -> bool {
        self.background.lightness() > 0.5
    }

    pub fn line(&self) -> Colour {
        self.border.fade(0.55)
    }

    pub fn track(&self) -> Colour {
        self.muted.fade(0.22)
    }

    pub fn level(&self, part: f32, warn: f32, alarm: f32) -> Colour {
        if part >= alarm {
            self.danger
        } else if part >= warn {
            self.warning
        } else {
            self.accent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_is_read_and_unknown_colours_are_ignored() {
        let look = Look::read("accent = \"#00d9fb\"\nsidebar = \"#121d20\"\n").unwrap();
        assert_eq!(look.accent, opaque(0, 0xd9, 0xfb));
        assert_ne!(look.second, look.accent);
        assert_eq!(look.text, Look::default().text);
        assert!(Look::read("accent = \"blue\"").is_err());
    }
}
