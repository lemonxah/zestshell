use super::bar::{
    battery_icon, battery_words, charge_words, profile_icon, profile_name, wifi_icon,
};
use super::words::{choice, section_name, switch};
use super::{BODY, SMALL, View, button, device_icon, quiet, volume_icon};
use crate::config::Programs;
use crate::message::{Message, Panel, Section};
use crate::services::light::Light;
use crate::services::sound::{self, Device, Kind, Thing};
use crate::services::vpn::{self, Link};
use crate::services::{Order, bluetooth, network};
use crate::state::State;
use crate::work::command as own;
use zestshell_common::tr;
use zestshell_hue::Mode as Appearance;
use zestshell_ui::{Icon, Length, Role, column, icon, row, scroll, slider, space, text};

const LONGEST_LIST: f32 = 210.0;

fn tile(
    state: &State,
    sign: Icon,
    title: &str,
    detail: String,
    is_on: bool,
    message: Message,
    more: Option<Section>,
) -> Tile {
    let opens = matches!(message, Message::Expand(_));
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
            text(&detail, SMALL, soft),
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
        let arrow = zestshell_ui::centred(icon(sign, 15.0, ink))
            .width(Length::Px(26.0))
            .height(Length::Px(30.0));
        parts.push(if opens {
            arrow
        } else {
            arrow
                .radius(9.0)
                .hover(if is_on {
                    look.on_accent.fade(0.15)
                } else {
                    look.raised
                })
                .on(Message::Expand(section))
                .name(section_name(section))
                .opened(state.section == Some(section))
        });
    }
    let tile = if opens {
        row(parts).opened(more.is_some_and(|section| state.section == Some(section)))
    } else {
        switch(row(parts), &message, is_on)
    };
    let tile = tile
        .gap(10.0)
        .edges(0.0, 8.0, 0.0, 13.0)
        .height(Length::Px(52.0))
        .wide()
        .radius(16.0)
        .on(message)
        .name(title)
        .about(detail);
    let tile = if is_on {
        tile.fill(look.glow())
    } else {
        tile.fill(look.well()).hover(look.raised)
    };
    (tile, more)
}

type Tile = (View, Option<Section>);

fn pairs(state: &State, tiles: Vec<Tile>) -> View {
    let mut rows = Vec::new();
    let mut tiles = tiles.into_iter();
    while let Some((first, section)) = tiles.next() {
        let (second, other) = tiles.next().unwrap_or((space().wide(), None));
        rows.push(row([first, second]).gap(8.0).wide());
        let open = state.section.filter(|open| {
            [section, other]
                .into_iter()
                .flatten()
                .any(|one| one == *open)
        });
        rows.extend(open.map(|section| below(state, section)));
    }
    column(rows).gap(8.0).wide()
}

fn below(state: &State, section: Section) -> View {
    let inside = match section {
        Section::Wifi => wifi(state),
        Section::Bluetooth => bluetooth(state),
        Section::Vpn => vpns(state),
        Section::Wired => cables(state),
        Section::Profiles => profiles(state),
        _ => space(),
    };
    row([inside]).pad(2.0, 4.0).wide()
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

fn power(state: &State, title: &str, is_on: bool, message: Message) -> View {
    let look = &state.look;
    let ink = if is_on { look.accent } else { look.text };
    let words = if is_on { tr!("On") } else { tr!("Off") };
    let line = row([
        icon(Icon::Power, 15.0, ink),
        text(title, BODY, look.text).weight(600).wide(),
        text(words, SMALL, ink)
            .room_for([tr!("On"), tr!("Off")])
            .align(zestshell_ui::Align::End),
    ]);
    switch(line, &message, is_on)
        .gap(10.0)
        .pad(0.0, 10.0)
        .height(Length::Px(36.0))
        .wide()
        .radius(10.0)
        .hover(look.raised)
        .on(message)
        .name(title)
}

fn more(state: &State, title: &str, page: &str) -> View {
    let settings = &state.config.programs.settings;
    let command = if *settings == Programs::default().settings {
        format!("{settings} system {page}")
    } else {
        settings.clone()
    };
    entry(state, Icon::Settings, title, String::new(), false).on(Message::Start(command))
}

fn level(
    state: &State,
    sign: Icon,
    device: Option<&Device>,
    (name, mute): (&str, &str),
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
        button(sign, ink, look)
            .on(mutes)
            .name(mute)
            .toggled(is_quiet),
        slider(volume, fill, look.track())
            .on_slide(slides)
            .name(name),
        text(format!("{:.0}%", volume * 100.0), SMALL, look.muted)
            .room_for(["100%"])
            .align(zestshell_ui::Align::End),
        button(open, look.muted, look)
            .on(Message::Expand(section))
            .name(section_name(section))
            .opened(state.section == Some(section)),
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
        let is_used = active == Some(at);
        let entry = entry(state, sign, &device.title, String::new(), is_used);
        choice(entry, is_used).on(Message::Order(Order::Sound(order(device.name.clone()))))
    });
    list(name, rows.collect(), LONGEST_LIST)
}

fn light(state: &State, monitor: &str) -> Option<View> {
    let look = &state.look;
    let light = state.lights.iter().find(|light| light.monitor == monitor)?;
    let has_more = state.lights.len() > 1;
    let sign = if state.section == Some(Section::Lights) {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let more = if has_more {
        button(sign, look.muted, look)
            .on(Message::Expand(Section::Lights))
            .name(section_name(Section::Lights))
            .opened(state.section == Some(Section::Lights))
    } else {
        space().width(Length::Px(30.0))
    };
    Some(shine(state, light, icon(Icon::Sun, 16.0, look.text), more))
}

fn shine(state: &State, light: &Light, name: View, more: View) -> View {
    let look = &state.look;
    let step = |steps| Message::BrightnessStep(light.monitor.clone(), steps);
    row([
        zestshell_ui::centred(name)
            .width(Length::Px(30.0))
            .height(Length::Px(28.0)),
        slider(light.part, look.glow(), look.track())
            .on_slide(Message::Brightness(light.monitor.clone()))
            .name(tr!("Brightness of {}", light.monitor)),
        text(format!("{:.0}%", light.part * 100.0), SMALL, look.muted)
            .room_for(["100%"])
            .align(zestshell_ui::Align::End),
        more,
    ])
    .gap(8.0)
    .wide()
    .on_wheel(step(1), step(-1))
}

fn lights(state: &State) -> View {
    let rows = state.lights.iter().map(|light| {
        let name = text(&light.monitor, SMALL, state.look.text).width(Length::Px(74.0));
        let line = shine(state, light, space(), space().width(Length::Px(4.0)));
        row([name, line])
            .gap(2.0)
            .height(Length::Px(36.0))
            .edges(0.0, 0.0, 0.0, 8.0)
            .wide()
    });
    list("lights", rows.collect(), LONGEST_LIST)
}

fn batteries(state: &State) -> View {
    let look = &state.look;
    let config = &state.config.batteries;
    let rows = state.devices.iter().map(|device| {
        let percent = device.part.map(|part| (part * 100.0).round());
        let ink = match percent {
            Some(percent) if percent <= config.critical as f32 => look.danger,
            Some(percent) if percent <= config.low as f32 => look.warning,
            _ => look.accent,
        };
        let detail = percent.map(|percent| format!("{percent}%"));
        let charging = if device.is_charging {
            icon(Icon::Zap, 12.0, look.accent).name(tr!("Charging"))
        } else {
            space().width(Length::Px(12.0))
        };
        let part = device.part.unwrap_or_default();
        let row = row([
            icon(device_icon(device.kind), 15.0, look.text),
            text(&device.name, BODY, look.text).weight(500).wide(),
            charging,
            quiet(detail.unwrap_or_default(), look)
                .room_for(["100%"])
                .align(zestshell_ui::Align::End),
            zestshell_ui::Node::ring(part, 16.0, 2.5, ink, look.track()),
        ])
        .gap(10.0)
        .pad(0.0, 10.0)
        .height(Length::Px(36.0))
        .wide();
        match &device.open {
            Some(command) => row
                .radius(10.0)
                .hover(look.raised)
                .on(Message::Start(command.clone()))
                .key(&device.id)
                .name(charge_words(device)),
            None => row,
        }
    });
    list("batteries", rows.collect(), LONGEST_LIST)
}

fn opener(state: &State, words: String, section: Section) -> View {
    let look = &state.look;
    let sign = if state.section == Some(section) {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    row([quiet(words, look).wide(), icon(sign, 14.0, look.muted)])
        .edges(0.0, 8.0, 0.0, 8.0)
        .height(Length::Px(28.0))
        .wide()
        .radius(9.0)
        .hover(look.raised)
        .on(Message::Expand(section))
        .opened(state.section == Some(section))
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
            button(sign, ink, look)
                .on(Message::Order(Order::Sound(sound::Order::Mute(
                    Thing::new(Kind::Player, app.index),
                    !app.is_muted,
                ))))
                .name(tr!("Mute {}", app.app))
                .toggled(app.is_muted),
            text(&app.app, SMALL, ink).width(Length::Px(104.0)),
            slider(app.volume, look.accent.fade(0.8), look.track())
                .on_slide(Message::AppVolume(app.index))
                .name(tr!("Volume of {}", app.app)),
            text(format!("{:.0}%", app.volume * 100.0), SMALL, look.muted)
                .room_for(["100%"])
                .align(zestshell_ui::Align::End),
        ])
        .gap(8.0)
        .height(Length::Px(36.0))
        .wide()
        .key(app.index.to_string())
    });
    list("streams", rows.collect(), LONGEST_LIST)
}

fn wifi(state: &State) -> View {
    let look = &state.look;
    let rows = state.network.points.iter().take(30).map(|point| {
        let detail = if point.is_active {
            tr!("Connected")
        } else if point.is_known {
            tr!("Saved")
        } else if point.needs_login {
            tr!("Login")
        } else if point.is_secure {
            tr!("Password")
        } else {
            tr!("Open")
        };
        let message = if point.is_active {
            Message::Order(Order::Network(network::Order::Disconnect))
        } else if point.is_known || !point.is_secure {
            Message::Order(Order::Network(network::Order::Connect(
                point.name.clone(),
                None,
            )))
        } else if point.needs_login {
            Message::Join(Some(point.name.clone()))
        } else {
            Message::AskPassword(point.name.clone())
        };
        let row = entry(
            state,
            wifi_icon(point.strength),
            &point.name,
            detail.into(),
            point.is_active,
        )
        .on(message)
        .key(&point.name);
        if point.is_known {
            let forget = network::Order::Forget(point.name.clone());
            row.on_right(Message::Order(Order::Network(forget)))
                .tip(tr!("A right click forgets it"))
        } else {
            row
        }
    });
    let rows: Vec<View> = rows.collect();
    let is_on = state.network.wifi_is_on;
    let turn = Message::Order(Order::Network(network::Order::Wifi(!is_on)));
    let mut parts = vec![power(state, tr!("Wi-Fi"), is_on, turn)];
    if let Some((name, password)) = &state.password {
        let dots = "•".repeat(password.chars().count());
        parts.push(
            column([
                quiet(tr!("Password of {}, then Enter", name), look),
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
                .border(look.accent.fade(0.6), 1.0)
                .role(Role::PasswordInput)
                .name(tr!("Password of {}", name))
                .value(dots)
                .focused(true),
            ])
            .gap(6.0)
            .wide(),
        );
    }
    parts.push(if rows.is_empty() {
        quiet(tr!("No networks were found"), look)
    } else {
        list("wifi", rows, LONGEST_LIST)
    });
    parts.push(if state.network.wifi_is_on {
        entry(
            state,
            Icon::Plus,
            tr!("Hidden network"),
            String::new(),
            false,
        )
        .on(Message::Join(None))
    } else {
        entry(
            state,
            Icon::Plus,
            tr!("Hidden network"),
            tr!("Wi-Fi is off").into(),
            false,
        )
    });
    parts.push(more(state, tr!("Wi-Fi settings"), "wifi"));
    column(parts).gap(4.0).wide()
}

fn link_words(link: Link) -> &'static str {
    match link {
        Link::On => tr!("Connected"),
        Link::Connecting => tr!("Connecting"),
        Link::Off => "",
    }
}

fn cables(state: &State) -> View {
    let rows = state.network.cables.iter().map(|cable| {
        let is_off = cable.link == Link::Off;
        let order = network::Order::Cable(cable.path.clone(), is_off);
        let detail = link_words(cable.link).into();
        entry(state, Icon::EthernetPort, &cable.name, detail, !is_off)
            .on(Message::Order(Order::Network(order)))
            .key(&cable.path)
    });
    column([
        list("cables", rows.collect(), LONGEST_LIST),
        more(state, tr!("Network settings"), "network"),
    ])
    .gap(4.0)
    .wide()
}

fn vpns(state: &State) -> View {
    let rows = state.network.vpns.iter().map(|vpn| {
        let detail = link_words(vpn.link);
        let is_off = vpn.link == Link::Off;
        let order = network::Order::Vpn(vpn.path.clone(), is_off);
        entry(state, Icon::Shield, &vpn.name, detail.into(), !is_off)
            .on(Message::Order(Order::Network(order)))
    });
    column([
        list("vpns", rows.collect(), LONGEST_LIST),
        more(state, tr!("Network settings"), "network"),
    ])
    .gap(4.0)
    .wide()
}

fn vpn_tile(state: &State) -> Option<Tile> {
    let vpns = &state.network.vpns;
    let next = vpn::next(vpns)?;
    let is_on = vpn::active(vpns).next().is_some();
    let order = if is_on {
        network::Order::VpnsOff
    } else {
        network::Order::Vpn(next.path.clone(), true)
    };
    let (tile, more) = tile(
        state,
        Icon::Shield,
        "VPN",
        vpn::words(vpns),
        is_on,
        Message::Expand(Section::Vpn),
        Some(Section::Vpn),
    );
    Some((tile.on_right(Message::Order(Order::Network(order))), more))
}

fn bluetooth(state: &State) -> View {
    let look = &state.look;
    let bluetooth = &state.bluetooth;
    let rows = bluetooth.devices.iter().take(30).map(|device| {
        let detail = match (device.is_connected, device.battery) {
            _ if device.is_busy => tr!("Connecting").into(),
            (true, Some(battery)) => format!("{battery}%"),
            (true, None) => tr!("Connected").into(),
            (false, _) if device.is_paired => String::new(),
            _ => tr!("New").into(),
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
            .on(Message::Order(Order::Bluetooth(order)))
            .key(&device.path);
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
        tr!("Stop searching")
    } else {
        tr!("Search for devices")
    };
    let is_on = bluetooth.is_on;
    let turn = Message::Order(Order::Bluetooth(bluetooth::Order::Power(!is_on)));
    column([
        power(state, "Bluetooth", is_on, turn),
        if rows.is_empty() {
            quiet(tr!("No devices are known"), look)
        } else {
            list("bluetooth", rows, LONGEST_LIST)
        },
        entry(state, Icon::Search, search, String::new(), false).on(Message::Order(
            Order::Bluetooth(bluetooth::Order::Search(!bluetooth.is_searching)),
        )),
        more(state, tr!("Bluetooth settings"), "bluetooth"),
    ])
    .gap(4.0)
    .wide()
}

fn profiles(state: &State) -> View {
    let rows = state.profiles.names.iter().map(|name| {
        let is_active = *name == state.profiles.active;
        let title = profile_name(name);
        let entry = entry(state, profile_icon(name), &title, String::new(), is_active);
        choice(entry, is_active).on(Message::Order(Order::Profile(name.clone())))
    });
    list("profiles", rows.collect(), LONGEST_LIST)
}

pub fn control(state: &State, monitor: &str) -> Vec<View> {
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
        None => top.push(super::heading(tr!("Quick settings"), look).wide()),
    }
    let or_own = |set: &Option<String>, words: &[&str]| set.clone().or_else(|| own(words));
    let tools = [
        (
            Icon::Camera,
            or_own(&programs.screenshot, &["screenshot"]),
            tr!("Screenshot"),
        ),
        (
            Icon::Video,
            or_own(&programs.recorder, &["record", "toggle"]),
            tr!("Record the screen"),
        ),
        (
            Icon::Pipette,
            programs.colour_picker.clone(),
            tr!("Pick a colour"),
        ),
    ];
    for (sign, command, tip) in tools {
        if let Some(command) = command {
            top.push(
                button(sign, look.text, look)
                    .on(Message::Capture(command))
                    .tip(tip),
            );
        }
    }
    let settings = Message::Start(programs.settings.clone());
    for (sign, message, name) in [
        (Icon::Settings, settings, tr!("Settings")),
        (Icon::Power, Message::Toggle(Panel::Power), tr!("Power")),
    ] {
        top.push(button(sign, look.text, look).on(message).name(name));
    }

    let mut tiles = Vec::new();
    let network = &state.network;
    if network.has_wifi {
        let detail = match &network.wifi {
            Some(point) => point.name.clone(),
            None if !network.wifi_is_on => tr!("Off").into(),
            None if network.is_connecting => tr!("Connecting").into(),
            None => tr!("Not connected").into(),
        };
        let toggle = network::Order::Wifi(!network.wifi_is_on);
        let (tile, more) = tile(
            state,
            Icon::Wifi,
            tr!("Wi-Fi"),
            detail,
            network.wifi_is_on,
            Message::Expand(Section::Wifi),
            Some(Section::Wifi),
        );
        let turn = Message::Order(Order::Network(toggle));
        tiles.push((tile.on_right(turn), more));
    }
    if network.wired.is_some() || !network.cables.is_empty() {
        let words = || tr!("Not connected").to_owned();
        tiles.push(tile(
            state,
            Icon::EthernetPort,
            tr!("Network"),
            network.wired.clone().unwrap_or_else(words),
            network.wired.is_some(),
            Message::Expand(Section::Wired),
            Some(Section::Wired),
        ));
    }
    tiles.extend(vpn_tile(state));
    let blue = &state.bluetooth;
    if blue.is_there {
        let detail = match blue.connected().count() {
            _ if !blue.is_on => tr!("Off").into(),
            0 => tr!("On").into(),
            1 => blue
                .connected()
                .next()
                .map_or_else(String::new, |device| device.name.clone()),
            count => tr!("{} devices", count),
        };
        let (tile, more) = tile(
            state,
            Icon::Bluetooth,
            "Bluetooth",
            detail,
            blue.is_on,
            Message::Expand(Section::Bluetooth),
            Some(Section::Bluetooth),
        );
        let turn = bluetooth::Order::Power(!blue.is_on);
        let turn = Message::Order(Order::Bluetooth(turn));
        tiles.push((tile.on_right(turn), more));
    }
    let on_off = |is_on: bool| if is_on { tr!("On") } else { tr!("Off") }.to_owned();
    tiles.push(tile(
        state,
        Icon::BellOff,
        tr!("Do not disturb"),
        match state.why_quiet() {
            Some(_) if !state.notes.is_quiet => tr!("On by itself").into(),
            _ => on_off(state.notes.is_quiet),
        },
        state.notes.is_quiet,
        Message::Quiet,
        None,
    ));
    if state.has_gamma {
        let night = &state.config.night;
        let detail = match (state.is_night(), night.enabled) {
            (true, true) => tr!("Until {}", night.to),
            (false, true) => tr!("From {}", night.from),
            (is_on, false) => on_off(is_on),
        };
        tiles.push(tile(
            state,
            Icon::Sunset,
            tr!("Night light"),
            detail,
            state.is_night(),
            Message::Night,
            None,
        ));
    }
    let is_dark = state.appearance == Appearance::Dark;
    tiles.push(tile(
        state,
        if is_dark { Icon::Moon } else { Icon::Sun },
        tr!("Dark colours"),
        on_off(is_dark),
        is_dark,
        Message::Appearance,
        None,
    ));
    if !state.profiles.active.is_empty() {
        tiles.push(tile(
            state,
            profile_icon(&state.profiles.active),
            tr!("Power profile"),
            profile_name(&state.profiles.active),
            state.profiles.active == "performance",
            Message::Profile,
            Some(Section::Profiles),
        ));
    }
    tiles.push(tile(
        state,
        Icon::Focus,
        tr!("Click to focus"),
        on_off(state.desktop.click_to_focus),
        state.desktop.click_to_focus,
        Message::ClickToFocus,
        None,
    ));
    tiles.push(tile(
        state,
        Icon::Coffee,
        tr!("Keep awake"),
        on_off(state.is_awake),
        state.is_awake,
        Message::KeepAwake,
        None,
    ));
    tiles.push(tile(
        state,
        Icon::Images,
        tr!("Wallpaper"),
        tr!("Choose").into(),
        false,
        Message::Toggle(Panel::Papers),
        None,
    ));

    let mut parts = vec![row(top).gap(4.0).wide(), pairs(state, tiles)];
    if let Some(light) = light(state, monitor) {
        parts.push(light);
        if state.section == Some(Section::Lights) {
            parts.push(lights(state));
        }
    }
    let sound = &state.sound;
    parts.push(level(
        state,
        volume_icon(sound.speaker()),
        sound.speaker(),
        (tr!("Volume"), tr!("Mute the sound")),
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
        (tr!("Volume of the microphone"), tr!("Mute the microphone")),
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
    let playing = match sound.apps.len() {
        0 => row([quiet(tr!("No program plays sound"), look)])
            .edges(0.0, 8.0, 0.0, 8.0)
            .height(Length::Px(28.0))
            .wide(),
        1 => opener(state, tr!("1 app plays sound").into(), Section::Apps),
        count => opener(state, tr!("{} apps play sound", count), Section::Apps),
    };
    let mixer = button(Icon::SlidersHorizontal, look.text, look)
        .on(Message::Toggle(Panel::Mixer))
        .tip(tr!("Mixer"))
        .name(tr!("Mixer"));
    parts.push(row([playing, mixer]).gap(8.0).wide());
    if state.section == Some(Section::Apps) && !sound.apps.is_empty() {
        parts.push(apps(state));
    }
    if !state.devices.is_empty() {
        parts.push(batteries(state));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::look::Look;
    use crate::services::bluetooth::Device as Phones;
    use crate::services::network::Point;
    use crate::services::vpn::Vpn;
    use zestshell_ui::{Board, Button, Canvas, Colour, Fonts, Rect, Size, Told};

    fn state() -> State {
        let (orders, _) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::default(), Look::default(), orders);
        let vpn = |name: &str| Vpn {
            path: format!("/{name}"),
            name: name.into(),
            ..Vpn::default()
        };
        state.network.has_wifi = true;
        state.network.wifi_is_on = true;
        state.network.vpns = vec![vpn("Home"), vpn("Old"), vpn("Work")];
        state.network.vpns[1].was_last = true;
        state.network.points = vec![Point {
            name: "Office".into(),
            needs_login: true,
            is_secure: true,
            ..Point::default()
        }];
        state.bluetooth.is_there = true;
        state.bluetooth.is_on = true;
        state.bluetooth.devices = vec![Phones {
            path: "/phones".into(),
            name: "Phones".into(),
            is_paired: true,
            ..Phones::default()
        }];
        state
    }

    fn drawn(state: &State) -> Board<Message> {
        let mut board = Board::default();
        board.show(
            column(control(state, "A"))
                .gap(12.0)
                .width(Length::Px(400.0)),
        );
        let size = Size::new(400.0, 1200.0);
        let mut data = vec![0; 400 * 1200 * 4];
        let mut canvas = Canvas::new(&mut data, 400, 1200, 1.0).unwrap();
        board.draw(
            &mut canvas,
            size,
            &mut Fonts::new("sans-serif"),
            Colour::NONE,
        );
        board
    }

    fn place(state: &State, message: &Message) -> Option<Rect> {
        drawn(state).place_of(message)
    }

    fn right_click(state: &State, on: &Message) -> Option<Message> {
        let mut board = drawn(state);
        let place = board.place_of(on)?;
        board.point(place.x + 12.0, place.y + place.height / 2.0);
        board.press(Button::Right);
        match board.release(Button::Right).pop()? {
            Told::Do(message) => Some(message),
            _ => None,
        }
    }

    fn network(order: network::Order) -> Message {
        Message::Order(Order::Network(order))
    }

    #[test]
    fn a_vpn_that_connects_moves_no_tile_and_no_row() {
        let mut state = state();
        state.section = Some(Section::Vpn);
        let others = [
            Message::Expand(Section::Wifi),
            Message::Expand(Section::Vpn),
            Message::Expand(Section::Bluetooth),
            Message::Quiet,
            network(network::Order::Vpn("/Home".into(), true)),
        ];
        let places = |state: &State| others.clone().map(|message| place(state, &message));
        let before = places(&state);
        assert!(before.iter().all(Option::is_some), "{before:?}");
        let work = |is_on| network(network::Order::Vpn("/Work".into(), is_on));
        let row = place(&state, &work(true));
        assert!(row.is_some());
        for link in [Link::Connecting, Link::On] {
            state.network.vpns[2].link = link;
            assert_eq!(places(&state), before);
            assert_eq!(place(&state, &work(false)), row);
            let off = network(network::Order::VpnsOff);
            let tile = Message::Expand(Section::Vpn);
            assert_eq!(right_click(&state, &tile), Some(off));
        }
        state.network.vpns.clear();
        assert_eq!(place(&state, &Message::Expand(Section::Vpn)), None);
    }

    #[test]
    fn the_tiles_of_connections_open_their_list_and_turn_nothing_off() {
        let mut state = state();
        state.network.cables = vec![Vpn {
            path: "/cable".into(),
            name: "Cable".into(),
            ..Vpn::default()
        }];
        let blue = |order| Message::Order(Order::Bluetooth(order));
        let turns = [
            (Section::Wifi, network(network::Order::Wifi(false)), "wifi"),
            (
                Section::Bluetooth,
                blue(bluetooth::Order::Power(false)),
                "bluetooth",
            ),
        ];
        for (section, turn, page) in turns {
            state.section = None;
            let tile = place(&state, &Message::Expand(section));
            assert!(tile.is_some_and(|tile| tile.width > 100.0), "{tile:?}");
            assert_eq!(place(&state, &turn), None);
            assert_eq!(
                right_click(&state, &Message::Expand(section)),
                Some(turn.clone())
            );
            state.section = Some(section);
            assert_eq!(place(&state, &Message::Expand(section)), tile);
            assert!(place(&state, &turn).is_some());
            let settings = format!("zestshell-settings system {page}");
            assert!(place(&state, &Message::Start(settings)).is_some());
        }
        state.section = Some(Section::Wired);
        let connect = |is_on| network(network::Order::Cable("/cable".into(), is_on));
        let row = place(&state, &connect(true));
        assert!(row.is_some());
        state.network.cables[0].link = Link::On;
        assert_eq!(place(&state, &connect(false)), row);
        state.config.programs.settings = "other-settings".into();
        assert!(place(&state, &Message::Start("other-settings".into())).is_some());
    }

    #[test]
    fn turning_wifi_off_moves_neither_its_switch_nor_its_tile() {
        let mut state = state();
        state.section = Some(Section::Wifi);
        let turn = |is_on| network(network::Order::Wifi(is_on));
        let before = place(&state, &turn(false));
        let tile = place(&state, &Message::Expand(Section::Wifi));
        state.network.wifi_is_on = false;
        assert_eq!(place(&state, &turn(true)), before);
        assert_eq!(place(&state, &Message::Expand(Section::Wifi)), tile);
    }

    #[test]
    fn a_network_that_needs_a_login_opens_the_form_until_it_is_known() {
        let mut state = state();
        state.section = Some(Section::Wifi);
        let form = Message::Join(Some("Office".into()));
        let row = place(&state, &form);
        assert!(row.is_some());
        let hidden = place(&state, &Message::Join(None));
        assert!(hidden.is_some());
        state.network.points[0].is_known = true;
        let connect = network(network::Order::Connect("Office".into(), None));
        assert_eq!(place(&state, &connect), row);
        assert_eq!(place(&state, &Message::Join(None)), hidden);
        state.network.wifi_is_on = false;
        assert_eq!(place(&state, &Message::Join(None)), None);
    }

    #[test]
    fn a_device_that_connects_stays_in_its_place() {
        let mut state = state();
        state.section = Some(Section::Bluetooth);
        let order = bluetooth::Order::Connect("/phones".into());
        let connect = Message::Order(Order::Bluetooth(order));
        let row = place(&state, &connect);
        assert!(row.is_some());
        state.bluetooth.devices[0].is_busy = true;
        assert_eq!(place(&state, &connect), row);
    }

    #[test]
    fn batteries_move_nothing_above_them() {
        let mut state = state();
        let app = crate::services::sound::Stream::default();
        state.sound.apps = vec![app];
        let others = [
            Message::Quiet,
            Message::OutputMute,
            Message::Expand(Section::Apps),
        ];
        let places = |state: &State| others.clone().map(|message| place(state, &message));
        let before = places(&state);
        assert!(before.iter().all(Option::is_some), "{before:?}");
        let open = Message::Start("u2gui".into());
        assert_eq!(place(&state, &open), None);
        for part in [Some(1.0), Some(0.09)] {
            state.devices.push(crate::services::power::Charge {
                part,
                ..Default::default()
            });
            assert_eq!(places(&state), before);
        }
        state.devices[1].open = Some("u2gui".into());
        let row = place(&state, &open);
        assert!(row.is_some_and(|row| row.width > 300.0), "{row:?}");
        for (part, is_charging) in [(Some(1.0), true), (None, true)] {
            (state.devices[1].part, state.devices[1].is_charging) = (part, is_charging);
            assert_eq!(place(&state, &open), row);
            assert_eq!(places(&state), before);
        }
    }
}
