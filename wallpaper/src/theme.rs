use crate::config::hex;
use std::path::{Path, PathBuf};
use zestshell_common::files;
use zestwall_engine::{Tints, tints};

const ACCENT: [u8; 3] = [0x8c, 0xc4, 0xff];
const DANGER: [u8; 3] = [0xff, 0xa8, 0xa3];
const TEXT: [u8; 3] = [0xe8, 0xea, 0xee];

pub fn file() -> PathBuf {
    files::config().join("theme.toml")
}

fn read(text: &str) -> Tints {
    let table: toml::Table = toml::from_str(text).unwrap_or_default();
    let colour = |name: &str| hex(table.get(name)?.as_str()?);
    let parts = |colour: [u8; 3]| colour.map(|part| f32::from(part) / 255.0);
    let known = |name: &str, usual: [u8; 3]| parts(colour(name).unwrap_or(usual));
    tints(
        known("accent", ACCENT),
        colour("accent-second").map(parts),
        known("danger", DANGER),
        known("text", TEXT),
    )
}

pub fn second(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    let second = table.get("accent-second")?.as_str()?;
    hex(second).map(|_| second.to_owned())
}

pub fn load(file: &Path) -> Tints {
    read(&std::fs::read_to_string(file).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colours_of_the_theme_are_read() {
        let own = read("accent = \"#ff0000\"\naccent-second = \"#00ff00\"\nborder = 5\n");
        assert_eq!((own[0], own[1]), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        let usual = read("");
        assert_eq!(read("accent = \"red\""), usual);
        assert_eq!(read("not a theme"), usual);
        assert_ne!(usual[0], usual[1]);
    }
}
