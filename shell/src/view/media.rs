use super::{BODY, SMALL, View, quiet};
use crate::message::Message;
use crate::services::{Order, media};
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{Icon, Length, Role, centred, column, icon, picture, row, text};

const COVER: f32 = 84.0;
const TWO_LINES: f32 = 36.0;

pub fn player(state: &State) -> Vec<View> {
    let look = &state.look;
    let Some(player) = state.players.first() else {
        return Vec::new();
    };
    let art = state.art.as_ref().and_then(|(_, art)| art.clone());
    let cover = match art {
        Some(art) => picture(art, COVER, COVER).radius(12.0),
        None => centred(icon(Icon::Music, 30.0, look.accent))
            .width(Length::Px(COVER))
            .height(Length::Px(COVER))
            .radius(12.0)
            .fill(look.well()),
    };
    let order = |order| Message::Order(Order::Media(player.name.clone(), order));
    let control = |sign: Icon, name: &str, is_ready: bool, message: Message| {
        let ink = if is_ready {
            look.text
        } else {
            look.muted.fade(0.4)
        };
        let part = centred(icon(sign, 17.0, ink))
            .width(Length::Px(36.0))
            .height(Length::Px(32.0))
            .radius(10.0)
            .role(Role::Button)
            .name(name);
        if is_ready {
            part.hover(look.raised).on(message)
        } else {
            part
        }
    };
    let (play, play_name) = if player.is_playing {
        (Icon::Pause, tr!("Pause"))
    } else {
        (Icon::Play, tr!("Play"))
    };
    let about = [player.artist.as_str(), player.album.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ");
    vec![
        row([
            cover,
            column([
                text(player.app.to_uppercase(), 10.0, look.accent).weight(700),
                row([text(&player.title, BODY, look.text).weight(700).lines(2)])
                    .height(Length::Px(TWO_LINES)),
                text(about, SMALL, look.muted),
                row([
                    control(
                        Icon::SkipBack,
                        tr!("Previous title"),
                        player.has_previous,
                        order(media::Order::Previous),
                    ),
                    centred(icon(play, 17.0, look.on_accent))
                        .width(Length::Px(40.0))
                        .height(Length::Px(32.0))
                        .radius(16.0)
                        .fill(look.glow())
                        .on(order(media::Order::PlayPause))
                        .name(play_name),
                    control(
                        Icon::SkipForward,
                        tr!("Next title"),
                        player.has_next,
                        order(media::Order::Next),
                    ),
                ])
                .gap(4.0),
            ])
            .gap(3.0)
            .wide(),
        ])
        .gap(14.0)
        .wide(),
    ]
    .into_iter()
    .chain(
        (state.players.len() > 1)
            .then(|| quiet(tr!("{} more players", state.players.len() - 1), look)),
    )
    .collect()
}
