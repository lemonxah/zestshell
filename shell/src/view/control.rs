use super::bar::{battery_icon, battery_words, profile_icon, profile_name, wifi_icon};
use super::{BODY, SMALL, View, button, quiet, volume_icon};
use crate::message::{Message, Panel, Section};
use crate::services::sound::{self, Device};
use crate::services::{Order, bluetooth, network};
use crate::state::State;
use zestshell_hue::Mode as Appearance;
use zestshell_ui::{Icon, Length, column, icon, row, scroll, slider, text};

const LONGEST_LIST: f32 = 210.0;

fn tile(
    state: &State,
    sign: Icon,
    title: &str,
    detail: String,
    is_on: bool,
    message: Message,
    more: Option<Section>,
) -> View {
    let look = &state.look;
    let (ink, soft) = if is_on {
        (look.on_accent, look.on_accent.fade(0.75))
    } else {
        (look.text, look.muted)
    };
    let mut parts = vec![
        icon(sign, 18.0, ink),
        column([
            text(title, BODY, ink).weight(700),
            text(detail, SMALL, soft),
        ])
        .gap(1.0)
        .wide(),
    ];
    if let Some(section) = more {
        let sign = if state.section == Some(section) {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        parts.push(
            zestshell_ui::centred(icon(sign, 15.0, ink))
                .width(Length::Px(26.0))
                .height(Length::Px(30.0))
                .radius(9.0)
                .hover(if is_on {
                    look.on_accent.fade(0.15)
                } else {
                    look.raised
                })
                .on(Message::Expand(section)),
        );
    }
    let tile = row(parts)
        .gap(10.0)
        .edges(0.0, 8.0, 0.0, 13.0)
        .height(Length::Px(52.0))
        .wide()
        .radius(16.0)
        .on(message);
    if is_on {
        tile.fill(look.glow())
    } else {
        tile.fill(look.well()).hover(look.raised)
    }
}

fn pairs(tiles: Vec<View>) -> View {
    let mut rows = Vec::new();
    let mut tiles = tiles.into_iter();
    while let Some(first) = tiles.next() {
        let pair = std::iter::once(first).chain(tiles.next());
        rows.push(row(pair).gap(8.0).wide());
    }
    column(rows).gap(8.0).wide()
}

fn list(name: &'static str, rows: Vec<View>, height: f32) -> View {
    let count = rows.len() as f32;
    let inside = column(rows).gap(2.0).wide();
    scroll(name, inside).height(Length::Px((count * 38.0).min(height)))
}

fn entry(state: &State, sign: Icon, title: &str, detail: String, is_on: bool) -> View {
    let look = &state.look;
    let ink = if is_on { look.accent } else { look.text };
    row([
        icon(sign, 15.0, ink),
        text(title, BODY, ink)
            .weight(if is_on { 700 } else { 500 })
            .wide(),
        quiet(detail, look),
    ])
    .gap(10.0)
    .pad(0.0, 10.0)
    .height(Length::Px(36.0))
    .wide()
    .radius(10.0)
    .hover(look.raised)
}

fn level(
    state: &State,
    sign: Icon,
    device: Option<&Device>,
    slides: Message,
    mutes: Message,
    section: Section,
) -> View {
    let look = &state.look;
    let volume = device.map_or(0.0, |device| device.volume);
    let is_quiet = device.is_none_or(|device| device.is_muted);
    let ink = if is_quiet { look.muted } else { look.text };
    let fill = if is_quiet {
        look.muted.fade(0.5).into()
    } else {
        look.glow()
    };
    let open = if state.section == Some(section) {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    row([
        button(sign, ink, look).on(mutes),
        slider(volume, fill, look.track()).on_slide(slides),
        text(format!("{:.0}%", volume * 100.0), SMALL, look.muted)
            .room_for(["100%"])
            .align(zestshell_ui::Align::End),
        button(open, look.muted, look).on(Message::Expand(section)),
    ])
    .gap(8.0)
    .wide()
}

fn devices(
    state: &State,
    name: &'static str,
    sign: Icon,
    list_of: &[Device],
    active: Option<usize>,
    order: fn(String) -> sound::Order,
) -> View {
    let rows = list_of.iter().enumerate().map(|(at, device)| {
        let sign = if device.is_headset {
            Icon::Headphones
        } else {
            sign
        };
        entry(
            state,
            sign,
            &device.title,
            String::new(),
            active == Some(at),
        )
        .on(Message::Order(Order::Sound(order(device.name.clone()))))
    });
    list(name, rows.collect(), LONGEST_LIST)
}

fn apps(state: &State) -> View {
    let look = &state.look;
    let rows = state.sound.apps.iter().map(|app| {
        let ink = if app.is_muted { look.muted } else { look.text };
        let sign = if app.is_muted {
            Icon::VolumeX
        } else {
            Icon::Volume2
        };
        row([
            button(sign, ink, look).on(Message::Order(Order::Sound(sound::Order::AppMute(
                app.index,
                !app.is_muted,
            )))),
            text(&app.app, SMALL, ink).width(Length::Px(104.0)),
            slider(app.volume, look.accent.fade(0.8), look.track())
                .on_slide(Message::AppVolume(app.index)),
            text(format!("{:.0}%", app.volume * 100.0), SMALL, look.muted)
                .room_for(["100%"])
                .align(zestshell_ui::Align::End),
        ])
        .gap(8.0)
        .height(Length::Px(36.0))
        .wide()
    });
    list("streams", rows.collect(), LONGEST_LIST)
}

fn wifi(state: &State) -> View {
    let look = &state.look;
    let rows = state.network.points.iter().take(30).map(|point| {
        let detail = if point.is_active {
            "Connected"
        } else if point.is_known {
            "Saved"
        } else if point.is_secure {
            "Password"
        } else {
            "Open"
        };
        let message = if point.is_active {
            Message::Order(Order::Network(network::Order::Disconnect))
        } else if point.is_known || !point.is_secure {
            Message::Order(Order::Network(network::Order::Connect(
                point.name.clone(),
                None,
            )))
        } else {
            Message::AskPassword(point.name.clone())
        };
        entry(
            state,
            wifi_icon(point.strength),
            &point.name,
            detail.into(),
            point.is_active,
        )
        .on(message)
    });
    let rows: Vec<View> = rows.collect();
    let mut parts = Vec::new();
    if let Some((name, password)) = &state.password {
        let dots = "•".repeat(password.chars().count());
        parts.push(
            column([
                quiet(format!("Password of {name}, then Enter"), look),
                row([
                    icon(Icon::LockKeyhole, 14.0, look.accent),
                    text(format!("{dots}|"), BODY, look.text).wide(),
                ])
                .gap(10.0)
                .pad(0.0, 12.0)
                .height(Length::Px(36.0))
                .wide()
                .radius(10.0)
                .fill(look.well())
                .border(look.accent.fade(0.6), 1.0),
            ])
            .gap(6.0)
            .wide(),
        );
    }
    parts.push(if rows.is_empty() {
        quiet("No networks were found", look)
    } else {
        list("wifi", rows, LONGEST_LIST)
    });
    column(parts).gap(8.0).wide()
}

fn bluetooth(state: &State) -> View {
    let look = &state.look;
    let bluetooth = &state.bluetooth;
    let rows = bluetooth.devices.iter().take(30).map(|device| {
        let detail = match (device.is_connected, device.battery) {
            (true, Some(battery)) => format!("{battery}%"),
            (true, None) => "Connected".into(),
            (false, _) if device.is_paired => String::new(),
            _ => "New".into(),
        };
        let sign = if device.icon.contains("head") || device.icon.contains("audio") {
            Icon::Headphones
        } else if device.icon.contains("gaming") {
            Icon::Gamepad2
        } else if device.icon.contains("keyboard") {
            Icon::Keyboard
        } else if device.icon.contains("mouse") {
            Icon::MousePointer2
        } else {
            Icon::Bluetooth
        };
        let order = if device.is_connected {
            bluetooth::Order::Disconnect(device.path.clone())
        } else {
            bluetooth::Order::Connect(device.path.clone())
        };
        let row = entry(state, sign, &device.name, detail, device.is_connected)
            .on(Message::Order(Order::Bluetooth(order)));
        if device.is_paired {
            row.on_right(Message::Order(Order::Bluetooth(bluetooth::Order::Forget(
                device.path.clone(),
            ))))
        } else {
            row
        }
    });
    let rows: Vec<View> = rows.collect();
    let search = if bluetooth.is_searching {
        "Stop searching"
    } else {
        "Search for devices"
    };
    column([
        if rows.is_empty() {
            quiet("No devices are known", look)
        } else {
            list("bluetooth", rows, LONGEST_LIST)
        },
        entry(state, Icon::Search, search, String::new(), false).on(Message::Order(
            Order::Bluetooth(bluetooth::Order::Search(!bluetooth.is_searching)),
        )),
    ])
    .gap(4.0)
    .wide()
}

fn profiles(state: &State) -> View {
    let rows = state.profiles.names.iter().map(|name| {
        entry(
            state,
            profile_icon(name),
            &profile_name(name),
            String::new(),
            *name == state.profiles.active,
        )
        .on(Message::Order(Order::Profile(name.clone())))
    });
    list("profiles", rows.collect(), LONGEST_LIST)
}

pub fn control(state: &State) -> Vec<View> {
    let look = &state.look;
    let programs = &state.config.programs;
    let mut top = Vec::new();
    match &state.battery {
        Some(battery) => {
            top.push(icon(battery_icon(battery), 17.0, look.text));
            top.push(
                text(
                    format!(
                        "{:.0}%  ·  {}",
                        battery.part * 100.0,
                        battery_words(battery)
                    ),
                    SMALL,
                    look.muted,
                )
                .wide(),
            );
        }
        None => top.push(super::heading("Quick settings", look).wide()),
    }
    let tools = [
        (Icon::Camera, &programs.screenshot, "Screenshot"),
        (Icon::Video, &programs.recorder, "Record the screen"),
        (Icon::Pipette, &programs.colour_picker, "Pick a colour"),
    ];
    for (sign, command, tip) in tools {
        if let Some(command) = command {
            top.push(
                button(sign, look.text, look)
                    .on(Message::Capture(command.clone()))
                    .tip(tip),
            );
        }
    }
    top.push(button(Icon::Settings, look.text, look).on(Message::Start(programs.settings.clone())));
    top.push(button(Icon::Power, look.text, look).on(Message::Toggle(Panel::Power)));

    let mut tiles = Vec::new();
    let network = &state.network;
    if network.has_wifi {
        let detail = match &network.wifi {
            Some(point) => point.name.clone(),
            None if !network.wifi_is_on => "Off".into(),
            None if network.is_connecting => "Connecting".into(),
            None => "Not connected".into(),
        };
        let toggle = network::Order::Wifi(!network.wifi_is_on);
        tiles.push(tile(
            state,
            Icon::Wifi,
            "Wi-Fi",
            detail,
            network.wifi_is_on,
            Message::Order(Order::Network(toggle)),
            Some(Section::Wifi),
        ));
    }
    if let Some(wired) = &network.wired {
        tiles.push(tile(
            state,
            Icon::EthernetPort,
            "Network",
            wired.clone(),
            true,
            Message::Nothing,
            None,
        ));
    }
    let blue = &state.bluetooth;
    if blue.is_there {
        let detail = match blue.connected().count() {
            _ if !blue.is_on => "Off".into(),
            0 => "On".into(),
            1 => blue
                .connected()
                .next()
                .map_or_else(String::new, |device| device.name.clone()),
            count => format!("{count} devices"),
        };
        tiles.push(tile(
            state,
            Icon::Bluetooth,
            "Bluetooth",
            detail,
            blue.is_on,
            Message::Order(Order::Bluetooth(bluetooth::Order::Power(!blue.is_on))),
            Some(Section::Bluetooth),
        ));
    }
    let on_off = |is_on: bool| if is_on { "On" } else { "Off" }.to_owned();
    tiles.push(tile(
        state,
        Icon::BellOff,
        "Do not disturb",
        on_off(state.notes.is_quiet),
        state.notes.is_quiet,
        Message::Quiet,
        None,
    ));
    let is_dark = state.appearance == Appearance::Dark;
    tiles.push(tile(
        state,
        if is_dark { Icon::Moon } else { Icon::Sun },
        "Dark colours",
        on_off(is_dark),
        is_dark,
        Message::Appearance,
        None,
    ));
    if !state.profiles.active.is_empty() {
        tiles.push(tile(
            state,
            profile_icon(&state.profiles.active),
            "Power profile",
            profile_name(&state.profiles.active),
            state.profiles.active == "performance",
            Message::Profile,
            Some(Section::Profiles),
        ));
    }
    tiles.push(tile(
        state,
        Icon::Focus,
        "Click to focus",
        on_off(state.desktop.click_to_focus),
        state.desktop.click_to_focus,
        Message::ClickToFocus,
        None,
    ));
    tiles.push(tile(
        state,
        Icon::Coffee,
        "Keep awake",
        on_off(state.is_awake),
        state.is_awake,
        Message::KeepAwake,
        None,
    ));
    tiles.push(tile(
        state,
        Icon::Images,
        "Wallpaper",
        "Choose".into(),
        false,
        Message::Toggle(Panel::Papers),
        None,
    ));

    let mut parts = vec![row(top).gap(4.0).wide(), pairs(tiles)];
    match state.section {
        Some(Section::Wifi) => parts.push(wifi(state)),
        Some(Section::Bluetooth) => parts.push(bluetooth(state)),
        Some(Section::Profiles) => parts.push(profiles(state)),
        _ => {}
    }
    let sound = &state.sound;
    parts.push(level(
        state,
        volume_icon(sound.speaker()),
        sound.speaker(),
        Message::OutputVolume,
        Message::OutputMute,
        Section::Outputs,
    ));
    if state.section == Some(Section::Outputs) {
        parts.push(devices(
            state,
            "outputs",
            Icon::Speaker,
            &sound.outputs,
            sound.output,
            sound::Order::UseOutput,
        ));
    }
    let is_off = sound.microphone().is_none_or(|device| device.is_muted);
    parts.push(level(
        state,
        if is_off { Icon::MicOff } else { Icon::Mic },
        sound.microphone(),
        Message::InputVolume,
        Message::InputMute,
        Section::Inputs,
    ));
    if state.section == Some(Section::Inputs) {
        parts.push(devices(
            state,
            "inputs",
            Icon::Mic,
            &sound.inputs,
            sound.input,
            sound::Order::UseInput,
        ));
    }
    if !sound.apps.is_empty() {
        let is_open = state.section == Some(Section::Apps);
        let words = match sound.apps.len() {
            1 => "1 app plays sound".into(),
            count => format!("{count} apps play sound"),
        };
        let sign = if is_open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        parts.push(
            row([quiet(words, look).wide(), icon(sign, 14.0, look.muted)])
                .edges(0.0, 8.0, 0.0, 8.0)
                .height(Length::Px(28.0))
                .wide()
                .radius(9.0)
                .hover(look.raised)
                .on(Message::Expand(Section::Apps)),
        );
        if is_open {
            parts.push(apps(state));
        }
    }
    parts
}
