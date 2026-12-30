use crate::files;
use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

#[derive(Debug, Default)]
struct Words {
    there: HashMap<&'static str, &'static str>,
    back: HashMap<&'static str, Vec<&'static str>>,
}

const OWN: [(&str, &str); 3] = [
    ("de", include_str!("../lang/de.po")),
    ("es", include_str!("../lang/es.po")),
    ("fr", include_str!("../lang/fr.po")),
];
const ENGLISH: &str = "en";
const LABELS: [(&str, &str); 14] = [
    ("af", "Afrikaans"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("pt_BR", "Português (Brasil)"),
    ("sv", "Svenska"),
    ("uk", "Українська"),
];

static CURRENT: RwLock<Option<&'static Words>> = RwLock::new(None);
static IS_CHOSEN: AtomicBool = AtomicBool::new(false);

pub fn wished() -> Vec<String> {
    let name = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    names_of(&name)
}

fn names_of(name: &str) -> Vec<String> {
    let name = name.split(['.', '@']).next().unwrap_or_default();
    let mut names = vec![name.to_owned()];
    if let Some((short, _)) = name.split_once('_') {
        names.push(short.to_owned());
    }
    names.retain(|name| !name.is_empty() && name != "C" && name != "POSIX");
    names
}

fn unquoted(line: &str) -> Option<String> {
    let inside = line.trim().strip_prefix('"')?.strip_suffix('"')?;
    let mut plain = String::with_capacity(inside.len());
    let mut letters = inside.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }
        match letters.next()? {
            'n' => plain.push('\n'),
            't' => plain.push('\t'),
            other => plain.push(other),
        }
    }
    Some(plain)
}

pub fn read(text: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut is_answer = false;
    for line in text.lines() {
        let line = line.trim();
        let rest = if let Some(rest) = line.strip_prefix("msgid ") {
            found.push(Default::default());
            is_answer = false;
            rest
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            is_answer = true;
            rest
        } else {
            line
        };
        if let (Some(part), Some(last)) = (unquoted(rest), found.last_mut()) {
            let side = if is_answer { &mut last.1 } else { &mut last.0 };
            side.push_str(&part);
        }
    }
    found.retain(|(from, to)| !from.is_empty() && !to.is_empty());
    found
}

fn kept(text: &str) -> &'static Words {
    let fixed = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let mut words = Words::default();
    for (from, to) in read(text) {
        let (from, to) = (fixed(from), fixed(to));
        words.there.insert(from, to);
        words.back.entry(to).or_default().push(from);
    }
    Box::leak(Box::new(words))
}

fn folder() -> PathBuf {
    files::data_home().join(files::NAME).join("lang")
}

fn load(name: &str, folder: &Path) -> Option<&'static Words> {
    static LOADED: [OnceLock<&'static Words>; OWN.len()] = [const { OnceLock::new() }; OWN.len()];
    static ADDED: RwLock<Vec<(String, &'static Words)>> = RwLock::new(Vec::new());
    if !name
        .chars()
        .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
    {
        return None;
    }
    if let Some((_, words)) = ADDED.read().ok()?.iter().find(|(known, _)| known == name) {
        return Some(*words);
    }
    if let Ok(text) = std::fs::read_to_string(folder.join(format!("{name}.po"))) {
        let words = kept(&text);
        ADDED.write().ok()?.push((name.to_owned(), words));
        return Some(words);
    }
    let place = OWN.iter().position(|(known, _)| *known == name)?;
    Some(*LOADED[place].get_or_init(|| kept(OWN[place].1)))
}

pub fn choose(language: Option<&str>) {
    let names = language.map_or_else(wished, names_of);
    let found = names
        .iter()
        .take_while(|name| *name != ENGLISH)
        .find_map(|name| load(name, &folder()));
    if let Ok(mut current) = CURRENT.write() {
        *current = found;
    }
    IS_CHOSEN.store(language.is_some(), Ordering::Relaxed);
}

pub fn is_chosen() -> bool {
    IS_CHOSEN.load(Ordering::Relaxed)
}

fn label(name: &str) -> &str {
    let known = LABELS.iter().find(|(known, _)| *known == name);
    known.map_or(name, |(_, label)| label)
}

pub fn all() -> Vec<(String, String)> {
    let mut names: Vec<String> = OWN.iter().map(|(name, _)| (*name).to_owned()).collect();
    for file in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let path = file.path();
        let is_catalog = path.extension().is_some_and(|ending| ending == "po");
        if let (true, Some(name)) = (is_catalog, path.file_stem()) {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    names.sort();
    names.dedup();
    let named = |name: String| {
        let label = label(&name).to_owned();
        (name, label)
    };
    names.into_iter().map(named).collect()
}

pub fn known(text: &str) -> Option<&'static str> {
    let words = (*CURRENT.read().ok()?)?;
    words.there.get(text).copied()
}

pub fn originals(text: &str) -> &'static [&'static str] {
    let words = CURRENT.read().ok().and_then(|words| *words);
    let found = words.and_then(|words| words.back.get(text));
    found.map_or(&[], Vec::as_slice)
}

pub fn tr(text: &'static str) -> &'static str {
    known(text).unwrap_or(text)
}

pub fn fill(pattern: &str, parts: &[&dyn Display]) -> String {
    let mut filled = String::with_capacity(pattern.len() + 16 * parts.len());
    let mut rest = pattern;
    let mut next = 0;
    while let Some(start) = rest.find('{') {
        filled.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('}').unwrap_or(rest.len() - 1);
        let place = match &rest[1..end.max(1)] {
            "" => {
                next += 1;
                Some(next - 1)
            }
            number => number.parse().ok(),
        };
        match place.and_then(|place: usize| parts.get(place)) {
            Some(part) => {
                let _ = write!(filled, "{part}");
            }
            None => filled.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    filled.push_str(rest);
    filled
}

#[macro_export]
macro_rules! tr {
    ($text:literal) => {
        $crate::lang::tr($text)
    };
    ($text:literal, $($part:expr),+ $(,)?) => {
        $crate::lang::fill($crate::lang::tr($text), &[$(&$part as &dyn ::std::fmt::Display),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_is_read() {
        let text = "msgid \"\"\nmsgstr \"Language: de\\n\"\n\nmsgid \"Say \\\"yes\\\"\"\nmsgstr \"\"\n\"Sag \"\n\"\\\"ja\\\"\\n\"\n\nmsgid \"Open\"\nmsgstr \"\"\n";
        let words = read(text);
        assert_eq!(words, [("Say \"yes\"".into(), "Sag \"ja\"\n".into())]);
    }

    #[test]
    fn places_are_filled_in_any_order() {
        assert_eq!(fill("In {} min, {}", &[&5, &"a"]), "In 5 min, a");
        assert_eq!(fill("{1} in {0} min", &[&5, &"a"]), "a in 5 min");
        assert_eq!(fill("{} {} {x} {", &[&"{}"]), "{} {} {x} {");
        assert_eq!(fill("ä{}ß", &[&1]), "ä1ß");
    }

    #[test]
    fn the_language_is_taken_from_the_name_of_the_locale() {
        assert_eq!(names_of("de_AT.UTF-8"), ["de_AT", "de"]);
        assert_eq!(names_of("pt_BR@euro"), ["pt_BR", "pt"]);
        assert_eq!(names_of("C.UTF-8"), Vec::<String>::new());
        assert_eq!(names_of("fr"), ["fr"]);
    }

    #[test]
    fn an_added_file_comes_before_the_own_ones() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("xx.po");
        std::fs::write(file, "msgid \"Open\"\nmsgstr \"Oop\"\n").unwrap();
        let words = load("xx", folder.path()).unwrap();
        assert_eq!(words.there.get("Open"), Some(&"Oop"));
        assert_eq!(words.back.get("Oop"), Some(&vec!["Open"]));
        assert!(load("../xx", folder.path()).is_none());
        assert!(load("yy", folder.path()).is_none());
    }

    #[test]
    fn places_in_the_catalogs_fit_the_english_text() {
        let places = |text: &str| {
            let mut next = 0_usize;
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .map(|rest| match rest.split('}').next().unwrap_or_default() {
                    "" => {
                        next += 1;
                        (next - 1).to_string()
                    }
                    name => name.to_owned(),
                })
                .collect();
            found.sort_unstable();
            found
        };
        for (name, text) in OWN {
            for (from, to) in read(text) {
                assert_eq!(places(&from), places(&to), "{name}: {from}");
                let is_sentence = from.contains(' ');
                let ends =
                    |text: &str| text.ends_with([' ', '\n']) || is_sentence && text.ends_with('.');
                assert_eq!(ends(&from), ends(&to), "{name}: {from}");
            }
        }
    }
}
