use super::words::choice;
use super::{BODY, SMALL, View, chip, links, quiet, sheet};
use crate::dialog::Dialog;
use crate::look::Look;
use crate::message::Message;
use crate::services::polkit::Login;
use crate::state::State;
use zestshell_common::{lang, tr};
use zestshell_ui::{
    Align, Icon, Length, Live, Node, Role, centred, column, icon, row, space, stack, text,
};

const WIDTH: f32 = 440.0;
const EDGE: f32 = 22.0;
const SIGN: f32 = 52.0;
const DOT: f32 = 8.0;
const DOTS: usize = 22;
const STATUS: f32 = 36.0;

pub fn dialog(state: &State, dialog: Dialog) -> View {
    let parts = match dialog {
        Dialog::Confirm => confirm(state),
        Dialog::Login => login(state),
        Dialog::Pairing => links::pairing(state),
        Dialog::Secrets => links::secrets(state),
        Dialog::Join => links::join(state),
    };
    let width = if dialog == Dialog::Join {
        links::WIDTH
    } else {
        WIDTH
    };
    let Some(parts) = parts else {
        return space();
    };
    let inside = column(parts)
        .gap(16.0)
        .pad(EDGE, EDGE)
        .width(Length::Px(width));
    sheet(&state.look, inside).radius(24.0)
}

pub fn button(label: &str, is_main: bool, press: Option<Message>, look: &Look) -> View {
    let ink = match (&press, is_main) {
        (None, _) => look.muted.fade(0.5),
        (_, true) => look.on_accent,
        (_, false) => look.text,
    };
    let button = centred(text(label, BODY, ink).weight(650))
        .wide()
        .height(Length::Px(42.0))
        .radius(13.0);
    match press {
        None => button.fill(look.well()).role(Role::Button),
        Some(message) if is_main => button.fill(look.glow()).on(message),
        Some(message) => button.fill(look.well()).hover(look.raised).on(message),
    }
}

pub fn head(sign: View, title: &str, words: &str, look: &Look) -> View {
    let mut lines = vec![text(title, 17.0, look.text).weight(700).lines(2).wide()];
    if !words.is_empty() {
        lines.push(text(words, BODY, look.muted).lines(5).wide());
    }
    row([
        sign.place(Align::Start, Align::Start),
        column(lines).gap(5.0).wide(),
    ])
    .gap(16.0)
    .wide()
}

pub fn tile(sign: Icon, look: &Look) -> View {
    centred(icon(sign, 24.0, look.accent))
        .width(Length::Px(SIGN))
        .height(Length::Px(SIGN))
        .radius(16.0)
        .fill(look.well())
}

fn confirm(state: &State) -> Option<Vec<View>> {
    let look = &state.look;
    let confirm = state.confirm.as_ref()?;
    let about = &confirm.about;
    let sign = if about.seconds == 0 {
        tile(Icon::Info, look)
    } else {
        let part = confirm.left as f32 / about.seconds as f32;
        let number = text(confirm.left.to_string(), 17.0, look.text)
            .weight(700)
            .name(tr!("{} seconds left", confirm.left));
        stack([
            Node::ring(part, SIGN, 4.0, look.accent, look.track()),
            centred(number)
                .width(Length::Px(SIGN))
                .height(Length::Px(SIGN)),
        ])
        .width(Length::Px(SIGN))
        .height(Length::Px(SIGN))
    };
    let answer = |label: &str, is_yes: bool| {
        let is_chosen = confirm.is_yes == is_yes;
        button(label, is_chosen, Some(Message::Decide(is_yes)), look).focused(is_chosen)
    };
    Some(vec![
        head(sign, &about.question, &about.text, look),
        row([answer(&about.no, false), answer(&about.yes, true)])
            .gap(10.0)
            .wide(),
    ])
}

fn entry(state: &State, login: &Login) -> View {
    let look = &state.look;
    let can_type = login.prompt.is_some() && !login.is_checking;
    let is_shown = login.prompt.as_ref().is_some_and(|prompt| prompt.is_shown);
    let cursor = || {
        let colour = if can_type {
            look.accent
        } else {
            look.accent.fade(0.0)
        };
        space()
            .width(Length::Px(2.0))
            .height(Length::Px(20.0))
            .fill(colour)
    };
    let mut parts: Vec<View> = Vec::new();
    if state.secret.is_empty() {
        let words = login.prompt.as_ref().map_or("", |prompt| &prompt.text);
        let words = lang::known(words).unwrap_or(words);
        parts.push(cursor());
        parts.push(text(words, 14.0, look.muted.fade(0.7)).wide());
    } else if is_shown {
        parts.push(text(state.secret.text(), 14.0, look.text));
        parts.push(cursor());
    } else {
        let dot = || {
            space()
                .width(Length::Px(DOT))
                .height(Length::Px(DOT))
                .radius(DOT / 2.0)
                .fill(look.text)
        };
        let count = state.secret.letters().min(DOTS);
        parts.extend(std::iter::repeat_with(dot).take(count));
        parts.push(cursor());
    }
    let caps = if state.caps_lock {
        icon(Icon::ArrowBigUpDash, 18.0, look.warning)
    } else {
        space().width(Length::Px(18.0)).height(Length::Px(18.0))
    };
    row([
        icon(Icon::LockKeyhole, 18.0, look.accent),
        row(parts).gap(6.0).wide(),
        caps,
    ])
    .gap(12.0)
    .pad(0.0, 16.0)
    .height(Length::Px(48.0))
    .wide()
    .radius(14.0)
    .fill(look.well())
    .border(look.accent.fade(if can_type { 0.7 } else { 0.25 }), 1.0)
    .role(if is_shown {
        Role::TextInput
    } else {
        Role::PasswordInput
    })
    .name(login.prompt.as_ref().map_or(tr!("Password"), |it| &it.text))
    .value(if is_shown {
        state.secret.text().to_owned()
    } else {
        "•".repeat(state.secret.letters().min(DOTS))
    })
    .focused(can_type)
}

fn status(state: &State, login: &Login) -> View {
    let look = &state.look;
    let (words, colour) = match &login.remark {
        _ if login.is_checking => (tr!("Checking"), look.muted),
        Some(remark) if remark.is_error => (remark.text.as_str(), look.danger),
        Some(remark) => (remark.text.as_str(), look.text),
        None if state.caps_lock => (tr!("Caps lock is on"), look.warning),
        None => ("", look.muted),
    };
    let words = text(words, SMALL, colour).lines(2).wide();
    row([words.live(Live::Assertive)])
        .height(Length::Px(STATUS))
        .wide()
}

fn login(state: &State) -> Option<Vec<View>> {
    let look = &state.look;
    let login = state.login.as_ref()?;
    let user = login.users.get(login.user)?;
    let title = if user.id == state.user {
        tr!("Your password is needed").to_owned()
    } else {
        tr!("The password of {} is needed", user.label)
    };
    let mut parts = vec![head(tile(Icon::Lock, look), &title, &login.message, look)];
    let words = [login.program.as_str(), login.action.as_str()];
    let words: Vec<&str> = words.into_iter().filter(|word| !word.is_empty()).collect();
    if !words.is_empty() {
        parts.push(quiet(words.join("  ·  "), look).wide());
    }
    if login.users.len() > 1 {
        let users = login.users.iter().enumerate().take(4);
        let chips = users.map(|(at, user)| {
            choice(chip(&user.label, at == login.user, look), at == login.user)
                .at_most(180.0)
                .on(Message::Account(at))
        });
        parts.push(row(chips.collect::<Vec<_>>()).gap(6.0).wide());
    }
    parts.push(
        column([entry(state, login), status(state, login)])
            .gap(6.0)
            .wide(),
    );
    let can = login.is_stopped || login.prompt.is_some() && !login.is_checking;
    let label = if login.is_stopped {
        tr!("Try again")
    } else {
        tr!("Allow")
    };
    parts.push(
        row([
            button(tr!("Cancel"), false, Some(Message::Decide(false)), look),
            button(label, true, can.then_some(Message::Decide(true)), look),
        ])
        .gap(10.0)
        .wide(),
    );
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::dialog::Confirmation;
    use crate::services::polkit::{Prompt, Remark, User};
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};
    use zestshell_ui::{Board, Canvas, Colour, Fonts, Rect, Size};

    const ROOM: Size = Size::new(1000.0, 800.0);

    fn state() -> State {
        let (orders, _) = tokio::sync::mpsc::unbounded_channel();
        State::bare(Config::default(), Look::default(), orders)
    }

    fn places(state: &State, wanted: Dialog, fonts: &mut Fonts) -> (Size, Vec<Option<Rect>>) {
        let mut board = Board::default();
        board.show(dialog(state, wanted));
        let size = board.size(ROOM, fonts, 1.0);
        let mut data = vec![0; size.width as usize * size.height as usize * 4];
        let (width, height) = (size.width as u32, size.height as u32);
        let mut canvas = Canvas::new(&mut data, width, height, 1.0).unwrap();
        board.draw(&mut canvas, size, fonts, Colour::NONE);
        let buttons = [Message::Decide(false), Message::Decide(true)];
        (
            size,
            buttons.iter().map(|one| board.place_of(one)).collect(),
        )
    }

    #[test]
    fn nothing_moves_while_a_password_is_typed_and_checked() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = state();
        let prompt = Prompt {
            text: "Password".into(),
            is_shown: false,
        };
        state.login = Some(Login {
            message: "Authentication is needed to change the time zone".into(),
            action: "org.freedesktop.timedate1.set-timezone".into(),
            program: "zestshell-system".into(),
            users: vec![User::default()],
            prompt: Some(prompt),
            ..Login::default()
        });
        let first = places(&state, Dialog::Login, fonts);
        assert!(first.1.iter().all(Option::is_some));
        state.caps_lock = true;
        state.secret.add(&"a".repeat(300));
        assert_eq!(places(&state, Dialog::Login, fonts), first);
        let login = state.login.as_mut().unwrap();
        login.remark = Some(Remark {
            text: "The account is locked due to 3 failed logins. (10 minutes left)".repeat(3),
            is_error: true,
        });
        assert_eq!(places(&state, Dialog::Login, fonts), first);
        let login = state.login.as_mut().unwrap();
        (login.prompt, login.is_checking) = (None, true);
        let checking = places(&state, Dialog::Login, fonts);
        assert_eq!((checking.0, checking.1[0]), (first.0, first.1[0]));
        assert_eq!(checking.1[1], None);
    }

    #[test]
    fn nothing_moves_while_a_question_counts_down() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = state();
        let about = Confirmation {
            question: "Keep these display settings?".into(),
            text: "Without an answer they are undone.".into(),
            seconds: 20,
            ..Confirmation::default()
        };
        let (asker, _answer) = UnixStream::pair().unwrap();
        state.confirm(about, asker);
        let first = places(&state, Dialog::Confirm, fonts);
        assert!(first.1.iter().all(Option::is_some));
        let confirm = state.confirm.as_mut().unwrap();
        confirm.is_over(Instant::now() + Duration::from_secs(13));
        confirm.is_yes = false;
        assert_eq!(places(&state, Dialog::Confirm, fonts), first);
    }
}
