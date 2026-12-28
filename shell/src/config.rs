use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use zestshell_common::time::Day;
use zestshell_common::{files, fonts, zestwm};
use zestshell_hue::Scheme;

const PICKER: &str = "zwmctl dispatch pick-colour";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Config {
    pub font: String,
    pub fixed_font: Option<String>,
    pub fonts_everywhere: bool,
    pub icon_theme: Option<String>,
    pub main_monitor: Option<String>,
    pub bar: Bar,
    pub workspaces: Workspaces,
    pub clock: Clock,
    pub system: System,
    pub apps: Apps,
    pub notifications: Notifications,
    pub osd: Osd,
    pub polkit: Polkit,
    pub lock: Lock,
    pub screens: Screens,
    pub wallpapers: Wallpapers,
    pub colours: Colours,
    pub programs: Programs,
    pub commands: BTreeMap<String, Command>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font: fonts::USUAL.into(),
            fixed_font: None,
            fonts_everywhere: false,
            icon_theme: None,
            main_monitor: None,
            bar: Bar::default(),
            workspaces: Workspaces::default(),
            clock: Clock::default(),
            system: System::default(),
            apps: Apps::default(),
            notifications: Notifications::default(),
            osd: Osd::default(),
            polkit: Polkit::default(),
            lock: Lock::default(),
            screens: Screens::default(),
            wallpapers: Wallpapers::default(),
            colours: Colours::default(),
            programs: Programs::default(),
            commands: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Bar {
    pub height: u32,
    pub opacity: f32,
    pub text_size: f32,
    pub left: Vec<String>,
    pub centre: Vec<String>,
    pub right: Vec<String>,
    pub monitors: Vec<String>,
    pub hidden: BTreeMap<String, Vec<String>>,
}

impl Bar {
    pub fn parts(&self) -> impl Iterator<Item = &String> {
        [&self.left, &self.centre, &self.right]
            .into_iter()
            .flatten()
    }

    pub fn is_on(&self, monitor: &str) -> bool {
        self.monitors.is_empty() || self.monitors.iter().any(|name| name == monitor)
    }

    pub fn shows(&self, part: &str, monitor: &str) -> bool {
        let hidden = self.hidden.get(monitor);
        !hidden.is_some_and(|hidden| hidden.iter().any(|name| name == part))
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            height: 42,
            opacity: 0.78,
            text_size: 13.0,
            left: names(&["launcher", "apps", "system", "title"]),
            centre: names(&["workspaces"]),
            right: names(&[
                "media",
                "privacy",
                "focus",
                "theme",
                "profile",
                "sound",
                "connections",
                "battery",
                "tray",
                "clock",
                "notifications",
            ]),
            monitors: Vec::new(),
            hidden: BTreeMap::new(),
        }
    }
}

pub const MODULES: [&str; 17] = [
    "launcher",
    "apps",
    "system",
    "title",
    "workspaces",
    "privacy",
    "media",
    "focus",
    "theme",
    "profile",
    "sound",
    "connections",
    "battery",
    "tray",
    "clock",
    "notifications",
    "power",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Labels {
    #[default]
    Name,
    Place,
    Dots,
}

impl Labels {
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Place => "place",
            Self::Dots => "dots",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Workspaces {
    pub per_screen: u32,
    pub order: Vec<String>,
    pub labels: Labels,
    pub all_screens: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Clock {
    pub format: String,
    pub other_format: String,
    pub week_starts_on_sunday: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            format: "%a %H:%M".into(),
            other_format: "%d %b %Y".into(),
            week_starts_on_sunday: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct System {
    pub every: u64,
    pub disks: Vec<String>,
    pub temperature: Option<String>,
    pub hottest: f32,
}

impl Default for System {
    fn default() -> Self {
        Self {
            every: 3,
            disks: names(&["/"]),
            temperature: None,
            hottest: 85.0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Apps {
    pub pinned: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Notifications {
    pub seconds: u64,
    pub low_seconds: u64,
    pub most: usize,
    pub kept: usize,
    pub monitor: Option<String>,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            seconds: 8,
            low_seconds: 5,
            most: 4,
            kept: 100,
            monitor: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Osd {
    pub enabled: bool,
}

impl Default for Osd {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Polkit {
    pub enabled: bool,
}

impl Default for Polkit {
    fn default() -> Self {
        Self { enabled: true }
    }
}

pub const LONGEST: u32 = 120;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Lock {
    pub minutes: u32,
    pub before_sleep: bool,
}

impl Default for Lock {
    fn default() -> Self {
        Self {
            minutes: 0,
            before_sleep: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Screens {
    pub dim_minutes: u32,
    pub off_minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Wallpapers {
    pub folders: Vec<String>,
}

impl Default for Wallpapers {
    fn default() -> Self {
        Self {
            folders: names(&["~/Pictures/Wallpapers"]),
        }
    }
}

impl Wallpapers {
    pub fn places(&self) -> Vec<PathBuf> {
        self.folders
            .iter()
            .map(|folder| files::expand(folder))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    #[default]
    All,
    Main,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Main => "main",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Colours {
    pub from_wallpaper: bool,
    pub wallpapers: Source,
    pub scheme: Scheme,
    pub icons: bool,
    pub templates: Vec<String>,
    pub after: Vec<String>,
}

impl Default for Colours {
    fn default() -> Self {
        Self {
            from_wallpaper: true,
            wallpapers: Source::default(),
            scheme: Scheme::default(),
            icons: true,
            templates: Vec::new(),
            after: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Programs {
    pub terminal: String,
    pub lock: String,
    pub log_out: Option<String>,
    pub settings: String,
    pub sound: String,
    pub screenshot: Option<String>,
    pub recorder: Option<String>,
    pub colour_picker: Option<String>,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            terminal: "kitty".into(),
            lock: "zestlogin lock".into(),
            log_out: None,
            settings: "zestshell-settings".into(),
            sound: "pavucontrol".into(),
            screenshot: None,
            recorder: None,
            colour_picker: zestwm::is_there().then(|| PICKER.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Command {
    pub run: String,
    #[serde(default)]
    pub every: Option<u64>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub click: Option<String>,
    #[serde(default)]
    pub right_click: Option<String>,
    #[serde(default)]
    pub longest: Option<String>,
}

impl Clock {
    pub fn samples(&self) -> Vec<String> {
        let mut samples = BTreeSet::new();
        for format in [&self.format, &self.other_format] {
            for (month, day) in (1..=12).flat_map(|month| (21..=27).map(move |day| (month, day))) {
                let text = Day::new(2026, month, day).format(format);
                samples.insert(text.replace(|letter: char| letter.is_ascii_digit(), "0"));
            }
        }
        samples.into_iter().collect()
    }
}

pub fn file() -> PathBuf {
    files::config().join("shell.toml")
}

impl Config {
    pub fn read(text: &str) -> Result<Self, String> {
        let config: Self =
            toml::from_str(text).map_err(|error| error.to_string().trim().to_owned())?;
        config.check()?;
        Ok(config)
    }

    fn check(&self) -> Result<(), String> {
        for name in self.bar.parts().chain(self.bar.hidden.values().flatten()) {
            if !MODULES.contains(&name.as_str()) && !self.commands.contains_key(name) {
                return Err(format!("the bar has no part named {name}"));
            }
        }
        if !(24..=96).contains(&self.bar.height) {
            return Err("the height of the bar is not between 24 and 96".into());
        }
        if !(8.0..=32.0).contains(&self.bar.text_size) {
            return Err("the text size of the bar is not between 8 and 32".into());
        }
        if self.workspaces.per_screen > 20 {
            return Err("per-screen is larger than 20".into());
        }
        let times = [
            self.lock.minutes,
            self.screens.dim_minutes,
            self.screens.off_minutes,
        ];
        if times.iter().any(|time| *time > LONGEST) {
            return Err(format!(
                "the minutes of lock or screens are more than {LONGEST}"
            ));
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::read(&text).map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    pub fn has_part(&self, name: &str) -> bool {
        self.bar.parts().any(|part| part == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_valid() {
        assert_eq!(Config::read("").unwrap(), Config::default());
        assert!(Config::default().check().is_ok());
    }

    #[test]
    fn a_command_can_be_part_of_the_bar() {
        let text = "[bar]\nright = [\"pad\", \"clock\"]\n[commands.pad]\nrun = \"u2ctl waybar\"\nclick = \"u2gui\"\n";
        let config = Config::read(text).unwrap();
        assert_eq!(config.commands["pad"].click.as_deref(), Some("u2gui"));
        assert!(config.has_part("pad") && !config.has_part("tray"));
    }

    #[test]
    fn a_part_can_be_hidden_on_one_monitor() {
        let config = Config::read("[bar.hidden]\nDP-1 = [\"system\"]\n").unwrap();
        assert!(!config.bar.shows("system", "DP-1") && config.bar.shows("clock", "DP-1"));
        assert!(config.bar.shows("system", "DP-2"));
        assert!(config.has_part("system"));
    }

    #[test]
    fn mistakes_are_told() {
        for wrong in [
            "[bar]\nright = [\"nothing\"]",
            "[bar.hidden]\nDP-1 = [\"nothing\"]",
            "[bar]\nheight = 4",
            "[bar]\ncolour = 4",
            "[workspaces]\nper-screen = 90",
        ] {
            assert!(Config::read(wrong).is_err(), "{wrong}");
        }
    }
}
