use super::words::{choice, tab};
use super::{BODY, SMALL, View, button, heading, image, named, of_window, quiet, sheet};
use crate::config::Programs;
use crate::message::{Message, Panel};
use crate::mixer::{Fold, Tab};
use crate::services::Order;
use crate::services::sound::{
    self, Card, Channel, Device, Kind, LOUDEST, Port, Profile, Side, Stream, Thing,
};
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{
    Align, Icon, Length, Role, centred, column, icon, row, scroll, slider, space, stack, text,
};

const WIDTH: f32 = 580.0;
const HEIGHT: f32 = 590.0;
const EDGE: f32 = 16.0;
const INSIDE: f32 = WIDTH - 2.0 * EDGE;
const GAP: f32 = 8.0;
const BAR: f32 = 10.0;
const COUNT: f32 = Tab::ALL.len() as f32;
const TILE: f32 = (INSIDE - (COUNT - 1.0) * GAP) / COUNT;
const SIGN: f32 = 30.0;
const CHOOSER: f32 = 196.0;
const LABEL: f32 = 70.0;
const SIDE: f32 = 96.0;
const HALF_KNOB: f32 = 7.0;
const CLIPS: f32 = 0.98;

pub fn opener(state: &State) -> Message {
    let command = &state.config.programs.sound;
    if *command == Programs::default().sound {
        Message::Toggle(Panel::Mixer)
    } else {
        Message::Start(command.clone())
    }
}

fn settings(state: &State) -> Message {
    let command = &state.config.programs.settings;
    let is_own = *command == Programs::default().settings;
    Message::Start(if is_own {
        format!("{command} system sound")
    } else {
        command.clone()
    })
}

fn order(order: sound::Order) -> Message {
    Message::Order(Order::Sound(order))
}

fn style(which: Tab) -> (Icon, &'static str, &'static str) {
    match which {
        Tab::Playing => (Icon::Play, tr!("Playing"), tr!("No program plays sound")),
        Tab::Recording => (
            Icon::CircleDot,
            tr!("Recording"),
            tr!("No program records sound"),
        ),
        Tab::Outputs => (
            Icon::Speaker,
            tr!("Outputs"),
            tr!("There is no sound output"),
        ),
        Tab::Inputs => (Icon::Mic, tr!("Inputs"), tr!("There is no microphone")),
        Tab::Cards => (Icon::Cpu, tr!("Devices"), tr!("There is no sound card")),
    }
}

fn tabs(state: &State) -> View {
    let look = &state.look;
    let tiles = Tab::ALL.into_iter().map(|which| {
        let (sign, words, _) = style(which);
        let is_on = state.mixer.tab == which;
        let count = which.count(&state.sound).to_string();
        let ink = if is_on { look.on_accent } else { look.text };
        let soft = if is_on {
            look.on_accent.fade(0.75)
        } else {
            look.muted
        };
        let above = row([
            icon(sign, 16.0, ink),
            text(&count, SMALL, soft).room_for(["00"]).align(Align::End),
        ])
        .gap(4.0);
        let below = text(words, SMALL, ink).weight(600).at_most(TILE - GAP);
        let line = |view: View| centred(view).width(Length::Px(TILE));
        let tile = centred(column([line(above), line(below)]).gap(5.0))
            .width(Length::Px(TILE))
            .height(Length::Px(52.0))
            .radius(14.0);
        let tile = if is_on {
            tile.fill(look.glow())
        } else {
            tile.fill(look.well()).hover(look.raised)
        };
        tab(tile, is_on)
            .on(Message::MixerTab(which))
            .name(words)
            .about(count)
    });
    row(tiles.collect::<Vec<_>>())
        .gap(GAP)
        .width(Length::Px(INSIDE))
        .role(Role::TabList)
        .name(tr!("Mixer"))
}

fn block(state: &State, parts: Vec<View>) -> View {
    column(parts)
        .gap(6.0)
        .edges(10.0, 10.0, 10.0, 12.0)
        .wide()
        .radius(14.0)
        .fill(state.look.well())
}

fn head(sign: View, title: View, below: View, end: View) -> View {
    row([
        centred(sign)
            .width(Length::Px(SIGN))
            .height(Length::Px(SIGN)),
        column([title, below]).gap(1.0).wide(),
        end,
    ])
    .gap(10.0)
    .height(Length::Px(34.0))
    .wide()
}

fn title(state: &State, words: &str) -> View {
    text(words, BODY, state.look.text).weight(700).wide()
}

fn chooser(state: &State, sign: Icon, chosen: &str, name: String, fold: Fold) -> View {
    let look = &state.look;
    let is_open = state.mixer.is_open(fold);
    let arrow = if is_open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    row([
        icon(sign, 14.0, look.muted),
        text(chosen, SMALL, look.text).wide(),
        icon(arrow, 14.0, look.muted),
    ])
    .gap(7.0)
    .pad(0.0, 9.0)
    .height(Length::Px(30.0))
    .radius(9.0)
    .fill(look.raised.fade(0.5))
    .hover(look.raised)
    .on(Message::MixerFold(fold))
    .name(name)
    .about(chosen)
    .opened(is_open)
}

fn option(state: &State, sign: Icon, title: &str, detail: &str, is_on: bool) -> View {
    let look = &state.look;
    let ink = if is_on { look.accent } else { look.text };
    let weight = if is_on { 700 } else { 500 };
    let line = row([
        icon(sign, 14.0, ink),
        text(title, SMALL, ink).weight(weight).wide(),
        quiet(detail, look),
    ])
    .gap(9.0)
    .pad(0.0, 10.0)
    .height(Length::Px(30.0))
    .wide()
    .radius(9.0)
    .hover(look.raised);
    choice(line, is_on)
}

fn options(name: &str, rows: Vec<View>) -> View {
    column(rows)
        .gap(2.0)
        .edges(0.0, 0.0, 0.0, SIGN + 10.0)
        .wide()
        .role(Role::RadioGroup)
        .name(name)
}

fn volume_text(state: &State, volume: f32) -> View {
    text(format!("{:.0}%", volume * 100.0), SMALL, state.look.muted)
        .room_for(["150%"])
        .align(Align::End)
}

fn volume_slider(state: &State, volume: f32, is_muted: bool) -> View {
    let look = &state.look;
    let fill = if is_muted {
        look.muted.fade(0.5).into()
    } else {
        look.glow()
    };
    slider(volume / LOUDEST, fill, look.track()).up_to(LOUDEST)
}

fn with_mark(state: &State, slider: View) -> View {
    let mark = space()
        .width(Length::Px(2.0))
        .height(Length::Px(14.0))
        .fill(state.look.muted.fade(0.6));
    let marks = row([
        space().width(Length::Fill(1.0)),
        mark,
        space().width(Length::Fill(LOUDEST - 1.0)),
    ])
    .edges(0.0, HALF_KNOB, 0.0, HALF_KNOB)
    .wide();
    stack([marks, slider]).wide()
}

fn meter(state: &State, thing: Thing) -> View {
    let look = &state.look;
    let level = state.mixer.level(thing);
    let ink = if level >= CLIPS {
        look.warning
    } else {
        look.accent
    };
    let part = |part: f32| space().width(Length::Fill(part)).height(Length::Px(3.0));
    let bar = row([part(level).radius(1.5).fill(ink), part(1.0 - level)])
        .height(Length::Px(3.0))
        .wide()
        .radius(1.5)
        .fill(look.track());
    row([bar])
        .edges(0.0, HALF_KNOB, 0.0, HALF_KNOB)
        .height(Length::Px(5.0))
        .wide()
}

struct Level<'a> {
    thing: Thing,
    name: &'a str,
    volume: f32,
    is_muted: bool,
    channels: &'a [Channel],
}

fn side_name(side: Side, at: usize) -> String {
    let name = match side {
        Side::Mono => tr!("Mono"),
        Side::FrontLeft => tr!("Left"),
        Side::FrontRight => tr!("Right"),
        Side::FrontCenter => tr!("Centre"),
        Side::RearCenter => tr!("Rear centre"),
        Side::RearLeft => tr!("Rear left"),
        Side::RearRight => tr!("Rear right"),
        Side::Lfe => tr!("Subwoofer"),
        Side::SideLeft => tr!("Side left"),
        Side::SideRight => tr!("Side right"),
        _ => return tr!("Channel {}", at + 1),
    };
    name.into()
}

fn volume(state: &State, level: &Level<'_>) -> Vec<View> {
    let look = &state.look;
    let Level { thing, name, .. } = *level;
    let is_input = matches!(thing.kind, Kind::Input | Kind::Recorder);
    let sign = match (is_input, level.is_muted) {
        (true, true) => Icon::MicOff,
        (true, false) => Icon::Mic,
        (false, true) => Icon::VolumeX,
        (false, false) => Icon::Volume2,
    };
    let ink = if level.is_muted {
        look.muted
    } else {
        look.text
    };
    let fold = Fold::Channels(thing);
    let is_open = state.mixer.is_open(fold);
    let slider = volume_slider(state, level.volume, level.is_muted)
        .on_slide(Message::Volume(thing))
        .name(tr!("Volume of {}", name));
    let more = if level.channels.len() > 1 {
        let ink = if is_open { look.accent } else { look.muted };
        button(Icon::SlidersHorizontal, ink, look)
            .on(Message::MixerFold(fold))
            .name(tr!("Channels of {}", name))
            .tip(tr!("Set every channel by itself"))
            .opened(is_open)
    } else {
        space().width(Length::Px(SIGN))
    };
    let mut lines = vec![
        row([
            button(sign, ink, look)
                .on(order(sound::Order::Mute(thing, !level.is_muted)))
                .name(tr!("Mute {}", name))
                .toggled(level.is_muted),
            column([with_mark(state, slider), meter(state, thing)]).wide(),
            volume_text(state, level.volume),
            more,
        ])
        .gap(GAP)
        .height(Length::Px(28.0))
        .wide(),
    ];
    if is_open {
        let channels = level.channels.iter().enumerate().map(|(at, channel)| {
            let side = side_name(channel.side, at);
            let slider = volume_slider(state, channel.volume, level.is_muted)
                .on_slide(Message::ChannelVolume(thing, at))
                .name(tr!("Volume of {}", format!("{name}, {side}")));
            row([
                space().width(Length::Px(SIGN)),
                quiet(side, look).width(Length::Px(SIDE)),
                with_mark(state, slider),
                volume_text(state, channel.volume),
                space().width(Length::Px(SIGN)),
            ])
            .gap(GAP)
            .height(Length::Px(26.0))
            .wide()
        });
        lines.push(column(channels.collect::<Vec<_>>()).wide());
    }
    lines
}

fn device_sign(device: &Device, kind: Kind) -> Icon {
    match kind {
        _ if device.is_headset => Icon::Headphones,
        Kind::Input => Icon::Mic,
        _ => Icon::Speaker,
    }
}

fn device_name(state: &State, thing: Thing, recorder: bool) -> Option<String> {
    let device = state.sound.device(thing)?;
    Some(if recorder && thing.kind == Kind::Output {
        tr!("Sound of {}", device.title)
    } else {
        device.title.clone()
    })
}

fn targets(state: &State, kind: Kind) -> Vec<(Thing, Icon, String)> {
    let sound = &state.sound;
    let is_recorder = kind == Kind::Recorder;
    let of = |kind: Kind| {
        let devices = sound.devices(kind).iter();
        devices.map(move |device| (Thing::new(kind, device.index), device_sign(device, kind)))
    };
    let inputs = is_recorder.then(|| of(Kind::Input)).into_iter().flatten();
    let all = inputs.chain(of(Kind::Output));
    all.filter_map(|(thing, sign)| Some((thing, sign, device_name(state, thing, is_recorder)?)))
        .collect()
}

fn picture(state: &State, stream: &Stream) -> View {
    let name = stream.icon.as_deref().unwrap_or(&stream.app);
    let found = named(state, name, 24.0).or_else(|| of_window(state, name, 24.0));
    match found {
        Some(found) => image(Some(found), 24.0, &state.look),
        None => icon(Icon::Music, 18.0, state.look.muted),
    }
}

fn stream(state: &State, kind: Kind, stream: &Stream) -> View {
    let thing = Thing::new(kind, stream.index);
    let fold = Fold::Choice(thing);
    let is_recorder = kind == Kind::Recorder;
    let device = stream
        .device
        .and_then(|device| device_name(state, device, is_recorder));
    let (sign, name) = if is_recorder {
        (Icon::Mic, tr!("Input of {}", stream.app))
    } else {
        (Icon::Speaker, tr!("Output of {}", stream.app))
    };
    let device = device.unwrap_or_else(|| tr!("Not connected").into());
    let mut parts = vec![head(
        picture(state, stream),
        title(state, &stream.app),
        quiet(&stream.title, &state.look).wide(),
        chooser(state, sign, &device, name.clone(), fold).width(Length::Px(CHOOSER)),
    )];
    if state.mixer.is_open(fold) {
        let rows = targets(state, kind)
            .into_iter()
            .map(|(target, sign, name)| {
                option(state, sign, &name, "", stream.device == Some(target))
                    .on(order(sound::Order::Move(thing, target)))
            });
        parts.push(options(&name, rows.collect()));
    }
    let level = Level {
        thing,
        name: &stream.app,
        volume: stream.volume,
        is_muted: stream.is_muted,
        channels: &stream.channels,
    };
    parts.extend(volume(state, &level));
    block(state, parts).key(stream.index.to_string())
}

fn port_words(port: &Port) -> &'static str {
    if port.is_missing {
        tr!("Not plugged in")
    } else {
        ""
    }
}

fn labelled(state: &State, label: &str, chooser: View) -> View {
    row([
        space().width(Length::Px(SIGN)),
        quiet(label, &state.look).width(Length::Px(LABEL)),
        chooser.wide(),
    ])
    .gap(GAP)
    .height(Length::Px(30.0))
    .wide()
}

fn shown(title: &str, detail: &str) -> String {
    if detail.is_empty() {
        title.to_owned()
    } else {
        format!("{title}, {detail}")
    }
}

fn usual(state: &State, device: &Device, kind: Kind, is_usual: bool) -> View {
    let look = &state.look;
    let (name, uses) = if kind == Kind::Input {
        (
            tr!("Usual input: {}", device.title),
            sound::Order::UseInput(device.name.clone()),
        )
    } else {
        (
            tr!("Usual output: {}", device.title),
            sound::Order::UseOutput(device.name.clone()),
        )
    };
    let (ink, sign) = if is_usual {
        (look.on_accent, icon(Icon::Check, 13.0, look.on_accent))
    } else {
        (look.text, space().width(Length::Px(13.0)))
    };
    let chip = row([sign, text(tr!("Usual"), SMALL, ink).weight(600)])
        .gap(5.0)
        .edges(0.0, 13.0, 0.0, 8.0)
        .height(Length::Px(28.0))
        .radius(14.0);
    let chip = if is_usual {
        chip.fill(look.glow())
    } else {
        chip.fill(look.raised.fade(0.5)).hover(look.raised)
    };
    choice(chip, is_usual).on(order(uses)).name(name)
}

fn device(state: &State, kind: Kind, device: &Device, is_usual: bool) -> View {
    let look = &state.look;
    let thing = Thing::new(kind, device.index);
    let sign = icon(device_sign(device, kind), 18.0, look.text);
    let title = text(&device.title, BODY, look.text)
        .weight(700)
        .lines(2)
        .wide();
    let mut parts = vec![
        row([
            centred(sign)
                .width(Length::Px(SIGN))
                .height(Length::Px(SIGN)),
            title,
            usual(state, device, kind, is_usual),
        ])
        .gap(10.0)
        .height(Length::Px(36.0))
        .wide(),
    ];
    let level = Level {
        thing,
        name: &device.title,
        volume: device.volume,
        is_muted: device.is_muted,
        channels: &device.channels,
    };
    parts.extend(volume(state, &level));
    if !device.ports.is_empty() {
        let fold = Fold::Choice(thing);
        let port = device.port.and_then(|at| device.ports.get(at));
        let chosen = port.map_or_else(String::new, |port| shown(&port.title, port_words(port)));
        let name = tr!("Port of {}", device.title);
        let chooser = chooser(state, Icon::Plug, &chosen, name.clone(), fold);
        parts.push(labelled(state, tr!("Port"), chooser));
        if state.mixer.is_open(fold) {
            let rows = device.ports.iter().enumerate().map(|(at, port)| {
                let is_on = device.port == Some(at);
                option(state, Icon::Plug, &port.title, port_words(port), is_on)
                    .on(order(sound::Order::Port(thing, port.name.clone())))
            });
            parts.push(options(&name, rows.collect()));
        }
    }
    block(state, parts).key(device.index.to_string())
}

fn profile_words(profile: &Profile) -> &'static str {
    if profile.is_missing {
        tr!("Not available")
    } else {
        ""
    }
}

fn card(state: &State, card: &Card) -> View {
    let look = &state.look;
    let fold = Fold::Profiles(card.index);
    let profile = card.profile.and_then(|at| card.profiles.get(at));
    let chosen = profile.map_or_else(String::new, |it| shown(&it.title, profile_words(it)));
    let name = tr!("Profile of {}", card.title);
    let sign = if card.is_headset {
        Icon::Headphones
    } else {
        Icon::Cpu
    };
    let count = |kind: Kind| {
        let devices = state.sound.devices(kind).iter();
        devices.filter(|one| one.card == Some(card.index)).count()
    };
    let has = tr!(
        "{} outputs, {} inputs",
        count(Kind::Output),
        count(Kind::Input)
    );
    let chooser = chooser(state, Icon::SlidersHorizontal, &chosen, name.clone(), fold);
    let mut parts = vec![
        head(
            icon(sign, 18.0, look.text),
            title(state, &card.title),
            quiet(has, look).wide(),
            space(),
        ),
        labelled(state, tr!("Profile"), chooser),
    ];
    if state.mixer.is_open(fold) {
        let rows = card.profiles.iter().enumerate().map(|(at, profile)| {
            let is_on = card.profile == Some(at);
            let words = profile_words(profile);
            option(state, Icon::SlidersHorizontal, &profile.title, words, is_on).on(order(
                sound::Order::Profile(card.index, profile.name.clone()),
            ))
        });
        parts.push(options(&name, rows.collect()));
    }
    block(state, parts).key(card.index.to_string())
}

fn streams(state: &State, kind: Kind) -> Vec<View> {
    let look = &state.look;
    let (others, own): (Vec<&Stream>, Vec<&Stream>) = state
        .sound
        .streams(kind)
        .iter()
        .partition(|stream| stream.is_virtual);
    let mut rows: Vec<View> = own.iter().map(|one| stream(state, kind, one)).collect();
    if !others.is_empty() {
        let is_open = state.mixer.is_open(Fold::Virtual);
        let arrow = if is_open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let line = row([
            quiet(tr!("Streams without a program: {}", others.len()), look).wide(),
            icon(arrow, 14.0, look.muted),
        ])
        .pad(0.0, 12.0)
        .height(Length::Px(32.0))
        .wide()
        .radius(10.0)
        .hover(look.raised)
        .on(Message::MixerFold(Fold::Virtual))
        .opened(is_open);
        rows.push(line);
        if is_open {
            rows.extend(others.iter().map(|one| stream(state, kind, one)));
        }
    }
    rows
}

fn devices(state: &State, kind: Kind) -> Vec<View> {
    let sound = &state.sound;
    let usual = if kind == Kind::Input {
        sound.input
    } else {
        sound.output
    };
    let devices = sound.devices(kind).iter().enumerate();
    devices
        .map(|(at, one)| device(state, kind, one, usual == Some(at)))
        .collect()
}

pub fn mixer(state: &State) -> View {
    let look = &state.look;
    let which = state.mixer.tab;
    let rows = match which.kind() {
        Some(kind @ (Kind::Player | Kind::Recorder)) => streams(state, kind),
        Some(kind) => devices(state, kind),
        None => state.sound.cards.iter().map(|it| card(state, it)).collect(),
    };
    let list = if rows.is_empty() {
        let (.., nothing) = style(which);
        centred(quiet(nothing, look))
            .width(Length::Px(INSIDE))
            .height(Length::Fill(1.0))
    } else {
        let rows = column(rows).gap(GAP).width(Length::Px(INSIDE));
        scroll(list_name(which), column([rows]).wide())
            .wide()
            .height(Length::Fill(1.0))
    };
    let head = row([
        heading(tr!("Mixer"), look).wide(),
        button(Icon::Settings, look.muted, look)
            .on(settings(state))
            .name(tr!("Sound settings"))
            .tip(tr!("Sound settings")),
    ])
    .width(Length::Px(INSIDE));
    let inside = column([head, tabs(state), list])
        .gap(12.0)
        .edges(EDGE, EDGE - BAR, EDGE, EDGE)
        .width(Length::Px(WIDTH))
        .height(Length::Px(HEIGHT));
    sheet(look, inside)
}

fn list_name(which: Tab) -> &'static str {
    match which {
        Tab::Playing => "mixer-playing",
        Tab::Recording => "mixer-recording",
        Tab::Outputs => "mixer-outputs",
        Tab::Inputs => "mixer-inputs",
        Tab::Cards => "mixer-cards",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::names::full;
    use zestshell_ui::{Board, Canvas, Colour, Fonts, Rect, Size};

    const APP: Thing = Thing {
        kind: Kind::Player,
        index: 0,
    };

    fn drawn(state: &State, fonts: &mut Fonts, room: Size) -> (Board<Message>, Size) {
        let mut board = Board::default();
        board.show(mixer(state));
        let size = board.size(room, fonts, 1.0);
        let (width, height) = (size.width as u32, size.height as u32);
        let mut data = vec![0; (width * height * 4) as usize];
        let mut canvas = Canvas::new(&mut data, width, height, 1.0).unwrap();
        board.draw(&mut canvas, size, fonts, Colour::NONE);
        (board, size)
    }

    fn places(state: &State, fonts: &mut Fonts, messages: &[Message]) -> Vec<Rect> {
        let (board, _) = drawn(state, fonts, Size::new(1200.0, 900.0));
        let place = |message| {
            let place = board.place_of(message);
            place.unwrap_or_else(|| panic!("{message:?} is not there"))
        };
        messages.iter().map(place).collect()
    }

    fn mute(thing: Thing, is_on: bool) -> Message {
        order(sound::Order::Mute(thing, is_on))
    }

    #[test]
    fn values_and_levels_move_nothing() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = full("");
        let others = [
            Message::MixerTab(Tab::Cards),
            Message::MixerFold(Fold::Choice(APP)),
            Message::MixerFold(Fold::Channels(APP)),
            Message::Volume(APP),
        ];
        let before = places(&state, fonts, &others);
        let button = places(&state, fonts, &[mute(APP, true)]);
        let stream = &mut state.sound.apps[0];
        (stream.volume, stream.is_muted) = (1.5, true);
        stream.title = "A title that is much longer than the place it has in the mixer".into();
        stream.device = None;
        state.mixer.levels.insert(APP, 1.0);
        assert_eq!(places(&state, fonts, &others), before);
        assert_eq!(places(&state, fonts, &[mute(APP, false)]), button);
        state.sound.apps[0].volume = 0.0;
        state.mixer.levels.insert(APP, 0.02);
        let first = state.sound.apps[0].clone();
        state.sound.apps.extend((1..40).map(|index| Stream {
            index,
            ..first.clone()
        }));
        assert_eq!(places(&state, fonts, &others), before);
    }

    #[test]
    fn a_device_that_becomes_the_usual_one_moves_nothing() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = full("");
        state.mixer.show(Tab::Outputs);
        let uses = |name: &str| order(sound::Order::UseOutput(name.into()));
        let port = Thing::new(Kind::Output, 1);
        let all = [
            uses("Speaker"),
            uses("Headphones"),
            Message::MixerFold(Fold::Choice(port)),
            Message::Volume(port),
        ];
        let before = places(&state, fonts, &all);
        state.sound.output = Some(1);
        state.sound.outputs[1].port = Some(1);
        assert_eq!(places(&state, fonts, &all), before);
    }

    #[test]
    fn the_panel_has_one_size_and_fits_on_a_small_screen() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = full("");
        let room = Size::new(1264.0, 664.0);
        for tab in Tab::ALL {
            state.mixer.show(tab);
            let (_, size) = drawn(&state, fonts, room);
            assert_eq!((size.width, size.height), (WIDTH, HEIGHT));
        }
        state.sound = sound::Sound::default();
        for tab in Tab::ALL {
            state.mixer.show(tab);
            let (_, size) = drawn(&state, fonts, room);
            assert_eq!((size.width, size.height), (WIDTH, HEIGHT));
        }
        let (_, size) = drawn(&state, fonts, Size::new(1264.0, 400.0));
        assert_eq!(size.height, 400.0);
    }

    #[test]
    fn lists_open_for_streams_ports_and_profiles() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut state = full("");
        let output = |index| Thing::new(Kind::Output, index);
        let call = Thing::new(Kind::Recorder, 1);
        let input = Thing::new(Kind::Input, 0);
        let moves = |thing, target| order(sound::Order::Move(thing, target));
        let cases = [
            (
                Tab::Playing,
                Fold::Choice(APP),
                vec![moves(APP, output(0)), moves(APP, output(1))],
            ),
            (
                Tab::Playing,
                Fold::Channels(APP),
                vec![
                    Message::ChannelVolume(APP, 0),
                    Message::ChannelVolume(APP, 1),
                ],
            ),
            (
                Tab::Recording,
                Fold::Choice(call),
                vec![
                    moves(call, input),
                    moves(call, output(0)),
                    moves(call, output(1)),
                ],
            ),
            (
                Tab::Outputs,
                Fold::Choice(output(0)),
                vec![
                    order(sound::Order::Port(output(0), "Front".into())),
                    order(sound::Order::Port(output(0), "Rear".into())),
                ],
            ),
            (
                Tab::Cards,
                Fold::Profiles(1),
                vec![
                    order(sound::Order::Profile(1, "Stereo".into())),
                    order(sound::Order::Profile(1, "Surround".into())),
                ],
            ),
        ];
        for (tab, fold, wanted) in cases {
            state.mixer.show(tab);
            let (board, _) = drawn(&state, fonts, Size::new(1200.0, 900.0));
            assert!(wanted.iter().all(|it| board.place_of(it).is_none()));
            state.mixer.turn(fold);
            places(&state, fonts, &wanted);
            state.mixer.turn(fold);
        }
    }

    #[test]
    fn an_own_command_replaces_the_mixer_of_the_shell() {
        let mut state = full("");
        assert_eq!(opener(&state), Message::Toggle(Panel::Mixer));
        state.config.programs.sound = "pavucontrol".into();
        assert_eq!(opener(&state), Message::Start("pavucontrol".into()));
    }
}
