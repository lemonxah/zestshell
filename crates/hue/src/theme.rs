use crate::{Palette, Rgb, Scheme, read_hex};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zestshell_common::files;

pub const THEME: &str = r#"background = "{{colors.surface_container_lowest.default.hex}}"
surface = "{{colors.surface_container.default.hex}}"
surface-raised = "{{colors.surface_container_high.default.hex}}"
text = "{{colors.on_surface.default.hex}}"
text-muted = "{{colors.on_surface_variant.default.hex}}"
accent = "{{colors.primary.default.hex}}"
accent-second = "{{colors.tertiary.default.hex}}"
accent-text = "{{colors.on_primary.default.hex}}"
border = "{{colors.outline_variant.default.hex}}"
success = "{{colors.green.default.hex}}"
warning = "{{colors.yellow.default.hex}}"
danger = "{{colors.red.default.hex}}"
"#;

const ROLES: [(&str, &[&str]); 12] = [
    (
        "background",
        &[
            "background",
            "surface",
            "surface_dim",
            "surface_container_lowest",
        ],
    ),
    (
        "surface",
        &[
            "surface_container",
            "surface_container_low",
            "surface_variant",
        ],
    ),
    (
        "surface-raised",
        &[
            "surface_container_high",
            "surface_container_highest",
            "surface_bright",
        ],
    ),
    ("text", &["on_surface", "on_background"]),
    ("text-muted", &["on_surface_variant"]),
    ("accent", &["primary", "surface_tint"]),
    ("accent-second", &["tertiary", "secondary"]),
    (
        "accent-text",
        &["on_primary", "on_tertiary", "on_secondary"],
    ),
    ("border", &["outline_variant", "outline"]),
    ("success", &["green"]),
    ("warning", &["yellow"]),
    ("danger", &["red", "error"]),
];

pub fn palette_of(colours: &BTreeMap<String, String>) -> Option<Palette> {
    let colour = |name: &str| -> Option<Rgb> { read_hex(colours.get(name)?) };
    let mut palette = Palette::new(colour("accent")?, Scheme::TonalSpot).with_standard_colours();
    for (name, roles) in ROLES {
        for role in colour(name).iter().flat_map(|_| roles) {
            palette.put(role, colour(name)?);
        }
    }
    Some(palette)
}

pub fn theme_file() -> PathBuf {
    files::config().join("theme.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, render};
    use std::path::Path;

    #[test]
    fn the_colours_of_a_theme_are_written_as_they_are() {
        let names = ROLES.iter().enumerate();
        let colours: BTreeMap<String, String> = names
            .map(|(at, (name, _))| ((*name).to_owned(), format!("#1020{at:02x}")))
            .collect();
        let palette = palette_of(&colours).unwrap();
        for mode in [Mode::Dark, Mode::Light] {
            let text = render(THEME, &palette, mode, Path::new("/")).unwrap();
            let written: BTreeMap<String, String> = toml::from_str(&text).unwrap();
            assert_eq!(written, colours);
        }
        assert!(palette_of(&BTreeMap::new()).is_none());
    }

    #[test]
    fn the_theme_can_be_written_for_both_modes() {
        let palette = Palette::new([200, 40, 90], Scheme::TonalSpot).with_standard_colours();
        let [dark, light] = [Mode::Dark, Mode::Light]
            .map(|mode| render(THEME, &palette, mode, Path::new("/")).unwrap());
        assert_ne!(dark, light);
        let theme: toml::Table = toml::from_str(&dark).unwrap();
        assert_eq!(theme.len(), 12);
    }
}
