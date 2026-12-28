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

pub fn theme_file() -> PathBuf {
    files::config().join("theme.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, Palette, Scheme, render};
    use std::path::Path;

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
