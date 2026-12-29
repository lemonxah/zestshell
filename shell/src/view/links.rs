use super::dialog::{button, head, tile};
use super::{BODY, SMALL, View, words};
use crate::dialog::Dialog;
use crate::links::{Form, Spot, Step};
use crate::look::Look;
use crate::message::Message;
use crate::secret::Secret;
use crate::services::join::{Inner, Method, Security, Trust};
use crate::services::pairing::{Ask, DIGITS, Pairing};
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{Align, Colour, Icon, Length, Live, Role, centred, column, row, space, text};

pub const WIDTH: f32 = 560.0;
pub const TALLEST: f32 = 660.0;
const BOX: f32 = 40.0;
const ROUND: f32 = 12.0;
const GAP: f32 = 12.0;
const DOT: f32 = 7.0;
const STATUS: f32 = 34.0;
const DIGIT: (f32, f32) = (44.0, 54.0);
const MOST_DIGITS: usize = 8;
const LONG: usize = 58;
const SHORT: usize = 26;

enum Shown<'a> {
    Text(&'a str),
    Dots(&'a Secret),
}

struct Line<'a> {
    label: &'a str,
    shown: Shown<'a>,
    hint: &'a str,
    most: usize,
    is_here: bool,
    press: Option<Message>,
}

fn labelled(label: &str, inside: View, ink: Colour) -> View {
    column([text(label, SMALL, ink), inside]).gap(4.0).wide()
}

fn end_of(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_owned();
    }
    let end = text.chars().skip(count + 1 - most);
    std::iter::once('…').chain(end).collect()
}

fn well(parts: Vec<View>, is_here: bool, look: &Look) -> View {
    let edge = if is_here {
        look.accent.fade(0.75)
    } else {
        look.line()
    };
    row(parts)
        .gap(5.0)
        .pad(0.0, 12.0)
        .height(Length::Px(BOX))
        .wide()
        .radius(ROUND)
        .fill(look.well())
        .border(edge, 1.0)
}

fn line(about: Line<'_>, look: &Look) -> View {
    let cursor = space()
        .width(Length::Px(2.0))
        .height(Length::Px(18.0))
        .fill(look.accent.fade(if about.is_here { 1.0 } else { 0.0 }));
    let (ink, soft) = if about.press.is_some() {
        (look.text, look.muted)
    } else {
        (look.muted.fade(0.5), look.muted.fade(0.5))
    };
    let dot = || {
        space()
            .width(Length::Px(DOT))
            .height(Length::Px(DOT))
            .radius(DOT / 2.0)
            .fill(ink)
    };
    let (role, value) = match &about.shown {
        Shown::Dots(secret) => (
            Role::PasswordInput,
            "•".repeat(secret.letters().min(about.most * 3 / 5)),
        ),
        Shown::Text(words) => (Role::TextInput, (*words).to_owned()),
    };
    let mut parts = Vec::new();
    match about.shown {
        Shown::Dots(secret) if !secret.is_empty() => {
            let count = secret.letters().min(about.most * 3 / 5);
            parts.extend(std::iter::repeat_with(dot).take(count));
            parts.push(cursor);
        }
        Shown::Text(words) if !words.is_empty() => {
            let words = text(end_of(words, about.most), BODY, ink);
            parts.push(row([words, cursor]).gap(1.0).wide());
        }
        _ => {
            let hint = text(about.hint, BODY, soft.fade(0.6));
            parts.push(row([cursor, hint]).gap(1.0).wide());
        }
    }
    let well = well(parts, about.is_here, look)
        .role(role)
        .name(about.label)
        .about(about.hint)
        .value(value)
        .focused(about.is_here);
    let well = match about.press {
        Some(message) => well.on(message),
        None => well,
    };
    labelled(about.label, well, soft)
}

fn choice<const N: usize>(
    label: &str,
    options: [(&str, bool, Option<Step>); N],
    is_here: bool,
    look: &Look,
) -> View {
    let cells = options.map(|(name, is_on, step)| {
        let ink = match (&step, is_on) {
            (_, true) => look.on_accent,
            (None, _) => look.muted.fade(0.5),
            _ => look.text,
        };
        let cell = centred(text(name, SMALL, ink).weight(600))
            .wide()
            .height(Length::Px(BOX - 8.0))
            .radius(ROUND - 4.0);
        let cell = words::choice(cell, is_on).focused(is_here && is_on);
        match step {
            _ if is_on => cell.fill(look.glow()),
            Some(step) => cell.hover(look.raised).on(Message::Link(step)),
            None => cell,
        }
    });
    let edge = if is_here {
        look.accent.fade(0.75)
    } else {
        look.line()
    };
    let cells = row(cells)
        .gap(4.0)
        .pad(4.0, 4.0)
        .height(Length::Px(BOX))
        .wide()
        .radius(ROUND)
        .fill(look.well())
        .border(edge, 1.0)
        .role(Role::RadioGroup)
        .name(label);
    labelled(label, cells, look.muted)
}

fn pair(left: View, right: View) -> View {
    row([left, right]).gap(GAP).wide()
}

fn status(words: &str, ink: Colour) -> View {
    row([text(words, SMALL, ink)
        .lines(2)
        .wide()
        .live(Live::Assertive)])
    .height(Length::Px(STATUS))
    .wide()
}

fn answers(no: &str, yes: &str, can: bool, is_yes: bool, look: &Look) -> View {
    let accept = can.then_some(Message::Decide(true));
    row([
        button(no, !is_yes, Some(Message::Decide(false)), look),
        button(yes, is_yes, accept, look),
    ])
    .gap(10.0)
    .wide()
}

fn login(form: &Form, look: &Look) -> Vec<View> {
    let join = &form.join;
    let is_here = |spot: Spot| form.at == spot && !form.is_waiting;
    let field = |spot: Spot, label: &str, hint: &str, is_on: bool| {
        let about = Line {
            label,
            shown: Shown::Text(form.text(spot)),
            hint,
            most: SHORT,
            is_here: is_here(spot),
            press: is_on.then_some(Message::Link(Step::To(spot))),
        };
        line(about, look)
    };
    let method = |name, method| (name, join.method == method, Some(Step::Method(method)));
    let inner = |name, inner, is_on: bool| {
        let step = is_on.then_some(Step::Inner(inner));
        (name, join.inner == inner, step)
    };
    let trust = |name, trust| (name, join.trust == trust, Some(Step::Trust(trust)));
    let is_tls = join.method == Method::Tls;
    let checks = join.trust != Trust::Anyone;
    let domain = || {
        let hint = tr!("Optional, radius.example.org");
        field(Spot::Domain, tr!("Name of the server"), hint, checks)
    };
    let password = Line {
        label: if is_tls {
            tr!("Password of the private key")
        } else {
            tr!("Password")
        },
        shown: Shown::Dots(&join.password),
        hint: if is_tls {
            tr!("Empty if it has none")
        } else {
            ""
        },
        most: SHORT,
        is_here: is_here(Spot::Password),
        press: Some(Message::Link(Step::To(Spot::Password))),
    };
    vec![
        pair(
            choice(
                tr!("Method"),
                [
                    method("PEAP", Method::Peap),
                    method("TTLS", Method::Ttls),
                    method("TLS", Method::Tls),
                ],
                is_here(Spot::Method),
                look,
            ),
            if is_tls {
                domain()
            } else {
                choice(
                    tr!("Inner authentication"),
                    [
                        inner("MSCHAPv2", Inner::Mschapv2, true),
                        inner("PAP", Inner::Pap, join.method == Method::Ttls),
                    ],
                    is_here(Spot::Inner),
                    look,
                )
            },
        ),
        pair(
            field(Spot::User, tr!("User"), "", true),
            line(password, look),
        ),
        if is_tls {
            let hint = tr!("A .pem or .p12 file");
            let same = tr!("Empty if in the same file");
            pair(
                field(Spot::Certificate, tr!("Client certificate"), hint, true),
                field(Spot::Key, tr!("Private key"), same, true),
            )
        } else {
            let hint = tr!("Optional");
            pair(
                field(Spot::Anonymous, tr!("Anonymous identity"), hint, true),
                domain(),
            )
        },
        pair(
            choice(
                tr!("Certificate of the server"),
                [
                    trust(tr!("System"), Trust::System),
                    trust(tr!("File"), Trust::File),
                    trust(tr!("No check"), Trust::Anyone),
                ],
                is_here(Spot::Trust),
                look,
            ),
            field(
                Spot::Authority,
                tr!("File of the authority"),
                "/etc/ssl/ca.pem",
                join.trust == Trust::File,
            ),
        ),
    ]
}

pub fn title(state: &State, dialog: Dialog) -> Option<String> {
    let links = &state.links;
    let title = match dialog {
        Dialog::Join => {
            let join = &links.form.as_ref()?.join;
            if join.is_hidden {
                tr!("Hidden network").into()
            } else if join.security == Security::Enterprise {
                tr!("Log in to {}", join.name)
            } else {
                tr!("Connect to {}", join.name)
            }
        }
        Dialog::Secrets => tr!("Password for {}", links.asked.as_ref()?.name),
        Dialog::Pairing => asks(links.pairing.as_ref()?),
        Dialog::Confirm | Dialog::Login => return None,
    };
    Some(title)
}

fn asks(pairing: &Pairing) -> String {
    let name = &pairing.name;
    match &pairing.ask {
        Ask::Pin => tr!("Enter the PIN of {}", name),
        Ask::Passkey => tr!("Enter the code of {}", name),
        Ask::ShownPin(_) | Ask::ShownPasskey(..) => tr!("Type this code on {}", name),
        Ask::Same(_) | Ask::Pair => tr!("Pair with {}?", name),
        Ask::Service(_) => tr!("Allow {} to connect?", name),
    }
}

pub fn join(state: &State) -> Option<Vec<View>> {
    let look = &state.look;
    let form = state.links.form.as_ref()?;
    let join = &form.join;
    let is_here = |spot: Spot| form.at == spot && !form.is_waiting;
    let title = title(state, Dialog::Join)?;
    let mut parts = Vec::new();
    if join.is_hidden {
        let words = tr!("Networks that do not show their name");
        parts.push(head(tile(Icon::Wifi, look), &title, words, look));
        let name = Line {
            label: tr!("Name"),
            shown: Shown::Text(&join.name),
            hint: tr!("The exact name"),
            most: LONG,
            is_here: is_here(Spot::Name),
            press: Some(Message::Link(Step::To(Spot::Name))),
        };
        let kind = |name, kind| (name, join.security == kind, Some(Step::Security(kind)));
        parts.push(line(name, look));
        parts.push(choice(
            tr!("Security"),
            [
                kind(tr!("None"), Security::Open),
                kind(tr!("WPA personal"), Security::Personal),
                kind(tr!("Enterprise (802.1X)"), Security::Enterprise),
            ],
            is_here(Spot::Security),
            look,
        ));
    } else {
        let words = match join.security {
            Security::Open => tr!("This network needs no password"),
            Security::Personal => tr!("This network needs a password"),
            Security::Enterprise => {
                tr!("This network needs a user and a password or a certificate")
            }
        };
        parts.push(head(tile(Icon::Wifi, look), &title, words, look));
    }
    match join.security {
        Security::Open => {}
        Security::Personal => {
            let password = Line {
                label: tr!("Password"),
                shown: Shown::Dots(&join.password),
                hint: tr!("8 to 63 characters"),
                most: LONG,
                is_here: is_here(Spot::Password),
                press: Some(Message::Link(Step::To(Spot::Password))),
            };
            parts.push(line(password, look));
        }
        Security::Enterprise => parts.extend(login(form, look)),
    }
    let is_login = join.security == Security::Enterprise;
    let is_open = is_login && join.trust == Trust::Anyone;
    let has_no_name = is_login && join.trust == Trust::System && join.domain.trim().is_empty();
    let (words, ink) = match &form.problem {
        _ if form.is_waiting => (tr!("Connecting"), look.muted),
        Some(problem) => (problem.as_str(), look.danger),
        None if state.caps_lock => (tr!("Caps lock is on"), look.warning),
        None if is_open => (
            tr!("Without the check, another network with this name can read the password"),
            look.warning,
        ),
        None if has_no_name => (
            tr!("Without the name of the server, every server with a valid certificate is trusted"),
            look.warning,
        ),
        None => ("", look.muted),
    };
    parts.push(status(words, ink));
    let can = !form.is_waiting;
    parts.push(answers(tr!("Cancel"), tr!("Connect"), can, true, look));
    Some(parts)
}

pub fn secrets(state: &State) -> Option<Vec<View>> {
    let look = &state.look;
    let links = &state.links;
    let asked = links.asked.as_ref()?;
    let title = title(state, Dialog::Secrets)?;
    let sign = if asked.is_vpn {
        Icon::Shield
    } else {
        Icon::Wifi
    };
    let mut parts = vec![head(tile(sign, look), &title, &asked.text, look)];
    let fields = asked.fields.iter().enumerate().map(|(at, field)| {
        let about = Line {
            label: &field.label,
            shown: if field.is_shown {
                Shown::Text(field.value.text())
            } else {
                Shown::Dots(&field.value)
            },
            hint: "",
            most: 40,
            is_here: at == links.field,
            press: Some(Message::Link(Step::Field(at))),
        };
        line(about, look)
    });
    parts.push(column(fields).gap(GAP).wide());
    let (words, ink) = if state.caps_lock {
        (tr!("Caps lock is on"), look.warning)
    } else if asked.is_again {
        (tr!("The last password was not accepted"), look.danger)
    } else {
        ("", look.muted)
    };
    parts.push(status(words, ink));
    parts.push(answers(tr!("Cancel"), tr!("Connect"), true, true, look));
    Some(parts)
}

fn question(no: &str, yes: &str, is_yes: bool, look: &Look) -> View {
    let answer = |label: &str, is_accept: bool| {
        let is_chosen = is_accept == is_yes;
        let press = Some(Message::Decide(is_accept));
        button(label, is_chosen, press, look).focused(is_chosen)
    };
    row([answer(no, false), answer(yes, true)]).gap(10.0).wide()
}

fn spelled(code: &str) -> String {
    let letters: Vec<String> = code.chars().map(String::from).collect();
    letters.join(" ")
}

fn digits(code: &str, count: usize, marked: usize, look: &Look) -> View {
    let mut letters = code.chars();
    let boxes = (0..count).map(|at| {
        let letter = letters.next().map(String::from).unwrap_or_default();
        let is_marked = at < marked;
        let (fill, edge) = if is_marked {
            (look.accent.fade(0.25), look.accent)
        } else {
            (look.well(), look.line())
        };
        centred(text(letter, 24.0, look.text).weight(700))
            .width(Length::Px(DIGIT.0))
            .height(Length::Px(DIGIT.1))
            .radius(ROUND)
            .fill(fill)
            .border(edge, 1.0)
    });
    centred(row(boxes).gap(8.0))
        .wide()
        .role(Role::Label)
        .name(spelled(code))
}

fn code(code: &str, marked: usize, look: &Look) -> View {
    let count = code.chars().count();
    if count <= MOST_DIGITS {
        return digits(code, count, marked, look);
    }
    let words = text(code, 24.0, look.text).weight(700).align(Align::Middle);
    centred(words)
        .wide()
        .height(Length::Px(DIGIT.1))
        .radius(ROUND)
        .fill(look.well())
        .role(Role::Label)
        .name(spelled(code))
}

pub fn pairing(state: &State) -> Option<Vec<View>> {
    let look = &state.look;
    let links = &state.links;
    let pairing = links.pairing.as_ref()?;
    let title = title(state, Dialog::Pairing)?;
    let words = match &pairing.ask {
        Ask::Pin => {
            tr!("It is shown on the device or in its manual. Many devices use 0000 or 1234").into()
        }
        Ask::Passkey => tr!("The device shows 6 digits").into(),
        Ask::ShownPin(_) | Ask::ShownPasskey(..) => tr!("Then press Enter on the device").into(),
        Ask::Same(_) => tr!("Check that the device shows the same code").into(),
        Ask::Pair => tr!("The device asks to be paired with this computer").into(),
        Ask::Service(service) => tr!(
            "It asks for: {}. It is trusted afterwards and does not ask again",
            service
        ),
    };
    let sign = tile(Icon::Bluetooth, look);
    let mut parts = vec![head(sign, &title, &words, look)];
    match &pairing.ask {
        Ask::Pin => {
            let pin = Line {
                label: "PIN",
                shown: Shown::Text(&links.code),
                hint: tr!("Up to 16 characters"),
                most: 40,
                is_here: true,
                press: Some(Message::Nothing),
            };
            parts.push(line(pin, look));
        }
        Ask::Passkey => {
            let typed = links.code.chars().count();
            let field = digits(&links.code, DIGITS, typed, look)
                .role(Role::TextInput)
                .name(tr!("Code"))
                .value(&links.code)
                .focused(true);
            parts.push(field);
        }
        Ask::ShownPin(pin) => parts.push(code(pin, 0, look)),
        Ask::ShownPasskey(passkey, typed) => {
            parts.push(code(&format!("{passkey:06}"), *typed, look));
        }
        Ask::Same(passkey) => parts.push(code(&format!("{passkey:06}"), 0, look)),
        Ask::Pair | Ask::Service(_) => {}
    }
    parts.push(match &pairing.ask {
        ask if ask.is_shown() => {
            let cancel = Some(Message::Decide(false));
            row([button(tr!("Cancel"), false, cancel, look).focused(true)]).wide()
        }
        ask if ask.is_typed() => answers(
            tr!("Cancel"),
            tr!("Pair"),
            !links.code.is_empty(),
            true,
            look,
        ),
        Ask::Service(_) => question(tr!("Refuse"), tr!("Allow"), links.is_yes, look),
        _ => question(tr!("Refuse"), tr!("Pair"), links.is_yes, look),
    });
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::services::secrets::{Asked, Field};
    use zestshell_ui::{Board, Canvas, Fonts, Rect, Size};

    const ROOM: Size = Size::new(1000.0, 1000.0);

    fn state() -> State {
        let (orders, _) = tokio::sync::mpsc::unbounded_channel();
        State::bare(Config::default(), Look::default(), orders)
    }

    fn places(state: &State, fonts: &mut Fonts) -> (Size, Vec<(String, Rect)>) {
        let mut board = Board::default();
        board.show(super::super::dialog::dialog(state, state.dialog().unwrap()));
        let size = board.size(ROOM, fonts, 1.0);
        let mut data = vec![0; size.width as usize * size.height as usize * 4];
        let (width, height) = (size.width as u32, size.height as u32);
        let mut canvas = Canvas::new(&mut data, width, height, 1.0).unwrap();
        board.draw(&mut canvas, size, fonts, Colour::NONE);
        let to = |spot| Message::Link(Step::To(spot));
        let parts = [
            Message::Decide(false),
            Message::Decide(true),
            Message::Link(Step::Field(0)),
            Message::Link(Step::Field(1)),
            to(Spot::Name),
            to(Spot::User),
            to(Spot::Password),
            to(Spot::Anonymous),
            to(Spot::Domain),
            to(Spot::Certificate),
            to(Spot::Key),
        ];
        let places = parts
            .into_iter()
            .filter_map(|message| Some((format!("{message:?}"), board.place_of(&message)?)))
            .collect();
        (size, places)
    }

    fn form(state: &mut State) -> &mut Form {
        state.links.form.as_mut().unwrap()
    }

    #[test]
    fn nothing_moves_in_the_form_while_it_is_filled_and_checked() {
        let fonts = &mut Fonts::new("sans-serif");
        for (name, method) in [
            (None, Method::Peap),
            (None, Method::Tls),
            (Some("Office".to_owned()), Method::Ttls),
        ] {
            let mut state = state();
            state.links.form = Some(Form::new(name));
            let join = &mut form(&mut state).join;
            (join.security, join.method) = (Security::Enterprise, method);
            let first = places(&state, fonts);
            assert!(first.0.height <= TALLEST, "{:?}", first.0);
            assert!(first.1.len() >= 6, "{first:?}");
            state.caps_lock = true;
            let long = "a very long value ".repeat(20);
            let join = &mut form(&mut state).join;
            join.user.clone_from(&long);
            join.domain.clone_from(&long);
            join.certificate.clone_from(&long);
            join.password.add(&long);
            assert_eq!(places(&state, fonts), first);
            form(&mut state).join.trust = Trust::File;
            assert_eq!(places(&state, fonts), first);
            form(&mut state).problem = Some("The network does not accept this. ".repeat(9));
            form(&mut state).at = Spot::Trust;
            assert_eq!(places(&state, fonts), first);
            form(&mut state).is_waiting = true;
            let waiting = places(&state, fonts);
            assert_eq!(waiting.0, first.0);
            let accept = format!("{:?}", Message::Decide(true));
            let rest = first.1.iter().filter(|(name, _)| *name != accept);
            assert!(waiting.1.iter().eq(rest));
        }
    }

    #[test]
    fn the_form_grows_only_downwards_and_stays_on_the_monitor() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = state();
        state.links.form = Some(Form::new(None));
        let name = format!("{:?}", Message::Link(Step::To(Spot::Name)));
        let top = |places: &(Size, Vec<(String, Rect)>)| {
            let found = places.1.iter().find(|(known, _)| *known == name);
            found.unwrap().1
        };
        let first = top(&places(&state, fonts));
        for security in [Security::Open, Security::Enterprise, Security::Personal] {
            form(&mut state).join.security = security;
            let now = places(&state, fonts);
            assert_eq!(top(&now), first);
            assert!(now.0.height <= TALLEST, "{:?}", now.0);
        }
    }

    #[test]
    fn nothing_moves_while_secrets_are_typed() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = state();
        let field = |label: &str| Field {
            label: label.into(),
            ..Field::default()
        };
        state.links.asked = Some(Asked {
            name: "Work".into(),
            is_vpn: true,
            fields: vec![field("Password"), field("Code")],
            ..Asked::default()
        });
        let first = places(&state, fonts);
        assert_eq!(first.1.len(), 4);
        state.links.field = 1;
        state.caps_lock = true;
        let asked = state.links.asked.as_mut().unwrap();
        asked.is_again = true;
        asked.fields[0].value.add(&"a".repeat(300));
        assert_eq!(places(&state, fonts), first);
        state.caps_lock = false;
        assert_eq!(places(&state, fonts), first);
    }

    #[test]
    fn nothing_moves_when_a_digit_is_typed() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = state();
        let pairing = |ask| Pairing {
            id: 1,
            device: "/a".into(),
            name: "Keyboard K2".into(),
            ask,
            is_own: true,
        };
        state.links.pairing = Some(pairing(Ask::ShownPasskey(42, 0)));
        let first = places(&state, fonts);
        assert_eq!(first.1.len(), 1);
        for typed in 1..=DIGITS {
            state.links.pairing = Some(pairing(Ask::ShownPasskey(42, typed)));
            assert_eq!(places(&state, fonts), first);
        }
        for ask in [Ask::Passkey, Ask::Pin] {
            state.links.pairing = Some(pairing(ask.clone()));
            state.links.code = "1".into();
            let first = places(&state, fonts);
            assert_eq!(first.1.len(), 2);
            state.links.code = "123456".into();
            assert_eq!(places(&state, fonts), first);
            state.links.code.clear();
            assert_eq!(places(&state, fonts).0, first.0, "{ask:?}");
        }
        assert_eq!(state.dialog(), Some(Dialog::Pairing));
    }
}
