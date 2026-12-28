use std::collections::HashMap;
use std::path::{Path, PathBuf};
use zestshell_common::apps;
use zestshell_common::files;
use zestshell_ui::{Colour, Picture};

const MOST_THEMES: usize = 8;
const USUAL: &str = "hicolor";

struct Folder {
    name: String,
    distance: u32,
}

struct Theme {
    roots: Vec<PathBuf>,
    folders: Vec<Folder>,
}

#[derive(Default)]
pub struct Icons {
    name: String,
    themes: Option<Vec<Theme>>,
    known: HashMap<(String, u32), Option<Picture>>,
    classes: HashMap<String, String>,
}

fn roots() -> Vec<PathBuf> {
    let mut roots = vec![files::home().join(".icons")];
    roots.extend(
        files::data_folders()
            .into_iter()
            .map(|folder| folder.join("icons")),
    );
    roots
}

pub fn chosen() -> String {
    std::fs::read_to_string(files::config_home().join("gtk-3.0/settings.ini"))
        .ok()
        .and_then(|text| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(key, _)| key.trim() == "gtk-icon-theme-name")
                .map(|(_, name)| name.trim().trim_matches('"').to_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Adwaita".into())
}

const WANTED: u32 = 64;
const USEFUL: [&str; 7] = [
    "apps",
    "devices",
    "status",
    "panel",
    "categories",
    "places",
    "actions",
];

fn read(text: &str) -> (Vec<Folder>, Vec<String>) {
    let mut folders: Vec<Folder> = Vec::new();
    let mut parents = Vec::new();
    let mut section = "";
    let (mut size, mut scale, mut scalable) = (0, 1, false);
    let finish = |section: &str, size: u32, scale: u32, scalable: bool, list: &mut Vec<Folder>| {
        let useful = section.split('/').any(|part| USEFUL.contains(&part));
        if size > 0 && useful && !section.starts_with("Icon Theme") {
            let side = size * scale;
            let distance = if scalable {
                0
            } else if side >= WANTED {
                side - WANTED
            } else {
                (WANTED - side) * 8
            };
            list.push(Folder {
                name: section.to_owned(),
                distance,
            });
        }
    };
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            finish(section, size, scale, scalable, &mut folders);
            section = name;
            (size, scale, scalable) = (0, 1, false);
        } else if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Inherits" => {
                    parents = value
                        .split(',')
                        .map(|name| name.trim().to_owned())
                        .filter(|name| !name.is_empty())
                        .collect();
                }
                "Size" => size = value.trim().parse().unwrap_or(0),
                "Scale" => scale = value.trim().parse().unwrap_or(1),
                "Type" => scalable = value.trim() == "Scalable",
                _ => {}
            }
        }
    }
    finish(section, size, scale, scalable, &mut folders);
    folders.sort_by_key(|folder| {
        let is_symbolic = folder.name.contains("symbolic");
        (is_symbolic, folder.distance)
    });
    (folders, parents)
}

fn load(first: &str) -> Vec<Theme> {
    let roots = roots();
    let mut names = vec![first.to_owned()];
    let mut themes = Vec::new();
    let mut at = 0;
    while at < names.len() && themes.len() < MOST_THEMES {
        let places: Vec<PathBuf> = roots
            .iter()
            .map(|root| root.join(&names[at]))
            .filter(|place| place.is_dir())
            .collect();
        let text = places
            .iter()
            .find_map(|place| std::fs::read_to_string(place.join("index.theme")).ok());
        if let Some(text) = text {
            let (folders, parents) = read(&text);
            for parent in parents {
                if !names.contains(&parent) && parent != USUAL {
                    names.push(parent);
                }
            }
            themes.push(Theme {
                roots: places,
                folders,
            });
        }
        at += 1;
        if at == names.len() && !names.iter().any(|name| name == USUAL) {
            names.push(USUAL.to_owned());
        }
    }
    themes
}

fn in_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    ["svg", "png", "xpm"]
        .iter()
        .map(|ending| folder.join(format!("{name}.{ending}")))
        .find(|path| path.is_file())
}

impl Icons {
    pub fn use_theme(&mut self, name: &str) {
        if self.name != name {
            name.clone_into(&mut self.name);
            self.reload();
        }
    }

    pub fn reload(&mut self) {
        self.themes = None;
        self.known.clear();
    }

    pub fn forget(&mut self, side: u32) {
        self.known.retain(|(_, known), _| *known != side);
    }

    fn find(&mut self, name: &str) -> Option<PathBuf> {
        if name.starts_with('/') {
            return Some(PathBuf::from(name)).filter(|path| path.is_file());
        }
        if name.is_empty() || name.contains('/') {
            return None;
        }
        let first = &self.name;
        let themes = self.themes.get_or_insert_with(|| load(first));
        themes
            .iter()
            .find_map(|theme| {
                theme.folders.iter().find_map(|folder| {
                    theme
                        .roots
                        .iter()
                        .find_map(|root| in_folder(&root.join(&folder.name), name))
                })
            })
            .or_else(|| in_folder(Path::new("/usr/share/pixmaps"), name))
    }

    pub fn path(&mut self, name: &str) -> Option<PathBuf> {
        let base = ["svg", "png", "xpm"]
            .iter()
            .find_map(|ending| name.strip_suffix(ending)?.strip_suffix('.'))
            .filter(|_| !name.starts_with('/'))
            .unwrap_or(name);
        let lower = base.to_lowercase();
        self.find(base)
            .or_else(|| (lower != base).then(|| self.find(&lower)).flatten())
    }

    pub fn get(&mut self, name: &str, side: u32, ink: Colour) -> Option<Picture> {
        let key = (name.to_owned(), side);
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let picture = self.path(name).and_then(|path| {
            let picture = Picture::load(&path, side)?;
            let is_symbolic = path
                .file_stem()
                .is_some_and(|name| name.to_string_lossy().ends_with("-symbolic"));
            Some(if is_symbolic {
                picture.tinted(ink)
            } else {
                picture
            })
        });
        self.known.insert(key, picture.clone());
        picture
    }

    pub fn in_folder(&mut self, folder: &str, name: &str, side: u32) -> Option<Picture> {
        if folder.is_empty() || name.is_empty() || name.contains('/') {
            return None;
        }
        let key = (format!("{folder}/{name}"), side);
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let folder = Path::new(folder);
        let picture = in_folder(folder, name)
            .or_else(|| {
                std::fs::read_dir(folder.join("hicolor"))
                    .ok()?
                    .flatten()
                    .find_map(|size| in_folder(&size.path().join("apps"), name))
            })
            .and_then(|path| Picture::load(&path, side));
        self.known.insert(key, picture.clone());
        picture
    }

    pub fn of_window(&mut self, class: &str, side: u32, ink: Colour) -> Option<Picture> {
        if class.is_empty() {
            return None;
        }
        if !self.classes.contains_key(class) {
            let icon = apps::load(class)
                .or_else(|| apps::load(&class.to_lowercase()))
                .or_else(|| apps::load_all().into_iter().find(|app| app.is_of(class)))
                .map_or_else(|| class.to_lowercase(), |app| app.icon);
            self.classes.insert(class.to_owned(), icon);
        }
        let icon = self.classes[class].clone();
        self.get(&icon, side, ink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_folders_of_a_theme_come_first() {
        let text = "[Icon Theme]\nName=a\nInherits=b, hicolor\nDirectories=x\n[16x16/apps]\nSize=16\nType=Fixed\n[64x64/apps]\nSize=64\nType=Fixed\n[symbolic/apps]\nSize=16\nType=Scalable\n[128x128/apps]\nSize=128\n[64x64/mimetypes]\nSize=64\n";
        let (folders, parents) = read(text);
        let names: Vec<&str> = folders.iter().map(|folder| folder.name.as_str()).collect();
        assert_eq!(
            names,
            ["64x64/apps", "128x128/apps", "16x16/apps", "symbolic/apps"]
        );
        assert_eq!(parents, ["b", "hicolor"]);
    }
}
