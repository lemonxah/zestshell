use crate::config::Workspaces;
use crate::desktop::{self, Desktop, Monitor, Window};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zestshell_common::hyprland::{self, text};
use zestshell_common::{files, zestwm};

pub type Rules = BTreeMap<i64, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Screens,
    Numbers,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    own: Rules,
    is_arranged: bool,
}

fn record_file() -> Option<PathBuf> {
    let session = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    Some(files::runtime().join(format!("zestshell-rules-{session}.json")))
}

fn record() -> Option<Record> {
    let text = std::fs::read(record_file()?).ok()?;
    serde_json::from_slice(&text).ok()
}

fn write(record: &Record) {
    if let (Some(file), Ok(text)) = (record_file(), serde_json::to_string(record))
        && let Err(error) = files::replace(&file, &text)
    {
        eprintln!("zestshell: {}: {error}", file.display());
    }
}

pub fn order(monitors: &[String], own: &Rules, chosen: &[String]) -> Vec<String> {
    let mut names = monitors.to_vec();
    names.sort_by_key(|name| {
        let chosen = chosen.iter().position(|one| one == name);
        let first = own.iter().find(|(_, monitor)| *monitor == name);
        (
            chosen.unwrap_or(usize::MAX),
            first.map_or(i64::MAX, |(id, _)| *id),
        )
    });
    names
}

pub fn known(chosen: &[String]) -> (Vec<String>, Vec<String>) {
    let monitors = desktop::monitors().unwrap_or_default();
    let mut names: Vec<String> = monitors.into_iter().map(|monitor| monitor.name).collect();
    for name in chosen {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let own = record().unwrap_or_default().own;
    (order(&names, &own, chosen), order(&names, &own, &[]))
}

fn wanted(monitors: &[String], per_screen: u32) -> Rules {
    let ids = monitors
        .iter()
        .flat_map(|name| std::iter::repeat_n(name.clone(), per_screen as usize));
    (1..).zip(ids).collect()
}

fn ids_of(rules: &Rules, monitor: &str) -> Vec<i64> {
    let own = rules.iter().filter(|(_, name)| *name == monitor);
    own.map(|(id, _)| *id).collect()
}

fn renumbered(id: i64, monitor: &str, old: &Rules, new: &Rules) -> i64 {
    let ids = ids_of(new, monitor);
    let Some(last) = ids.last() else {
        return id;
    };
    match ids_of(old, monitor).iter().position(|one| *one == id) {
        Some(place) => *ids.get(place).unwrap_or(last),
        None if new.get(&id).is_none_or(|name| name == monitor) => id,
        None => *last,
    }
}

fn set(id: i64, monitor: Option<&str>) {
    let place = monitor.map_or_else(String::new, |name| format!("monitor = {}, ", text(name)));
    let stays = monitor.is_some();
    let rule =
        format!("hl.workspace_rule({{ workspace = \"{id}\", {place}persistent = {stays} }})");
    if hyprland::eval(&rule).is_err() {
        let place = monitor.map_or_else(String::new, |name| format!("monitor:{name},"));
        let _ = hyprland::ask(&format!(
            "/keyword workspace {id},{place}persistent:{stays}"
        ));
    }
}

fn settle(before: &Desktop, windows: &[Window], old: &Rules, new: &Rules) {
    let monitor_of = |id: i64| {
        let mut all = before.workspaces.iter();
        all.find(|workspace| workspace.id == id)
            .map(|workspace| workspace.monitor.as_str())
    };
    for window in windows.iter().filter(|window| window.workspace.id > 0) {
        let id = window.workspace.id;
        let Some(monitor) = monitor_of(id) else {
            continue;
        };
        let target = renumbered(id, monitor, old, new);
        if target != id {
            let _ = desktop::put_window_on(&window.address, target);
        }
    }
    let open = |monitor: &Monitor| {
        let id = monitor.active_workspace.id;
        renumbered(id, &monitor.name, old, new)
    };
    reopen(&before.monitors, open);
}

pub fn reopen(before: &[Monitor], open: impl Fn(&Monitor) -> i64) {
    let shown = desktop::monitors().unwrap_or_default();
    let mut has_moved = false;
    for monitor in before {
        let target = open(monitor);
        let is_shown = shown
            .iter()
            .any(|now| now.name == monitor.name && now.active_workspace.id == target);
        if target > 0 && !is_shown {
            has_moved |= desktop::go_to(target).is_ok();
        }
    }
    let focused = before.iter().find(|monitor| monitor.focused);
    if let Some(focused) = focused.filter(|_| has_moved) {
        let _ = desktop::focus_monitor(&focused.name);
    }
}

pub fn arrange(desktop: &Desktop, config: &Workspaces, keep: Keep) -> bool {
    if zestwm::is_there() {
        return false;
    }
    let old = desktop.rules();
    let is_reloaded = keep == Keep::Numbers;
    let mut record = record().filter(|_| !is_reloaded).unwrap_or_else(|| Record {
        own: old.clone(),
        is_arranged: false,
    });
    let is_fixed = config.per_screen > 0;
    if !is_fixed && !record.is_arranged {
        write(&record);
        return false;
    }
    let names: Vec<String> = desktop
        .monitors
        .iter()
        .map(|monitor| monitor.name.clone())
        .collect();
    let new = if is_fixed {
        wanted(
            &order(&names, &record.own, &config.order),
            config.per_screen,
        )
    } else {
        record.own.clone()
    };
    record.is_arranged = is_fixed;
    write(&record);
    let mut has_changed = false;
    if new != *old {
        let windows: Vec<Window> = hyprland::read("clients").unwrap_or_default();
        for (id, monitor) in &new {
            if old.get(id) != Some(monitor) {
                set(*id, Some(monitor));
            }
        }
        if keep == Keep::Screens {
            settle(desktop, &windows, old, &new);
        }
        for id in old.keys().filter(|id| !new.contains_key(id)) {
            set(*id, None);
        }
        has_changed = true;
    }
    let workspaces = desktop::workspaces().unwrap_or_default();
    for workspace in &workspaces {
        if let Some(monitor) = new.get(&workspace.id)
            && *monitor != workspace.monitor
            && names.contains(monitor)
        {
            let _ = desktop::move_workspace(workspace.id, monitor);
            has_changed = true;
        }
    }
    has_changed
}

pub fn has_stranger(desktop: &Desktop) -> bool {
    let rules = desktop.rules();
    let mut monitors = desktop.monitors.iter();
    monitors.any(|monitor| ids_of(rules, &monitor.name).is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn rules(order: &[&str], per_screen: u32) -> Rules {
        wanted(&names(order), per_screen)
    }

    #[test]
    fn the_order_is_chosen_or_comes_from_the_rules_or_the_places() {
        let monitors = names(&["L", "M", "R"]);
        let own = Rules::from([(1, "M".into()), (2, "M".into()), (4, "L".into())]);
        assert_eq!(order(&monitors, &Rules::new(), &[]), ["L", "M", "R"]);
        assert_eq!(order(&monitors, &own, &[]), ["M", "L", "R"]);
        let chosen = names(&["R", "gone", "L"]);
        assert_eq!(order(&monitors, &own, &chosen), ["R", "L", "M"]);
    }

    #[test]
    fn every_monitor_gets_the_same_number() {
        let rules = rules(&["M", "L"], 3);
        assert_eq!(ids_of(&rules, "M"), [1, 2, 3]);
        assert_eq!(ids_of(&rules, "L"), [4, 5, 6]);
        assert_eq!(rules.len(), 6);
    }

    #[test]
    fn windows_stay_on_their_screen_when_the_numbers_change() {
        let (five, three) = (rules(&["L", "M"], 5), rules(&["L", "M"], 3));
        let less = |id, monitor| renumbered(id, monitor, &five, &three);
        assert_eq!([1, 3, 5].map(|id| less(id, "L")), [1, 3, 3]);
        assert_eq!([6, 7, 10].map(|id| less(id, "M")), [4, 5, 6]);
        let more = |id, monitor| renumbered(id, monitor, &three, &five);
        assert_eq!([4, 6].map(|id| more(id, "M")), [6, 8]);
        let other = rules(&["M", "L"], 3);
        assert_eq!(renumbered(1, "L", &three, &other), 4);
        assert_eq!(renumbered(5, "M", &three, &other), 2);
    }

    #[test]
    fn workspaces_without_a_rule_keep_their_number() {
        let (old, new) = (rules(&["L", "M"], 2), rules(&["L", "M"], 3));
        assert_eq!(renumbered(20, "L", &old, &new), 20);
        assert_eq!(renumbered(5, "L", &old, &new), 3);
        assert_eq!(renumbered(7, "gone", &old, &new), 7);
    }
}
