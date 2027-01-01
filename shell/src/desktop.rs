use crate::config::Workspaces;
use crate::spaces::Rules;
use crate::tiling;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use zestshell_common::hyprland::{self, text};
use zestshell_common::{process, zestwm};

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Named {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Monitor {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub transform: u32,
    pub active_workspace: Named,
    pub special_workspace: Named,
    pub focused: bool,
    pub color_management_preset: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub monitor: String,
    pub windows: u32,
    pub aside: u32,
    #[serde(rename = "lastwindow")]
    pub last: String,
    #[serde(rename = "lastwindowtitle")]
    pub title: String,
    pub mode: String,
    pub layout: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Window {
    pub address: String,
    pub class: String,
    pub title: String,
    pub monitor: i64,
    pub workspace: Named,
    #[serde(rename = "aside")]
    pub is_aside: bool,
    #[serde(rename = "from")]
    pub came_from: i64,
    #[serde(rename = "visible")]
    pub is_visible: bool,
    #[serde(rename = "focusHistoryID")]
    pub age: i64,
    #[serde(deserialize_with = "fills")]
    pub fullscreen: bool,
}

impl Window {
    fn number(&self) -> u64 {
        let digits = self.address.trim_start_matches("0x");
        u64::from_str_radix(digits, 16).unwrap_or_default()
    }

    pub fn name(&self) -> &str {
        if self.title.is_empty() {
            &self.class
        } else {
            &self.title
        }
    }
}

const FULLSCREEN: u64 = 2;
const STACKED: &str = "stacked";

pub fn fills<'a, D: serde::Deserializer<'a>>(value: D) -> Result<bool, D::Error> {
    let value = serde_json::Value::deserialize(value)?;
    Ok(value.as_u64().is_some_and(|mode| mode & FULLSCREEN != 0) || value == true)
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Rule {
    workspace_string: String,
    monitor: String,
    persistent: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub id: i64,
    pub name: String,
    pub place: usize,
    pub is_active: bool,
    pub is_used: bool,
    pub is_urgent: bool,
    pub class: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Desktop {
    pub is_there: bool,
    pub monitors: Vec<Monitor>,
    pub workspaces: Vec<Workspace>,
    pub window: Window,
    pub windows: Vec<Window>,
    pub casts: u32,
    pub click_to_focus: bool,
    classes: BTreeMap<String, String>,
    rules: Rules,
    urgent: BTreeSet<i64>,
    full: BTreeSet<i64>,
    knows_full: bool,
    knows_casts: bool,
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub struct Changed {
    pub layout: bool,
    pub config: bool,
    pub monitors: bool,
    pub theme: bool,
}

impl Monitor {
    pub fn is_hdr(&self) -> bool {
        self.color_management_preset.starts_with("hdr")
    }

    pub fn room(&self) -> f32 {
        let side = if self.transform.is_multiple_of(2) {
            self.width
        } else {
            self.height
        };
        side as f32 / self.scale.max(0.1)
    }

    pub fn size(&self) -> (i32, i32) {
        let (width, height) = (self.width as i32, self.height as i32);
        if self.transform.is_multiple_of(2) {
            (width, height)
        } else {
            (height, width)
        }
    }
}

pub fn monitors() -> io::Result<Vec<Monitor>> {
    let mut monitors: Vec<Monitor> = hyprland::read("monitors")?;
    monitors.sort_by_key(|monitor| (monitor.x, monitor.y));
    Ok(monitors)
}

pub fn workspaces() -> io::Result<Vec<Workspace>> {
    let mut workspaces: Vec<Workspace> = hyprland::read("workspaces")?;
    workspaces.sort_by_key(|workspace| workspace.id);
    Ok(workspaces)
}

impl Desktop {
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    fn read_rules(&mut self) {
        let rules: Vec<Rule> = hyprland::read("workspacerules").unwrap_or_default();
        self.rules = rules
            .into_iter()
            .filter(|rule| rule.persistent && !rule.monitor.is_empty())
            .filter_map(|rule| Some((rule.workspace_string.parse().ok()?, rule.monitor)))
            .collect();
    }

    pub fn load_rules(&mut self) {
        self.read_rules();
        #[derive(Deserialize)]
        struct Choice {
            int: i64,
        }
        self.click_to_focus = hyprland::read::<Choice>("getoption input:follow_mouse")
            .is_ok_and(|choice| choice.int == 2 || choice.int == 0);
    }

    pub fn load(&mut self) -> io::Result<()> {
        self.is_there = false;
        self.monitors = monitors()?;
        self.workspaces = workspaces()?;
        if zestwm::is_there() {
            self.read_rules();
        }
        self.window = hyprland::read("activewindow").unwrap_or_default();
        self.windows = hyprland::read("clients").unwrap_or_default();
        self.windows.sort_by_key(Window::number);
        for monitor in &self.monitors {
            self.urgent.remove(&monitor.active_workspace.id);
        }
        self.load_classes();
        if !self.knows_full {
            self.load_full();
        }
        if !self.knows_casts {
            self.load_casts();
        }
        self.is_there = true;
        Ok(())
    }

    fn load_casts(&mut self) {
        self.knows_casts = true;
        if let Ok(casts) = hyprland::read("captures") {
            self.casts = casts;
        }
    }

    fn load_full(&mut self) {
        self.full = self
            .windows
            .iter()
            .filter(|window| window.fullscreen)
            .map(|window| window.workspace.id)
            .collect();
        self.knows_full = self.full.is_empty();
    }

    pub fn is_filled(&self, monitor: &str) -> bool {
        self.monitor(monitor)
            .is_some_and(|monitor| self.full.contains(&monitor.active_workspace.id))
    }

    fn load_classes(&mut self) {
        let is_shown = |address: &str| {
            self.workspaces
                .iter()
                .any(|workspace| workspace.last == address)
        };
        let mut classes = std::mem::take(&mut self.classes);
        classes.retain(|address, _| is_shown(address));
        if !self.window.address.is_empty() {
            classes.insert(self.window.address.clone(), self.window.class.clone());
        }
        let is_missing = self
            .workspaces
            .iter()
            .any(|workspace| workspace.windows > 0 && !classes.contains_key(&workspace.last));
        if is_missing {
            let windows = self.windows.iter();
            classes.extend(
                windows
                    .filter(|window| is_shown(&window.address))
                    .map(|window| (window.address.clone(), window.class.clone())),
            );
        }
        self.classes = classes;
    }

    pub fn title(&self, monitor: &str) -> Option<(&str, &str)> {
        let monitor = self.monitor(monitor)?;
        let shown = if monitor.special_workspace.id == 0 {
            &monitor.active_workspace
        } else {
            &monitor.special_workspace
        };
        let workspace = self
            .workspaces
            .iter()
            .find(|workspace| workspace.id == shown.id && workspace.windows > 0)?;
        let class = self.classes.get(&workspace.last).map_or("", String::as_str);
        let title = if workspace.title.is_empty() {
            class
        } else {
            &workspace.title
        };
        (!title.is_empty()).then_some((title, class))
    }

    pub fn is_stacked(&self, monitor: &str) -> bool {
        self.workspace_on(monitor)
            .is_some_and(|workspace| workspace.mode == STACKED)
    }

    pub fn listed(&self, monitor: &str) -> Vec<&Window> {
        let Some(workspace) = self.workspace_on(monitor) else {
            return Vec::new();
        };
        let is_stacked = workspace.mode == STACKED;
        let is_listed = |window: &&Window| {
            if window.is_aside {
                window.came_from == workspace.id
            } else {
                is_stacked && window.workspace.id == workspace.id
            }
        };
        self.windows.iter().filter(is_listed).collect()
    }

    pub fn hear(&mut self, name: &str, data: &str) -> Changed {
        let mut changed = Changed {
            monitors: name == "monitoraddedv2",
            ..Changed::default()
        };
        match name {
            "workspacev2" | "focusedmonv2" | "createworkspacev2" | "destroyworkspacev2"
            | "moveworkspacev2" | "renameworkspace" | "openwindow" | "closewindow"
            | "movewindowv2" | "monitoraddedv2" | "monitorremovedv2" | "activespecialv2"
            | "activewindowv2" => changed.layout = true,
            "theme" => changed.theme = true,
            "configreloaded" => {
                changed.layout = true;
                changed.config = true;
            }
            "windowtitlev2" => {
                if let Some((address, title)) = data.split_once(',') {
                    let is_it = |known: &str| known.trim_start_matches("0x") == address;
                    let mut workspaces = self.workspaces.iter_mut();
                    if let Some(workspace) = workspaces.find(|workspace| is_it(&workspace.last)) {
                        title.clone_into(&mut workspace.title);
                    }
                    let mut windows = self.windows.iter_mut();
                    if let Some(window) = windows.find(|window| is_it(&window.address)) {
                        title.clone_into(&mut window.title);
                    }
                }
            }
            "screencast" => {
                if data.starts_with('1') {
                    self.casts += 1;
                } else {
                    self.casts = self.casts.saturating_sub(1);
                }
            }
            "captures" => self.load_casts(),
            "fullscreen" => {
                self.knows_full = false;
                changed.layout = true;
            }
            "urgent" => {
                let windows: Vec<Window> = hyprland::read("clients").unwrap_or_default();
                let urgent = windows
                    .iter()
                    .find(|window| window.address.trim_start_matches("0x") == data);
                self.urgent.extend(urgent.map(|window| window.workspace.id));
                changed.layout = true;
            }
            _ => {}
        }
        changed
    }

    pub fn focused(&self) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|monitor| monitor.focused)
            .or(self.monitors.first())
    }

    pub fn monitor(&self, name: &str) -> Option<&Monitor> {
        self.monitors.iter().find(|monitor| monitor.name == name)
    }

    pub fn workspace_on(&self, monitor: &str) -> Option<&Workspace> {
        let id = self.monitor(monitor)?.active_workspace.id;
        self.workspaces.iter().find(|workspace| workspace.id == id)
    }

    pub fn restyled(&self, before: &[Workspace]) -> Option<(&Monitor, &Workspace)> {
        let is_other = |now: &Workspace| {
            let mut before = before.iter();
            let known = before.find(|old| old.id == now.id && !old.mode.is_empty());
            known.is_some_and(|old| old.last == now.last && tiling::name(old) != tiling::name(now))
        };
        self.monitors
            .iter()
            .filter_map(|monitor| Some((monitor, self.workspace_on(&monitor.name)?)))
            .filter(|(_, workspace)| is_other(workspace))
            .max_by_key(|(monitor, _)| monitor.focused)
    }

    fn ids(&self, monitor: &str) -> Vec<i64> {
        let mut ids: Vec<i64> = self
            .workspaces
            .iter()
            .filter(|workspace| workspace.monitor == monitor && workspace.id > 0)
            .map(|workspace| workspace.id)
            .collect();
        let taken = |id: i64| {
            self.workspaces
                .iter()
                .any(|workspace| workspace.id == id && workspace.monitor != monitor)
        };
        let own = self.rules.iter().filter(|(_, name)| *name == monitor);
        ids.extend(own.map(|(id, _)| *id).filter(|id| !taken(*id)));
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    pub fn slots(&self, monitor: &str, config: &Workspaces) -> Vec<Slot> {
        let active: Vec<i64> = self
            .monitors
            .iter()
            .map(|monitor| monitor.active_workspace.id)
            .collect();
        let own = self
            .monitor(monitor)
            .map_or(0, |monitor| monitor.active_workspace.id);
        let ids = if config.all_screens {
            let mut ids: Vec<i64> = self
                .monitors
                .iter()
                .flat_map(|monitor| self.ids(&monitor.name))
                .collect();
            ids.sort_unstable();
            ids
        } else {
            self.ids(monitor)
        };
        ids.into_iter()
            .enumerate()
            .map(|(at, id)| {
                let known = self.workspaces.iter().find(|workspace| workspace.id == id);
                Slot {
                    id,
                    name: known.map_or_else(|| id.to_string(), |known| known.name.clone()),
                    place: at + 1,
                    is_active: id == own || (config.all_screens && active.contains(&id)),
                    is_used: known.is_some_and(|known| known.windows + known.aside > 0),
                    is_urgent: self.urgent.contains(&id),
                    class: known
                        .filter(|known| known.windows > 0)
                        .and_then(|known| self.classes.get(&known.last))
                        .cloned()
                        .unwrap_or_default(),
                }
            })
            .collect()
    }

    pub fn next(&self, monitor: &str, config: &Workspaces, step: i64) -> Option<i64> {
        let own = Workspaces {
            all_screens: false,
            ..config.clone()
        };
        let slots = self.slots(monitor, &own);
        let at = slots.iter().position(|slot| slot.is_active)? as i64;
        let next = (at + step).rem_euclid(slots.len() as i64) as usize;
        (slots[next].id != slots[at as usize].id).then(|| slots[next].id)
    }

    pub fn nth(&self, monitor: &str, config: &Workspaces, place: usize) -> Option<i64> {
        let own = Workspaces {
            all_screens: false,
            ..config.clone()
        };
        let slots = self.slots(monitor, &own);
        slots.get(place.checked_sub(1)?).map(|slot| slot.id)
    }
}

fn either(new: &str, old: &str) -> Result<(), String> {
    hyprland::dispatch(new)
        .or_else(|error| hyprland::dispatch(old).map_err(|_| error))
        .map_err(|error| error.to_string())
}

pub fn go_to(id: i64) -> Result<(), String> {
    either(
        &format!("hl.dsp.focus({{ workspace = {id} }})"),
        &format!("workspace {id}"),
    )
}

pub fn move_window_to(id: i64) -> Result<(), String> {
    either(
        &format!("hl.dsp.window.move({{ workspace = {id} }})"),
        &format!("movetoworkspace {id}"),
    )
}

pub fn focus_window(address: &str) -> Result<(), String> {
    let window = format!("address:{address}");
    either(
        &format!("hl.dsp.focus({{ window = {} }})", text(&window)),
        &format!("focuswindow {window}"),
    )
}

fn is_in_front(windows: &[Window], address: &str) -> bool {
    let Some(own) = windows.iter().find(|window| window.address == address) else {
        return false;
    };
    let mut beside = windows
        .iter()
        .filter(|window| window.is_visible && window.workspace.id == own.workspace.id);
    own.age == 0 && beside.next_back() == Some(own)
}

pub fn show_or_hide(address: &str) -> Result<(), String> {
    let windows: Vec<Window> = hyprland::read("clients").unwrap_or_default();
    if is_in_front(&windows, address) {
        let window = format!("putaside address:{address}");
        hyprland::dispatch(&window).map_err(|error| error.to_string())
    } else {
        focus_window(address)
    }
}

pub fn close_window(address: &str) -> Result<(), String> {
    let window = format!("address:{address}");
    either(
        &format!("hl.dsp.window.close({{ window = {} }})", text(&window)),
        &format!("closewindow {window}"),
    )
}

#[derive(Deserialize)]
struct Locked {
    locked: bool,
}

pub fn is_locked() -> bool {
    hyprland::read::<Locked>("locked").is_ok_and(|state| state.locked)
}

pub fn start(command: &str) -> Result<(), String> {
    if hyprland::is_there()
        && either(
            &format!("hl.dsp.exec_cmd({})", text(command)),
            &format!("exec {command}"),
        )
        .is_ok()
    {
        return Ok(());
    }
    process::start(command)
}

pub fn leave() -> Result<(), String> {
    either("hl.dsp.exit()", "exit")
}

fn set(new: &str, old: &str) -> Result<(), String> {
    hyprland::eval(new)
        .or_else(|error| {
            hyprland::ask(&format!("/keyword {old}"))
                .ok()
                .filter(|answer| answer.trim() == "ok")
                .map(|_| ())
                .ok_or(error)
        })
        .map_err(|error| error.to_string())
}

pub fn set_click_to_focus(click: bool) -> Result<(), String> {
    if zestwm::is_there() {
        return zestwm::set_click_to_focus(click).map_err(|error| error.to_string());
    }
    let value = if click { 2 } else { 1 };
    set(
        &format!("hl.config({{ input = {{ follow_mouse = {value} }} }})"),
        &format!("input:follow_mouse {value}"),
    )
}

pub fn shade_the_lock(name: &str) -> Result<(), String> {
    if zestwm::is_there() {
        return Ok(());
    }
    let quoted = text(name);
    set(
        &format!(
            "hl.layer_rule({{ name = {quoted}, match = {{ namespace = {quoted} }}, above_lock = true, animation = \"fade\" }})"
        ),
        &format!("layerrule above_lock true, match:namespace {name}"),
    )
}

pub fn turn_screens(on: bool) -> Result<(), String> {
    if !on {
        for option in ["key_press_enables_dpms", "mouse_move_enables_dpms"] {
            set(
                &format!("hl.config({{ misc = {{ {option} = true }} }})"),
                &format!("misc:{option} true"),
            )?;
        }
    }
    let action = if on { "on" } else { "off" };
    either(
        &format!("hl.dsp.dpms({{ action = \"{action}\" }})"),
        &format!("dpms {action}"),
    )
}

pub fn put_window_on(address: &str, id: i64) -> Result<(), String> {
    let window = format!("address:{address}");
    either(
        &format!(
            "hl.dsp.window.move({{ workspace = {id}, window = {}, follow = false }})",
            text(&window)
        ),
        &format!("movetoworkspacesilent {id},{window}"),
    )
}

pub fn move_workspace(id: i64, monitor: &str) -> Result<(), String> {
    either(
        &format!(
            "hl.dsp.workspace.move({{ workspace = \"{id}\", monitor = {} }})",
            text(monitor)
        ),
        &format!("moveworkspacetomonitor {id} {monitor}"),
    )
}

pub fn focus_monitor(name: &str) -> Result<(), String> {
    either(
        &format!("hl.dsp.focus({{ monitor = {} }})", text(name)),
        &format!("focusmonitor {name}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop() -> Desktop {
        let monitor = |name: &str, x, active, focused| Monitor {
            name: name.into(),
            x,
            focused,
            active_workspace: Named {
                id: active,
                name: active.to_string(),
            },
            ..Monitor::default()
        };
        let workspace = |id: i64, monitor: &str, windows| Workspace {
            id,
            name: id.to_string(),
            monitor: monitor.into(),
            windows,
            last: format!("0x{id}"),
            title: format!("Window {id}"),
            ..Workspace::default()
        };
        Desktop {
            is_there: true,
            monitors: vec![monitor("DP-2", 0, 4, false), monitor("DP-3", 1920, 2, true)],
            workspaces: vec![
                workspace(-98, "DP-3", 1),
                workspace(1, "DP-3", 2),
                workspace(2, "DP-3", 0),
                workspace(4, "DP-2", 1),
            ],
            rules: Rules::from([
                (1, "DP-3".into()),
                (2, "DP-3".into()),
                (3, "DP-3".into()),
                (4, "DP-2".into()),
                (5, "DP-2".into()),
            ]),
            ..Desktop::default()
        }
    }

    fn window(address: &str, space: i64, came_from: i64, age: i64) -> Window {
        Window {
            address: address.into(),
            title: address.into(),
            workspace: Named {
                id: space,
                name: space.to_string(),
            },
            is_aside: came_from > 0,
            came_from,
            is_visible: space > 0,
            age,
            ..Window::default()
        }
    }

    #[test]
    fn windows_of_a_stacked_workspace_and_hidden_ones_are_listed() {
        let mut desktop = desktop();
        desktop.windows = vec![
            window("0x1", 2, 0, 1),
            window("0x2", 0, 2, 2),
            window("0x3", 4, 0, 0),
            window("0x4", 0, 1, 3),
            window("0x5", 0, 4, 4),
        ];
        let listed = |desktop: &Desktop, monitor: &str| -> Vec<String> {
            let windows = desktop.listed(monitor).into_iter();
            windows.map(|window| window.address.clone()).collect()
        };
        assert_eq!(listed(&desktop, "DP-3"), ["0x2"]);
        assert_eq!(listed(&desktop, "DP-2"), ["0x5"]);
        desktop.workspaces[2].mode = "stacked".into();
        assert!(desktop.is_stacked("DP-3") && !desktop.is_stacked("DP-2"));
        assert_eq!(listed(&desktop, "DP-3"), ["0x1", "0x2"]);
        assert_eq!(listed(&desktop, "DP-9"), [""; 0]);
        desktop.hear("windowtitlev2", "2,new title");
        assert_eq!(desktop.listed("DP-3")[1].name(), "new title");
        assert!(!desktop.slots("DP-3", &Workspaces::default())[1].is_used);
        desktop.workspaces[2].aside = 1;
        assert!(desktop.slots("DP-3", &Workspaces::default())[1].is_used);
    }

    #[test]
    fn only_the_window_in_front_is_hidden_by_a_click() {
        let mut windows = vec![
            window("0x3", 1, 0, 1),
            window("0x1", 1, 0, 0),
            window("0x2", 0, 1, 2),
            window("0x4", 2, 0, 3),
        ];
        assert!(is_in_front(&windows, "0x1"));
        for address in ["0x2", "0x3", "0x4", "0x5"] {
            assert!(!is_in_front(&windows, address), "{address}");
        }
        windows.swap(0, 1);
        assert!(!is_in_front(&windows, "0x1"), "another window is above");
    }

    fn ids(slots: &[Slot]) -> Vec<i64> {
        slots.iter().map(|slot| slot.id).collect()
    }

    #[test]
    fn each_screen_has_its_own_workspaces() {
        let desktop = desktop();
        let config = Workspaces::default();
        let slots = desktop.slots("DP-3", &config);
        assert_eq!(ids(&slots), [1, 2, 3]);
        assert!(slots[1].is_active && slots[0].is_used && !slots[2].is_used);
        assert_eq!(ids(&desktop.slots("DP-2", &config)), [4, 5]);
        assert_eq!(desktop.nth("DP-2", &config, 2), Some(5));
        assert_eq!(desktop.nth("DP-2", &config, 3), None);
        assert_eq!(desktop.next("DP-3", &config, 1), Some(3));
        assert_eq!(desktop.next("DP-3", &config, 2), Some(1));
        assert_eq!(desktop.next("DP-3", &config, 3), None);
    }

    #[test]
    fn a_screen_shows_the_workspace_that_is_open_on_it() {
        let desktop = desktop();
        let on = |monitor: &str| desktop.workspace_on(monitor).map(|workspace| workspace.id);
        assert_eq!(
            (on("DP-3"), on("DP-2"), on("DP-9")),
            (Some(2), Some(4), None)
        );
    }

    #[test]
    fn only_a_new_style_of_a_workspace_that_is_seen_is_told() {
        let mut desktop = desktop();
        for workspace in &mut desktop.workspaces {
            (workspace.mode, workspace.layout) = ("tiled".into(), "split".into());
        }
        let before = desktop.workspaces.clone();
        let told = |desktop: &Desktop, before: &[Workspace]| {
            let found = desktop.restyled(before);
            found.map(|(monitor, workspace)| (monitor.name.clone(), workspace.id))
        };
        assert_eq!(told(&desktop, &before), None);
        desktop.monitors[1].active_workspace.id = 1;
        assert_eq!(told(&desktop, &before), None, "another workspace");
        desktop.workspaces[2].layout = "grid".into();
        assert_eq!(told(&desktop, &before), None, "a hidden workspace");
        desktop.workspaces[3].mode = "tabbed".into();
        assert_eq!(told(&desktop, &before), Some(("DP-2".into(), 4)));
        let tabbed = desktop.workspaces.clone();
        desktop.workspaces[3].layout = "grid".into();
        assert_eq!(told(&desktop, &tabbed), None, "a layout below the tabs");
        desktop.workspaces[1].layout = "main".into();
        assert_eq!(told(&desktop, &before), Some(("DP-3".into(), 1)));
        assert_eq!(told(&desktop, &[]), None, "a new workspace");
        let mut moved = desktop.workspaces.clone();
        (moved[3].mode, moved[3].last) = ("stacked".into(), "0x9".into());
        assert_eq!(told(&desktop, &moved), None, "another one took its number");
    }

    #[test]
    fn all_workspaces_can_be_on_every_bar() {
        let all = Workspaces {
            all_screens: true,
            ..Workspaces::default()
        };
        assert_eq!(ids(&desktop().slots("DP-2", &all)), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_workspace_on_another_screen_is_not_shown_twice() {
        let mut desktop = desktop();
        desktop.workspaces[2].monitor = "DP-2".into();
        let config = Workspaces::default();
        assert_eq!(ids(&desktop.slots("DP-3", &config)), [1, 3]);
        assert_eq!(ids(&desktop.slots("DP-2", &config)), [2, 4, 5]);
    }

    #[test]
    fn events_change_the_title_and_count_casts() {
        let mut desktop = desktop();
        desktop.classes.insert("0x4".into(), "kitty".into());
        assert_eq!(
            desktop.hear("windowtitlev2", "4,one, two"),
            Changed::default()
        );
        assert_eq!(desktop.title("DP-2"), Some(("one, two", "kitty")));
        assert_eq!(desktop.title("DP-3"), None);
        desktop.hear("windowtitlev2", "def,three");
        assert_eq!(desktop.title("DP-2"), Some(("one, two", "kitty")));
        desktop.hear("screencast", "1,0");
        assert_eq!(desktop.casts, 1);
        desktop.hear("screencast", "0,0");
        desktop.hear("screencast", "0,0");
        assert_eq!(desktop.casts, 0);
        assert!(desktop.hear("workspacev2", "1,1").layout);
    }
}
