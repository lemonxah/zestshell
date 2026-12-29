use super::still::Still;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zestshell_common::time::Time;
use zestshell_ui::Picture;

const SIDE: u32 = 96;
const MOST: u32 = 1000;

pub struct Job {
    pub still: Still,
    pub copies: bool,
    pub folder: Option<PathBuf>,
}

#[derive(Debug, Default)]
pub struct Done {
    pub picture: Option<Picture>,
    pub size: (u32, u32),
    pub is_copied: bool,
    pub file: Option<PathBuf>,
    pub problems: Vec<String>,
}

pub fn name(what: &str, time: &Time) -> String {
    format!("{what} {}", time.format("%Y-%m-%d %H.%M.%S"))
}

pub fn create(folder: &Path, name: &str, ending: &str) -> Result<(File, PathBuf), String> {
    let told = |error: io::Error| format!("{}: {error}", folder.display());
    std::fs::create_dir_all(folder).map_err(told)?;
    for number in 1..=MOST {
        let path = folder.join(match number {
            1 => format!("{name}.{ending}"),
            _ => format!("{name} ({number}).{ending}"),
        });
        match File::create_new(&path) {
            Ok(file) => return Ok((file, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(told(error)),
        }
    }
    Err(format!("{}: {name} is taken", folder.display()))
}

fn png(still: &Still) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    PngEncoder::new_with_quality(&mut data, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            &still.pixels,
            still.width,
            still.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(|error| error.to_string())?;
    Ok(data)
}

fn copy(data: &[u8]) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => "wl-copy of wl-clipboard is not installed".to_owned(),
            _ => format!("wl-copy: {error}"),
        })?;
    let written = child
        .stdin
        .take()
        .map_or(Ok(()), |mut to| to.write_all(data));
    let status = child.wait().map_err(|error| format!("wl-copy: {error}"))?;
    if status.success() && written.is_ok() {
        Ok(())
    } else {
        Err("wl-copy does not take the picture".into())
    }
}

fn save(data: &[u8], folder: &Path, time: &Time) -> Result<PathBuf, String> {
    let (mut file, path) = create(folder, &name("Screenshot", time), "png")?;
    match file.write_all(data).and_then(|()| file.sync_all()) {
        Ok(()) => Ok(path),
        Err(error) => {
            let _ = std::fs::remove_file(&path);
            Err(format!("{}: {error}", path.display()))
        }
    }
}

fn small(still: Still) -> Option<Picture> {
    let (width, height) = (still.width, still.height);
    let part = SIDE as f32 / width.max(height) as f32;
    let whole = RgbaImage::from_raw(width, height, still.pixels)?;
    if part >= 1.0 {
        return Picture::from_rgba(width, height, whole.into_raw());
    }
    let side = |side: u32| ((side as f32 * part).round() as u32).max(1);
    let small = image::imageops::thumbnail(&whole, side(width), side(height));
    Picture::from_rgba(small.width(), small.height(), small.into_raw())
}

pub fn deliver(job: Job) -> Done {
    let time = Time::now();
    let mut done = Done {
        size: (job.still.width, job.still.height),
        ..Done::default()
    };
    match png(&job.still) {
        Ok(data) => {
            if let Some(folder) = &job.folder {
                match save(&data, folder, &time) {
                    Ok(path) => done.file = Some(path),
                    Err(error) => done.problems.push(error),
                }
            }
            if job.copies {
                match copy(&data) {
                    Ok(()) => done.is_copied = true,
                    Err(error) => done.problems.push(error),
                }
            }
        }
        Err(error) => done.problems.push(error),
    }
    done.picture = small(job.still);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(width: u32, height: u32) -> Still {
        Still {
            width,
            height,
            pixels: (0..width * height)
                .flat_map(|at| [at as u8, 100, 200, 255])
                .collect(),
        }
    }

    #[test]
    fn names_have_the_date_and_the_time() {
        let name = name("Screenshot", &Time::at(1_798_500_000));
        let digits = |letter: char| if letter.is_ascii_digit() { '0' } else { letter };
        let shape: String = name.chars().map(digits).collect();
        assert_eq!(shape, "Screenshot 0000-00-00 00.00.00");
    }

    #[test]
    fn a_file_is_never_overwritten_and_its_folder_is_made() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("a/b");
        let time = Time::at(0);
        let first = save(b"one", &place, &time).unwrap();
        let second = save(b"two", &place, &time).unwrap();
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with(" (2).png"));
        assert_eq!(std::fs::read(&first).unwrap(), b"one");
        assert_eq!(std::fs::read(&second).unwrap(), b"two");
        assert!(save(b"x", &first, &time).is_err());
    }

    #[test]
    fn a_saved_picture_has_the_same_pixels() {
        let folder = tempfile::tempdir().unwrap();
        let done = deliver(Job {
            still: still(300, 150),
            copies: false,
            folder: Some(folder.path().into()),
        });
        assert!(done.problems.is_empty() && !done.is_copied);
        let read = image::open(done.file.unwrap()).unwrap().into_rgba8();
        assert_eq!(read.dimensions(), (300, 150));
        assert_eq!(read.into_raw(), still(300, 150).pixels);
        let picture = done.picture.unwrap();
        assert_eq!((picture.width(), picture.height()), (96, 48));
    }

    #[test]
    fn a_picture_that_cannot_be_saved_is_told() {
        let done = deliver(Job {
            still: still(2, 2),
            copies: false,
            folder: Some("/proc/nothing".into()),
        });
        assert_eq!((done.file, done.problems.len()), (None, 1));
    }
}
