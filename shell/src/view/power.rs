use super::{BODY, View, sheet};
use crate::message::{Message, Session};
use crate::state::State;
use zestshell_common::lang;
use zestshell_ui::{Icon, Length, centred, column, icon, row, text};

pub const SESSIONS: [(Session, Icon, &str); 5] = [
    (Session::Lock, Icon::Lock, "Lock"),
    (Session::Sleep, Icon::Moon, "Suspend"),
    (Session::Leave, Icon::LogOut, "Log out"),
    (Session::Restart, Icon::RotateCcw, "Restart"),
    (Session::Off, Icon::Power, "Shut down"),
];

pub fn power(state: &State) -> View {
    let look = &state.look;
    let tiles = SESSIONS
        .into_iter()
        .enumerate()
        .map(|(at, (session, sign, name))| {
            let is_chosen = at == state.power;
            let ink = if is_chosen { look.on_accent } else { look.text };
            let inside = column([
                centred(icon(sign, 30.0, ink)).width(Length::Px(96.0)),
                centred(text(lang::tr(name), BODY, ink).weight(600)).width(Length::Px(96.0)),
            ])
            .gap(14.0);
            let tile = centred(inside)
                .width(Length::Px(116.0))
                .height(Length::Px(116.0))
                .radius(20.0)
                .on(Message::Session(session))
                .focused(is_chosen);
            if is_chosen {
                tile.fill(look.glow())
            } else {
                tile.fill(look.well()).hover(look.raised)
            }
        });
    let inside = row(tiles.collect::<Vec<_>>()).gap(12.0).pad(20.0, 20.0);
    sheet(look, inside).radius(28.0)
}
