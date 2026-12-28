use crate::palette::Rgb;
use std::fmt::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

const SIZES: [u32; 8] = [16, 22, 24, 32, 48, 64, 96, 128];
const COLOURS: [(&str, Rgb); 24] = [
    ("adwaita", [0x93, 0xc0, 0xea]),
    ("black", [0x4f, 0x4f, 0x4f]),
    ("bluegrey", [0x60, 0x7d, 0x8b]),
    ("blue", [0x52, 0x94, 0xe2]),
    ("breeze", [0x57, 0xb8, 0xec]),
    ("brown", [0xae, 0x8e, 0x6c]),
    ("carmine", [0xa3, 0x00, 0x02]),
    ("cyan", [0x00, 0xbc, 0xd4]),
    ("darkcyan", [0x45, 0xab, 0xb7]),
    ("deeporange", [0xeb, 0x66, 0x37]),
    ("green", [0x87, 0xb1, 0x58]),
    ("grey", [0x8e, 0x8e, 0x8e]),
    ("indigo", [0x5c, 0x6b, 0xc0]),
    ("magenta", [0xca, 0x71, 0xdf]),
    ("nordic", [0x81, 0xa1, 0xc1]),
    ("orange", [0xee, 0x92, 0x3a]),
    ("palebrown", [0xd1, 0xbf, 0xae]),
    ("paleorange", [0xee, 0xca, 0x8f]),
    ("pink", [0xf0, 0x62, 0x92]),
    ("red", [0xe2, 0x52, 0x52]),
    ("teal", [0x16, 0xa0, 0x85]),
    ("violet", [0x7e, 0x57, 0xc2]),
    ("white", [0xe4, 0xe4, 0xe4]),
    ("yellow", [0xf9, 0xbd, 0x30]),
];
pub const LIGHT: &str = "Papirus-Zestshell";
pub const DARK: &str = "Papirus-Zestshell-Dark";
pub const PAPIRUS: &str = "/usr/share/icons/Papirus";

fn hsv(colour: Rgb) -> (f32, f32, f32) {
    let [red, green, blue] = colour.map(|part| f32::from(part) / 255.0);
    let most = red.max(green).max(blue);
    let range = most - red.min(green).min(blue);
    let hue = if range == 0.0 {
        0.0
    } else if most == red {
        60.0 * ((green - blue) / range).rem_euclid(6.0)
    } else if most == green {
        60.0 * ((blue - red) / range + 2.0)
    } else {
        60.0 * ((red - green) / range + 4.0)
    };
    (hue, if most > 0.0 { range / most } else { 0.0 }, most)
}

pub fn closest(accent: Rgb) -> &'static str {
    let (hue, saturation, value) = hsv(accent);
    let is_grey = saturation < 0.15;
    COLOURS
        .iter()
        .filter_map(|(name, colour)| {
            let (other_hue, other_saturation, other_value) = hsv(*colour);
            if (other_saturation < 0.05) != is_grey {
                return None;
            }
            let score = if is_grey {
                (value - other_value).abs()
            } else {
                let apart = (hue - other_hue).abs();
                apart.min(360.0 - apart) / 60.0
                    + (saturation - other_saturation).abs() * 0.5
                    + (value - other_value).abs() * 0.5
            };
            Some((*name, score))
        })
        .min_by(|one, other| one.1.total_cmp(&other.1))
        .map_or("blue", |(name, _)| name)
}

fn index(name: &str, parents: &str) -> String {
    let mut text = format!("[Icon Theme]\nName={name}\nInherits={parents}\nDirectories=");
    for size in SIZES {
        let _ = write!(text, "{size}x{size}/places,{size}x{size}@2x/places,");
    }
    text.push('\n');
    for size in SIZES {
        let _ = write!(
            text,
            "\n[{size}x{size}/places]\nContext=Places\nSize={size}\nType=Fixed\n\
             \n[{size}x{size}@2x/places]\nContext=Places\nSize={size}\nScale=2\nType=Fixed\n"
        );
    }
    text
}

fn is_blue(name: &str) -> bool {
    name.contains("-blue-") || name.ends_with("-blue.svg")
}

fn links(papirus: &Path, theme: &Path, colour: &str) -> std::io::Result<()> {
    for size in SIZES {
        let size = format!("{size}x{size}");
        let from = papirus.join(&size).join("places");
        let Ok(entries) = std::fs::read_dir(&from) else {
            continue;
        };
        let to = theme.join(&size).join("places");
        std::fs::create_dir_all(&to)?;
        symlink(&size, theme.join(format!("{size}@2x")))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_blue(&name) || !entry.file_type()?.is_symlink() {
                continue;
            }
            let Ok(real) = entry.path().canonicalize() else {
                continue;
            };
            let real = real
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !is_blue(&real) {
                continue;
            }
            let tinted = real.replacen("-blue-", &format!("-{colour}-"), 1).replacen(
                "-blue.svg",
                &format!("-{colour}.svg"),
                1,
            );
            let target = [tinted, real]
                .into_iter()
                .map(|name| from.join(name))
                .find(|path| path.exists());
            if let Some(target) = target {
                symlink(target, to.join(name))?;
            }
        }
    }
    Ok(())
}

pub fn build(papirus: &Path, icons: &Path, accent: Rgb) -> std::io::Result<bool> {
    if !papirus.is_dir() {
        return Ok(false);
    }
    let colour = closest(accent);
    let (light, dark) = (icons.join(LIGHT), icons.join(DARK));
    let mark = light.join("colour");
    if dark.is_dir() && std::fs::read_to_string(&mark).is_ok_and(|built| built == colour) {
        return Ok(false);
    }
    let fresh = |name: &str| -> std::io::Result<PathBuf> {
        let folder = icons.join(format!(".{name}.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder)?;
        Ok(folder)
    };
    let new = fresh(LIGHT)?;
    std::fs::write(
        new.join("index.theme"),
        index("Papirus Zestshell", "Papirus,breeze,hicolor"),
    )?;
    std::fs::write(new.join("colour"), colour)?;
    links(papirus, &new, colour)?;
    let new_dark = fresh(DARK)?;
    std::fs::write(
        new_dark.join("index.theme"),
        index("Papirus Zestshell Dark", "Papirus-Dark,breeze-dark,hicolor"),
    )?;
    for size in SIZES {
        for size in [format!("{size}x{size}"), format!("{size}x{size}@2x")] {
            symlink(format!("../{LIGHT}/{size}"), new_dark.join(&size))?;
        }
    }
    for (new, place) in [(new, light), (new_dark, dark)] {
        if place.exists() {
            std::fs::remove_dir_all(&place)?;
        }
        std::fs::rename(new, place)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_folder_colour_is_found() {
        assert_eq!(closest([0x00, 0xd9, 0xfb]), "cyan");
        assert_eq!(closest([0xff, 0x50, 0x50]), "red");
        assert_eq!(closest([0x88, 0x88, 0x88]), "grey");
        assert_eq!(closest([0xf0, 0xf0, 0xf0]), "white");
    }

    #[test]
    fn folders_point_at_the_icons_in_the_chosen_colour() {
        let folder = tempfile::tempdir().unwrap();
        let papirus = folder.path().join("Papirus");
        let places = papirus.join("16x16/places");
        std::fs::create_dir_all(&places).unwrap();
        for name in ["folder-blue.svg", "folder-cyan.svg", "folder-blue-open.svg"] {
            std::fs::write(places.join(name), name).unwrap();
        }
        symlink("folder-blue.svg", places.join("folder.svg")).unwrap();
        symlink("folder-blue-open.svg", places.join("folder-open.svg")).unwrap();
        let icons = folder.path().join("icons");
        assert!(build(&papirus, &icons, [0x00, 0xd9, 0xfb]).unwrap());
        assert!(!build(&papirus, &icons, [0x00, 0xd9, 0xfb]).unwrap());
        for theme in [LIGHT, DARK] {
            let read = |name: &str| {
                std::fs::read_to_string(icons.join(theme).join("16x16/places").join(name))
            };
            assert_eq!(read("folder.svg").unwrap(), "folder-cyan.svg");
            assert_eq!(read("folder-open.svg").unwrap(), "folder-blue-open.svg");
        }
        assert!(build(&papirus, &icons, [0xff, 0x50, 0x50]).unwrap());
        assert_eq!(std::fs::read_dir(&icons).unwrap().count(), 2);
        assert!(!build(&folder.path().join("none"), &icons, [0; 3]).unwrap());
    }
}
