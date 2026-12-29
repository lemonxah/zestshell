use crate::config;
use std::path::{Path, PathBuf};
use zestshell_common::files;
use zestshell_ui::Icon;

const KNOWN: [&str; 6] = [
    "k10temp",
    "zenpower",
    "coretemp",
    "cpu_thermal",
    "cpu-thermal",
    "acpitz",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    pub path: String,
    pub free: u64,
    pub total: u64,
}

impl Disk {
    pub fn icon(&self) -> Icon {
        let path = files::expand(&self.path);
        if path == files::home() || path == Path::new("/home") {
            Icon::House
        } else {
            Icon::HardDrive
        }
    }

    pub fn used(&self) -> f32 {
        1.0 - self.free as f32 / self.total.max(1) as f32
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct System {
    pub cpu: f32,
    pub memory: u64,
    pub memory_total: u64,
    pub temperature: Option<f32>,
    pub disks: Vec<Disk>,
}

#[derive(Default)]
pub struct Reader {
    last: Option<(u64, u64)>,
    sensor: Option<PathBuf>,
    looked: bool,
}

fn times(text: &str) -> Option<(u64, u64)> {
    let numbers: Vec<u64> = text
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .filter_map(|number| number.parse().ok())
        .collect();
    let idle = numbers.get(3)? + numbers.get(4)?;
    Some((idle, numbers.iter().sum()))
}

fn memory(text: &str) -> Option<(u64, u64)> {
    let find = |name: &str| -> Option<u64> {
        let line = text.lines().find_map(|line| line.strip_prefix(name))?;
        let number: u64 = line.split_whitespace().next()?.parse().ok()?;
        Some(number << 10)
    };
    let total = find("MemTotal:")?;
    Some((total - find("MemAvailable:")?.min(total), total))
}

fn sensor(root: &Path) -> Option<PathBuf> {
    let mut found: Vec<(usize, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = std::fs::read_to_string(entry.path().join("name")).ok()?;
            let rank = KNOWN.iter().position(|known| *known == name.trim())?;
            let input = entry.path().join("temp1_input");
            input.exists().then_some((rank, input))
        })
        .collect();
    found.sort();
    found.into_iter().next().map(|(_, path)| path)
}

pub fn disk(path: &str) -> Option<Disk> {
    let usage = rustix::fs::statvfs(files::expand(path)).ok()?;
    let part = usage.f_frsize;
    Some(Disk {
        path: path.to_owned(),
        free: usage.f_bavail * part,
        total: (usage.f_blocks - usage.f_bfree + usage.f_bavail) * part,
    })
}

fn end(path: &Path, depth: usize) -> PathBuf {
    let parts: Vec<_> = path.components().collect();
    parts[parts.len().saturating_sub(depth)..].iter().collect()
}

pub fn names(disks: &[Disk]) -> Vec<String> {
    let paths: Vec<PathBuf> = disks.iter().map(|disk| files::expand(&disk.path)).collect();
    let name = |path: &PathBuf| {
        let is_free = |name: &PathBuf| {
            let mut others = paths.iter().filter(|other| *other != path);
            !others.any(|other| other.ends_with(name))
        };
        let mut ends = (1..=path.components().count()).map(|depth| end(path, depth));
        let name = ends.find(is_free).unwrap_or_else(|| path.clone());
        name.display().to_string()
    };
    paths.iter().map(name).collect()
}

impl Reader {
    pub fn read(&mut self, config: &config::System) -> System {
        let mut system = System::default();
        if let Some((idle, total)) = std::fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|text| times(&text))
        {
            if let Some((old_idle, old_total)) = self.last {
                let passed = total.saturating_sub(old_total).max(1) as f32;
                system.cpu = 1.0 - idle.saturating_sub(old_idle) as f32 / passed;
            }
            self.last = Some((idle, total));
        }
        if let Some((used, total)) = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| memory(&text))
        {
            system.memory = used;
            system.memory_total = total;
        }
        if !std::mem::replace(&mut self.looked, true) {
            self.sensor = config
                .temperature
                .as_ref()
                .map(PathBuf::from)
                .or_else(|| sensor(Path::new("/sys/class/hwmon")));
        }
        system.temperature = self
            .sensor
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| text.trim().parse::<f32>().ok())
            .map(|temperature| (temperature / 1000.0).round());
        system.disks = config.disks.iter().filter_map(|path| disk(path)).collect();
        system.cpu = (system.cpu * 100.0).round() / 100.0;
        system.memory = system.memory >> 26 << 26;
        system
    }

    pub fn forget(&mut self) {
        self.looked = false;
    }
}

pub fn amount(bytes: u64) -> String {
    let gibibytes = bytes as f64 / f64::from(1 << 30);
    if gibibytes >= 1000.0 {
        format!("{:.1}T", gibibytes / 1024.0)
    } else if gibibytes >= 10.0 {
        format!("{gibibytes:.0}G")
    } else {
        format!("{gibibytes:.1}G")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_has_its_own_icon() {
        let home = disk("~").unwrap();
        let named = disk(files::home().to_str().unwrap()).unwrap();
        assert_eq!((home.total, home.icon()), (named.total, Icon::House));
        assert_eq!(named.icon(), Icon::House);
        assert_eq!(disk("/").unwrap().icon(), Icon::HardDrive);
        assert_eq!(disk("/no/such/folder"), None);
    }

    #[test]
    fn a_disk_is_named_by_the_end_of_its_path() {
        let named = |paths: &[&str]| {
            let disk = |path: &&str| Disk {
                path: (*path).to_owned(),
                free: 1,
                total: 2,
            };
            names(&paths.iter().map(disk).collect::<Vec<_>>())
        };
        assert_eq!(
            named(&["/", "/home/a/games", "/home/a/storage"]),
            ["/", "games", "storage"]
        );
        assert_eq!(named(&["/one/data", "/two/data"]), ["one/data", "two/data"]);
        assert_eq!(named(&["/data", "/mnt/data"]), ["/data", "mnt/data"]);
        assert_eq!(named(&["/data", "/data/"]), ["data", "data"]);
        let home = files::home();
        let last = home.file_name().unwrap().to_str().unwrap();
        assert_eq!(named(&["~"]), [last]);
    }

    #[test]
    fn the_kernel_files_are_read() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3\n";
        assert_eq!(times(stat), Some((850, 1000)));
        let text = "MemTotal:       1000 kB\nMemFree: 1 kB\nMemAvailable:    400 kB\n";
        assert_eq!(memory(text), Some((600 << 10, 1000 << 10)));
        assert_eq!(memory(""), None);
    }

    #[test]
    fn the_sensor_of_the_processor_is_preferred() {
        let folder = tempfile::tempdir().unwrap();
        for (name, kind) in [
            ("hwmon0", "nvme"),
            ("hwmon1", "acpitz"),
            ("hwmon2", "k10temp"),
        ] {
            let place = folder.path().join(name);
            std::fs::create_dir(&place).unwrap();
            std::fs::write(place.join("name"), format!("{kind}\n")).unwrap();
            std::fs::write(place.join("temp1_input"), "50000\n").unwrap();
        }
        assert_eq!(
            sensor(folder.path()),
            Some(folder.path().join("hwmon2/temp1_input"))
        );
    }

    #[test]
    fn amounts_are_short() {
        assert_eq!(amount(3 << 29), "1.5G");
        assert_eq!(amount(50 << 30), "50G");
        assert_eq!(amount(2048 << 30), "2.0T");
    }
}
