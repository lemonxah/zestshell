use crate::{command, percent};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use zestshell_common::{files, hyprland};
use zestshell_settings_protocol::{Choice, Field, Group, Page};

const SCHEMA: &str = "org.gnome.desktop.interface";

fn get(key: &str) -> Option<String> {
    let text = command("gsettings", &["get", SCHEMA, key]).ok()?;
    Some(text.trim().trim_matches('\'').to_owned())
}

fn folders(kind: &str, fits: impl Fn(&Path) -> bool) -> Vec<Choice> {
    let mut names = BTreeSet::new();
    let places = files::data_folders()
        .into_iter()
        .map(|folder| folder.join(kind))
        .chain([files::home().join(format!(".{kind}"))]);
    for place in places {
        let Ok(entries) = std::fs::read_dir(place) else {
            continue;
        };
        for entry in entries.flatten() {
            if fits(&entry.path()) {
                names.insert(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    names
        .into_iter()
        .map(|name| Choice::new(name.clone(), name))
        .collect()
}

fn is_an_icon_theme(folder: &Path) -> bool {
    std::fs::read_to_string(folder.join("index.theme"))
        .is_ok_and(|text| text.lines().any(|line| line.starts_with("Directories=")))
}

fn number(text: Option<String>, usual: f64) -> f64 {
    text.and_then(|text| text.rsplit(' ').next()?.parse().ok())
        .unwrap_or(usual)
}

fn text(key: &str) -> String {
    get(key).unwrap_or_default()
}

pub fn theme() -> Option<Page> {
    let scheme = get("color-scheme")?;
    let is_light = scheme == "prefer-light";
    let gtk = folders("themes", |folder| {
        folder.join("gtk-3.0").is_dir() || folder.join("gtk-4.0").is_dir()
    });
    let cursors = folders("icons", |folder| folder.join("cursors").is_dir());
    let icons = folders("icons", is_an_icon_theme);
    let page = Page::new(
        "Theme",
        vec![
            Group::new(
                "Colours",
                vec![
                    Field::choice(
                        "look.mode",
                        "Light or dark",
                        if is_light { "light" } else { "dark" },
                        "dark",
                        Choice::list(&[("dark", "Dark"), ("light", "Light")]),
                    )
                    .help("For apps. The colours can follow the wallpaper."),
                    Field::choice("look.gtk", "Theme of GTK apps", &text("gtk-theme"), "", gtk),
                    Field::choice("look.icons", "Icons", &text("icon-theme"), "", icons),
                ],
            ),
            Group::new(
                "Pointer",
                vec![
                    Field::choice("look.cursor", "Theme", &text("cursor-theme"), "", cursors),
                    Field::number(
                        "look.cursor-size",
                        "Size",
                        number(get("cursor-size"), 24.0).clamp(12.0, 96.0),
                        24.0,
                        (12.0, 96.0, 4.0),
                    )
                    .unit("px"),
                ],
            ),
        ],
    );
    Some(page.under("Appearance"))
}

pub fn fonts() -> Option<Page> {
    get("font-name")?;
    let scale = number(get("text-scaling-factor"), 1.0);
    let page = Page::new(
        "Fonts",
        vec![
            Group::new(
                "Text of apps",
                vec![
                    Field::font("look.font", "Font", &text("font-name"), "Adwaita Sans 11").sized(),
                    Field::font(
                        "look.document-font",
                        "Font of documents",
                        &text("document-font-name"),
                        "Adwaita Sans 12",
                    )
                    .sized(),
                    Field::font(
                        "look.code-font",
                        "Font with a fixed width",
                        &text("monospace-font-name"),
                        "Adwaita Mono 11",
                    )
                    .fixed()
                    .sized(),
                    Field::number(
                        "look.text-scale",
                        "Text size",
                        (scale * 100.0).round().clamp(50.0, 300.0),
                        100.0,
                        (50.0, 300.0, 5.0),
                    )
                    .unit("%"),
                ],
            )
            .note("The group Fonts of zestshell can set one font for all programs."),
        ],
    );
    Some(page.under("Appearance"))
}

fn put(key: &str, value: &str) -> Result<(), String> {
    command("gsettings", &["set", SCHEMA, key, value]).map(|_| ())
}

pub fn set(name: &str, value: &Value) -> Result<(), String> {
    let text = value.as_str().unwrap_or_default();
    let key = match name {
        "mode" => {
            return if files::has_program("zestshell") {
                command("zestshell", &["theme", text]).map(|_| ())
            } else {
                put("color-scheme", &format!("prefer-{text}"))
            };
        }
        "cursor-size" => {
            put("cursor-size", &percent(value).to_string())?;
            return use_cursor();
        }
        "cursor" => {
            put("cursor-theme", text)?;
            return use_cursor();
        }
        "text-scale" => {
            let scale = percent(value) as f64 / 100.0;
            return put("text-scaling-factor", &scale.to_string());
        }
        "gtk" => "gtk-theme",
        "icons" => "icon-theme",
        "font" => "font-name",
        "document-font" => "document-font-name",
        _ => "monospace-font-name",
    };
    put(key, text)
}

fn use_cursor() -> Result<(), String> {
    let (Some(theme), Some(size)) = (get("cursor-theme"), get("cursor-size")) else {
        return Ok(());
    };
    let size = size.rsplit(' ').next().unwrap_or("24");
    if crate::is_hyprland() {
        hyprland::ask(&format!("setcursor {theme} {size}")).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_gsettings_are_read() {
        assert_eq!(number(Some("uint32 24".into()), 1.0), 24.0);
        assert_eq!(number(Some("1.25".into()), 1.0), 1.25);
        assert_eq!(number(None, 1.0), 1.0);
    }

    #[test]
    fn a_cursor_theme_is_no_icon_theme() {
        let folder = tempfile::tempdir().unwrap();
        let index = folder.path().join("index.theme");
        std::fs::write(&index, "[Icon Theme]\nName=A\n").unwrap();
        assert!(!is_an_icon_theme(folder.path()));
        std::fs::write(&index, "[Icon Theme]\nName=A\nDirectories=16x16\n").unwrap();
        assert!(is_an_icon_theme(folder.path()));
    }
}
