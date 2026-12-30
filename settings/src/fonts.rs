use crate::follow::follow;
use futures_util::Stream;
use iced::advanced::graphics::text::{Paragraph, cosmic_text, font_system};
use iced::advanced::text::{self, Paragraph as _};
use iced::font::{Font, Weight};
use iced::{Size, alignment};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use zestshell_common::{files, fonts, tables};

const FIXED: u32 = 90;
const LARGEST: f32 = 200.0;
const STRONG: [(u16, Weight); 5] = [
    (600, Weight::Semibold),
    (700, Weight::Bold),
    (800, Weight::ExtraBold),
    (500, Weight::Medium),
    (400, Weight::Normal),
];
static HEADING: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Family {
    pub name: &'static str,
    pub is_fixed: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Fonts {
    pub families: Vec<Family>,
    pub problem: Option<String>,
}

fn kept(name: &str) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = names.get(name) {
        return known;
    }
    let name: &'static str = Box::leak(name.into());
    names.insert(name);
    name
}

fn languages(locale: &str) -> Vec<String> {
    let locale = locale.split(['.', '@']).next().unwrap_or_default();
    let locale = locale.to_lowercase().replace('_', "-");
    let language = locale.split('-').next().unwrap_or_default();
    let mut languages = vec!["en".to_owned()];
    if language.len() > 1 && !["en", "posix"].contains(&language) {
        languages.push(language.to_owned());
        if locale != language {
            languages.push(locale);
        }
    }
    languages
}

fn locale() -> String {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn listed(language: &str) -> Result<String, String> {
    let output = Command::new("fc-list")
        .args(["-f", "%{family[0]}\t%{spacing}\n"])
        .arg(format!(":lang={language}"))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("fc-list: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err("fc-list failed".into())
    }
}

pub fn file() -> PathBuf {
    files::config().join("shell.toml")
}

fn chosen(text: &str) -> Option<String> {
    let table: toml::Table = toml::from_str(text).ok()?;
    Some(table.get("font")?.as_str()?.to_owned())
}

pub fn overall(file: &Path) -> Option<String> {
    let names = tables::read(file).ok().and_then(|text| chosen(&text));
    fonts::family(names.as_deref().unwrap_or(fonts::USUAL))
}

pub fn watch(file: &Path) -> impl Stream<Item = Option<String>> + use<> {
    follow(file, overall)
}

fn strongest(known: &[u16]) -> usize {
    let place = STRONG.iter().position(|(weight, _)| known.contains(weight));
    place.unwrap_or(STRONG.len() - 1)
}

pub fn heading() -> Font {
    Font {
        weight: STRONG[HEADING.load(Ordering::Relaxed)].1,
        ..Font::DEFAULT
    }
}

pub fn wear(family: &str) {
    let mut system = font_system()
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    let fonts = system.raw().db_mut();
    fonts.set_sans_serif_family(family);
    let known: Vec<u16> = fonts
        .faces()
        .filter(|face| face.style == cosmic_text::Style::Normal)
        .filter(|face| face.stretch == cosmic_text::Stretch::Normal)
        .filter(|face| face.families.iter().any(|(name, _)| name == family))
        .map(|face| face.weight.0)
        .collect();
    HEADING.store(strongest(&known), Ordering::Relaxed);
    system.load_font(Cow::Owned(Vec::new()));
}

pub fn width(words: &str, size: f32) -> f32 {
    let paragraph = Paragraph::with_text(text::Text {
        content: words,
        bounds: Size::INFINITE,
        size: size.into(),
        line_height: text::LineHeight::default(),
        font: Font::DEFAULT,
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    });
    paragraph.min_bounds().width
}

pub fn split(value: &str) -> (&str, &str) {
    let is_size = |text: &str| text.chars().all(|c| c.is_ascii_digit() || c == '.');
    let (name, size) = match value.rsplit_once(' ') {
        Some((name, size)) if is_size(size) => (name, size),
        _ => (value, ""),
    };
    (name.trim_end_matches([' ', ',']), size)
}

pub fn is_a_size(text: &str) -> bool {
    text.parse()
        .is_ok_and(|size: f32| size > 0.0 && size <= LARGEST)
}

impl Fonts {
    pub fn read(text: &str) -> Self {
        let mut families = BTreeMap::new();
        for line in text.lines() {
            let (name, spacing) = line.split_once('\t').unwrap_or((line, ""));
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            let is_fixed = spacing.parse().is_ok_and(|spacing: u32| spacing >= FIXED);
            let family = families.entry(name.to_lowercase()).or_insert(Family {
                name: kept(name),
                is_fixed,
            });
            family.is_fixed |= is_fixed;
        }
        Self {
            families: families.into_values().collect(),
            problem: None,
        }
    }

    fn installed() -> Self {
        let texts: Result<String, String> =
            languages(&locale()).iter().map(|one| listed(one)).collect();
        texts.map_or_else(
            |problem| Self {
                families: Vec::new(),
                problem: Some(problem),
            },
            |text| Self::read(&text),
        )
    }

    pub async fn load() -> Self {
        let read = tokio::task::spawn_blocking(Self::installed).await;
        read.unwrap_or_default()
    }

    pub fn used(&self, names: &str) -> Option<&'static str> {
        names.split(',').find_map(|name| {
            let name = name.trim().to_lowercase();
            let fits = |family: &&Family| {
                let rest = name.strip_prefix(&family.name.to_lowercase());
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            };
            let found = self.families.iter().filter(fits);
            found
                .max_by_key(|family| family.name.len())
                .map(|family| family.name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_read_once_and_in_order() {
        let text = "inter\t\nFira Code\t100\nDejaVu Sans\t\nFira Code\t\n.Hidden\t\n\t\n";
        let fonts = Fonts::read(text);
        let names: Vec<_> = fonts.families.iter().map(|one| one.name).collect();
        assert_eq!(names, ["DejaVu Sans", "Fira Code", "inter"]);
        let fixed: Vec<_> = fonts.families.iter().map(|one| one.is_fixed).collect();
        assert_eq!(fixed, [false, true, false]);
    }

    #[test]
    fn the_first_installed_name_is_used() {
        let fonts = Fonts::read("Noto Sans\t\nNoto Sans Mono\t100\nInter\t\n");
        assert_eq!(fonts.used("Adwaita Sans,Inter,sans-serif"), Some("Inter"));
        assert_eq!(fonts.used("noto sans mono"), Some("Noto Sans Mono"));
        assert_eq!(fonts.used("Noto Sans Bold"), Some("Noto Sans"));
        assert_eq!(fonts.used("Noto Sansation"), None);
        assert_eq!(fonts.used(""), None);
    }

    #[test]
    fn the_overall_font_is_read_from_the_shell() {
        assert_eq!(
            chosen("font = \"A\"\n[bar]\nheight = 4\n"),
            Some("A".into())
        );
        for text in ["", "font = 4", "font = "] {
            assert_eq!(chosen(text), None, "{text}");
        }
    }

    #[test]
    fn a_heading_uses_a_weight_that_the_font_has() {
        let weight = |known: &[u16]| STRONG[strongest(known)].0;
        assert_eq!(weight(&[400, 600, 700]), 600);
        assert_eq!(weight(&[300, 400, 700]), 700);
        assert_eq!(weight(&[400]), 400);
        assert_eq!(weight(&[]), 400);
    }

    #[test]
    fn a_size_is_split_from_the_name() {
        for (value, name, size) in [
            ("Noto Sans  10", "Noto Sans", "10"),
            ("Cantarell, 11.5", "Cantarell", "11.5"),
            ("Noto Sans ", "Noto Sans", ""),
            ("Noto Sans", "Noto Sans", ""),
            ("Inter", "Inter", ""),
            ("", "", ""),
        ] {
            assert_eq!(split(value), (name, size), "{value:?}");
        }
        assert!(is_a_size("10") && is_a_size("9.5"));
        for wrong in ["", "0", ".", "1.2.3", "999", "nan"] {
            assert!(!is_a_size(wrong), "{wrong}");
        }
    }

    #[test]
    fn fonts_for_the_language_are_asked_for() {
        assert_eq!(languages("en_ZA.UTF-8"), ["en"]);
        assert_eq!(languages("C.UTF-8"), ["en"]);
        assert_eq!(languages(""), ["en"]);
        assert_eq!(languages("ru_RU.UTF-8"), ["en", "ru", "ru-ru"]);
        assert_eq!(languages("ja"), ["en", "ja"]);
    }
}
