use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

pub struct Watch {
    descriptor: OwnedFd,
    folders: BTreeMap<i32, PathBuf>,
    files: Vec<(PathBuf, PathBuf)>,
}

impl Watch {
    pub fn new(files: &[PathBuf]) -> io::Result<Self> {
        let descriptor = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        let mut watch = Self {
            descriptor,
            folders: BTreeMap::new(),
            files: Vec::new(),
        };
        for file in files {
            watch.add(file)?;
        }
        Ok(watch)
    }

    fn add(&mut self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let real = file.canonicalize().unwrap_or_else(|_| file.to_owned());
        for path in [file, &real] {
            let Some(folder) = path.parent() else {
                continue;
            };
            if folder.exists() {
                let flags = WatchFlags::CLOSE_WRITE
                    | WatchFlags::MOVED_TO
                    | WatchFlags::MOVED_FROM
                    | WatchFlags::DELETE
                    | WatchFlags::CREATE;
                let id = inotify::add_watch(&self.descriptor, folder, flags)?;
                self.folders.insert(id, folder.to_owned());
            }
            self.files.push((path.to_owned(), file.to_owned()));
        }
        Ok(())
    }

    pub fn wait(&self) -> io::Result<Vec<PathBuf>> {
        loop {
            let changed = self.changed();
            if !changed.is_empty() {
                return Ok(changed);
            }
            match poll(&mut [PollFd::new(self, PollFlags::IN)], None) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    pub fn changed(&self) -> Vec<PathBuf> {
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.descriptor, &mut buffer);
        let mut changed = Vec::new();
        while let Ok(event) = reader.next() {
            let (Some(folder), Some(name)) = (self.folders.get(&event.wd()), event.file_name())
            else {
                continue;
            };
            let created = event.events().contains(ReadFlags::CREATE);
            let path = folder.join(OsString::from_vec(name.to_bytes().to_vec()));
            if created && !path.is_symlink() {
                continue;
            }
            for (seen, file) in &self.files {
                if *seen == path && !changed.contains(file) {
                    changed.push(file.clone());
                }
            }
        }
        changed
    }
}

impl AsFd for Watch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.descriptor.as_fd()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_a_missing_folder_is_watched() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("new/a.toml");
        let watch = Watch::new(std::slice::from_ref(&file)).unwrap();
        crate::files::replace(&file, "x").unwrap();
        assert_eq!(watch.wait().unwrap(), [file]);
    }

    #[test]
    fn changes_are_seen_also_behind_links() {
        let folder = tempfile::tempdir().unwrap();
        let real = tempfile::tempdir().unwrap();
        let plain = folder.path().join("a.toml");
        let link = folder.path().join("b.toml");
        std::fs::write(real.path().join("b.toml"), "").unwrap();
        std::os::unix::fs::symlink(real.path().join("b.toml"), &link).unwrap();
        let watch = Watch::new(&[plain.clone(), link.clone()]).unwrap();
        assert!(watch.changed().is_empty());
        std::fs::write(folder.path().join("other"), "x").unwrap();
        assert!(watch.changed().is_empty());
        crate::files::replace(&plain, "x").unwrap();
        assert_eq!(watch.changed(), [plain]);
        crate::files::replace(&link, "x").unwrap();
        assert_eq!(watch.changed(), [link]);
    }
}
