use crate::palette::{Mode, Palette, Rgb, hex, read_hex};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use zestshell_common::files;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Custom {
    Colour(String),
    Table {
        color: String,
        #[serde(default = "yes")]
        blend: bool,
    },
}

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Common {
    custom_colors: BTreeMap<String, Custom>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    input_path: String,
    output_path: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct File {
    config: Common,
    templates: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub input: PathBuf,
    pub output: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct List {
    colours: Vec<(String, Rgb, bool)>,
    pub templates: Vec<Template>,
}

fn place(path: &str, folder: &Path) -> PathBuf {
    let path = files::expand(path);
    if path.is_absolute() {
        path
    } else {
        folder.join(path)
    }
}

impl List {
    pub fn load(path: &Path) -> Result<Self, String> {
        let wrong = |error: String| format!("{}: {error}", path.display());
        let text = std::fs::read_to_string(path).map_err(|error| wrong(error.to_string()))?;
        let folder = path.parent().unwrap_or(Path::new("/"));
        Self::read(&text, folder).map_err(wrong)
    }

    fn read(text: &str, folder: &Path) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|error| error.to_string())?;
        let mut colours = Vec::new();
        for (name, custom) in file.config.custom_colors {
            let (colour, blend) = match custom {
                Custom::Colour(colour) => (colour, true),
                Custom::Table { color, blend } => (color, blend),
            };
            let colour = read_hex(&colour).ok_or_else(|| format!("{colour} is not a colour"))?;
            colours.push((name, colour, blend));
        }
        let templates = file
            .templates
            .into_iter()
            .map(|(name, entry)| Template {
                name,
                input: place(&entry.input_path, folder),
                output: place(&entry.output_path, folder),
            })
            .collect();
        Ok(Self { colours, templates })
    }

    pub fn write(&self, palette: &Palette, mode: Mode, image: &Path) -> Vec<String> {
        let mut palette = palette.clone();
        for (name, colour, blend) in &self.colours {
            palette.add(name, *colour, *blend);
        }
        let mut problems = Vec::new();
        for template in &self.templates {
            let written = std::fs::read_to_string(&template.input)
                .map_err(|error| format!("{}: {error}", template.input.display()))
                .and_then(|text| render(&text, &palette, mode, image))
                .and_then(|text| {
                    if std::fs::read_to_string(&template.output).is_ok_and(|old| old == text) {
                        return Ok(());
                    }
                    files::replace(&template.output, &text)
                        .map_err(|error| format!("{}: {error}", template.output.display()))
                });
            if let Err(error) = written {
                problems.push(format!("{}: {error}", template.name));
            }
        }
        problems
    }
}

fn hsl(colour: Rgb) -> (f32, f32, f32) {
    let [red, green, blue] = colour.map(|part| f32::from(part) / 255.0);
    let most = red.max(green).max(blue);
    let least = red.min(green).min(blue);
    let (range, light) = (most - least, (most + least) / 2.0);
    if range == 0.0 {
        return (0.0, 0.0, light * 100.0);
    }
    let hue = if most == red {
        ((green - blue) / range).rem_euclid(6.0)
    } else if most == green {
        (blue - red) / range + 2.0
    } else {
        (red - green) / range + 4.0
    };
    let saturation = range / (1.0 - (2.0 * light - 1.0).abs());
    (hue * 60.0, saturation * 100.0, light * 100.0)
}

fn from_hsl(hue: f32, saturation: f32, light: f32) -> Rgb {
    let (saturation, light) = (saturation / 100.0, (light / 100.0).clamp(0.0, 1.0));
    let reach = saturation * light.min(1.0 - light);
    [0.0, 8.0, 4.0].map(|offset| {
        let place = (offset + hue / 30.0).rem_euclid(12.0);
        let part = light - reach * (place - 3.0).min(9.0 - place).clamp(-1.0, 1.0);
        (part * 255.0).round() as u8
    })
}

fn written(colour: Rgb, alpha: f32, format: &str) -> Option<String> {
    let [red, green, blue] = colour;
    let (hue, saturation, light) = hsl(colour);
    let part = (alpha * 255.0).round() as u8;
    Some(match format {
        "hex" => hex(colour),
        "hex_stripped" => hex(colour)[1..].to_owned(),
        "hex_alpha" => format!("#{red:02X}{green:02X}{blue:02X}{part:02X}"),
        "hex_alpha_stripped" => format!("{red:02X}{green:02X}{blue:02X}{part:02X}"),
        "alpha_hex" => format!("#{part:02X}{red:02X}{green:02X}{blue:02X}"),
        "alpha_hex_stripped" => format!("{part:02X}{red:02X}{green:02X}{blue:02X}"),
        "rgb" => format!("rgb({red}, {green}, {blue})"),
        "rgba" => format!("rgba({red}, {green}, {blue}, {alpha})"),
        "hsl" => format!("hsl({hue:.0}, {saturation:.0}%, {light:.0}%)"),
        "hsla" => format!("hsla({hue:.0}, {saturation:.0}%, {light:.0}%, {alpha})"),
        "red" => red.to_string(),
        "green" => green.to_string(),
        "blue" => blue.to_string(),
        "hue" => format!("{hue:.0}"),
        "saturation" => format!("{saturation:.0}"),
        "lightness" => format!("{light:.0}"),
        _ => return None,
    })
}

fn value(name: &str, palette: &Palette, mode: Mode, image: &Path) -> Option<String> {
    let mut words = name.split('|').map(str::trim);
    let (role, which, format) = match words.next()?.split('.').collect::<Vec<_>>()[..] {
        ["image"] => return Some(image.to_string_lossy().into_owned()),
        ["mode"] => return Some(mode.name().to_owned()),
        ["colors", role, which, format] => (role, which, format),
        _ => return None,
    };
    let mode = match which {
        "default" => mode,
        "dark" => Mode::Dark,
        "light" => Mode::Light,
        _ => return None,
    };
    let mut colour = palette.shade(role)?.of(mode);
    let mut alpha = 1.0;
    for filter in words {
        let (filter, number) = filter.split_once(':')?;
        let number: f32 = number.trim().parse().ok()?;
        match filter.trim() {
            "lighten" => {
                let (hue, saturation, light) = hsl(colour);
                colour = from_hsl(hue, saturation, light + number);
            }
            "set_alpha" => alpha = number.clamp(0.0, 1.0),
            _ => return None,
        }
    }
    written(colour, alpha, format)
}

pub fn render(text: &str, palette: &Palette, mode: Mode, image: &Path) -> Result<String, String> {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let end = rest[start..].find("}}").ok_or("{{ without }}")? + start;
        let name = rest[start + 2..end].trim();
        output.push_str(&rest[..start]);
        output.push_str(
            &value(name, palette, mode, image)
                .ok_or_else(|| format!("{{{{{name}}}}} is not known"))?,
        );
        rest = &rest[end + 2..];
    }
    output.push_str(rest);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Scheme;

    fn palette() -> Palette {
        Palette::new([0x30, 0xad, 0xc6], Scheme::Vibrant)
    }

    #[test]
    fn expressions_are_replaced() {
        let show = |text: &str| render(text, &palette(), Mode::Dark, Path::new("/a.png"));
        assert_eq!(
            show("a {{colors.primary.default.hex}} {{ colors.primary.light.hex_stripped }} b"),
            Ok("a #00d9fb 006879 b".into())
        );
        assert_eq!(
            show("{{colors.primary.dark.rgb}} {{image}} {{mode}}"),
            Ok("rgb(0, 217, 251) /a.png dark".into())
        );
        assert_eq!(show("{ {x} }"), Ok("{ {x} }".into()));
        for (text, shown) in [
            ("{{colors.primary.default.rgba}}", "rgba(0, 217, 251, 1)"),
            (
                "{{colors.primary.default.rgba | set_alpha: 0.25}}",
                "rgba(0, 217, 251, 0.25)",
            ),
            ("{{colors.primary.default.hex | lighten: 10}}", "#2fe3ff"),
            (
                "{{colors.surface_container.default.hex | lighten: 10}}",
                "#293e45",
            ),
            ("{{colors.tertiary.default.hex | lighten: 10}}", "#d2e5fa"),
            ("{{colors.primary.default.hex | lighten: -10}}", "#00adc8"),
            ("{{colors.primary.default.hsl}}", "hsl(188, 100%, 49%)"),
            (
                "{{colors.primary.default.hex_alpha | set_alpha: 0.5}}",
                "#00D9FB80",
            ),
        ] {
            assert_eq!(show(text), Ok(shown.into()), "{text}");
        }
        for wrong in [
            "{{colors.nothing.default.hex}}",
            "{{colors.primary.default.hex",
            "{{colors.primary.default.hex | blur: 5}}",
        ] {
            assert!(show(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_list_of_templates_is_written() {
        let folder = tempfile::tempdir().unwrap();
        let list = "[config.custom_colors]\nblue = \"#65a8ff\"\ncyan = { color = \"#39e7ff\", blend = false }\n\
                    [templates.one]\ninput_path = \"in.txt\"\noutput_path = \"deep/out.txt\"\n\
                    [templates.two]\ninput_path = \"missing.txt\"\noutput_path = \"two.txt\"\n";
        std::fs::write(folder.path().join("list.toml"), list).unwrap();
        std::fs::write(
            folder.path().join("in.txt"),
            "{{colors.blue.default.hex}} {{colors.cyan_source.default.hex}}",
        )
        .unwrap();
        let list = List::load(&folder.path().join("list.toml")).unwrap();
        let problems = list.write(&palette(), Mode::Dark, Path::new("/a.png"));
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("two: "));
        let text = std::fs::read_to_string(folder.path().join("deep/out.txt")).unwrap();
        assert_eq!(text, "#8fcdff #39e7ff");
    }
}
