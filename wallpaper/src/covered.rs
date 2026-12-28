use serde::Deserialize;
use std::collections::BTreeSet;
use std::io;
use std::os::unix::net::UnixStream;
use zestshell_common::hyprland::{self, Lines};

const REAL_FULLSCREEN: u8 = 2;
const NEARLY: i32 = 2;
const GAME_LAUNCHERS: [&str; 4] = [
    "SteamAppId",
    "SteamGameId",
    "LUTRIS_GAME_UUID",
    "HEROIC_APP_NAME",
];

#[derive(Deserialize)]
struct Workspace {
    id: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Monitor {
    name: String,
    active_workspace: Workspace,
    x: i32,
    y: i32,
    width: f64,
    height: f64,
    scale: f64,
    transform: u8,
}

impl Monitor {
    fn size(&self) -> [i32; 2] {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        let [wide, high] = [self.width, self.height].map(|side| (side / scale).round() as i32);
        if self.transform % 2 == 1 {
            [high, wide]
        } else {
            [wide, high]
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    workspace: Workspace,
    #[serde(default)]
    fullscreen: u8,
    #[serde(default)]
    class: String,
    #[serde(default)]
    initial_class: String,
    #[serde(default)]
    content_type: String,
    #[serde(default)]
    pid: i32,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
}

impl Window {
    fn is_game(&self, is_launched_as_game: impl Fn(i32) -> bool) -> bool {
        self.content_type == "game"
            || [&self.class, &self.initial_class].iter().any(|class| {
                let class = class.to_ascii_lowercase();
                class == "gamescope" || class.starts_with("steam_app_") || class.ends_with(".exe")
            })
            || is_launched_as_game(self.pid)
    }

    fn fills(&self, monitor: &Monitor) -> bool {
        let size = monitor.size();
        let starts = [monitor.x, monitor.y];
        (0..2).all(|side| {
            self.at[side] <= starts[side] + NEARLY
                && self.at[side] + self.size[side] >= starts[side] + size[side] - NEARLY
        })
    }
}

fn is_launched_as_game(pid: i32) -> bool {
    pid > 0
        && std::fs::read(format!("/proc/{pid}/environ"))
            .is_ok_and(|environment| names_a_game(&environment))
}

fn names_a_game(environment: &[u8]) -> bool {
    environment
        .split(|byte| *byte == 0)
        .filter_map(|entry| std::str::from_utf8(entry).ok()?.split_once('='))
        .any(|(name, value)| GAME_LAUNCHERS.contains(&name) && !value.is_empty() && value != "0")
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub covered: BTreeSet<String>,
    pub has_game: bool,
    pub has_fullscreen_game: bool,
}

impl Seen {
    fn new(
        windows: &[Window],
        monitors: &[Monitor],
        is_launched_as_game: impl Fn(i32) -> bool,
    ) -> Self {
        let mut seen = Self::default();
        for monitor in monitors {
            for window in windows {
                if window.workspace.id != monitor.active_workspace.id {
                    continue;
                }
                let is_game = window.is_game(&is_launched_as_game);
                let is_full = window.fullscreen >= REAL_FULLSCREEN;
                seen.has_game |= is_game;
                if is_full || (is_game && window.fills(monitor)) {
                    seen.covered.insert(monitor.name.clone());
                    seen.has_fullscreen_game |= is_game;
                }
            }
        }
        seen
    }

    pub fn now() -> io::Result<Self> {
        let windows: Vec<Window> = hyprland::read("clients")?;
        let monitors: Vec<Monitor> = hyprland::read("monitors")?;
        Ok(Self::new(&windows, &monitors, is_launched_as_game))
    }
}

pub struct Covered {
    pub stream: UnixStream,
    lines: Lines,
}

impl Covered {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            stream: hyprland::events()?,
            lines: Lines::default(),
        })
    }

    pub fn changed(&mut self) -> io::Result<bool> {
        let events = self.lines.read(&mut self.stream)?;
        Ok(events.iter().any(|(name, _)| {
            matches!(
                name.as_str(),
                "fullscreen"
                    | "workspacev2"
                    | "openwindow"
                    | "closewindow"
                    | "movewindowv2"
                    | "moveworkspacev2"
                    | "activewindowv2"
                    | "changefloatingmode"
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const GAME: i32 = 7;

    fn see(windows: &Value) -> Seen {
        let monitor = |name: &str, x: i32, workspace: i64, transform: u8| {
            json!({
                "name": name, "x": x, "y": 0, "width": 2560, "height": 1440, "scale": 2.0,
                "transform": transform, "activeWorkspace": { "id": workspace },
            })
        };
        let monitors = json!([monitor("A", 0, 1, 0), monitor("B", 1280, 2, 1)]);
        let windows: Vec<Window> = serde_json::from_value(windows.clone()).unwrap();
        let monitors: Vec<Monitor> = serde_json::from_value(monitors).unwrap();
        Seen::new(&windows, &monitors, |pid| pid == GAME)
    }

    fn window(workspace: i64, changes: &Value) -> Value {
        let mut window = json!({
            "workspace": { "id": workspace }, "fullscreen": 0, "class": "a", "initialClass": "a",
            "contentType": "none", "pid": 1, "at": [100, 100], "size": [300, 200],
        });
        for (name, value) in changes.as_object().unwrap() {
            window[name] = value.clone();
        }
        window
    }

    #[test]
    fn a_fullscreen_window_covers_its_monitor_and_is_no_game() {
        let seen = see(&json!([window(1, &json!({ "fullscreen": 2 }))]));
        assert_eq!(seen.covered, BTreeSet::from(["A".to_owned()]));
        assert!(!seen.has_game && !seen.has_fullscreen_game);
        let maximized = see(&json!([window(1, &json!({ "fullscreen": 1 }))]));
        assert_eq!(maximized, Seen::default());
        let elsewhere = see(&json!([window(3, &json!({ "fullscreen": 2 }))]));
        assert_eq!(elsewhere, Seen::default());
    }

    #[test]
    fn games_are_known_by_class_content_and_launcher() {
        for game in [
            json!({ "class": "steam_app_570" }),
            json!({ "class": "", "initialClass": "Gamescope" }),
            json!({ "class": "witcher3.exe" }),
            json!({ "contentType": "game" }),
            json!({ "pid": GAME }),
        ] {
            let mut game = window(2, &game);
            let small = see(&json!([game]));
            assert!(small.has_game && !small.has_fullscreen_game, "{game}");
            assert!(small.covered.is_empty(), "{game}");
            game["fullscreen"] = json!(2);
            let full = see(&json!([game]));
            assert!(full.has_fullscreen_game, "{game}");
            assert_eq!(full.covered, BTreeSet::from(["B".to_owned()]), "{game}");
        }
        let steam = see(&json!([window(
            1,
            &json!({ "class": "steam", "fullscreen": 2 })
        )]));
        assert!(!steam.has_game);
    }

    #[test]
    fn a_game_without_borders_is_fullscreen() {
        let filling = |workspace, at: [i32; 2], size: [i32; 2], pid: i32| {
            see(&json!([window(
                workspace,
                &json!({ "at": at, "size": size, "pid": pid })
            )]))
        };
        assert!(filling(1, [0, 0], [1280, 720], GAME).has_fullscreen_game);
        assert!(filling(2, [1280, 0], [720, 1280], GAME).has_fullscreen_game);
        assert!(!filling(1, [0, 30], [1280, 690], GAME).has_fullscreen_game);
        assert_eq!(filling(1, [0, 0], [1280, 720], 1), Seen::default());
    }

    #[test]
    fn launchers_are_known_by_the_environment() {
        assert!(names_a_game(b"HOME=/root\0SteamAppId=570\0"));
        assert!(names_a_game(b"LUTRIS_GAME_UUID=a-b"));
        for other in [
            &b""[..],
            b"SteamAppId=0\0",
            b"SteamAppId=\0A=\xff\0",
            b"MySteamAppId=5",
        ] {
            assert!(!names_a_game(other));
        }
    }
}
