pub mod bar;
mod calendar;
pub mod capture;
mod control;
mod dialog;
mod launcher;
mod links;
mod media;
mod menu;
mod mixer;
pub mod notes;
mod papers;
mod power;
mod shortcuts;
mod system;
mod tiling;
mod words;

#[cfg(test)]
pub mod names;

pub use links::TALLEST;
pub use power::SESSIONS;
pub use words::window;

use crate::dialog::Dialog;
use crate::launcher::Sign;
use crate::look::Look;
use crate::message::{Message, Panel};
use crate::services::power::Kind;
use crate::services::sound::Device;
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{
    Align, Colour, Icon, Length, Live, Node, Picture, Role, centred, column, icon, picture, row,
    space, text,
};

pub type View = Node<Message>;

pub const LARGE_ICON: f32 = 34.0;
pub const WIDE_ICON: f32 = 62.0;
pub const SMALL_ICON: f32 = 18.0;
pub const BODY: f32 = 13.0;
pub const SMALL: f32 = 11.5;
pub const TITLE: f32 = 15.0;

const SHADE: Colour = Colour::new(0, 0, 0, 166);

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Bar(String),
    Catcher(String),
    Shade(String),
    Popup(Panel, String, Option<i32>, u32),
    Dialog(Dialog, String),
    Toasts(String),
    Osd(String),
    Name(String),
    Tip(String, i32),
}

impl Place {
    pub fn is_whole(&self) -> bool {
        matches!(self, Self::Catcher(_) | Self::Shade(_))
    }

    pub fn monitor(&self) -> &str {
        match self {
            Self::Bar(name)
            | Self::Catcher(name)
            | Self::Shade(name)
            | Self::Popup(_, name, _, _)
            | Self::Dialog(_, name)
            | Self::Toasts(name)
            | Self::Osd(name)
            | Self::Name(name)
            | Self::Tip(name, _) => name,
        }
    }
}

pub fn build(state: &State, place: &Place) -> View {
    match place {
        Place::Bar(monitor) => bar::bar(state, monitor),
        Place::Catcher(_) => space(),
        Place::Shade(_) => space().fill(SHADE),
        Place::Popup(panel, monitor, ..) => popup(state, *panel, monitor),
        Place::Dialog(wanted, _) => dialog::dialog(state, *wanted),
        Place::Toasts(_) => notes::toasts(state),
        Place::Osd(_) => osd(state),
        Place::Name(monitor) => name(state, monitor),
        Place::Tip(..) => tip(state),
    }
}

fn popup(state: &State, panel: Panel, monitor: &str) -> View {
    let look = &state.look;
    match panel {
        Panel::Launcher => launcher::launcher(state),
        Panel::Papers => papers::papers(state),
        Panel::Control => card(look, 380.0, control::control(state, monitor)),
        Panel::Calendar => card(look, 316.0, calendar::calendar(state)),
        Panel::Notes => card(look, 400.0, notes::center(state)),
        Panel::System => card(look, 320.0, system::system(state)),
        Panel::Media => card(look, 340.0, media::player(state)),
        Panel::Menu => menu::menu(state),
        Panel::Power => power::power(state),
        Panel::Shortcuts => shortcuts::shortcuts(state),
        Panel::Tiling => card(look, tiling::WIDTH, tiling::tiling(state, monitor)),
        Panel::Mixer => mixer::mixer(state),
    }
}

fn sheet(look: &Look, child: View) -> View {
    child
        .fill(look.glass())
        .border(look.line(), 1.0)
        .radius(18.0)
        .glass()
}

fn card(look: &Look, width: f32, children: Vec<View>) -> View {
    let inside = column(children)
        .gap(12.0)
        .pad(16.0, 16.0)
        .width(Length::Px(width));
    sheet(look, inside)
}

fn button(sign: Icon, colour: Colour, look: &Look) -> View {
    centred(icon(sign, 16.0, colour))
        .width(Length::Px(30.0))
        .height(Length::Px(28.0))
        .radius(9.0)
        .hover(look.raised)
}

fn chip(label: &str, is_on: bool, look: &Look) -> View {
    let ink = if is_on { look.on_accent } else { look.text };
    let chip = row([text(label, SMALL, ink).weight(600)])
        .pad(5.0, 11.0)
        .radius(12.0);
    if is_on {
        chip.fill(look.glow())
    } else {
        chip.fill(look.well()).hover(look.raised)
    }
}

fn dim_chip(label: &str, look: &Look) -> View {
    row([text(label, SMALL, look.muted.fade(0.5)).weight(600)])
        .pad(5.0, 11.0)
        .radius(12.0)
        .fill(look.well())
        .role(Role::Button)
}

fn heading(title: &str, look: &Look) -> View {
    text(title, TITLE, look.text)
        .weight(700)
        .role(Role::Heading)
}

fn quiet(words: impl Into<String>, look: &Look) -> View {
    text(words, SMALL, look.muted)
}

pub fn side(state: &State, size: f32) -> u32 {
    (size * state.scale).ceil() as u32
}

fn image(found: Option<Picture>, size: f32, look: &Look) -> View {
    match found {
        Some(found) => picture(found, size, size).whole(),
        None => centred(icon(Icon::AppWindow, size * 0.72, look.muted))
            .width(Length::Px(size))
            .height(Length::Px(size)),
    }
}

fn named(state: &State, name: &str, size: f32) -> Option<Picture> {
    let side = side(state, size);
    state.icons.borrow_mut().get(name, side, state.look.text)
}

fn of_window(state: &State, class: &str, size: f32) -> Option<Picture> {
    let side = side(state, size);
    state
        .icons
        .borrow_mut()
        .of_window(class, side, state.look.text)
}

fn sign(state: &State, sign: &Sign, size: f32) -> Option<View> {
    let look = &state.look;
    match sign {
        Sign::None => None,
        Sign::Named(name) => Some(image(named(state, name, size), size, look)),
        Sign::Window(class) => Some(image(of_window(state, class, size), size, look)),
        Sign::Emoji(emoji) => Some(text(emoji, size * 0.7, look.text)),
        Sign::Copy(id) => {
            let known = state.launcher.as_ref()?.pictures.get(id).cloned();
            Some(match known {
                Some(known) => picture(known, WIDE_ICON, size + 6.0).radius(7.0),
                None => centred(icon(Icon::Image, size * 0.6, look.accent))
                    .width(Length::Px(WIDE_ICON))
                    .height(Length::Px(size + 6.0))
                    .radius(7.0)
                    .fill(look.well()),
            })
        }
        Sign::Drawn(drawn) => Some(
            centred(icon(*drawn, size * 0.6, look.accent))
                .width(Length::Px(size))
                .height(Length::Px(size))
                .radius(size * 0.3)
                .fill(look.well()),
        ),
    }
}

pub fn device_icon(kind: Kind) -> Icon {
    match kind {
        Kind::Mouse => Icon::Mouse,
        Kind::Keyboard => Icon::Keyboard,
        Kind::Headset => Icon::Headphones,
        Kind::Controller => Icon::Gamepad2,
        Kind::Phone => Icon::Smartphone,
        Kind::Other => Icon::BatteryMedium,
    }
}

pub fn volume_icon(device: Option<&Device>) -> Icon {
    match device {
        None => Icon::VolumeX,
        Some(device) if device.is_muted => Icon::VolumeX,
        Some(device) if device.is_headset => Icon::Headphones,
        Some(device) if device.volume <= 0.0 => Icon::Volume,
        Some(device) if device.volume < 0.5 => Icon::Volume1,
        Some(_) => Icon::Volume2,
    }
}

const OSD_WIDTH: f32 = 304.0;

fn name(state: &State, monitor: &str) -> View {
    let look = &state.look;
    let mut lines = vec![text(monitor, 44.0, look.text).weight(700)];
    let models = state.names.as_ref().map(|names| &names.models);
    let model = models.and_then(|models| models.get(monitor));
    if let Some(model) = model.filter(|model| !model.is_empty()) {
        lines.push(text(model, TITLE, look.muted));
    }
    let lines = lines
        .into_iter()
        .map(|line| line.place(Align::Middle, Align::Middle));
    let inside = column(lines).gap(4.0).pad(26.0, 40.0);
    sheet(look, inside).radius(24.0)
}

fn osd(state: &State) -> View {
    let look = &state.look;
    let Some(osd) = &state.osd else {
        return space();
    };
    let mut parts = vec![icon(osd.icon, 20.0, look.accent)];
    match osd.part {
        Some(part) => {
            parts.push(
                row([space()
                    .width(Length::Px(180.0 * part.clamp(0.0, 1.0)))
                    .height(Length::Px(8.0))
                    .radius(4.0)
                    .fill(look.glow())])
                .width(Length::Px(180.0))
                .height(Length::Px(8.0))
                .radius(4.0)
                .fill(look.track()),
            );
            parts.push(
                text(&osd.title, BODY, look.text)
                    .weight(600)
                    .room_for(["100%", tr!("Muted")])
                    .at_most(420.0)
                    .align(Align::End),
            );
        }
        None => parts.push(
            text(&osd.title, BODY, look.text)
                .weight(600)
                .lines(3)
                .at_most(420.0),
        ),
    }
    let inside = row(parts).gap(14.0).pad(14.0, 20.0);
    let is_short = osd.title.chars().count() < 24;
    let inside = if osd.part.is_none() && is_short {
        inside.width(Length::Px(OSD_WIDTH))
    } else {
        inside
    };
    sheet(look, inside)
        .radius(22.0)
        .role(Role::Status)
        .live(Live::Polite)
        .name(words::osd_words(osd))
}

fn tip(state: &State) -> View {
    let look = &state.look;
    let Some(tip) = &state.tip else {
        return space();
    };
    let words = text(&tip.text, 12.0, look.text).lines(16).at_most(360.0);
    sheet(look, row([words]).pad(7.0, 11.0)).radius(10.0)
}

fn gibibytes(bytes: u64) -> f32 {
    bytes as f32 / (1_u64 << 30) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::look::Look;
    use zestshell_ui::{Board, Fonts, Size};

    const ROOM: Size = Size::new(1000.0, 400.0);

    fn width(view: View, fonts: &mut Fonts) -> f32 {
        let mut board = Board::default();
        board.show(view);
        board.size(ROOM, fonts, 1.0).width
    }

    #[test]
    fn the_volume_has_room_for_every_value() {
        let (orders, _) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let mut widths = |font: &str, title: &str| {
            let fonts = &mut Fonts::new(font);
            state.show_osd(Icon::Volume2, title.into(), Some(0.5));
            let words = text(title, BODY, state.look.text).weight(600);
            (width(osd(&state), fonts), width(words, fonts))
        };
        for font in ["sans-serif", "monospace"] {
            let (muted, words) = widths(font, "Muted");
            let (full, number) = widths(font, "100%");
            let others = muted - words.max(number);
            assert!(others >= 20.0 + 180.0 + 2.0 * 14.0 + 2.0 * 20.0, "{others}");
            assert_eq!([full, widths(font, "7%").0], [muted; 2]);
        }
    }
}
