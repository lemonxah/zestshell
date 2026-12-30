use crate::files;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(2);
const FULLSCREEN: i32 = 2;
const FOCUS_FOLLOWS_MOUSE: &str = "windows.focus-follows-mouse";
const OWN: [&str; 3] = ["zestshell", "wayvr", "wlx-overlay"];
pub const TIME_TO_FADE: Duration = Duration::from_millis(200);

fn connect(runtime: &Path, display: &str) -> io::Result<UnixStream> {
    let name = Path::new(display).file_name().unwrap_or_default();
    let mut name = name.to_owned();
    name.push(".sock");
    UnixStream::connect(runtime.join("zestwm").join(name))
}

fn own() -> io::Result<UnixStream> {
    let display = std::env::var("WAYLAND_DISPLAY")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "there is no Wayland session"))?;
    connect(&files::runtime(), &display)
}

fn ask(mut stream: UnixStream, words: &[&str]) -> io::Result<Value> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    writeln!(stream, "{}", json!(words))?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let mut answer: Value = serde_json::from_str(&line)?;
    match answer["error"].as_str() {
        Some(error) => Err(io::Error::other(error.to_owned())),
        None => Ok(answer["ok"].take()),
    }
}

pub fn is_there() -> bool {
    own().is_ok()
}

pub fn version() -> Option<String> {
    let answer = ask(own().ok()?, &["version"]).ok()?;
    answer["version"].as_str().map(str::to_owned)
}

fn asked(words: &[&str]) -> io::Result<Value> {
    ask(own()?, words)
}

pub fn events() -> io::Result<UnixStream> {
    let mut stream = own()?;
    writeln!(stream, "{}", json!(["events"]))?;
    stream.set_nonblocking(true)?;
    Ok(stream)
}

fn address(id: &Value) -> String {
    id.as_u64()
        .map_or_else(String::new, |id| format!("0x{id:x}"))
}

fn space(id: &Value) -> Value {
    json!({"id": id, "name": id.to_string()})
}

fn all(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn window(window: &Value, monitors: &Value) -> Value {
    let number = |name: &str| window[name].as_i64().unwrap_or_default();
    let is_full = window["fullscreen"] == true;
    json!({
        "address": address(&window["id"]),
        "class": window["class"],
        "initialClass": window["class"],
        "title": window["title"],
        "pid": window["pid"].as_i64().unwrap_or(-1),
        "at": [number("x"), number("y")],
        "size": [number("width"), number("height")],
        "monitor": all(monitors).position(|monitor| monitor["name"] == window["monitor"]),
        "workspace": space(&window["workspace"]),
        "floating": window["floating"],
        "fullscreen": if is_full { FULLSCREEN } else { 0 },
        "xwayland": window["x11"],
        "focusHistoryID": number("recent"),
        "aside": window["aside"] == true,
        "from": number("from"),
        "visible": window["visible"] == true,
        "identifier": window["identifier"],
    })
}

fn monitor((id, monitor): (usize, &Value)) -> Value {
    json!({
        "id": id,
        "name": monitor["name"],
        "make": monitor["make"],
        "model": monitor["model"],
        "x": monitor["x"],
        "y": monitor["y"],
        "width": monitor["width"],
        "height": monitor["height"],
        "refreshRate": monitor["refresh"],
        "scale": monitor["scale"],
        "transform": monitor["rotation"].as_i64().unwrap_or_default() / 90,
        "activeWorkspace": space(&monitor["workspace"]),
        "focused": monitor["focused"],
        "colorManagementPreset": if monitor["hdr"] == true { "hdr" } else { "srgb" },
    })
}

fn workspace(workspace: &Value, windows: &Value) -> Value {
    let last = &workspace["last"];
    let title = all(windows)
        .find(|window| window["id"] == *last && !last.is_null())
        .map_or("", |window| window["title"].as_str().unwrap_or_default());
    json!({
        "id": workspace["id"],
        "name": workspace["id"].to_string(),
        "monitor": workspace["monitor"],
        "windows": workspace["windows"],
        "aside": workspace["aside"].as_u64().unwrap_or_default(),
        "lastwindow": address(last),
        "lastwindowtitle": title,
        "mode": workspace["mode"],
        "layout": workspace["layout"],
    })
}

fn rules(monitors: &Value) -> Value {
    all(monitors)
        .flat_map(|monitor| {
            all(&monitor["workspaces"]).map(|number| {
                json!({
                    "workspaceString": number.to_string(),
                    "monitor": monitor["name"],
                    "persistent": true,
                })
            })
        })
        .collect()
}

fn follow_mouse(option: &Value) -> Value {
    json!({"int": if option["value"] == false { 2 } else { 1 }})
}

pub fn set_click_to_focus(click: bool) -> io::Result<()> {
    let mode = if click { "click" } else { "pointer" };
    let follows = (!click).to_string();
    asked(&["dispatch", "focus-mode", mode])
        .or_else(|_| asked(&["keyword", FOCUS_FOLLOWS_MOUSE, &follows]))
        .map(|_| ())
}

pub fn set_layout(name: &str, workspace: i64) -> io::Result<()> {
    asked(&["dispatch", "layout", name, &workspace.to_string()]).map(|_| ())
}

pub fn set_mode(name: &str, workspace: i64) -> io::Result<()> {
    asked(&["dispatch", "mode", name, &workspace.to_string()]).map(|_| ())
}

pub fn read(what: &str) -> io::Result<Value> {
    match what {
        "monitors" => {
            let monitors = asked(&["monitors"])?;
            Ok(all(&monitors).enumerate().map(monitor).collect())
        }
        "workspaces" => {
            let (known, windows) = (asked(&["workspaces"])?, asked(&["clients"])?);
            Ok(all(&known).map(|one| workspace(one, &windows)).collect())
        }
        "workspacerules" => Ok(rules(&asked(&["monitors"])?)),
        "clients" => {
            let (windows, monitors) = (asked(&["clients"])?, asked(&["monitors"])?);
            Ok(all(&windows).map(|one| window(one, &monitors)).collect())
        }
        "activewindow" => {
            let (windows, monitors) = (asked(&["clients"])?, asked(&["monitors"])?);
            let focused = all(&windows).find(|one| one["focused"] == true);
            Ok(focused.map_or_else(|| json!({}), |one| window(one, &monitors)))
        }
        "locked" => asked(&["locked"]),
        "captures" => {
            let captures = asked(&["captures"])?;
            let names = all(&captures).filter_map(|capture| capture["pid"].as_u64());
            let names: Vec<String> = names.map(program).collect();
            Ok(json!(
                all(&captures).count() - names.iter().filter(|name| is_own(name)).count()
            ))
        }
        "getoption input:follow_mouse" => {
            Ok(follow_mouse(&asked(&["getoption", FOCUS_FOLLOWS_MOUSE])?))
        }
        _ => Err(unknown(what)),
    }
}

fn program(pid: u64) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default()
}

fn is_own(name: &str) -> bool {
    OWN.iter().any(|own| name.contains(own))
}

fn unknown(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!("zestwm does not know {what}"),
    )
}

fn words(what: &str) -> Option<Vec<String>> {
    let (name, rest) = what.split_once(' ').unwrap_or((what, ""));
    let id = |text: &str| {
        let digits = text.strip_prefix("address:")?.trim_start_matches("0x");
        u64::from_str_radix(digits, 16)
            .ok()
            .map(|id| id.to_string())
    };
    let words = match name {
        "workspace" => vec!["workspace".into(), rest.into()],
        "movetoworkspace" => vec!["move-to-workspace".into(), rest.into()],
        "movetoworkspacesilent" => {
            let (number, window) = rest.split_once(',')?;
            vec!["move-to-workspace".into(), number.into(), id(window)?]
        }
        "focuswindow" => vec!["focus".into(), id(rest)?],
        "closewindow" => vec!["close".into(), id(rest)?],
        "putaside" => vec!["put-aside".into(), id(rest)?],
        "focusmonitor" => vec!["focus-monitor".into(), rest.into()],
        "dpms" => vec!["screens".into(), rest.into()],
        "exec" => vec!["exec".into(), rest.into()],
        "exit" => vec!["exit".into()],
        _ => return None,
    };
    Some(words)
}

pub fn dispatch(what: &str) -> io::Result<()> {
    let words = words(what).ok_or_else(|| unknown(what))?;
    let all: Vec<&str> = std::iter::once("dispatch")
        .chain(words.iter().map(String::as_str))
        .collect();
    asked(&all).map(|_| ())
}

pub fn heard(line: &str) -> Vec<(String, String)> {
    let Ok(event) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let window = &event["window"];
    let id = address(&window["id"]);
    let id = id.trim_start_matches("0x");
    let one = |name: &str, data: &str| (name.to_owned(), data.to_owned());
    match event["event"].as_str() {
        Some("monitors") => vec![one("monitoraddedv2", ""), one("workspacev2", "")],
        Some("opened") => vec![one("openwindow", id)],
        Some("closed") => vec![one("closewindow", id)],
        Some("changed") => {
            let title = window["title"].as_str().unwrap_or_default();
            let has = |names: &[&str]| {
                all(&event["changes"]).any(|name| names.iter().any(|known| name == known))
            };
            let mut events = Vec::new();
            if has(&["title"]) {
                events.push(one("windowtitlev2", &format!("{id},{title}")));
            }
            if has(&["focused"]) {
                events.push(one("activewindowv2", id));
            }
            if has(&["workspace", "monitor"]) {
                events.push(one("movewindowv2", id));
            }
            if has(&["fullscreen"]) {
                events.push(one("fullscreen", id));
            }
            if has(&["floating"]) {
                events.push(one("changefloatingmode", id));
            }
            events
        }
        Some("capture-started" | "capture-stopped") => vec![one("captures", "")],
        Some("reloaded") => vec![one("configreloaded", "")],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn only_the_session_of_the_own_display_counts() {
        let runtime = tempfile::tempdir().unwrap();
        let folder = runtime.path().join("zestwm");
        std::fs::create_dir(&folder).unwrap();
        let listener = UnixListener::bind(folder.join("wayland-2.sock")).unwrap();
        assert!(connect(runtime.path(), "wayland-2").is_ok());
        assert!(connect(runtime.path(), "/run/user/1/wayland-2").is_ok());
        assert!(connect(runtime.path(), "wayland-1").is_err());
        drop(listener);
        assert!(connect(runtime.path(), "wayland-2").is_err());
    }

    #[test]
    fn answers_are_read() {
        for (answer, value) in [
            (
                r#"{"ok": {"version": "1.2"}}"#,
                Some(json!({"version": "1.2"})),
            ),
            (r#"{"ok": null}"#, Some(Value::Null)),
            (r#"{"error": "no"}"#, None),
            ("", None),
        ] {
            let (own, mut other) = UnixStream::pair().unwrap();
            let asked = std::thread::spawn(move || ask(own, &["version"]));
            let mut line = String::new();
            BufReader::new(&other).read_line(&mut line).unwrap();
            assert_eq!(line, "[\"version\"]\n");
            writeln!(other, "{answer}").unwrap();
            assert_eq!(asked.join().unwrap().ok(), value);
        }
    }
    #[test]
    fn windows_and_workspaces_are_told_like_hyprland_does() {
        let monitors = json!([
            {"name": "DP-2", "workspace": 4, "workspaces": [4, 5], "rotation": 90},
            {"name": "DP-3", "workspace": 1, "workspaces": [1], "rotation": 0, "hdr": true},
        ]);
        let windows = json!([{
            "id": 26, "class": "zestterm", "title": "one", "monitor": "DP-3", "workspace": 1,
            "x": 1920, "y": 0, "width": 800, "height": 600, "fullscreen": true, "pid": null,
            "identifier": "a1", "visible": true, "from": null,
        }]);
        let told = window(&windows[0], &monitors);
        assert_eq!(told["address"], "0x1a");
        assert_eq!(told["monitor"], 1);
        assert_eq!(told["workspace"], json!({"id": 1, "name": "1"}));
        assert_eq!(told["fullscreen"], 2);
        assert_eq!(told["pid"], -1);
        assert_eq!(told["identifier"], "a1");
        assert_eq!((&told["visible"], &told["from"]), (&json!(true), &json!(0)));
        let hidden = json!({"id": 27, "workspace": 0, "monitor": "DP-2", "aside": true, "from": 4});
        let hidden = window(&hidden, &monitors);
        assert_eq!(
            (&hidden["aside"], &hidden["from"]),
            (&json!(true), &json!(4))
        );
        let known = json!({
            "id": 1, "monitor": "DP-3", "windows": 1, "last": 26, "mode": "tiled",
            "layout": "main", "aside": 2,
        });
        let known = workspace(&known, &windows);
        assert_eq!(known["lastwindow"], "0x1a");
        assert_eq!(known["lastwindowtitle"], "one");
        assert_eq!(known["aside"], 2);
        assert_eq!(
            (&known["mode"], &known["layout"]),
            (&json!("tiled"), &json!("main"))
        );
        let empty = json!({"id": 4, "monitor": "DP-2", "windows": 0, "last": null});
        assert_eq!(workspace(&empty, &windows)["lastwindow"], "");
        assert_eq!(workspace(&empty, &windows)["aside"], 0);
        let known: Vec<Value> = all(&monitors).enumerate().map(monitor).collect();
        assert_eq!(known[0]["transform"], 1);
        assert_eq!(known[0]["colorManagementPreset"], "srgb");
        assert_eq!(known[1]["colorManagementPreset"], "hdr");
        assert_eq!(rules(&monitors).as_array().map(Vec::len), Some(3));
    }

    #[test]
    fn the_focus_mode_is_told_like_hyprland_does() {
        let told = |value: Value| follow_mouse(&json!({"id": FOCUS_FOLLOWS_MOUSE, "value": value}));
        assert_eq!(told(json!(true)), json!({"int": 1}));
        assert_eq!(told(json!(false)), json!({"int": 2}));
    }

    #[test]
    fn the_own_recorder_and_the_vr_overlay_do_not_share_the_screen() {
        for (name, is_known) in [
            ("zestshell\n", true),
            (".wayvr-wrapped\n", true),
            ("wlx-overlay-s\n", true),
            ("firefox\n", false),
            ("", false),
        ] {
            assert_eq!(is_own(name), is_known, "{name}");
        }
    }

    #[test]
    fn commands_for_hyprland_are_translated() {
        let said = |what: &str| words(what).map(|words| words.join(" "));
        assert_eq!(said("workspace 3").as_deref(), Some("workspace 3"));
        assert_eq!(
            said("movetoworkspacesilent 5,address:0x1a").as_deref(),
            Some("move-to-workspace 5 26")
        );
        assert_eq!(
            said("focuswindow address:0x1a").as_deref(),
            Some("focus 26")
        );
        assert_eq!(
            said("putaside address:0x1a").as_deref(),
            Some("put-aside 26")
        );
        assert_eq!(said("dpms off").as_deref(), Some("screens off"));
        assert_eq!(said("exec a b").as_deref(), Some("exec a b"));
        assert_eq!(said("hl.dsp.focus({ workspace = 3 })"), None);
    }

    #[test]
    fn only_what_changed_is_heard() {
        let names = |event: Value| -> Vec<String> {
            let events = heard(&event.to_string());
            events.into_iter().map(|(name, _)| name).collect()
        };
        let window = json!({"id": 26, "title": "a, b"});
        let changed = |changes: Value| {
            json!({"event": "changed", "window": window, "changes": changes}).to_string()
        };
        assert_eq!(
            heard(&changed(json!(["title"]))),
            [("windowtitlev2".to_owned(), "1a,a, b".to_owned())]
        );
        assert!(heard(&changed(json!(["x", "width"]))).is_empty());
        assert_eq!(
            names(json!({"event": "opened", "window": window})),
            ["openwindow"]
        );
        assert_eq!(
            names(json!({"event": "capture-started", "capture": {"id": 1}})),
            ["captures"]
        );
        assert!(names(json!({"ok": null})).is_empty());
        assert!(heard("nothing").is_empty());
    }
}
