use super::{BODY, SMALL, View, button, chip, dim_chip, heading, image, named, quiet, sheet};
use crate::message::Message;
use crate::services::notes::{Note, Reason, Urgency};
use crate::state::State;
use zestshell_ui::{Align, Icon, Length, centred, column, icon, picture, row, scroll, space, text};

const TOAST: f32 = 380.0;
const PICTURE: f32 = 46.0;

fn ago(seconds: i64) -> String {
    match seconds {
        ..60 => "now".into(),
        60..3600 => format!("{} min", seconds / 60),
        3600..86400 => format!("{} h", seconds / 3600),
        _ => format!("{} d", seconds / 86400),
    }
}

fn note(state: &State, note: &Note, lines: u16) -> View {
    let look = &state.look;
    let found = note.picture.clone().or_else(|| {
        [Some(&note.icon), note.entry.as_ref(), Some(&note.app)]
            .into_iter()
            .flatten()
            .filter(|name| !name.is_empty())
            .find_map(|name| named(state, name, PICTURE))
    });
    let shown = match found {
        Some(found) if note.picture.is_some() => picture(found, PICTURE, PICTURE).radius(12.0),
        Some(found) => image(Some(found), PICTURE, look),
        None => centred(icon(Icon::Bell, 20.0, look.accent))
            .width(Length::Px(PICTURE))
            .height(Length::Px(PICTURE))
            .radius(14.0)
            .fill(look.well()),
    };
    let mut words = vec![
        row([
            text(&note.app, 10.5, look.muted).weight(600).wide(),
            text(ago(state.now - note.time), 10.5, look.muted),
        ])
        .gap(8.0)
        .wide(),
        text(&note.title, 13.5, look.text).weight(700).lines(2),
    ];
    if !note.body.is_empty() {
        words.push(text(&note.body, BODY, look.muted).lines(lines));
    }
    if let Some(part) = note.part {
        words.push(
            row([space()
                .width(Length::Px(240.0 * part))
                .height(Length::Px(6.0))
                .radius(3.0)
                .fill(look.glow())])
            .width(Length::Px(240.0))
            .height(Length::Px(6.0))
            .radius(3.0)
            .fill(look.track()),
        );
    }
    let actions: Vec<View> = note
        .actions
        .iter()
        .filter(|(key, label)| key != "default" && !label.is_empty())
        .take(3)
        .map(|(key, label)| {
            row([text(label, SMALL, look.accent).weight(700).at_most(120.0)])
                .pad(6.0, 12.0)
                .radius(10.0)
                .fill(look.accent.fade(0.14))
                .hover(look.accent.fade(0.28))
                .on(Message::ActNote(note.id, key.clone()))
        })
        .collect();
    if !actions.is_empty() {
        words.push(row(actions).gap(6.0).edges(4.0, 0.0, 0.0, 0.0));
    }
    row([
        shown.place(Align::Start, Align::Start),
        column(words)
            .gap(3.0)
            .wide()
            .place(Align::Start, Align::Start),
        centred(icon(Icon::X, 13.0, look.muted))
            .width(Length::Px(24.0))
            .height(Length::Px(24.0))
            .radius(8.0)
            .hover(look.raised)
            .on(Message::CloseNote(note.id, Reason::Dismissed))
            .place(Align::End, Align::Start),
    ])
    .gap(12.0)
}

pub fn toasts(state: &State) -> View {
    let look = &state.look;
    let toasts = state.notes.toasts.iter().map(|toast| {
        let inside = note(state, &toast.note, 4)
            .pad(14.0, 14.0)
            .width(Length::Px(TOAST))
            .on(Message::OpenNote(toast.note.id))
            .on_right(Message::CloseNote(toast.note.id, Reason::Dismissed));
        let border = match toast.note.urgency {
            Urgency::Critical => look.danger,
            _ => look.accent.fade(0.45),
        };
        sheet(look, inside).border(border, 1.0)
    });
    column(toasts.collect::<Vec<_>>()).gap(10.0)
}

pub fn center(state: &State) -> Vec<View> {
    let look = &state.look;
    let history = &state.notes.history;
    let top = row([
        heading("Notifications", look).wide(),
        button(
            if state.notes.is_quiet {
                Icon::BellOff
            } else {
                Icon::Bell
            },
            if state.notes.is_quiet {
                look.accent
            } else {
                look.text
            },
            look,
        )
        .on(Message::Quiet),
        if history.is_empty() {
            dim_chip("Clear all", look)
        } else {
            chip("Clear all", false, look).on(Message::ClearNotes)
        },
    ])
    .gap(6.0)
    .wide();
    if history.is_empty() {
        let empty = column([
            icon(Icon::Bell, 30.0, look.muted.fade(0.5)).place(Align::Middle, Align::Middle),
            quiet(
                if state.notes.is_quiet {
                    "Do not disturb is on"
                } else {
                    "There are no notifications"
                },
                look,
            ),
        ])
        .gap(10.0);
        return vec![top, centred(empty).wide().height(Length::Px(140.0))];
    }
    let notes = history.iter().map(|entry| {
        note(state, entry, 5)
            .pad(12.0, 12.0)
            .wide()
            .radius(14.0)
            .fill(look.well())
            .hover(look.raised.fade(0.8))
            .on(Message::OpenNote(entry.id))
            .on_right(Message::CloseNote(entry.id, Reason::Dismissed))
    });
    vec![
        top,
        scroll("notes", column(notes.collect::<Vec<_>>()).gap(8.0).wide())
            .edges(0.0, 0.0, 0.0, 0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_short() {
        assert_eq!(ago(-5), "now");
        assert_eq!(ago(120), "2 min");
        assert_eq!(ago(7300), "2 h");
        assert_eq!(ago(200_000), "2 d");
    }
}
