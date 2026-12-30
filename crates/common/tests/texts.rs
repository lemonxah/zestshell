use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use zestshell_common::lang;

const MARK: &str = "tr!(";

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            found.push(path);
        }
    }
}

fn literal(rest: &str) -> Option<String> {
    let mut letters = rest.trim_start().strip_prefix('"')?.chars().peekable();
    let mut text = String::new();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => return Some(text),
            '\\' => match letters.next()? {
                'n' => text.push('\n'),
                '\n' => while letters.next_if(|next| next.is_whitespace()).is_some() {},
                other => text.push(other),
            },
            other => text.push(other),
        }
    }
    None
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_tiling_styles_start_with_a_short_name() {
    let names = [
        "Split", "Main", "Centre", "Columns", "Rows", "Grid", "Scroll", "Tiled", "Tabbed",
        "Stacked",
    ];
    for language in ["de", "es", "fr"] {
        let file = root().join(format!("crates/common/lang/{language}.po"));
        let words = lang::read(&std::fs::read_to_string(file).unwrap());
        for name in names {
            let start = format!("{name}: ");
            let text = words.iter().find(|(from, _)| from.starts_with(&start));
            let (_, text) = text.unwrap_or_else(|| panic!("{language}: {name}"));
            let short = text.split_once(':').map(|(short, _)| short.trim_end());
            assert!(
                short.is_some_and(|short| short.chars().count() <= 12),
                "{text}"
            );
        }
    }
}

#[test]
fn every_text_of_the_programs_has_a_translation() {
    let mut files = Vec::new();
    for program in ["shell/src", "settings/src", "crates/common/src"] {
        sources(&root().join(program), &mut files);
    }
    let mut texts = BTreeSet::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        let marks = source.match_indices(MARK).filter(|(at, _)| {
            let before = source[..*at].chars().next_back();
            !before.is_some_and(char::is_alphanumeric)
        });
        for (at, _) in marks {
            texts.extend(literal(&source[at + MARK.len()..]));
        }
    }
    assert!(texts.len() > 100);
    for name in ["de", "es", "fr"] {
        let file = root().join(format!("crates/common/lang/{name}.po"));
        let known: BTreeSet<String> = lang::read(&std::fs::read_to_string(file).unwrap())
            .into_iter()
            .map(|(from, _)| from)
            .collect();
        let missing: Vec<&String> = texts.difference(&known).collect();
        assert!(missing.is_empty(), "{name}: {missing:#?}");
    }
}
