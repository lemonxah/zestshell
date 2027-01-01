use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

const STAND_IN: &str = "#!/bin/bash
exec -a zestwall cat <> \"$(dirname \"$0\")/pipe\"
";

struct Desk {
    folder: tempfile::TempDir,
    display: String,
}

impl Desk {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let place = |name: &str| folder.path().join(name);
        std::fs::copy(env!("CARGO_BIN_EXE_zestshell"), place("zsctl")).unwrap();
        std::fs::write(place("zestwall"), STAND_IN).unwrap();
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(place("zestwall"), runs).unwrap();
        let made = Command::new("mkfifo").arg(place("pipe")).status().unwrap();
        assert!(made.success());
        let own = folder.path().file_name().unwrap().to_string_lossy();
        let display = format!("stand-in-{own}");
        Self { folder, display }
    }

    fn path(&self) -> &Path {
        self.folder.path()
    }

    fn call(&self, words: &[&str]) -> Output {
        Command::new(self.path().join("zsctl"))
            .args(words)
            .env("WAYLAND_DISPLAY", &self.display)
            .env("XDG_RUNTIME_DIR", self.path())
            .env("HOME", self.path())
            .env_remove("HYPRLAND_INSTANCE_SIGNATURE")
            .output()
            .unwrap()
    }

    fn does(&self, words: &[&str]) -> String {
        let output = self.call(words);
        let problem = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{words:?}: {problem}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn process(&self) -> Option<String> {
        let status = self.does(&["status", "wallpaper"]);
        let (_, id) = status.trim().split_once("process ")?;
        assert!(!id.contains(','), "{status}");
        Some(id.to_owned())
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.call(&["stop", "wallpaper"]);
    }
}

#[test]
fn a_program_is_started_restarted_and_stopped() {
    let desk = Desk::new();
    assert_eq!(
        desk.does(&["status"]),
        "zestwall: not running\nzestshell: not running\n"
    );
    desk.does(&["start", "wallpaper"]);
    let first = desk.process().unwrap();
    desk.does(&["start", "wallpaper"]);
    assert_eq!(desk.process().as_ref(), Some(&first));
    desk.does(&["restart", "wallpaper"]);
    let second = desk.process().unwrap();
    assert_ne!(first, second);
    let frozen = Command::new("kill").args(["-STOP", &second]).status();
    assert!(frozen.unwrap().success());
    desk.does(&["restart", "wallpaper"]);
    let third = desk.process().unwrap();
    assert_ne!(second, third);
    desk.does(&["stop"]);
    assert_eq!(desk.process(), None);
}

#[test]
fn zsctl_without_a_command_shows_the_help() {
    let desk = Desk::new();
    assert!(desk.does(&[]).contains("zsctl <command>"));
    let wrong = desk.call(&["restart", "bar"]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("bar is not known"));
}
