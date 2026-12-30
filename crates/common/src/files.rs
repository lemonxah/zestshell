use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const NAME: &str = "zestshell";

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

pub fn home() -> PathBuf {
    variable("HOME").unwrap_or_else(|| "/".into())
}

pub fn config_home() -> PathBuf {
    variable("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
}

pub fn config() -> PathBuf {
    config_home().join(NAME)
}

fn common_folders() -> Vec<PathBuf> {
    let folders = std::env::var_os("XDG_CONFIG_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    std::env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(NAME))
        .collect()
}

fn read_or_common(path: &Path, own: &Path, folders: &[PathBuf]) -> io::Result<String> {
    let is_missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    std::fs::read_to_string(path).or_else(|error| {
        let Some(name) = path.strip_prefix(own).ok().filter(|_| is_missing(&error)) else {
            return Err(error);
        };
        folders
            .iter()
            .map(|folder| std::fs::read_to_string(folder.join(name)))
            .find(|read| !read.as_ref().is_err_and(is_missing))
            .unwrap_or(Err(error))
    })
}

pub fn read(path: &Path) -> io::Result<String> {
    read_or_common(path, &config(), &common_folders())
}

pub fn cache() -> PathBuf {
    variable("XDG_CACHE_HOME")
        .unwrap_or_else(|| home().join(".cache"))
        .join(NAME)
}

pub fn state() -> PathBuf {
    variable("XDG_STATE_HOME")
        .unwrap_or_else(|| home().join(".local/state"))
        .join(NAME)
}

pub fn runtime() -> PathBuf {
    variable("XDG_RUNTIME_DIR").unwrap_or_else(std::env::temp_dir)
}

pub fn data_home() -> PathBuf {
    variable("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share"))
}

pub fn data_folders() -> Vec<PathBuf> {
    let common = std::env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::iter::once(data_home())
        .chain(std::env::split_paths(&common))
        .filter(|folder| folder.is_absolute())
        .collect()
}

pub fn expand(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home(),
        Some(rest) if rest.starts_with('/') => home().join(&rest[1..]),
        _ => path.into(),
    }
}

pub fn has_program(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|folder| folder.join(name).is_file()))
}

pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    put(path, text, 0o666)
}

pub fn replace_private(path: &Path, text: &str) -> io::Result<()> {
    put(path, text, 0o600)
}

fn put(path: &Path, text: &str, mode: u32) -> io::Result<()> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(folder)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let part = folder.join(format!(
        ".{}.{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&part)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_gives_the_common_one() {
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("own");
        let folders = ["none", "first", "second"].map(|name| folder.path().join(name));
        let read = |path: &Path| read_or_common(path, &own, &folders).ok();
        let file = own.join("a.toml");
        assert_eq!(read(&file), None);
        replace(&folders[1].join("a.toml"), "first").unwrap();
        replace(&folders[2].join("a.toml"), "second").unwrap();
        assert_eq!(read(&file).as_deref(), Some("first"));
        assert_eq!(read(&own.join("b.toml")), None);
        assert_eq!(read(&folder.path().join("a.toml")), None);
        replace(&file, "own").unwrap();
        assert_eq!(read(&file).as_deref(), Some("own"));
    }

    #[test]
    fn a_file_behind_a_link_is_replaced_and_the_link_stays() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real.toml");
        let link = folder.path().join("link.toml");
        std::fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        replace(&link, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_private_file_is_only_for_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.json");
        replace_private(&path, "x").unwrap();
        let mode = path.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn folders_are_made() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/b.toml");
        replace(&path, "x").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "x");
    }

    #[test]
    fn the_home_folder_is_expanded() {
        assert_eq!(expand("~/a"), home().join("a"));
        assert_eq!(expand("/~/a"), PathBuf::from("/~/a"));
        assert_eq!(expand("~other/a"), PathBuf::from("~other/a"));
    }
}
