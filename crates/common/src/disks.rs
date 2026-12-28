use std::path::{Path, PathBuf};

const REMOTE: [&str; 8] = [
    "9p",
    "cifs",
    "fuse.rclone",
    "fuse.sshfs",
    "nfs",
    "nfs4",
    "smb3",
    "virtiofs",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mounted {
    pub folder: PathBuf,
    pub source: String,
    pub is_local: bool,
}

fn unescaped(text: &str) -> String {
    let mut parts = text.split('\\');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let code = part
            .get(..3)
            .and_then(|code| u8::from_str_radix(code, 8).ok());
        match code {
            Some(code) => {
                plain.push(char::from(code));
                plain.push_str(&part[3..]);
            }
            None => {
                plain.push('\\');
                plain.push_str(part);
            }
        }
    }
    plain
}

fn read(text: &str) -> Vec<Mounted> {
    let mut disks: Vec<Mounted> = Vec::new();
    for line in text.lines() {
        let Some((place, about)) = line.split_once(" - ") else {
            continue;
        };
        let mut about = about.split(' ');
        let (Some(folder), Some(kind), Some(source)) =
            (place.split(' ').nth(4), about.next(), about.next())
        else {
            continue;
        };
        let is_device = source.starts_with("/dev/") && !source.starts_with("/dev/loop");
        let is_local = kind == "zfs" || (is_device && kind != "squashfs");
        if !is_local && !REMOTE.contains(&kind) {
            continue;
        }
        let disk = Mounted {
            folder: unescaped(folder).into(),
            source: unescaped(source),
            is_local,
        };
        let depth = |folder: &Path| folder.components().count();
        match disks.iter_mut().find(|known| known.source == disk.source) {
            Some(known) if depth(&disk.folder) < depth(&known.folder) => *known = disk,
            Some(_) => {}
            None => disks.push(disk),
        }
    }
    disks.sort_by(|one, other| one.folder.cmp(&other.folder));
    disks
}

pub fn mounted() -> Vec<Mounted> {
    let text = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    read(&String::from_utf8_lossy(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_disk_is_listed_once() {
        let text = "\
22 1 0:21 / /proc rw - proc proc rw
23 1 259:2 / / rw,noatime shared:1 - ext4 /dev/nvme1n1p2 rw
24 23 0:30 /@home /home/a/My\\040Files rw - btrfs /dev/sdb1 rw
25 23 0:31 /@log /data rw shared:3 master:1 - btrfs /dev/sdb1 rw
26 23 7:0 / /snap/x rw - squashfs /dev/loop0 ro
27 23 0:40 / /mnt/nas rw - nfs4 nas:/files rw
28 23 0:41 / /var/lib/docker/overlay2/x rw - overlay overlay rw
29 23 0:42 / /run tmpfs
30 23 8:1 / /media/USB\\040Stick rw - vfat /dev/sda1 rw
";
        let disks = read(text);
        let folders: Vec<_> = disks
            .iter()
            .map(|disk| disk.folder.to_str().unwrap())
            .collect();
        assert_eq!(folders, ["/", "/data", "/media/USB Stick", "/mnt/nas"]);
        let local: Vec<_> = disks.iter().map(|disk| disk.is_local).collect();
        assert_eq!(local, [true, true, true, false]);
    }

    #[test]
    fn letters_are_unescaped() {
        assert_eq!(unescaped("/a\\040b\\134c"), "/a b\\c");
        assert_eq!(unescaped("/a\\9"), "/a\\9");
    }
}
