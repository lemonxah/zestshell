use crate::appearance::{INTERFACE, output, setting, write_gtk};
use std::path::Path;
use toml_edit::value;
use zestshell_common::{files, fonts, tables};

const SIZE: &str = "11";
const QT: &str = "10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Text,
    Fixed,
}

impl Face {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Fixed => "fixed",
        }
    }

    fn desktop(self) -> &'static [&'static str] {
        match self {
            Self::Text => &["font-name", "document-font-name"],
            Self::Fixed => &["monospace-font-name"],
        }
    }

    fn kde(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Text => &[
                ("General", "font"),
                ("General", "menuFont"),
                ("General", "toolBarFont"),
                ("General", "smallestReadableFont"),
                ("WM", "activeFont"),
            ],
            Self::Fixed => &[("General", "fixed")],
        }
    }

    fn program(self) -> (&'static str, &'static str) {
        match self {
            Self::Text => ("zestfiles", "appearance.font"),
            Self::Fixed => ("zestterm", "font.family"),
        }
    }
}

fn sized(family: &str, old: &str) -> String {
    let size = old.rsplit(' ').next().unwrap_or_default();
    let is_a_size = size.parse().is_ok_and(|size: f32| size > 0.0);
    format!("{family} {}", if is_a_size { size } else { SIZE })
}

fn qt(family: &str, old: &str) -> String {
    let is_a_number = |part: &&str| part.parse::<f32>().is_ok();
    let rest: Vec<&str> = old.split(',').skip(1).filter(is_a_number).collect();
    let rest = if rest.is_empty() {
        QT.to_owned()
    } else {
        rest.join(",")
    };
    format!("{family},{rest}")
}

fn set_desktop(face: Face, family: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for key in face.desktop() {
        let old = setting(key).unwrap_or_default();
        let new = sized(family, &old);
        if new != old && output("gsettings", &["set", INTERFACE, key, &new]).is_none() {
            problems.push(format!("gsettings does not take {key}"));
        }
    }
    problems
}

fn set_gtk(folder: &Path, family: &str) -> Vec<String> {
    let old = setting("font-name").unwrap_or_default();
    let name = sized(family, &old);
    let write = |version: &str| {
        let file = folder.join(version).join("settings.ini");
        write_gtk(&file, &[("gtk-font-name", &name)])
            .err()
            .map(|error| format!("{}: {error}", file.display()))
    };
    ["gtk-3.0", "gtk-4.0"]
        .into_iter()
        .filter_map(write)
        .collect()
}

fn set_kde(face: Face, family: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (group, key) in face.kde() {
        let place = ["--file", "kdeglobals", "--group", group, "--key", key];
        let old = output("kreadconfig6", &place).unwrap_or_default();
        let new = qt(family, &old);
        if new == old {
            continue;
        }
        let words = [place.as_slice(), &["--notify", &new]].concat();
        if output("kwriteconfig6", &words).is_none() {
            problems.push(format!("kwriteconfig6 does not take {key}"));
        }
    }
    problems
}

pub fn apply(face: Face, names: &str) -> Vec<String> {
    let Some(family) = fonts::family(names) else {
        return vec![format!("fontconfig does not find {names}")];
    };
    let folder = files::config_home();
    let mut problems = Vec::new();
    if files::has_program("gsettings") {
        problems.extend(set_desktop(face, &family));
    }
    if face == Face::Text {
        problems.extend(set_gtk(&folder, &family));
    }
    if files::has_program("kwriteconfig6") {
        problems.extend(set_kde(face, &family));
    }
    let (program, id) = face.program();
    if files::has_program(program) {
        let file = folder.join(program).join("config.toml");
        let changed = tables::change(&file, [(id, Some(value(family.as_str())))]);
        problems.extend(changed.err());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_a_font_stays() {
        assert_eq!(sized("Inter", "Noto Sans  10"), "Inter 10");
        assert_eq!(sized("Inter", "Cantarell, 11.5"), "Inter 11.5");
        for old in ["", "Noto Sans", "Noto Sans 0"] {
            assert_eq!(sized("Fira Code", old), "Fira Code 11", "{old:?}");
        }
    }

    #[test]
    fn a_font_of_qt_keeps_everything_but_its_name_and_style() {
        let old = "Noto Sans,8,-1,5,400,0,0,0,0,0,0,0,0,0,0,1";
        let new = "Inter,8,-1,5,400,0,0,0,0,0,0,0,0,0,0,1";
        assert_eq!(qt("Inter", old), new);
        assert_eq!(qt("Inter", &format!("{old},Regular")), new);
        assert_eq!(qt("Inter", ""), format!("Inter,{QT}"));
    }

    #[test]
    fn the_font_is_written_for_gtk() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(set_gtk(folder.path(), "Inter"), Vec::<String>::new());
        let file = folder.path().join("gtk-4.0/settings.ini");
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.starts_with("[Settings]\ngtk-font-name=Inter "));
    }
}
