use super::{BODY, LARGE_ICON, SMALL, View, chip, quiet, sheet, sign};
use crate::launcher::{Launcher, Mode, ROWS};
use crate::message::Message;
use crate::state::State;
use zestshell_ui::{Icon, Length, column, icon, row, space, text};

const WIDTH: f32 = 640.0;
const ROW: f32 = 50.0;

pub fn entry_line(state: &State, query: &str, prompt: &str, width: f32) -> View {
    let look = &state.look;
    let words = if query.is_empty() {
        text(prompt, 16.0, look.muted.fade(0.7))
    } else {
        text(format!("{query}|"), 16.0, look.text).weight(600)
    };
    row([icon(Icon::Search, 18.0, look.accent), words.wide()])
        .gap(12.0)
        .pad(0.0, 16.0)
        .height(Length::Px(48.0))
        .width(Length::Px(width))
        .radius(14.0)
        .fill(look.well())
}

pub fn position(state: &State, first: usize, shown: usize, count: usize, height: f32) -> View {
    if count <= shown {
        return space().width(Length::Px(4.0));
    }
    let length = (height * shown as f32 / count as f32).max(24.0);
    let most = (count - shown).max(1) as f32;
    let top = (height - length) * (first as f32 / most).min(1.0);
    column([
        space().height(Length::Px(top)),
        space()
            .width(Length::Px(4.0))
            .height(Length::Px(length))
            .radius(2.0)
            .fill(state.look.track()),
    ])
    .width(Length::Px(4.0))
    .height(Length::Px(height))
}

fn rows(state: &State, launcher: &Launcher) -> View {
    let look = &state.look;
    let mut rows: Vec<View> = Vec::new();
    if let Some(sum) = &launcher.sum {
        rows.push(
            row([
                zestshell_ui::centred(icon(Icon::Calculator, 20.0, look.on_accent))
                    .width(Length::Px(LARGE_ICON))
                    .height(Length::Px(LARGE_ICON)),
                column([
                    text(sum, 18.0, look.on_accent).weight(700),
                    text("Enter copies the result", SMALL, look.on_accent.fade(0.8)),
                ])
                .wide(),
            ])
            .gap(14.0)
            .pad(0.0, 12.0)
            .height(Length::Px(ROW))
            .width(Length::Px(WIDTH - 44.0))
            .radius(13.0)
            .fill(look.glow()),
        );
    }
    let room = ROWS - rows.len();
    for (place, item) in launcher.shown().take(room) {
        let is_chosen = place == launcher.chosen && launcher.sum.is_none();
        let (ink, soft) = if is_chosen {
            (look.on_accent, look.on_accent.fade(0.78))
        } else {
            (look.text, look.muted)
        };
        let title = text(item.title.clone(), 14.0, ink).weight(600);
        let words = if item.detail.is_empty() {
            title
        } else {
            column([title, text(item.detail.clone(), SMALL, soft)]).gap(1.0)
        };
        let mut parts: Vec<View> = sign(state, &item.sign, LARGE_ICON).into_iter().collect();
        parts.push(words.wide());
        if is_chosen {
            parts.push(icon(Icon::CornerDownLeft, 15.0, soft));
        }
        let line = row(parts)
            .gap(14.0)
            .pad(0.0, 12.0)
            .height(Length::Px(ROW))
            .width(Length::Px(WIDTH - 44.0))
            .radius(13.0)
            .on(Message::Row(place));
        rows.push(if is_chosen {
            line.fill(look.glow())
        } else {
            line.hover(look.raised.fade(0.7))
        });
    }
    if rows.is_empty() {
        let words = match launcher.mode {
            Mode::Clipboard => "Nothing was copied, or cliphist does not run",
            _ => "Nothing was found",
        };
        rows.push(
            zestshell_ui::centred(quiet(words, look))
                .width(Length::Px(WIDTH - 44.0))
                .height(Length::Px(ROW)),
        );
    }
    let shown = if launcher.mode == Mode::Ask {
        launcher.total().clamp(1, ROWS)
    } else {
        ROWS
    };
    let height = shown as f32 * (ROW + 2.0) - 2.0;
    row([
        column(rows)
            .gap(2.0)
            .height(Length::Px(height))
            .width(Length::Px(WIDTH - 44.0))
            .place(zestshell_ui::Align::Start, zestshell_ui::Align::Start),
        position(state, launcher.first, ROWS, launcher.len(), height),
    ])
    .gap(6.0)
    .on_wheel(Message::Rows(-2), Message::Rows(2))
}

pub fn launcher(state: &State) -> View {
    let look = &state.look;
    let Some(launcher) = &state.launcher else {
        return space();
    };
    let mut parts = vec![entry_line(
        state,
        &launcher.query,
        &launcher.prompt,
        WIDTH - 34.0,
    )];
    if launcher.mode == Mode::Ask {
        if !launcher.message.is_empty() {
            parts.push(text(&launcher.message, BODY, look.muted).lines(4));
        }
    } else {
        let tabs = Mode::TABS
            .into_iter()
            .map(|mode| chip(mode.title(), mode == launcher.mode, look).on(Message::Launch(mode)));
        let mut line: Vec<View> = tabs.collect();
        line.push(space().wide());
        line.push(quiet(launcher.len().to_string(), look));
        parts.push(row(line).gap(6.0).width(Length::Px(WIDTH - 34.0)));
    }
    parts.push(rows(state, launcher));
    let inside = column(parts)
        .gap(12.0)
        .pad(17.0, 17.0)
        .width(Length::Px(WIDTH));
    sheet(look, inside).radius(22.0)
}
