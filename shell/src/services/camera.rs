use super::{Event, Tell, followed};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use std::collections::BTreeSet;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::unix::AsyncFd;

const FOLDER: &str = "/dev";
const PREFIX: &str = "video";
const SETTLED: Duration = Duration::from_millis(400);
const AGAIN: Duration = Duration::from_secs(4);

fn cameras(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut cameras: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX))
        .map(|entry| entry.path())
        .collect();
    cameras.sort();
    cameras
}

fn users(processes: &Path, cameras: &[PathBuf]) -> Vec<String> {
    let mut names = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(processes) else {
        return Vec::new();
    };
    for process in entries.flatten() {
        let is_number = |name: &str| name.bytes().all(|letter| letter.is_ascii_digit());
        if !is_number(&process.file_name().to_string_lossy()) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(process.path().join("fd")) else {
            continue;
        };
        let is_user = files.flatten().any(|file| {
            std::fs::read_link(file.path()).is_ok_and(|target| cameras.contains(&target))
        });
        if is_user {
            let name = std::fs::read_to_string(process.path().join("comm")).unwrap_or_default();
            names.insert(name.trim().to_owned());
        }
    }
    names.into_iter().collect()
}

fn watched(folder: &Path, cameras: &[PathBuf]) -> io::Result<OwnedFd> {
    let changes = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
    inotify::add_watch(&changes, folder, WatchFlags::CREATE | WatchFlags::DELETE)?;
    for camera in cameras {
        let kinds = WatchFlags::OPEN | WatchFlags::CLOSE;
        let _ = inotify::add_watch(&changes, camera, kinds);
    }
    Ok(changes)
}

async fn changed(changes: &AsyncFd<OwnedFd>) -> io::Result<()> {
    let mut buffer = [0; 4096];
    loop {
        let mut ready = changes.readable().await?;
        let read = ready
            .try_io(|file| rustix::io::read(file.get_ref(), &mut buffer).map_err(io::Error::from));
        match read {
            Ok(read) => return read.map(|_| ()),
            Err(_) => continue,
        }
    }
}

async fn follow(tell: &Tell, folder: &Path) -> io::Result<()> {
    let mut last = Vec::new();
    loop {
        let known = cameras(folder);
        let changes = followed(watched(folder, &known)?)?;
        while cameras(folder) == known {
            let used = if known.is_empty() {
                Vec::new()
            } else {
                let known = known.clone();
                tokio::task::spawn_blocking(move || users(Path::new("/proc"), &known))
                    .await
                    .unwrap_or_default()
            };
            if used != last {
                tell.tell(Event::Camera(used.clone()));
                last = used;
            }
            if last.is_empty() {
                changed(&changes).await?;
            } else {
                let _ = tokio::time::timeout(AGAIN, changed(&changes)).await;
            }
            tokio::time::sleep(SETTLED).await;
        }
    }
}

pub async fn run(tell: Tell) {
    if let Err(error) = follow(&tell, Path::new(FOLDER)).await {
        eprintln!("zestshell: cameras: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn the_programs_that_have_a_camera_open_are_found() {
        let folder = tempfile::tempdir().unwrap();
        let camera = folder.path().join("video0");
        std::fs::write(&camera, "").unwrap();
        std::fs::write(folder.path().join("tty0"), "").unwrap();
        assert_eq!(cameras(folder.path()), std::slice::from_ref(&camera));
        let processes = tempfile::tempdir().unwrap();
        for (number, name, target) in [
            ("12", "obs\n", camera.as_path()),
            ("13", "obs\n", camera.as_path()),
            ("14", "sh\n", Path::new("/dev/null")),
            ("self", "no\n", camera.as_path()),
        ] {
            let process = processes.path().join(number);
            std::fs::create_dir_all(process.join("fd")).unwrap();
            std::fs::write(process.join("comm"), name).unwrap();
            symlink(target, process.join("fd/3")).unwrap();
        }
        assert_eq!(users(processes.path(), &[camera]), ["obs"]);
        assert!(users(processes.path(), &[]).is_empty());
    }
}
