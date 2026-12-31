use crate::config::{Colours, Config, Source};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use zestshell_common::files;
use zestshell_common::hyprland::{self, Screen};

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Walls {
    background: Option<String>,
    fit: Option<String>,
    monitors: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    walls: Walls,
    colours: Colours,
    main_monitor: Option<String>,
}

impl Recipe {
    pub fn of(config: &Config) -> Self {
        Self {
            walls: Walls::load(),
            colours: config.colours.clone(),
            main_monitor: config.main_monitor.clone(),
        }
    }
}

pub fn file() -> PathBuf {
    files::config().join("wallpaper.toml")
}

fn usable(path: &str) -> Option<PathBuf> {
    Some(files::expand(path)).filter(|path| path.is_file())
}

impl Walls {
    pub fn load() -> Self {
        files::read(&file())
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn background(&self) -> Option<PathBuf> {
        self.background.as_deref().map(files::expand)
    }

    pub fn fit(&self) -> Option<&str> {
        self.fit.as_deref()
    }

    pub fn shown(&self, monitor: Option<&str>) -> Option<PathBuf> {
        match monitor {
            Some(monitor) => self.on(monitor).map(files::expand),
            None => self.background(),
        }
    }

    pub fn own(&self, monitor: &str) -> Option<PathBuf> {
        self.monitors.get(monitor).map(|path| files::expand(path))
    }

    fn on(&self, monitor: &str) -> Option<&str> {
        self.monitors
            .get(monitor)
            .or(self.background.as_ref())
            .map(String::as_str)
    }

    fn all<'a>(&'a self, screens: &[Screen]) -> Vec<&'a str> {
        if screens.is_empty() {
            let own = self.monitors.values();
            return self
                .background
                .iter()
                .chain(own)
                .map(String::as_str)
                .collect();
        }
        screens
            .iter()
            .filter_map(|screen| self.on(&screen.name))
            .collect()
    }

    fn main<'a>(&'a self, chosen: Option<&str>, screens: &[Screen]) -> Option<&'a str> {
        chosen
            .or_else(|| hyprland::largest(screens).map(|screen| screen.name.as_str()))
            .and_then(|monitor| self.on(monitor))
            .or(self.background.as_deref())
            .or_else(|| self.all(screens).first().copied())
    }

    pub fn sources(&self, config: &Config) -> Option<(PathBuf, Vec<PathBuf>)> {
        let screens = hyprland::screens();
        let all: Vec<PathBuf> = self.all(&screens).into_iter().filter_map(usable).collect();
        let main = self
            .main(config.main_monitor.as_deref(), &screens)
            .and_then(usable)
            .or_else(|| all.first().cloned())?;
        let used = match config.colours.wallpapers {
            Source::All if !all.is_empty() => all,
            _ => vec![main.clone()],
        };
        Some((main, used))
    }
}

pub fn shares(files: &[PathBuf]) -> BTreeMap<&Path, usize> {
    let mut shares = BTreeMap::new();
    for file in files {
        *shares.entry(file.as_path()).or_default() += 1;
    }
    shares
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walls(text: &str) -> Walls {
        toml::from_str(text).unwrap()
    }

    fn screens() -> Vec<Screen> {
        [("A", 1920, 1080), ("B", 2560, 1440), ("C", 1920, 1080)]
            .map(|(name, width, height)| Screen {
                name: name.into(),
                width,
                height,
                ..Screen::default()
            })
            .into()
    }

    #[test]
    fn each_screen_counts_with_the_wallpaper_it_shows() {
        let walls =
            walls("background = \"/x\"\nfit = \"auto\"\n[monitors]\nB = \"/b\"\nZ = \"/z\"\n");
        assert_eq!(walls.all(&screens()), ["/x", "/b", "/x"]);
        assert_eq!(walls.all(&[]), ["/x", "/b", "/z"]);
        assert_eq!(walls.shown(Some("B")), Some("/b".into()));
        assert_eq!(walls.shown(Some("A")), Some("/x".into()));
        assert_eq!(walls.shown(None), Some("/x".into()));
        let files = ["/x", "/b", "/x"].map(PathBuf::from);
        let shares = shares(&files);
        assert_eq!(shares[Path::new("/x")], 2);
        assert_eq!(shares[Path::new("/b")], 1);
    }

    #[test]
    fn the_main_screen_is_the_chosen_one_or_the_largest() {
        let walls = walls("background = \"/x\"\n[monitors]\nB = \"/b\"\nC = \"/c\"\n");
        assert_eq!(walls.main(None, &screens()), Some("/b"));
        assert_eq!(walls.main(Some("C"), &screens()), Some("/c"));
        assert_eq!(walls.main(Some("A"), &screens()), Some("/x"));
        assert_eq!(walls.main(None, &[]), Some("/x"));
        assert_eq!(Walls::default().main(None, &screens()), None);
    }
}
