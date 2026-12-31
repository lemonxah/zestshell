use crate::dress::{Dress, Wear, Wearer};
use crate::look::Look;
use crate::message::Press;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use zestshell_common::command::{Face, Signs};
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
    pub launcher: Launcher,
    pub notifications: Notifications,
    pub osd: Osd,
    pub polkit: Polkit,
    pub lock: Lock,
    pub screens: Screens,
    pub sleep: Sleep,
    pub night: Night,
    pub brightness: Brightness,
    pub batteries: Batteries,
    pub calendars: Calendars,
    pub captures: Captures,
    pub language: Option<String>,
    pub animations: Animations,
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
            launcher: Launcher::default(),
            notifications: Notifications::default(),
            osd: Osd::default(),
            polkit: Polkit::default(),
            lock: Lock::default(),
            screens: Screens::default(),
            sleep: Sleep::default(),
            night: Night::default(),
            brightness: Brightness::default(),
            batteries: Batteries::default(),
            calendars: Calendars::default(),
            captures: Captures::default(),
            language: None,
            animations: Animations::All,
            wallpapers: Wallpapers::default(),
            colours: Colours::default(),
            programs: Programs::default(),
            commands: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[default]
    Islands,
    Solid,
    Groups,
    Parts,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Self::Islands => "islands",
            Self::Solid => "solid",
            Self::Groups => "groups",
            Self::Parts => "parts",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Animations {
    #[default]
    All,
    Short,
    Off,
}

impl Animations {
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Short => "short",
            Self::Off => "off",
        }
    }
}

impl Edge {
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn is_upright(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Bar {
    pub style: Style,
    pub place: Edge,
    pub height: u32,
    pub width: u32,
    pub opacity: Option<f32>,
    pub look: Wear,
    pub text_size: f32,
    pub left: Vec<String>,
    pub centre: Vec<String>,
    pub right: Vec<String>,
    pub monitors: Vec<String>,
    pub hidden: BTreeMap<String, Vec<String>>,
    pub same: BTreeMap<String, String>,
}

impl Bar {
    pub fn thickness(&self) -> u32 {
        if self.place.is_upright() {
            self.width
        } else {
            self.height
        }
    }

    pub fn dress(&self, look: &Look) -> Dress {
        let wear = Wear {
            opacity: self.look.opacity.or(self.opacity),
            ..self.look.clone()
        };
        let of = match self.style {
            Style::Solid => Wearer::Surface,
            _ => Wearer::Bar,
        };
        Dress {
            is_upright: self.place.is_upright(),
            ..wear.dress(look, of)
        }
    }

    pub fn parts(&self) -> impl Iterator<Item = &String> {
        [&self.left, &self.centre, &self.right]
            .into_iter()
            .flatten()
    }

    fn give_way(&mut self, given: &[String]) {
        let is_given = |name: &str| given.iter().any(|known| known == name);
        let lists = [
            (is_given("left"), &mut self.left),
            (is_given("centre"), &mut self.centre),
            (is_given("right"), &mut self.right),
        ];
        let (own, usual): (Vec<_>, Vec<_>) = lists.into_iter().partition(|(is_own, _)| *is_own);
        for (_, list) in usual {
            list.retain(|part| !own.iter().any(|(_, own)| own.contains(part)));
        }
    }

    pub fn is_on(&self, monitor: &str) -> bool {
        self.monitors.is_empty() || self.monitors.iter().any(|name| name == monitor)
    }

    pub fn source<'a>(&'a self, monitor: &'a str) -> Option<&'a str> {
        let mut source = monitor;
        for _ in 0..=self.same.len() {
            match self.same.get(source) {
                Some(next) => source = next,
                None => return Some(source),
            }
        }
        None
    }

    pub fn shows(&self, part: &str, monitor: &str) -> bool {
        let hidden = self.hidden.get(self.source(monitor).unwrap_or(monitor));
        !hidden.is_some_and(|hidden| hidden.iter().any(|name| name == part))
    }
}

fn given(text: &str) -> Vec<String> {
    let table: toml::Table = toml::from_str(text).unwrap_or_default();
    let bar = table.get("bar").and_then(toml::Value::as_table);
    bar.into_iter()
        .flat_map(|bar| bar.keys().cloned())
        .collect()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            style: Style::Islands,
            place: Edge::Top,
            height: 42,
            width: 52,
            opacity: None,
            look: Wear::default(),
            text_size: 13.0,
            left: names(&["launcher", "apps", "workspaces", "tiling", "title"]),
            centre: names(&["media", "clock", "activity"]),
            right: names(&["privacy", "tray", "system", "quick", "notifications"]),
            monitors: Vec::new(),
            hidden: BTreeMap::new(),
            same: BTreeMap::new(),
        }
    }
}

pub const MODULES: [&str; 21] = [
    "launcher",
    "apps",
    "system",
    "title",
    "workspaces",
    "tiling",
    "privacy",
    "media",
    "focus",
    "theme",
    "profile",
    "sound",
    "connections",
    "battery",
    "devices",
    "quick",
    "activity",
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
    Apps,
}

impl Labels {
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Place => "place",
            Self::Dots => "dots",
            Self::Apps => "apps",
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
    pub numbers: bool,
    pub disks: Vec<String>,
    pub temperature: Option<String>,
    pub hottest: f32,
}

impl Default for System {
    fn default() -> Self {
        Self {
            every: 3,
            numbers: false,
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
pub struct Launcher {
    pub folders: Vec<String>,
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            folders: names(&["~"]),
        }
    }
}

impl Launcher {
    pub fn places(&self) -> Vec<PathBuf> {
        self.folders
            .iter()
            .map(|path| files::expand(path))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Notifications {
    pub seconds: u64,
    pub low_seconds: u64,
    pub most: usize,
    pub kept: usize,
    pub monitor: Option<String>,
    pub place: Corner,
    pub width: u32,
    pub stripe: bool,
    pub look: Wear,
    pub quiet_in_fullscreen: bool,
    pub quiet_while_sharing: bool,
    pub remember: bool,
    pub apps: BTreeMap<String, Showing>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Showing {
    #[default]
    Show,
    Always,
    List,
    Nothing,
}

impl Showing {
    pub fn name(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Always => "always",
            Self::List => "list",
            Self::Nothing => "nothing",
        }
    }
}

pub const WIDTHS: (u32, u32) = (280, 640);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    Top,
    #[default]
    TopRight,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Corner {
    pub const ALL: [(Self, &'static str, &'static str); 6] = [
        (Self::TopLeft, "top-left", "Top left"),
        (Self::Top, "top", "Top"),
        (Self::TopRight, "top-right", "Top right"),
        (Self::BottomLeft, "bottom-left", "Bottom left"),
        (Self::Bottom, "bottom", "Bottom"),
        (Self::BottomRight, "bottom-right", "Bottom right"),
    ];

    pub fn name(self) -> &'static str {
        let own = Self::ALL.iter().find(|(corner, ..)| *corner == self);
        own.map_or("", |(_, name, _)| name)
    }

    pub fn is_below(self) -> bool {
        matches!(self, Self::BottomLeft | Self::Bottom | Self::BottomRight)
    }

    pub fn is_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    pub fn is_right(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }
}

impl Notifications {
    pub fn dress(&self, look: &Look) -> Dress {
        self.look.dress(look, Wearer::Note)
    }

    pub fn of<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Showing {
        names
            .into_iter()
            .find_map(|name| {
                let same = |known: &&String| known.eq_ignore_ascii_case(name);
                let known = self.apps.keys().find(same)?;
                self.apps.get(known).copied()
            })
            .unwrap_or_default()
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            seconds: 8,
            low_seconds: 5,
            most: 4,
            kept: 100,
            monitor: None,
            place: Corner::default(),
            width: 380,
            stripe: false,
            look: Wear::default(),
            quiet_in_fullscreen: true,
            quiet_while_sharing: true,
            remember: true,
            apps: BTreeMap::new(),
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
pub const LATEST: u32 = 600;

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

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Screens {
    pub dim_minutes: u32,
    pub off_minutes: u32,
    pub programs_keep_awake: bool,
    pub controllers_keep_awake: bool,
}

impl Default for Screens {
    fn default() -> Self {
        Self {
            dim_minutes: 0,
            off_minutes: 0,
            programs_keep_awake: true,
            controllers_keep_awake: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Sleep {
    pub minutes: u32,
    pub only_on_battery: bool,
}

pub const COLDEST: u32 = 6500;
pub const WARMEST: u32 = 1500;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Night {
    pub enabled: bool,
    pub temperature: u32,
    pub from: String,
    pub to: String,
}

impl Default for Night {
    fn default() -> Self {
        Self {
            enabled: false,
            temperature: 4000,
            from: "20:00".into(),
            to: "07:00".into(),
        }
    }
}

pub fn minute_of_day(text: &str) -> Option<u32> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let is_short = |part: &str| (1..=2).contains(&part.len());
    if !is_short(hours) || minutes.len() != 2 {
        return None;
    }
    let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

impl Night {
    pub fn is_due(&self, minute: u32) -> bool {
        let (Some(from), Some(to)) = (minute_of_day(&self.from), minute_of_day(&self.to)) else {
            return false;
        };
        self.enabled
            && if from <= to {
                (from..to).contains(&minute)
            } else {
                minute >= from || minute < to
            }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Brightness {
    pub monitors: bool,
}

impl Default for Brightness {
    fn default() -> Self {
        Self { monitors: true }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Batteries {
    pub low: u32,
    pub critical: u32,
}

impl Default for Batteries {
    fn default() -> Self {
        Self {
            low: 15,
            critical: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Calendars {
    pub sources: Vec<String>,
    pub remind_minutes: u32,
}

impl Default for Calendars {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            remind_minutes: 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Captures {
    pub pictures: String,
    pub videos: String,
    pub frames: u32,
    pub sound: bool,
}

impl Default for Captures {
    fn default() -> Self {
        Self {
            pictures: "~/Pictures/Screenshots".into(),
            videos: "~/Videos/Recordings".into(),
            frames: 60,
            sound: true,
        }
    }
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
            sound: "zestshell mixer".into(),
            screenshot: None,
            recorder: None,
            colour_picker: zestwm::is_there().then(|| PICKER.into()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Command {
    pub run: Option<String>,
    pub every: Option<u64>,
    pub text: Option<String>,
    pub icon: Option<String>,
    pub icons: Option<Signs>,
    pub tip: Option<String>,
    pub click: Option<String>,
    pub right_click: Option<String>,
    pub middle_click: Option<String>,
    pub wheel_up: Option<String>,
    pub wheel_down: Option<String>,
    pub longest: Option<String>,
    pub battery: Option<String>,
}

impl Command {
    pub fn face(&self) -> Face<'_> {
        Face {
            runs: self.run.is_some(),
            text: self.text.as_deref(),
            icon: self.icon.as_deref(),
            icons: self.icons.as_ref(),
        }
    }

    pub fn on(&self, press: Press) -> Option<&String> {
        match press {
            Press::Click => self.click.as_ref(),
            Press::Right => self.right_click.as_ref(),
            Press::Middle => self.middle_click.as_ref(),
            Press::Up => self.wheel_up.as_ref(),
            Press::Down => self.wheel_down.as_ref(),
        }
    }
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
        let mut config: Self =
            toml::from_str(text).map_err(|error| error.to_string().trim().to_owned())?;
        config.bar.give_way(&given(text));
        config.check()?;
        Ok(config)
    }

    fn check(&self) -> Result<(), String> {
        for name in self.bar.parts().chain(self.bar.hidden.values().flatten()) {
            if !MODULES.contains(&name.as_str()) && !self.commands.contains_key(name) {
                return Err(format!("the bar has no part named {name}"));
            }
        }
        for name in self.bar.same.keys() {
            if self.bar.source(name).is_none() {
                return Err(format!("the bar of {name} is a copy of itself"));
            }
        }
        let wears = [
            ("bar.look", &self.bar.look),
            ("notifications.look", &self.notifications.look),
        ];
        for (name, wear) in wears {
            wear.check().map_err(|error| format!("{name}: {error}"))?;
        }
        if self
            .bar
            .opacity
            .is_some_and(|own| !(0.0..=1.0).contains(&own))
        {
            return Err("the opacity of the bar is not between 0 and 1".into());
        }
        let (least, most) = WIDTHS;
        if !(least..=most).contains(&self.notifications.width) {
            return Err(format!(
                "the width of notifications is not between {least} and {most}"
            ));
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
        if !(36..=120).contains(&self.bar.width) {
            return Err("the width of the bar is not between 36 and 120".into());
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
        if self.sleep.minutes > LATEST {
            return Err(format!("the minutes of sleep are more than {LATEST}"));
        }
        if !(WARMEST..=COLDEST).contains(&self.night.temperature) {
            return Err(format!(
                "the temperature of night is not between {WARMEST} and {COLDEST}"
            ));
        }
        for time in [&self.night.from, &self.night.to] {
            if minute_of_day(time).is_none() {
                return Err(format!("{time} is not a time such as 20:00"));
            }
        }
        if self.batteries.low > 50 || self.batteries.critical > self.batteries.low {
            return Err("low of batteries is over 50 or below critical".into());
        }
        if !(1..=120).contains(&self.captures.frames) {
            return Err("frames of captures is not between 1 and 120".into());
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        match files::read(path) {
            Ok(text) => Self::read(&text).map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    pub fn has_part(&self, name: &str) -> bool {
        self.bar.parts().any(|part| part == name)
    }

    pub fn uses_command(&self, name: &str) -> bool {
        let tells_battery = |command: &Command| command.battery.is_some();
        self.has_part(name) || self.commands.get(name).is_some_and(tells_battery)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_an_own_list_leaves_the_usual_ones() {
        let config = Config::read("[bar]\nright = [\"media\", \"clock\", \"apps\"]\n").unwrap();
        assert_eq!(
            config.bar.left,
            ["launcher", "workspaces", "tiling", "title"]
        );
        assert_eq!(config.bar.centre, ["activity"]);
        assert_eq!(config.bar.right, ["media", "clock", "apps"]);
        let own = "[bar]\nleft = [\"clock\"]\ncentre = [\"clock\"]\n";
        let config = Config::read(own).unwrap();
        assert_eq!(config.bar.left, config.bar.centre);
        assert_eq!(config.bar.right, Bar::default().right);
        assert_eq!(Config::read("").unwrap(), Config::default());
    }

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
    fn a_part_can_be_a_button_without_a_command() {
        let text = "[bar]\nright = [\"shot\"]\n[commands.shot]\nicon = \"camera\"\nmiddle-click = \"a\"\nwheel-up = \"b\"\nwheel-down = \"c\"\n";
        let config = Config::read(text).unwrap();
        let shot = &config.commands["shot"];
        assert_eq!((shot.run.as_ref(), shot.every), (None, None));
        let on = |press| shot.on(press).map(String::as_str);
        assert_eq!(on(Press::Middle), Some("a"));
        assert_eq!((on(Press::Up), on(Press::Down)), (Some("b"), Some("c")));
        assert_eq!((on(Press::Click), on(Press::Right)), (None, None));
    }

    #[test]
    fn icons_go_by_the_percentage_or_by_the_state() {
        let signs = |icons: &str| {
            let text = format!("[commands.a]\nicons = {icons}\n");
            Config::read(&text).map(|config| config.commands["a"].icons.clone().unwrap())
        };
        let steps = Signs::Steps(vec!["sun".into(), "moon".into()]);
        assert_eq!(signs("[\"sun\", \"moon\"]").unwrap(), steps);
        let states = Signs::States(BTreeMap::from([("on".into(), "sun".into())]));
        assert_eq!(signs("{ on = \"sun\" }").unwrap(), states);
        assert!(signs("5").is_err());
    }

    #[test]
    fn a_part_can_be_hidden_on_one_monitor() {
        let config = Config::read("[bar.hidden]\nDP-1 = [\"system\"]\n").unwrap();
        assert!(!config.bar.shows("system", "DP-1") && config.bar.shows("clock", "DP-1"));
        assert!(config.bar.shows("system", "DP-2"));
        assert!(config.has_part("system"));
    }

    #[test]
    fn a_bar_is_the_same_as_another() {
        let text = "[bar.hidden]\nA-1 = [\"system\"]\nB-1 = [\"clock\"]\n[bar.same]\nB-1 = \"A-1\"\nC-1 = \"B-1\"\n";
        let bar = Config::read(text).unwrap().bar;
        for monitor in ["A-1", "B-1", "C-1"] {
            assert_eq!(bar.source(monitor), Some("A-1"));
            assert!(!bar.shows("system", monitor) && bar.shows("clock", monitor));
        }
        assert_eq!(bar.source("D-1"), Some("D-1"));
    }

    #[test]
    fn the_night_can_go_over_midnight() {
        let night = |from: &str, to: &str| Night {
            enabled: true,
            from: from.into(),
            to: to.into(),
            ..Night::default()
        };
        let long = night("20:00", "7:00");
        assert!(long.is_due(20 * 60) && long.is_due(0) && long.is_due(7 * 60 - 1));
        assert!(!long.is_due(7 * 60) && !long.is_due(12 * 60));
        let short = night("01:00", "02:30");
        assert!(short.is_due(90) && !short.is_due(150) && !short.is_due(23 * 60));
        assert!(!Night::default().is_due(0));
        for wrong in ["", "7", "7:5", "24:00", "12:60", "a:00"] {
            assert_eq!(minute_of_day(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn an_app_has_its_own_rule_for_notifications() {
        let text = "[notifications.apps]\ndiscord = \"list\"\n\"org.x.Mail\" = \"always\"\n";
        let config = Config::read(text).unwrap().notifications;
        assert_eq!(config.of(["", "Discord"]), Showing::List);
        assert_eq!(config.of(["org.x.Mail", "Discord"]), Showing::Always);
        assert_eq!(config.of(["firefox"]), Showing::Show);
    }

    #[test]
    fn mistakes_are_told() {
        for wrong in [
            "[bar]\nright = [\"nothing\"]",
            "[bar.hidden]\nDP-1 = [\"nothing\"]",
            "[bar.same]\nDP-1 = \"DP-1\"",
            "[bar.same]\nDP-1 = \"DP-2\"\nDP-2 = \"DP-1\"",
            "[bar]\nheight = 4",
            "[bar]\ncolour = 4",
            "[workspaces]\nper-screen = 90",
            "[bar]\nplace = \"middle\"",
            "[bar]\nplace = \"left\"\nwidth = 4",
            "[night]\nfrom = \"25:00\"",
            "[night]\ntemperature = 100",
            "[batteries]\nlow = 5\ncritical = 9",
            "[captures]\nframes = 0",
            "[sleep]\nminutes = 9000",
        ] {
            assert!(Config::read(wrong).is_err(), "{wrong}");
        }
    }
}
