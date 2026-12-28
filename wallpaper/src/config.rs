use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table, value};
use zestshell_common::files;
use zestwall_engine::{Falling, Fit, Settings, film};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Config {
    pub background: Option<String>,
    pub fit: Fit,
    pub colour: String,
    pub frame_rate: u32,
    pub pause_when_covered: bool,
    pub pause_in_games: bool,
    pub pause_in_vr: bool,
    pub monitors: BTreeMap<String, String>,
    pub effects: Settings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            background: None,
            fit: Fit::Auto,
            colour: "#101216".into(),
            frame_rate: film::FASTEST,
            pause_when_covered: true,
            pause_in_games: true,
            pause_in_vr: true,
            monitors: BTreeMap::new(),
            effects: Settings::default(),
        }
    }
}

pub fn file() -> PathBuf {
    files::config().join("wallpaper.toml")
}

pub fn hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some([red, green, blue])
}

impl Config {
    pub fn read(text: &str) -> Result<Self, String> {
        let config: Self =
            toml::from_str(text).map_err(|error| error.to_string().trim().to_owned())?;
        if hex(&config.colour).is_none() {
            return Err(format!("{} is not a colour such as #101216", config.colour));
        }
        if !(1..=film::FASTEST).contains(&config.frame_rate) {
            return Err(format!("frame-rate is not between 1 and {}", film::FASTEST));
        }
        Ok(config)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::read(&text).map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    pub fn plain(&self) -> [u8; 3] {
        hex(&self.colour).unwrap_or_default()
    }

    pub fn own(&self, monitor: &str) -> Option<PathBuf> {
        self.monitors.get(monitor).map(|path| files::expand(path))
    }

    pub fn every(&self) -> Option<PathBuf> {
        self.background.as_deref().map(files::expand)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    pub background: Option<Option<PathBuf>>,
    pub monitors: BTreeMap<String, Option<PathBuf>>,
    pub only_these: bool,
    pub fit: Option<Fit>,
    pub frame_rate: Option<u32>,
    pub pause_when_covered: Option<bool>,
    pub pause_in_games: Option<bool>,
    pub pause_in_vr: Option<bool>,
    pub ripples: Option<bool>,
    pub gas: Option<bool>,
    pub particles: Option<bool>,
    pub falling: Option<Falling>,
    pub amount: Option<f64>,
    pub wind: Option<f64>,
}

fn table<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, String> {
    document
        .entry(name)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("{name} is not a table"))
}

fn path(path: &Path) -> Result<Item, String> {
    path.to_str()
        .map(value)
        .ok_or_else(|| format!("{} is not UTF-8", path.display()))
}

impl Changes {
    pub fn write_into(&self, text: &str) -> Result<String, String> {
        let mut document: DocumentMut = text
            .parse()
            .map_err(|error: toml_edit::TomlError| error.to_string())?;
        if self.only_these {
            document.remove("monitors");
        }
        match &self.background {
            Some(Some(file)) => document["background"] = path(file)?,
            Some(None) => {
                document.remove("background");
            }
            None => {}
        }
        if let Some(fit) = self.fit {
            document["fit"] = value(fit.name());
        }
        if let Some(rate) = self.frame_rate {
            document["frame-rate"] = value(i64::from(rate));
        }
        if let Some(pauses) = self.pause_when_covered {
            document["pause-when-covered"] = value(pauses);
        }
        if let Some(pauses) = self.pause_in_games {
            document["pause-in-games"] = value(pauses);
        }
        if let Some(pauses) = self.pause_in_vr {
            document["pause-in-vr"] = value(pauses);
        }
        for (monitor, file) in &self.monitors {
            let monitors = table(&mut document, "monitors")?;
            match file {
                Some(file) => monitors[monitor.as_str()] = path(file)?,
                None => {
                    monitors.remove(monitor);
                }
            }
        }
        let mut effects = |name: &str, item: Option<Item>| -> Result<(), String> {
            if let Some(item) = item {
                table(&mut document, "effects")?[name] = item;
            }
            Ok(())
        };
        effects("ripples", self.ripples.map(value))?;
        effects("gas", self.gas.map(value))?;
        effects("particles", self.particles.map(value))?;
        effects("falling", self.falling.map(|falling| value(falling.name())))?;
        effects("amount", self.amount.map(value))?;
        effects("wind", self.wind.map(value))?;
        let text = document.to_string();
        Config::read(&text)?;
        Ok(text)
    }

    pub fn save(&self, file: &Path) -> Result<(), String> {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("{}: {error}", file.display())),
        };
        let text = self
            .write_into(&text)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        files::replace(file, &text).map_err(|error| format!("{}: {error}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_is_read() {
        let config = Config::read(
            "background = \"~/a.png\"\nfit = \"spread\"\n[monitors]\nDP-2 = \"/b.mp4\"\n[effects]\nripples = true\nfalling = \"snow\"\n",
        )
        .unwrap();
        assert_eq!(config.every(), Some(files::home().join("a.png")));
        assert_eq!(config.own("DP-2"), Some("/b.mp4".into()));
        assert_eq!(config.fit, Fit::Spread);
        assert!(config.effects.ripples);
        assert_eq!(config.effects.falling, Falling::Snow);
        assert_eq!(config.effects.wind, 1.0);
        assert_eq!(Config::read("").unwrap(), Config::default());
        for wrong in [
            "colour = \"red\"",
            "frame-rate = 0",
            "frame-rate = 241",
            "fit = \"tile\"",
        ] {
            assert!(Config::read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn changes_keep_the_rest_of_the_file() {
        let text = "# mine\nfit = \"spread\"\n\n[monitors]\nDP-1 = \"/a.png\"\nDP-2 = \"/b.png\"\n";
        let changes = Changes {
            monitors: BTreeMap::from([
                ("DP-1".into(), None),
                ("DP-3".into(), Some("/c.png".into())),
            ]),
            falling: Some(Falling::Leaves),
            gas: Some(true),
            wind: Some(0.5),
            pause_in_games: Some(false),
            pause_in_vr: Some(false),
            ..Changes::default()
        };
        let text = changes.write_into(text).unwrap();
        assert!(text.starts_with("# mine\nfit = \"spread\"\n"));
        let config = Config::read(&text).unwrap();
        assert_eq!(config.monitors.keys().collect::<Vec<_>>(), ["DP-2", "DP-3"]);
        assert!(config.effects.gas && !config.effects.particles);
        assert!(config.pause_when_covered && !config.pause_in_games && !config.pause_in_vr);
        assert_eq!(config.effects.falling, Falling::Leaves);
        let all = Changes {
            background: Some(Some("/d.png".into())),
            only_these: true,
            ..Changes::default()
        };
        let config = Config::read(&all.write_into(&text).unwrap()).unwrap();
        assert_eq!(config.background.as_deref(), Some("/d.png"));
        assert!(config.monitors.is_empty());
        assert_eq!(config.effects.falling, Falling::Leaves);
    }
}
