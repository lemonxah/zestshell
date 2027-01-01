use super::words::tab;
use super::{BODY, LARGE_ICON, SMALL, View, WIDE_ICON, chip, quiet, sheet, sign};
use crate::launcher::{EMOJI_COLUMNS, EMOJI_ROWS, Launcher, Mode, ROWS};
use crate::message::Message;
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{Icon, Length, Role, column, icon, row, space, text};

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
        .role(Role::SearchInput)
        .name(prompt)
        .value(query)
        .focused(true)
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
                    text(
                        tr!("Enter copies the result"),
                        SMALL,
                        look.on_accent.fade(0.8),
                    ),
                ])
                .wide(),
            ])
            .gap(14.0)
            .pad(0.0, 12.0)
            .height(Length::Px(ROW))
            .width(Length::Px(WIDTH - 44.0))
            .radius(13.0)
            .fill(look.glow())
            .role(Role::ListBoxOption)
            .chosen(true)
            .focused(true),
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
        if launcher.mode == Mode::Clipboard {
            let inside = std::mem::take(&mut parts);
            parts.push(zestshell_ui::centred(row(inside)).width(Length::Px(WIDE_ICON)));
        }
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
            .on(Message::Row(place))
            .role(Role::ListBoxOption)
            .chosen(is_chosen)
            .focused(is_chosen)
            .key(format!("{} {}", item.title, item.detail));
        rows.push(if is_chosen {
            line.fill(look.glow())
        } else {
            line.hover(look.raised.fade(0.7))
        });
    }
    if rows.is_empty() {
        let words = match launcher.mode {
            Mode::Clipboard => tr!("Nothing was copied, or cliphist does not run"),
            Mode::Files if launcher.is_looking => tr!("Searching"),
            Mode::Files if launcher.query.is_empty() => tr!("No file was used recently"),
            _ => tr!("Nothing was found"),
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
            .place(zestshell_ui::Align::Start, zestshell_ui::Align::Start)
            .role(Role::ListBox)
            .name(tr!("Results")),
        position(state, launcher.first, ROWS, launcher.len(), height),
    ])
    .gap(6.0)
    .on_scroll(Message::Rows(-2), Message::Rows(2))
}

fn grid(state: &State, launcher: &Launcher) -> View {
    let look = &state.look;
    let width = WIDTH - 44.0;
    let height = ROWS as f32 * (ROW + 2.0) - 2.0;
    let cell = (width - (EMOJI_COLUMNS - 1) as f32 * 2.0) / EMOJI_COLUMNS as f32;
    let shown: Vec<_> = launcher.shown().collect();
    let lines = shown.chunks(EMOJI_COLUMNS).map(|line| {
        let cells = line.iter().map(|(place, item)| {
            let inside = sign(state, &item.sign, LARGE_ICON).unwrap_or_else(space);
            let cell = zestshell_ui::centred(inside)
                .width(Length::Px(cell))
                .height(Length::Px(ROW))
                .radius(13.0)
                .on(Message::Row(*place))
                .role(Role::ListBoxOption)
                .name(&item.title)
                .chosen(*place == launcher.chosen)
                .focused(*place == launcher.chosen)
                .key(&item.title);
            if *place == launcher.chosen {
                cell.fill(look.glow())
            } else {
                cell.hover(look.raised.fade(0.7))
            }
        });
        row(cells.collect::<Vec<_>>()).gap(2.0)
    });
    let cells = EMOJI_ROWS as f32 * (ROW + 2.0);
    let name = if launcher.len() == 0 {
        tr!("Nothing was found")
    } else {
        launcher.chosen_title()
    };
    let inside = column([
        column(lines.collect::<Vec<_>>())
            .gap(2.0)
            .width(Length::Px(width))
            .height(Length::Px(cells))
            .role(Role::ListBox)
            .name(tr!("Results")),
        row([text(name, 14.0, look.text).weight(600).wide()])
            .pad(0.0, 12.0)
            .width(Length::Px(width))
            .height(Length::Px(height - cells)),
    ]);
    let (first, count) = (
        launcher.first / EMOJI_COLUMNS,
        launcher.len().div_ceil(EMOJI_COLUMNS),
    );
    row([inside, position(state, first, EMOJI_ROWS, count, height)])
        .gap(6.0)
        .on_scroll(Message::Rows(-1), Message::Rows(1))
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
        let tabs = Mode::TABS.into_iter().map(|mode| {
            let is_on = mode == launcher.mode;
            tab(chip(mode.title(), is_on, look), is_on).on(Message::Launch(mode))
        });
        let mut line: Vec<View> = tabs.collect();
        line.push(space().wide());
        let count = launcher.len();
        line.push(quiet(count.to_string(), look).name(tr!("{} results", count)));
        parts.push(row(line).gap(6.0).width(Length::Px(WIDTH - 34.0)));
    }
    parts.push(if launcher.mode == Mode::Emoji {
        grid(state, launcher)
    } else {
        rows(state, launcher)
    });
    let inside = column(parts)
        .gap(12.0)
        .pad(17.0, 17.0)
        .width(Length::Px(WIDTH));
    sheet(look, inside).radius(22.0)
}
