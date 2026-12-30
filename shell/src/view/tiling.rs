use super::words::choice;
use super::{SMALL, View, heading, quiet};
use crate::desktop::Workspace;
use crate::message::Message;
use crate::state::State;
use crate::tiling::{LAYOUTS, MODES, TILED, name, style, title};
use zestshell_common::tr;
use zestshell_ui::{Icon, Length, Role, centred, column, icon, row, text};

const TILE: f32 = 84.0;
const GAP: f32 = 8.0;
const IN_A_ROW: usize = 4;
const INSIDE: f32 = IN_A_ROW as f32 * (TILE + GAP) - GAP;
pub const WIDTH: f32 = INSIDE + 32.0;

fn tile(state: &State, sign: Icon, words: &str, width: f32, is_on: bool) -> View {
    let look = &state.look;
    let ink = if is_on { look.on_accent } else { look.text };
    let label = text(title(words), SMALL, ink)
        .weight(600)
        .at_most(width - GAP);
    let line = |view: View| centred(view).width(Length::Px(width));
    let inside = column([line(icon(sign, 24.0, ink)), line(label)]).gap(8.0);
    let tile = centred(inside)
        .width(Length::Px(width))
        .height(Length::Px(68.0))
        .radius(14.0);
    let tile = if is_on {
        tile.fill(look.glow())
    } else {
        tile.fill(look.well()).hover(look.raised)
    };
    choice(tile, is_on).name(title(words)).about(words)
}

fn modes(state: &State, monitor: &str, workspace: &Workspace) -> View {
    let count = MODES.len() as f32;
    let width = (INSIDE - (count - 1.0) * GAP) / count;
    let tiles = MODES.into_iter().filter_map(|mode| {
        let (sign, words) = style(mode)?;
        let sign = if mode == TILED {
            style(&workspace.layout).map_or(sign, |(sign, _)| sign)
        } else {
            sign
        };
        let tile = tile(state, sign, words, width, workspace.mode == mode);
        Some(tile.on(Message::TileMode(monitor.to_owned(), mode)))
    });
    row(tiles.collect::<Vec<_>>())
        .gap(GAP)
        .role(Role::RadioGroup)
        .name(tr!("Tiling style"))
}

fn layouts(state: &State, monitor: &str, workspace: &Workspace) -> View {
    let rows = LAYOUTS.chunks(IN_A_ROW).map(|layouts| {
        let tiles = layouts.iter().filter_map(|layout| {
            let (sign, words) = style(layout)?;
            let tile = tile(state, sign, words, TILE, name(workspace) == *layout);
            Some(tile.on(Message::TileLayout(monitor.to_owned(), layout)))
        });
        row(tiles.collect::<Vec<_>>()).gap(GAP)
    });
    column(rows.collect::<Vec<_>>())
        .gap(GAP)
        .role(Role::RadioGroup)
        .name(tr!("Layout for tiles"))
}

pub fn tiling(state: &State, monitor: &str) -> Vec<View> {
    let look = &state.look;
    let mut parts = vec![heading(tr!("Tiling style"), look)];
    let workspace = state.desktop.workspace_on(monitor);
    if let Some(workspace) = workspace
        && let Some((_, words)) = style(name(workspace))
    {
        parts.push(modes(state, monitor, workspace));
        parts.push(quiet(tr!("Layout for tiles"), look));
        parts.push(layouts(state, monitor, workspace));
        parts.push(
            quiet(words, look)
                .lines(2)
                .at_most(INSIDE)
                .height(Length::Px(32.0)),
        );
    }
    parts
}
