use super::launcher::{entry_line, position};
use super::{BODY, SMALL, View, quiet, sheet};
use crate::look::Look;
use crate::message::Message;
use crate::shortcuts::{ROWS, Shortcut, Shown};
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{Align, Length, Role, centred, column, row, space, text};

const COLUMN: f32 = 440.0;
const GAP: f32 = 32.0;
const ROW: f32 = 36.0;
const WIDTH: f32 = 2.0 * COLUMN + GAP;

fn cap(words: &str, look: &Look) -> View {
    row([text(words, SMALL, look.text).weight(600)])
        .pad(3.0, 7.0)
        .radius(6.0)
        .fill(look.raised)
        .border(look.line(), 1.0)
}

fn title(words: &str, look: &Look) -> View {
    let words_below = text(words, BODY, look.accent)
        .weight(700)
        .place(Align::Start, Align::End);
    row([words_below])
        .edges(0.0, 0.0, 5.0, 0.0)
        .width(Length::Px(COLUMN))
        .height(Length::Px(ROW))
        .role(Role::Heading)
        .name(words)
}

fn line(shortcut: &Shortcut, look: &Look) -> View {
    let caps = shortcut.keys.iter().map(|key| cap(key, look));
    row([
        text(&shortcut.title, BODY, look.text).lines(2).wide(),
        row(caps).gap(4.0),
    ])
    .gap(12.0)
    .width(Length::Px(COLUMN))
    .height(Length::Px(ROW))
    .role(Role::ListItem)
    .name(format!("{}, {}", shortcut.title, shortcut.keys.join("+")))
}

pub fn shortcuts(state: &State) -> View {
    let look = &state.look;
    let Some(shortcuts) = &state.shortcuts else {
        return space();
    };
    let height = ROWS as f32 * ROW;
    let count = shortcuts.len();
    let list = if count == 0 {
        centred(quiet(tr!("Nothing was found"), look))
            .width(Length::Px(WIDTH))
            .height(Length::Px(height))
    } else {
        let columns = shortcuts.shown().map(|lines| {
            let lines = lines.into_iter().map(|shown| match shown {
                Shown::Title(words) => title(words, look),
                Shown::Shortcut(shortcut) => line(shortcut, look),
            });
            column(lines.collect::<Vec<_>>())
                .width(Length::Px(COLUMN))
                .height(Length::Px(height))
                .place(Align::Start, Align::Start)
        });
        row(columns)
            .gap(GAP)
            .role(Role::List)
            .name(tr!("Shortcuts"))
    };
    let inside = column([
        entry_line(state, &shortcuts.query, tr!("Search shortcuts"), WIDTH),
        row([list, position(state, shortcuts.first, ROWS, count, height)])
            .gap(8.0)
            .on_scroll(Message::ShortcutRows(-3), Message::ShortcutRows(3)),
    ])
    .gap(8.0)
    .edges(18.0, 8.0, 18.0, 18.0);
    sheet(look, inside).radius(24.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::names::full;
    use zestshell_ui::{Board, Fonts, Size};

    #[test]
    fn the_panel_keeps_its_size_while_the_list_changes() {
        let mut fonts = Fonts::new("sans-serif");
        let mut state = full("");
        let mut sizes = Vec::new();
        for (query, down) in [("", 0), ("", 100), ("window", 0), ("close", 0), ("qqq", 0)] {
            let own = state.shortcuts.as_mut().unwrap();
            own.query = query.into();
            own.search();
            own.scroll(down);
            let mut board = Board::default();
            board.show(shortcuts(&state));
            let size = board.size(Size::new(2000.0, 1200.0), &mut fonts, 1.0);
            sizes.push((size.width, size.height));
        }
        assert!(sizes.iter().all(|size| *size == sizes[0]), "{sizes:?}");
    }
}
