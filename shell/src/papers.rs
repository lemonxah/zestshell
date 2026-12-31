use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zestshell_common::files;
use zestshell_common::tr;
use zestshell_ui::Picture;

pub const COLUMNS: usize = 4;
pub const ROWS: usize = 3;
pub const THUMB: (u32, u32) = (288, 180);
const DEEPEST: usize = 4;
const KEPT: usize = COLUMNS * ROWS * 3;
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "apng", "jfif"];
const FILMS: [&str; 7] = ["mp4", "webm", "mkv", "mov", "avi", "m4v", "ogv"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paper {
    pub path: PathBuf,
    pub modified: u64,
    pub size: u64,
    pub group: String,
}

fn ending(path: &Path) -> String {
    path.extension()
        .map(|ending| ending.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

impl Paper {
    pub fn name(&self) -> String {
        self.path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn is_film(&self) -> bool {
        FILMS.contains(&ending(&self.path).as_str())
    }

    pub fn is_moving(&self) -> bool {
        self.is_film() || ["gif", "apng"].contains(&ending(&self.path).as_str())
    }

    pub fn thumb(&self) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        (&self.path, self.modified, self.size, THUMB).hash(&mut hasher);
        thumbs().join(format!("{:016x}.jpg", hasher.finish()))
    }
}

pub fn thumbs() -> PathBuf {
    files::cache().join("wallpapers")
}

fn collect(folder: &Path, group: &str, depth: usize, found: &mut Vec<Paper>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(about) = path.metadata() else {
            continue;
        };
        if about.is_dir() {
            if depth < DEEPEST {
                let name = if group.is_empty() {
                    entry.file_name().to_string_lossy().into_owned()
                } else {
                    group.to_owned()
                };
                collect(&path, &name, depth + 1, found);
            }
            continue;
        }
        let ending = ending(&path);
        if PICTURES.contains(&ending.as_str()) || FILMS.contains(&ending.as_str()) {
            let modified = about
                .modified()
                .unwrap_or(SystemTime::UNIX_EPOCH)
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            found.push(Paper {
                path,
                modified,
                size: about.len(),
                group: group.to_owned(),
            });
        }
    }
}

pub fn list(folders: &[PathBuf]) -> Vec<Paper> {
    let mut found = Vec::new();
    for folder in folders {
        collect(folder, "", 0, &mut found);
    }
    found.sort_by(|one, other| {
        other
            .modified
            .cmp(&one.modified)
            .then_with(|| one.path.cmp(&other.path))
    });
    found.dedup_by(|one, other| one.path == other.path);
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    folder: String,
    pub title: String,
    pub count: usize,
}

const NEWEST: usize = 30;

pub struct Papers {
    pub papers: Vec<Paper>,
    pub groups: Vec<Group>,
    pub group: usize,
    pub query: String,
    pub chosen: usize,
    pub first: usize,
    pub current: Option<PathBuf>,
    pub monitor: Option<String>,
    pub asked: Option<String>,
    pub waits: usize,
    found: Vec<usize>,
    pictures: HashMap<PathBuf, Option<Picture>>,
}

impl Papers {
    pub fn new(papers: Vec<Paper>, current: Option<PathBuf>) -> Self {
        let mut names: Vec<&str> = papers.iter().map(|paper| paper.group.as_str()).collect();
        names.sort_unstable_by_key(|name| name.to_lowercase());
        names.dedup();
        let mut groups = vec![
            Group {
                folder: String::new(),
                title: tr!("Newest").into(),
                count: papers.len().min(NEWEST),
            },
            Group {
                folder: String::new(),
                title: tr!("All").into(),
                count: papers.len(),
            },
        ];
        groups.extend(names.into_iter().map(|name| Group {
            folder: name.to_owned(),
            title: if name.is_empty() {
                tr!("Other").into()
            } else {
                name.to_owned()
            },
            count: papers.iter().filter(|paper| paper.group == name).count(),
        }));
        let mut papers = Self {
            papers,
            groups,
            group: 1,
            query: String::new(),
            chosen: 0,
            first: 0,
            current,
            monitor: None,
            asked: None,
            waits: 0,
            found: Vec::new(),
            pictures: HashMap::new(),
        };
        papers.search();
        papers
    }

    pub fn search(&mut self) {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let folder = &self.groups[self.group].folder;
        self.found = self
            .papers
            .iter()
            .enumerate()
            .filter(|(at, paper)| match self.group {
                0 => *at < NEWEST,
                1 => true,
                _ => paper.group == *folder,
            })
            .filter(|(_, paper)| {
                let name = paper.name().to_lowercase();
                words.iter().all(|word| name.contains(word))
            })
            .map(|(at, _)| at)
            .collect();
        self.first = 0;
        let current = self.current.as_ref().and_then(|current| {
            self.found
                .iter()
                .position(|at| self.papers[*at].path == *current)
        });
        self.choose(current.unwrap_or(0));
    }

    pub fn len(&self) -> usize {
        self.found.len()
    }

    pub fn show_on(&mut self, monitor: Option<String>, current: Option<PathBuf>) {
        self.monitor = monitor;
        self.current = current;
    }

    pub fn ask_for(&mut self, monitor: String, current: Option<PathBuf>) {
        self.asked = Some(monitor.clone());
        self.show_on(Some(monitor), current);
        self.search();
    }

    pub fn monitors<'a>(&'a self, connected: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let mut names: Vec<&str> = connected.collect();
        let asked = self.asked.as_deref();
        names.extend(
            asked
                .filter(|name| !names.contains(name))
                .into_iter()
                .collect::<Vec<_>>(),
        );
        names
    }

    pub fn use_group(&mut self, group: usize) {
        self.group = group.min(self.groups.len() - 1);
        self.search();
    }

    pub fn choose(&mut self, place: usize) {
        self.chosen = place.min(self.found.len().saturating_sub(1));
        let row = self.chosen / COLUMNS;
        self.first = self.first.min(row).max((row + 1).saturating_sub(ROWS));
    }

    pub fn step(&mut self, by: i32) {
        let last = self.found.len().saturating_sub(1) as i32;
        let next = (self.chosen as i32 + by).clamp(0, last);
        self.choose(next as usize);
    }

    pub fn rows(&self) -> usize {
        self.found.len().div_ceil(COLUMNS)
    }

    pub fn scroll(&mut self, by: i32) {
        let most = self.rows().saturating_sub(ROWS) as i32;
        self.first = (self.first as i32 + by).clamp(0, most) as usize;
    }

    pub fn at(&self, place: usize) -> Option<&Paper> {
        self.found.get(place).map(|at| &self.papers[*at])
    }

    pub fn shown(&self) -> std::ops::Range<usize> {
        let start = self.first * COLUMNS;
        start..(start + COLUMNS * ROWS).min(self.found.len())
    }

    pub fn load_pictures(&mut self) {
        let wanted: Vec<(PathBuf, PathBuf)> = self
            .shown()
            .filter_map(|place| self.at(place))
            .map(|paper| (paper.path.clone(), paper.thumb()))
            .collect();
        if self.pictures.len() > KEPT {
            self.pictures
                .retain(|path, _| wanted.iter().any(|(wanted, _)| wanted == path));
        }
        for (path, thumb) in wanted {
            self.pictures
                .entry(path)
                .or_insert_with(|| Picture::load(&thumb, THUMB.0));
        }
    }

    pub fn picture(&self, paper: &Paper) -> Option<Picture> {
        self.pictures.get(&paper.path).cloned().flatten()
    }

    pub fn is_ready(&mut self, path: &Path) {
        if self.pictures.get(path).is_some_and(Option::is_none) {
            self.pictures.remove(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(name: &str, group: &str, modified: u64) -> Paper {
        Paper {
            path: format!("/w/{group}/{name}.png").into(),
            modified,
            size: 1,
            group: group.into(),
        }
    }

    #[test]
    fn folders_are_groups_and_the_newest_come_first() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        std::fs::create_dir_all(root.join("Trees/deep")).unwrap();
        for name in [
            "a.png",
            "note.txt",
            ".hidden.png",
            "Trees/b.MP4",
            "Trees/deep/c.gif",
        ] {
            std::fs::write(root.join(name), "x").unwrap();
        }
        let list = list(&[root.to_owned(), root.to_owned()]);
        assert_eq!(list.len(), 3);
        let papers = Papers::new(list, None);
        let titles: Vec<&str> = papers.groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Newest", "All", "Other", "Trees"]);
        assert_eq!(papers.groups[3].count, 2);
        assert!(papers.papers.iter().any(|paper| paper.is_film()));
    }

    #[test]
    fn the_present_wallpaper_is_chosen_and_in_view() {
        let list = (0..40).map(|at| paper(&at.to_string(), "g", at)).collect();
        let mut papers = Papers::new(list, Some("/w/g/30.png".into()));
        assert_eq!(papers.chosen, 30);
        assert!(papers.shown().contains(&30));
        papers.step(-100);
        assert_eq!((papers.chosen, papers.first), (0, 0));
        papers.scroll(99);
        assert_eq!(papers.shown(), 28..40);
        papers.query = "1".into();
        papers.search();
        assert_eq!(papers.len(), 13);
        papers.query = "nothing".into();
        papers.search();
        assert_eq!(papers.shown(), 0..0);
        papers.step(1);
        assert!(papers.at(papers.chosen).is_none());
    }

    #[test]
    fn a_picker_for_one_monitor_starts_with_its_wallpaper() {
        let list = (0..40).map(|at| paper(&at.to_string(), "g", at)).collect();
        let mut papers = Papers::new(list, Some("/w/g/3.png".into()));
        papers.ask_for("B".into(), Some("/w/g/30.png".into()));
        assert_eq!((papers.chosen, papers.monitor.as_deref()), (30, Some("B")));
        assert_eq!(papers.monitors(["A", "B"].into_iter()), ["A", "B"]);
        assert_eq!(papers.monitors(["A"].into_iter()), ["A", "B"]);
        let first = papers.first;
        papers.show_on(None, Some("/w/g/3.png".into()));
        assert_eq!((papers.chosen, papers.first), (30, first));
        assert_eq!(papers.monitors(["A"].into_iter()), ["A", "B"]);
    }

    #[test]
    fn a_changed_file_gets_a_new_thumbnail() {
        let old = paper("a", "g", 1);
        let new = paper("a", "g", 2);
        assert_ne!(old.thumb(), new.thumb());
        assert_eq!(old.thumb(), paper("a", "g", 1).thumb());
    }
}
