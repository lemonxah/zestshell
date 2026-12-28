use crate::icons;
use crate::palette::Mode;
use std::path::Path;
use std::process::{Command, Stdio};
use zestshell_common::files;

pub(crate) const INTERFACE: &str = "org.gnome.desktop.interface";

pub(crate) fn output(program: &str, words: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub(crate) fn setting(key: &str) -> Option<String> {
    output("gsettings", &["get", INTERFACE, key]).map(|text| text.trim_matches('\'').to_owned())
}

pub fn mode() -> Option<Mode> {
    match setting("color-scheme")?.as_str() {
        "prefer-light" => Some(Mode::Light),
        "prefer-dark" => Some(Mode::Dark),
        _ => None,
    }
}

fn theme_exists(name: &str) -> bool {
    files::data_folders()
        .iter()
        .map(|folder| folder.join("themes"))
        .chain([files::home().join(".themes")])
        .any(|folder| folder.join(name).is_dir())
}

fn icon_theme_exists(name: &str) -> bool {
    files::data_folders()
        .iter()
        .any(|folder| folder.join("icons").join(name).is_dir())
}

fn with_line(text: &str, section: &str, key: &str, value: &str) -> String {
    let line = format!("{key}={value}");
    let header = format!("[{section}]");
    let mut lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|line| line.trim() == header);
    let Some(start) = start else {
        let mut text = text.trim_end().to_owned();
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        return format!("{text}{header}\n{line}\n");
    };
    let end = lines[start + 1..]
        .iter()
        .position(|line| line.trim_start().starts_with('['))
        .map_or(lines.len(), |end| start + 1 + end);
    let old = lines[start + 1..end].iter().position(|line| {
        line.split_once('=')
            .is_some_and(|(name, _)| name.trim() == key)
    });
    match old {
        Some(old) => lines[start + 1 + old] = &line,
        None => lines.insert(start + 1, &line),
    }
    lines.join("\n") + "\n"
}

pub(crate) fn write_gtk(file: &Path, values: &[(&str, &str)]) -> std::io::Result<()> {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let new = values.iter().fold(old.clone(), |text, (key, value)| {
        with_line(&text, "Settings", key, value)
    });
    if new == old {
        return Ok(());
    }
    files::replace(file, &new)
}

pub struct Look<'a> {
    pub mode: Mode,
    pub icons: Option<&'a str>,
    pub gtk: Option<&'a str>,
}

pub fn icons_for(mode: Mode) -> Option<&'static str> {
    let name = match mode {
        Mode::Dark => icons::DARK,
        Mode::Light => icons::LIGHT,
    };
    icon_theme_exists(name).then_some(name)
}

pub fn gtk_for(mode: Mode) -> Option<&'static str> {
    let known: &[&str] = match mode {
        Mode::Dark => &["adw-gtk3-dark", "Adwaita-dark"],
        Mode::Light => &["adw-gtk3", "Adwaita"],
    };
    known.iter().copied().find(|name| theme_exists(name))
}

pub fn apply(look: &Look<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    let scheme = format!("prefer-{}", look.mode.name());
    let wanted = [
        ("gtk-theme", look.gtk),
        ("icon-theme", look.icons),
        ("color-scheme", Some(scheme.as_str())),
    ];
    if files::has_program("gsettings") {
        for (key, value) in wanted {
            let Some(value) = value else { continue };
            if setting(key).as_deref() != Some(value)
                && output("gsettings", &["set", INTERFACE, key, value]).is_none()
            {
                problems.push(format!("gsettings does not take {key}"));
            }
        }
    }
    let is_dark = (look.mode == Mode::Dark).to_string();
    for version in ["gtk-3.0", "gtk-4.0"] {
        let file = files::config_home().join(version).join("settings.ini");
        let mut values = vec![("gtk-application-prefer-dark-theme", is_dark.as_str())];
        values.extend(look.gtk.map(|name| ("gtk-theme-name", name)));
        values.extend(look.icons.map(|name| ("gtk-icon-theme-name", name)));
        if let Err(error) = write_gtk(&file, &values) {
            problems.push(format!("{}: {error}", file.display()));
        }
    }
    if files::has_program("plasma-apply-colorscheme") {
        let scheme = match look.mode {
            Mode::Dark => "BreezeDark",
            Mode::Light => "BreezeLight",
        };
        let _ = output("plasma-apply-colorscheme", &[scheme]);
        if let Some(icons) = look.icons {
            let words = [
                "--file",
                "kdeglobals",
                "--group",
                "Icons",
                "--key",
                "Theme",
                "--notify",
                icons,
            ];
            let _ = output("kwriteconfig6", &words);
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_changed_in_its_section() {
        let text =
            "[Other]\nname=1\n\n[Settings]\ngtk-font-name = Sans\nname=2\n\n[Last]\nname=3\n";
        assert_eq!(
            with_line(text, "Settings", "name", "5"),
            "[Other]\nname=1\n\n[Settings]\ngtk-font-name = Sans\nname=5\n\n[Last]\nname=3\n"
        );
        assert_eq!(
            with_line(text, "Settings", "gtk-font-name", "Serif")
                .matches("Serif")
                .count(),
            1
        );
        assert_eq!(with_line("", "Settings", "a", "b"), "[Settings]\na=b\n");
        assert_eq!(
            with_line("[Settings]\nc=d\n", "Settings", "a", "b"),
            "[Settings]\na=b\nc=d\n"
        );
    }
}
