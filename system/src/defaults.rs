use crate::command;
use std::collections::BTreeMap;
use zestshell_common::{apps, files};
use zestshell_settings_protocol::{Choice, Field, Group, Page};

type Kinds = &'static [&'static str];

const PROGRAMS: [(&str, &str, Kinds); 10] = [
    (
        "browser",
        "Web browser",
        &[
            "x-scheme-handler/https",
            "x-scheme-handler/http",
            "text/html",
            "application/xhtml+xml",
        ],
    ),
    ("mail", "Mail", &["x-scheme-handler/mailto"]),
    ("files", "Folders", &["inode/directory"]),
    ("text", "Text", &["text/plain"]),
    (
        "pictures",
        "Pictures",
        &[
            "image/png",
            "image/jpeg",
            "image/webp",
            "image/gif",
            "image/bmp",
            "image/avif",
        ],
    ),
    (
        "videos",
        "Videos",
        &[
            "video/mp4",
            "video/x-matroska",
            "video/webm",
            "video/quicktime",
            "video/x-msvideo",
        ],
    ),
    (
        "music",
        "Music",
        &["audio/mpeg", "audio/flac", "audio/ogg", "audio/x-wav"],
    ),
    ("documents", "PDF documents", &["application/pdf"]),
    (
        "archives",
        "Archives",
        &[
            "application/zip",
            "application/x-tar",
            "application/x-compressed-tar",
            "application/x-7z-compressed",
        ],
    ),
    ("calendar", "Calendar files", &["text/calendar"]),
];

fn section(text: &str, name: &str, into: &mut BTreeMap<String, Vec<String>>) {
    let lines = text
        .lines()
        .skip_while(|line| line.trim() != name)
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    for line in lines {
        let Some((kind, ids)) = line.split_once('=') else {
            continue;
        };
        let known = into.entry(kind.trim().to_owned()).or_default();
        for id in ids.split(';').map(str::trim).filter(|id| !id.is_empty()) {
            if !known.iter().any(|known| known == id) {
                known.push(id.to_owned());
            }
        }
    }
}

fn read(files: &[std::path::PathBuf], sections: &[&str]) -> BTreeMap<String, Vec<String>> {
    let mut found = BTreeMap::new();
    for file in files {
        if let Ok(text) = std::fs::read_to_string(file) {
            for name in sections {
                section(&text, name, &mut found);
            }
        }
    }
    found
}

pub fn page() -> Option<Page> {
    let folders: Vec<_> = files::data_folders()
        .into_iter()
        .map(|folder| folder.join("applications"))
        .collect();
    let mut lists = vec![files::config_home().join("mimeapps.list")];
    lists.extend(folders.iter().map(|folder| folder.join("mimeapps.list")));
    let caches: Vec<_> = folders
        .iter()
        .map(|folder| folder.join("mimeinfo.cache"))
        .collect();
    let chosen = read(&lists, &["[Default Applications]"]);
    let mut able = read(&lists, &["[Added Associations]"]);
    for (kind, ids) in read(&caches, &["[MIME Cache]"]) {
        able.entry(kind).or_default().extend(ids);
    }
    let fields = PROGRAMS.iter().filter_map(|(id, label, kinds)| {
        let mut options: Vec<Choice> = Vec::new();
        let ids = kinds
            .iter()
            .flat_map(|kind| chosen.get(*kind).into_iter().chain(able.get(*kind)))
            .flatten();
        for id in ids {
            if options.iter().any(|option| option.value == *id) {
                continue;
            }
            if let Some(app) = apps::load(id) {
                options.push(Choice::new(id, app.name));
            }
        }
        let first = |known: &BTreeMap<String, Vec<String>>| {
            let ids = known.get(kinds[0])?;
            ids.iter()
                .find(|id| options.iter().any(|option| option.value == **id))
                .cloned()
        };
        let active = first(&chosen).or_else(|| first(&able))?;
        Some(Field::choice(
            &format!("defaults.{id}"),
            label,
            &active,
            "",
            options,
        ))
    });
    let fields: Vec<Field> = fields.collect();
    (!fields.is_empty())
        .then(|| Page::new("Apps & startup", vec![Group::new("Default apps", fields)]))
}

pub fn set(name: &str, text: &str) -> Result<(), String> {
    let Some((_, _, kinds)) = PROGRAMS.iter().find(|(id, _, _)| *id == name) else {
        return Ok(());
    };
    let mut words = vec!["default", text];
    words.extend_from_slice(kinds);
    command("xdg-mime", &words).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associations_keep_their_order() {
        let mut found = BTreeMap::new();
        let text = "[Added Associations]\ntext/html=x.desktop;\n[Default Applications]\ntext/html=a.desktop;b.desktop;\nimage/png=c.desktop\n";
        section(text, "[Default Applications]", &mut found);
        section(
            "[Default Applications]\ntext/html=c.desktop;a.desktop;\n",
            "[Default Applications]",
            &mut found,
        );
        assert_eq!(found["text/html"], ["a.desktop", "b.desktop", "c.desktop"]);
        assert_eq!(found["image/png"], ["c.desktop"]);
    }
}
