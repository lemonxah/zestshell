use crate::follow::follow;
use crate::style::mix;
use futures_util::Stream;
use iced::{Color, Theme, theme};
use std::path::{Path, PathBuf};

const DIMMED: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub surface: Color,
    pub raised: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub border: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            background: Color::from_rgb8(0x10, 0x12, 0x16),
            surface: Color::from_rgb8(0x1a, 0x1d, 0x23),
            raised: Color::from_rgb8(0x28, 0x2c, 0x34),
            text: Color::from_rgb8(0xe8, 0xea, 0xee),
            muted: Color::from_rgb8(0xb0, 0xb6, 0xc2),
            accent: Color::from_rgb8(0x8c, 0xc4, 0xff),
            accent_text: Color::from_rgb8(0x06, 0x23, 0x3d),
            border: Color::from_rgb8(0x45, 0x4b, 0x57),
            success: Color::from_rgb8(0x8f, 0xe0, 0xa6),
            warning: Color::from_rgb8(0xff, 0xc4, 0x6b),
            danger: Color::from_rgb8(0xff, 0xa8, 0xa3),
        }
    }
}

pub fn colour(text: &str) -> Option<Color> {
    zestshell_settings_protocol::is_a_colour(text).then_some(())?;
    let part = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).ok();
    Some(Color::from_rgb8(part(1)?, part(3)?, part(5)?))
}

pub fn file() -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let folder = variable("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(variable("HOME")?).join(".config")))?;
    Some(folder.join("zestshell/theme.toml"))
}

pub fn watch(file: &Path) -> impl Stream<Item = Palette> + use<> {
    follow(file, Palette::load)
}

impl Palette {
    pub fn parse(text: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(text).map_err(|e| e.message().to_owned())?;
        let mut palette = Self::default();
        for (name, place) in [
            ("background", &mut palette.background),
            ("surface", &mut palette.surface),
            ("surface-raised", &mut palette.raised),
            ("text", &mut palette.text),
            ("text-muted", &mut palette.muted),
            ("accent", &mut palette.accent),
            ("accent-text", &mut palette.accent_text),
            ("border", &mut palette.border),
            ("success", &mut palette.success),
            ("warning", &mut palette.warning),
            ("danger", &mut palette.danger),
        ] {
            if let Some(value) = table.get(name) {
                *place = value
                    .as_str()
                    .and_then(colour)
                    .ok_or_else(|| format!("{name} is not a colour like \"#8cc4ff\""))?;
            }
        }
        Ok(palette)
    }

    pub fn load(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else {
            return Self::default();
        };
        Self::parse(&text).unwrap_or_else(|error| {
            eprintln!("zestshell-settings: {}: {error}", file.display());
            Self::default()
        })
    }

    pub fn dim(self) -> Self {
        let dim = |colour| mix(colour, self.surface, DIMMED);
        Self {
            text: dim(self.text),
            muted: dim(self.muted),
            accent: dim(self.accent),
            border: dim(self.border),
            ..self
        }
    }

    pub fn theme(&self) -> Theme {
        Theme::custom(
            "zestshell",
            theme::Palette {
                background: self.surface,
                text: self.text,
                primary: self.accent,
                success: self.success,
                warning: self.warning,
                danger: self.danger,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use std::time::Duration;

    #[tokio::test]
    async fn a_new_theme_is_seen() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("theme.toml");
        std::fs::write(&file, "text = \"#ffffff\"\n").unwrap();
        let mut palettes = std::pin::pin!(watch(&file));
        assert_eq!(palettes.next().await.unwrap().text, Color::WHITE);
        for (text, colour) in [("#000000", Color::BLACK), ("#ffffff", Color::WHITE)] {
            let theme = format!("text = \"{text}\"\n");
            zestshell_common::files::replace(&file, &theme).unwrap();
            let next = tokio::time::timeout(Duration::from_secs(5), palettes.next());
            assert_eq!(next.await.unwrap().unwrap().text, colour);
        }
    }

    #[test]
    fn colours_are_read_and_the_rest_keeps_its_default() {
        let palette = Palette::parse("accent = \"#ffb779\"\nsidebar = \"#25190f\"\n").unwrap();
        assert_eq!(palette.accent, Color::from_rgb8(0xff, 0xb7, 0x79));
        assert_eq!(palette.text, Palette::default().text);
        for wrong in ["\"red\"", "\"#ééé\"", "5"] {
            let error = Palette::parse(&format!("accent = {wrong}")).unwrap_err();
            assert!(error.contains("accent"), "{error}");
        }
    }
}
