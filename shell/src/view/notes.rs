use super::words::note_words;
use super::{BODY, SMALL, View, button, chip, dim_chip, heading, image, named, quiet};
use crate::look::Look;
use crate::message::Message;
use crate::services::notes::{Note, Reason, Urgency};
use crate::state::State;
use zestshell_common::files;
use zestshell_common::tr;
use zestshell_ui::{
    Align, Icon, Length, Live, Role, centred, column, icon, picture, row, scroll, space, stack,
    text,
};

const STRIPE: f32 = 4.0;
const PICTURE: f32 = 46.0;

fn ago(seconds: i64) -> String {
    match seconds {
        ..60 => tr!("now").into(),
        60..3600 => tr!("{} min", seconds / 60),
        3600..86400 => tr!("{} h", seconds / 3600),
        _ => tr!("{} d", seconds / 86400),
    }
}

fn note(state: &State, look: &Look, note: &Note, lines: u16) -> View {
    let drawn = Icon::named(&note.icon).filter(|_| note.app == files::NAME);
    let found = note.picture.clone().or_else(|| {
        [Some(&note.icon), note.entry.as_ref(), Some(&note.app)]
            .into_iter()
            .flatten()
            .filter(|name| !name.is_empty() && drawn.is_none())
            .find_map(|name| named(state, name, PICTURE))
    });
    let shown = match found {
        Some(found) if note.picture.is_some() => picture(found, PICTURE, PICTURE).radius(12.0),
        Some(found) => image(Some(found), PICTURE, look),
        None => centred(icon(drawn.unwrap_or(Icon::Bell), 20.0, look.accent))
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
            .name(tr!("Close"))
            .place(Align::End, Align::Start),
    ])
    .gap(12.0)
}

pub fn toasts(state: &State) -> View {
    let config = &state.config.notifications;
    let usual = config.dress(&state.look);
    let look = &usual.worn(&state.look);
    let toasts = state.notes.toasts.iter().map(|toast| {
        let (dress, colour, live) = match toast.note.urgency {
            Urgency::Critical => (usual.alarming(look.danger), look.danger, Live::Assertive),
            _ => (usual, usual.halo, Live::Polite),
        };
        let inside = note(state, look, &toast.note, 4);
        let inside = if config.stripe {
            let stripe = space().width(Length::Px(STRIPE)).height(Length::Fill(1.0));
            let stripe = stripe.radius(STRIPE / 2.0).fill(colour);
            stack([inside.wide().edges(0.0, 0.0, 0.0, STRIPE + 10.0), stripe])
        } else {
            inside
        };
        let inside = inside
            .pad(14.0, 14.0)
            .width(Length::Px(config.width as f32))
            .on(Message::OpenNote(toast.note.id))
            .on_right(Message::CloseNote(toast.note.id, Reason::Dismissed));
        dress
            .on(inside)
            .role(Role::Alert)
            .live(live)
            .name(note_words(&toast.note))
            .key(format!("note {}", toast.note.id))
    });
    let mut toasts: Vec<View> = toasts.collect();
    if config.place.is_below() {
        toasts.reverse();
    }
    let spill = usual.spill();
    column(toasts).gap(spill.max(10.0)).pad(spill, spill)
}

pub fn center(state: &State) -> Vec<View> {
    let look = &state.look;
    let history = &state.notes.history;
    let top = row([
        heading(tr!("Notifications"), look).wide(),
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
        .on(Message::Quiet)
        .name(tr!("Do not disturb"))
        .toggled(state.notes.is_quiet),
        if history.is_empty() {
            dim_chip(tr!("Clear all"), look)
        } else {
            chip(tr!("Clear all"), false, look).on(Message::ClearNotes)
        },
    ])
    .gap(6.0)
    .wide();
    if history.is_empty() {
        let empty = column([
            icon(Icon::Bell, 30.0, look.muted.fade(0.5)).place(Align::Middle, Align::Middle),
            quiet(
                if state.notes.is_quiet {
                    tr!("Do not disturb is on")
                } else {
                    tr!("There are no notifications")
                },
                look,
            ),
        ])
        .gap(10.0);
        return vec![top, centred(empty).wide().height(Length::Px(140.0))];
    }
    let notes = history.iter().map(|entry| {
        note(state, look, entry, 5)
            .pad(12.0, 12.0)
            .wide()
            .radius(14.0)
            .fill(look.well())
            .hover(look.raised.fade(0.8))
            .on(Message::OpenNote(entry.id))
            .on_right(Message::CloseNote(entry.id, Reason::Dismissed))
            .role(Role::ListItem)
            .name(note_words(entry))
            .about(ago(state.now - entry.time))
            .key(format!("note {}", entry.id))
    });
    let notes = column(notes.collect::<Vec<_>>()).gap(8.0).wide();
    let notes = notes.role(Role::List).name(tr!("Notifications"));
    vec![top, scroll("notes", notes).edges(0.0, 0.0, 0.0, 0.0)]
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
