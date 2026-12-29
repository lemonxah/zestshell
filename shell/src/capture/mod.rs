pub mod copy;
pub mod file;
pub mod marks;
pub mod record;
pub mod reel;
pub mod select;
pub mod still;

use crate::desktop::{self, Monitor};
use select::Area;
use serde::Deserialize;
use zestshell_common::hyprland;

pub const NO_PROTOCOL: &str = "The compositor does not have zwlr_screencopy_manager_v1";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum What {
    #[default]
    Region,
    Monitor,
    Window,
}

impl What {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "region" => Some(Self::Region),
            "monitor" => Some(Self::Monitor),
            "window" => Some(Self::Window),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    Picture,
    Film { sound: bool },
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Client {
    at: (i32, i32),
    size: (i32, i32),
    workspace: desktop::Named,
    floating: bool,
    hidden: bool,
    #[serde(rename = "focusHistoryID")]
    age: i64,
    #[serde(deserialize_with = "desktop::fills")]
    fullscreen: bool,
}

fn place(client: &Client, corner: (i32, i32), ratio: f32) -> Area {
    let pixels = |value: i32| (value as f32 * ratio).round() as i32;
    let (left, top) = (client.at.0 - corner.0, client.at.1 - corner.1);
    Area::between(
        (pixels(left), pixels(top)),
        (pixels(left + client.size.0), pixels(top + client.size.1)),
    )
}

fn on(clients: &[Client], monitor: &Monitor, room: (i32, i32), ratio: f32) -> Vec<Area> {
    let open = [&monitor.active_workspace, &monitor.special_workspace];
    let mut shown: Vec<&Client> = clients
        .iter()
        .filter(|client| {
            let is_open =
                |space: &&desktop::Named| space.id != 0 && space.id == client.workspace.id;
            !client.hidden && open.iter().any(is_open)
        })
        .collect();
    shown.sort_by_key(|client| {
        let is_special = client.workspace.id == monitor.special_workspace.id;
        (
            !is_special,
            !client.fullscreen,
            !client.floating,
            client.age,
        )
    });
    shown
        .into_iter()
        .filter_map(|client| place(client, (monitor.x, monitor.y), ratio).inside(room))
        .collect()
}

pub fn windows(monitor: &Monitor, room: (i32, i32), ratio: f32) -> Vec<Area> {
    let clients: Vec<Client> = hyprland::read("clients").unwrap_or_default();
    on(&clients, monitor, room, ratio)
}

pub fn focused_window(monitor: &Monitor, room: (i32, i32), ratio: f32) -> Option<Area> {
    let client: Client = hyprland::read("activewindow").ok()?;
    place(&client, (monitor.x, monitor.y), ratio).inside(room)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(at: (i32, i32), size: (i32, i32), workspace: i64) -> Client {
        Client {
            at,
            size,
            workspace: desktop::Named {
                id: workspace,
                name: workspace.to_string(),
            },
            ..Client::default()
        }
    }

    #[test]
    fn windows_are_found_in_pixels_with_the_upper_ones_first() {
        let monitor = Monitor {
            x: 1920,
            y: 0,
            active_workspace: desktop::Named {
                id: 2,
                name: "2".into(),
            },
            ..Monitor::default()
        };
        let tiled = client((1930, 10), (800, 600), 2);
        let floating = Client {
            floating: true,
            age: 4,
            ..client((3000, 100), (900, 300), 2)
        };
        let elsewhere = client((0, 0), (500, 500), 1);
        let found = on(&[tiled, elsewhere, floating], &monitor, (2400, 1350), 1.25);
        let wanted = [
            Area::new(1350, 125, 1050, 375),
            Area::new(13, 13, 1000, 750),
        ];
        assert_eq!(found, wanted);
    }

    #[test]
    fn the_answer_of_hyprland_is_read() {
        let text = r#"{"address":"0x1","at":[1,2],"size":[30,40],"workspace":{"id":3,"name":"3"},
            "floating":true,"hidden":false,"fullscreen":2,"focusHistoryID":5,"class":"a"}"#;
        let client: Client = serde_json::from_str(text).unwrap();
        assert_eq!((client.at, client.size), ((1, 2), (30, 40)));
        assert!(client.floating && client.fullscreen && client.age == 5);
    }
}
