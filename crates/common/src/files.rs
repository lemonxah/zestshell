use std::io::{self, Write};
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

pub fn data_folders() -> Vec<PathBuf> {
    let own = variable("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share"));
    let common = std::env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::iter::once(own)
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
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(folder)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let part = folder.join(format!(
        ".{}.{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    let written = std::fs::File::create(&part)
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
