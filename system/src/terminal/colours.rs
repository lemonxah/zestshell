use std::collections::BTreeMap;
use zestshell_ui::Colour;

const BUILT_IN: [(&str, &str); 35] = [
    ("foreground", "#e4e4e8"),
    ("background", "#121216"),
    ("color0", "#2a2a32"),
    ("color1", "#f05f6a"),
    ("color2", "#8ccf6e"),
    ("color3", "#f0c45f"),
    ("color4", "#6aa4f5"),
    ("color5", "#c68aee"),
    ("color6", "#5cc8cf"),
    ("color7", "#c8c8d0"),
    ("color8", "#6c6c7a"),
    ("color9", "#ff7f88"),
    ("color10", "#a8e68a"),
    ("color11", "#ffd87d"),
    ("color12", "#8cbbff"),
    ("color13", "#d9a6fa"),
    ("color14", "#7ddee4"),
    ("color15", "#f6f6fa"),
    ("cursor", "#e4e4e8"),
    ("cursor_text", "#121216"),
    ("selection_foreground", "#f6f6fa"),
    ("selection_background", "#3a4a6b"),
    ("match_foreground", "#121216"),
    ("match_background", "#b89a55"),
    ("current_match_foreground", "#121216"),
    ("current_match_background", "#ffd87d"),
    ("status_foreground", "#c8c8d0"),
    ("status_background", "#1e1e26"),
    ("status_muted", "#84849a"),
    ("status_error", "#ff7f88"),
    ("mode_text", "#121216"),
    ("mode_insert", "#6aa4f5"),
    ("mode_normal", "#8ccf6e"),
    ("mode_visual", "#c68aee"),
    ("mode_search", "#f0c45f"),
];

pub struct Colours(BTreeMap<String, Colour>);

impl Default for Colours {
    fn default() -> Self {
        let known = BUILT_IN.iter();
        let known = known.filter_map(|(name, text)| Some(((*name).into(), Colour::read(text)?)));
        Self(known.collect())
    }
}

impl Colours {
    pub fn of(&self, name: &str) -> Colour {
        let own = self.0.get(name).or_else(|| self.0.get("foreground"));
        own.copied().unwrap_or_default()
    }

    pub fn apply(&mut self, table: &toml::Table) -> Result<(), String> {
        for (name, value) in table {
            let own = self
                .0
                .get_mut(name)
                .ok_or_else(|| format!("unknown colour \"{name}\""))?;
            *own = value
                .as_str()
                .and_then(Colour::read)
                .ok_or_else(|| format!("{name} should look like \"#rrggbb\" or \"#rrggbbaa\""))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changes_the_built_in_colours() {
        let mut colours = Colours::default();
        assert_eq!(colours.0.len(), BUILT_IN.len());
        assert_eq!(colours.of("none"), colours.of("foreground"));
        let own = "color1 = \"#010203\"\nstatus_background = \"#11223344\"";
        colours.apply(&own.parse().unwrap()).unwrap();
        assert_eq!(colours.of("color1"), Colour::new(1, 2, 3, 255));
        assert_eq!(colours.of("status_background"), Colour::new(17, 34, 51, 68));
        for wrong in ["color16 = \"#010203\"", "cursor = \"red\"", "cursor = 1"] {
            assert!(colours.apply(&wrong.parse().unwrap()).is_err(), "{wrong}");
        }
    }
}
