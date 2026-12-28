use super::{SMALL_ICON, View, button, gibibytes, image, named, of_window, side, volume_icon};
use crate::config::{Labels, MODULES};
use crate::launcher::Mode;
use crate::message::{Message, Panel};
use crate::services::commands::Output;
use crate::services::notes::Urgency;
use crate::services::power::Battery;
use crate::services::tray::Order as Tray;
use crate::services::{Order, bluetooth, media, network};
use crate::state::State;
use crate::system::amount;
use zestshell_common::time::Time;
use zestshell_hue::Mode as Appearance;
use zestshell_ui::{
    Align, Colour, Fill, Icon, Length, Node, centred, icon, row, space, stack, text, thirds,
};

const WELL: f32 = 30.0;
const TOGETHER: [&str; 7] = [
    "privacy",
    "focus",
    "theme",
    "profile",
    "sound",
    "connections",
    "battery",
];

fn well(parts: Vec<View>, state: &State) -> View {
    row(parts)
        .gap(8.0)
        .pad(0.0, 11.0)
        .height(Length::Px(WELL))
        .radius(11.0)
        .fill(state.look.well())
}

fn label(words: impl Into<String>, state: &State, colour: Colour) -> View {
    text(words, state.config.bar.text_size, colour).weight(600)
}

fn percent(part: f32, state: &State, colour: Colour) -> View {
    label(format!("{:.0}%", part * 100.0), state, colour).room_for(["100%"])
}

fn dot(colour: Colour) -> View {
    space()
        .width(Length::Px(6.0))
        .height(Length::Px(6.0))
        .radius(3.0)
        .fill(colour)
        .place(Align::End, Align::Start)
}

fn gauge(sign: Icon, part: f32, colour: Colour, state: &State) -> View {
    stack([
        Node::ring(part, 22.0, 2.5, colour, state.look.track()).place(Align::Middle, Align::Middle),
        icon(sign, 11.0, state.look.text).place(Align::Middle, Align::Middle),
    ])
    .width(Length::Px(22.0))
    .height(Length::Px(22.0))
}

fn system(state: &State) -> View {
    let (look, system) = (&state.look, &state.system);
    let mut parts = Vec::new();
    let mut add = |sign, part, colour, words: View| {
        parts.push(row([gauge(sign, part, colour, state), words]).gap(6.0));
    };
    let ink = look.text;
    for disk in &system.disks {
        let part = disk.used();
        let words = label(amount(disk.free), state, ink).room_for(["000G", "0.0T"]);
        add(disk.icon(), part, look.level(part, 0.8, 0.9), words);
    }
    let part = system.memory as f32 / system.memory_total.max(1) as f32;
    let total = format!("{:.1}G", gibibytes(system.memory_total));
    let words = label(format!("{:.1}G", gibibytes(system.memory)), state, ink).room_for([total]);
    add(Icon::MemoryStick, part, look.level(part, 0.75, 0.85), words);
    if let Some(degrees) = system.temperature {
        let part = degrees / 100.0;
        let hottest = state.config.system.hottest / 100.0;
        let colour = look.level(part, hottest - 0.1, hottest);
        let words = label(format!("{degrees:.0}°"), state, ink).room_for(["00°"]);
        add(Icon::Thermometer, part, colour, words);
    }
    let colour = look.level(system.cpu, 0.75, 0.9);
    add(
        Icon::Cpu,
        system.cpu,
        colour,
        percent(system.cpu, state, ink),
    );
    well(parts, state)
        .gap(12.0)
        .hover(look.raised)
        .on(Message::Toggle(Panel::System))
}

fn title(state: &State, monitor: &str) -> Option<View> {
    let (words, class) = state.desktop.title(monitor)?;
    let sign = image(of_window(state, class, SMALL_ICON), SMALL_ICON, &state.look);
    let words: String = words.chars().take(160).collect();
    Some(
        row([
            sign,
            text(words.clone(), state.config.bar.text_size, state.look.muted)
                .weight(500)
                .at_most(380.0),
        ])
        .gap(8.0)
        .edges(0.0, 4.0, 0.0, 6.0)
        .height(Length::Px(WELL))
        .tip(words),
    )
}

fn workspaces(state: &State, monitor: &str) -> View {
    let look = &state.look;
    let config = &state.config.workspaces;
    let slots = state.desktop.slots(monitor, config);
    let pills = slots.into_iter().map(|slot| {
        let words = match config.labels {
            Labels::Name => slot.name.clone(),
            Labels::Place => slot.place.to_string(),
            Labels::Dots => String::new(),
        };
        let ink = if slot.is_active {
            look.on_accent
        } else if slot.is_urgent {
            look.background
        } else if slot.is_used {
            look.text
        } else {
            look.muted.fade(0.6)
        };
        let inside = if config.labels == Labels::Dots {
            space()
                .width(Length::Px(6.0))
                .height(Length::Px(6.0))
                .radius(3.0)
                .fill(ink)
        } else {
            text(words, state.config.bar.text_size, ink).weight(700)
        };
        let is_long = slot.name.chars().count() > 2 && config.labels == Labels::Name;
        let pill = centred(inside).height(Length::Px(22.0)).radius(11.0);
        let pill = if is_long {
            pill.pad(0.0, 10.0)
        } else {
            pill.width(Length::Px(30.0))
        };
        let pill = if slot.is_active {
            pill.fill(look.glow())
        } else if slot.is_urgent {
            pill.fill(look.danger)
        } else {
            pill.hover(look.raised)
        };
        pill.on(Message::Workspace(slot.id))
    });
    row(pills.collect::<Vec<_>>())
        .gap(3.0)
        .pad(0.0, 4.0)
        .height(Length::Px(WELL))
        .radius(15.0)
        .fill(look.well())
        .on_wheel(
            Message::NextWorkspace(monitor.to_owned(), -1),
            Message::NextWorkspace(monitor.to_owned(), 1),
        )
}

fn privacy(state: &State) -> View {
    let look = &state.look;
    let mut tips = Vec::new();
    let mut sign = Icon::Eye;
    if !state.sound.recorders.is_empty() {
        sign = Icon::Mic;
        let programs = state.sound.recorders.join(", ");
        tips.push(format!("The microphone is used by {programs}"));
    }
    if state.desktop.casts > 0 {
        sign = Icon::ScreenShare;
        tips.push("The screen is shared".into());
    }
    if tips.is_empty() {
        return button(sign, look.muted.fade(0.5), look)
            .tip("The microphone and the screen are not in use");
    }
    button(sign, look.warning, look).tip(tips.join("\n"))
}

fn media(state: &State, monitor: &str) -> Option<View> {
    let player = state.players.first()?;
    let look = &state.look;
    let words = if player.artist.is_empty() {
        player.title.clone()
    } else {
        format!("{}  ·  {}", player.title, player.artist)
    };
    if words.is_empty() {
        return None;
    }
    let sign = if player.is_playing {
        Icon::Music
    } else {
        Icon::Pause
    };
    let order = |order| Message::Order(Order::Media(player.name.clone(), order));
    let is_wide = state
        .desktop
        .monitor(monitor)
        .is_none_or(|monitor| monitor.room() > 2200.0);
    let most = if is_wide { 220.0 } else { 120.0 };
    Some(
        well(
            vec![
                icon(sign, 14.0, look.accent),
                label(words.clone(), state, look.text).width(Length::Px(most)),
            ],
            state,
        )
        .hover(look.raised)
        .on(Message::Toggle(Panel::Media))
        .on_middle(order(media::Order::PlayPause))
        .on_wheel(order(media::Order::Previous), order(media::Order::Next))
        .tip(words),
    )
}

fn sound(state: &State) -> View {
    let look = &state.look;
    let speaker = state.sound.speaker();
    let microphone = state.sound.microphone();
    let is_quiet = speaker.is_none_or(|device| device.is_muted);
    let ink = if is_quiet { look.muted } else { look.text };
    let volume = match speaker {
        Some(device) => percent(device.volume, state, ink),
        None => label("", state, ink).room_for(["100%"]),
    };
    let output = row([icon(volume_icon(speaker), 16.0, ink), volume])
        .gap(6.0)
        .pad(0.0, 7.0)
        .height(Length::Px(28.0))
        .radius(9.0)
        .hover(look.raised)
        .on(Message::Toggle(Panel::Control))
        .on_right(Message::OutputMute)
        .on_middle(Message::Start(state.config.programs.sound.clone()))
        .on_wheel(Message::OutputStep(1), Message::OutputStep(-1))
        .tip(speaker.map_or("There is no sound output".into(), |device| {
            device.title.clone()
        }));
    let is_off = microphone.is_none_or(|device| device.is_muted);
    let (sign, ink) = if is_off {
        (Icon::MicOff, look.danger)
    } else {
        (Icon::Mic, look.text)
    };
    let input = button(sign, ink, look)
        .on(Message::InputMute)
        .on_wheel(Message::InputStep(1), Message::InputStep(-1))
        .tip(
            microphone.map_or("There is no microphone".into(), |device| {
                device.title.clone()
            }),
        );
    row([output, input])
}

pub fn wifi_icon(strength: u8) -> Icon {
    match strength {
        0..=20 => Icon::WifiZero,
        21..=45 => Icon::WifiLow,
        46..=70 => Icon::WifiHigh,
        _ => Icon::Wifi,
    }
}

fn connections(state: &State) -> Option<View> {
    let look = &state.look;
    let (network, bluetooth) = (&state.network, &state.bluetooth);
    let mut parts = Vec::new();
    if network.is_there {
        let (sign, ink, tip) = if let Some(wired) = &network.wired {
            (
                Icon::EthernetPort,
                look.text,
                format!("{wired} is connected"),
            )
        } else if let Some(point) = &network.wifi {
            (
                wifi_icon(point.strength),
                look.text,
                format!("{}, {}%", point.name, point.strength),
            )
        } else if network.is_connecting {
            (Icon::WifiLow, look.muted, "Connecting".into())
        } else {
            (Icon::WifiOff, look.muted, "Not connected".into())
        };
        let part = button(sign, ink, look)
            .on(Message::Toggle(Panel::Control))
            .tip(tip);
        parts.push(if network.has_wifi {
            part.on_right(Message::Order(Order::Network(network::Order::Wifi(
                !network.wifi_is_on,
            ))))
        } else {
            part
        });
    }
    if bluetooth.is_there {
        let names: Vec<String> = bluetooth
            .connected()
            .map(|device| match device.battery {
                Some(battery) => format!("{}, {battery}%", device.name),
                None => device.name.clone(),
            })
            .collect();
        let (sign, ink, tip) = if !bluetooth.is_on {
            (Icon::BluetoothOff, look.muted, "Bluetooth is off".into())
        } else if names.is_empty() {
            (Icon::Bluetooth, look.text, "No device is connected".into())
        } else {
            (Icon::BluetoothConnected, look.accent, names.join("\n"))
        };
        parts.push(
            button(sign, ink, look)
                .on(Message::Toggle(Panel::Control))
                .on_right(Message::Order(Order::Bluetooth(bluetooth::Order::Power(
                    !bluetooth.is_on,
                ))))
                .tip(tip),
        );
    }
    (!parts.is_empty()).then(|| row(parts))
}

pub fn battery_icon(battery: &Battery) -> Icon {
    if battery.is_charging {
        Icon::BatteryCharging
    } else if battery.part <= 0.15 {
        Icon::BatteryWarning
    } else if battery.part <= 0.4 {
        Icon::BatteryLow
    } else if battery.part <= 0.8 {
        Icon::BatteryMedium
    } else {
        Icon::BatteryFull
    }
}

pub fn battery_words(battery: &Battery) -> String {
    let minutes = battery.seconds / 60;
    let time = format!("{}:{:02} h", minutes / 60, minutes % 60);
    if battery.is_full {
        "Full".into()
    } else if battery.seconds <= 0 {
        if battery.is_charging {
            "Charging".into()
        } else {
            "On battery".into()
        }
    } else if battery.is_charging {
        format!("Full in {time}")
    } else {
        format!("{time} left")
    }
}

fn battery(state: &State) -> Option<View> {
    let battery = state.battery.as_ref()?;
    let look = &state.look;
    let ink = if battery.is_charging {
        look.success
    } else if battery.part <= 0.15 {
        look.danger
    } else if battery.part <= 0.3 {
        look.warning
    } else {
        look.text
    };
    Some(
        row([
            icon(battery_icon(battery), 17.0, ink),
            percent(battery.part, state, ink),
        ])
        .gap(6.0)
        .pad(0.0, 7.0)
        .height(Length::Px(28.0))
        .radius(9.0)
        .hover(look.raised)
        .on(Message::Toggle(Panel::Control))
        .tip(battery_words(battery)),
    )
}

pub fn profile_icon(name: &str) -> Icon {
    match name {
        "performance" => Icon::Zap,
        "power-saver" => Icon::Leaf,
        _ => Icon::Scale,
    }
}

pub fn profile_name(name: &str) -> String {
    let name = name.replace('-', " ");
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn profile(state: &State) -> Option<View> {
    let active = &state.profiles.active;
    let look = &state.look;
    (!active.is_empty()).then(|| {
        button(profile_icon(active), look.text, look)
            .on(Message::Profile)
            .tip(format!("Power profile: {}", profile_name(active)))
    })
}

fn focus(state: &State) -> View {
    let look = &state.look;
    let (sign, ink, tip) = if state.desktop.click_to_focus {
        (Icon::Focus, look.accent, "A click focuses windows")
    } else {
        (
            Icon::MousePointer2,
            look.text,
            "Windows under the pointer have the focus",
        )
    };
    button(sign, ink, look).on(Message::ClickToFocus).tip(tip)
}

fn theme(state: &State) -> View {
    let (sign, tip) = match state.appearance {
        Appearance::Dark => (Icon::Moon, "Dark. A click changes to light"),
        Appearance::Light => (Icon::Sun, "Light. A click changes to dark"),
    };
    button(sign, state.look.text, &state.look)
        .on(Message::Appearance)
        .on_right(Message::Toggle(Panel::Papers))
        .tip(tip)
}

fn tray(state: &State) -> View {
    let look = &state.look;
    let is_empty = state.tray.is_empty();
    let sign = if state.tray_is_open {
        Icon::ChevronRight
    } else {
        Icon::ChevronLeft
    };
    let ink = look.muted.fade(if is_empty { 0.4 } else { 1.0 });
    let mut layers = vec![icon(sign, 13.0, ink).place(Align::Middle, Align::Middle)];
    if !state.tray_is_open && state.tray.iter().any(|item| item.needs_attention) {
        layers.push(dot(look.accent));
    }
    let arrow = stack(layers)
        .width(Length::Px(16.0))
        .height(Length::Px(26.0))
        .radius(8.0);
    let mut parts = vec![if is_empty {
        arrow.tip("There are no tray icons")
    } else {
        arrow.hover(look.raised).on(Message::TrayOpen)
    }];
    let side = side(state, SMALL_ICON);
    for item in state.tray.iter().filter(|_| state.tray_is_open) {
        let picture = item
            .picture
            .clone()
            .or_else(|| {
                state
                    .icons
                    .borrow_mut()
                    .in_folder(&item.icon_folder, &item.icon, side)
            })
            .or_else(|| named(state, &item.icon, SMALL_ICON))
            .or_else(|| named(state, &item.id, SMALL_ICON));
        let order = |order| Message::Order(Order::Tray(order));
        let address = || item.address.clone();
        let part = centred(image(picture, SMALL_ICON, look))
            .width(Length::Px(28.0))
            .height(Length::Px(26.0))
            .radius(8.0)
            .hover(look.raised)
            .on(order(Tray::Click(address(), 0, 0)))
            .on_middle(order(Tray::MiddleClick(address(), 0, 0)))
            .on_right(order(Tray::OpenMenu(address())))
            .on_wheel(
                order(Tray::Scroll(address(), -120)),
                order(Tray::Scroll(address(), 120)),
            )
            .tip(item.title.clone());
        parts.push(if item.needs_attention {
            part.fill(look.accent.fade(0.25))
        } else {
            part
        });
    }
    row(parts)
        .gap(1.0)
        .pad(0.0, 4.0)
        .height(Length::Px(WELL))
        .radius(11.0)
        .fill(look.well())
}

fn clock(state: &State) -> View {
    let look = &state.look;
    let format = if state.other_clock {
        &state.config.clock.other_format
    } else {
        &state.config.clock.format
    };
    let words = Time::at(state.now).format(format);
    let words = label(words, state, look.text)
        .weight(700)
        .align(Align::Middle)
        .room_for(&state.clock_samples);
    row([words])
        .pad(0.0, 11.0)
        .height(Length::Px(WELL))
        .radius(11.0)
        .fill(look.well())
        .hover(look.raised)
        .on(Message::Toggle(Panel::Calendar))
        .on_right(Message::ClockFormat)
}

fn notifications(state: &State) -> View {
    let look = &state.look;
    let count = state.notes.history.len();
    let is_critical = state
        .notes
        .history
        .iter()
        .any(|note| note.urgency == Urgency::Critical);
    let (sign, ink) = if state.notes.is_quiet {
        (Icon::BellOff, look.muted)
    } else if count > 0 {
        (
            Icon::Bell,
            if is_critical {
                look.danger
            } else {
                look.accent
            },
        )
    } else {
        (Icon::Bell, look.text)
    };
    let mut layers = vec![icon(sign, 16.0, ink).place(Align::Middle, Align::Middle)];
    if count > 0 {
        let words = if count > 9 {
            "9+".into()
        } else {
            count.to_string()
        };
        let badge = centred(text(words, 9.0, look.background).weight(700))
            .width(Length::Px(if count > 9 { 17.0 } else { 13.0 }))
            .height(Length::Px(13.0))
            .radius(6.5)
            .fill(ink);
        layers.push(
            row([badge])
                .edges(2.0, 2.0, 0.0, 0.0)
                .place(Align::End, Align::Start),
        );
    }
    stack(layers)
        .width(Length::Px(38.0))
        .height(Length::Px(WELL))
        .radius(11.0)
        .fill(look.well())
        .hover(look.raised)
        .on(Message::Toggle(Panel::Notes))
        .on_right(Message::Quiet)
        .tip(if state.notes.is_quiet {
            "Do not disturb is on".into()
        } else {
            match count {
                0 => "There are no notifications".into(),
                1 => "1 notification".into(),
                _ => format!("{count} notifications"),
            }
        })
}

fn apps(state: &State) -> Option<View> {
    let look = &state.look;
    let pinned = &state.config.apps.pinned;
    if pinned.is_empty() {
        return None;
    }
    let parts = pinned.iter().map(|id| {
        let (name, sign) = state.pinned.get(id).map_or_else(
            || (id.clone(), id.clone()),
            |app| (app.name.clone(), app.icon.clone()),
        );
        centred(image(named(state, &sign, 20.0), 20.0, look))
            .width(Length::Px(30.0))
            .height(Length::Px(26.0))
            .radius(8.0)
            .hover(look.raised)
            .on(Message::StartApp(id.clone()))
            .tip(name)
    });
    Some(
        row(parts.collect::<Vec<_>>())
            .gap(1.0)
            .pad(0.0, 4.0)
            .height(Length::Px(WELL))
            .radius(11.0)
            .fill(look.well()),
    )
}

fn single(sign: Icon, ink: Colour, state: &State) -> View {
    centred(icon(sign, 16.0, ink))
        .width(Length::Px(36.0))
        .height(Length::Px(WELL))
        .radius(11.0)
        .fill(state.look.well())
        .hover(state.look.raised)
}

fn command(state: &State, name: &str) -> Option<View> {
    let command = state.config.commands.get(name)?;
    let nothing = Output::default();
    let output = state.outputs.get(name).unwrap_or(&nothing);
    let is_empty = output.text.is_empty() && output.alt.is_empty();
    if is_empty && command.longest.is_none() {
        return None;
    }
    let look = &state.look;
    let has = |class: &str| output.classes.iter().any(|known| known == class);
    let ink = if is_empty {
        look.muted.fade(0.5)
    } else if has("critical") || has("urgent") {
        look.danger
    } else if has("warning") {
        look.warning
    } else if has("charging") || has("active") {
        look.accent
    } else {
        look.text
    };
    let mut parts = Vec::new();
    if let Some(sign) = &command.icon {
        let sign = match Icon::named(sign) {
            Some(sign) => match output.part {
                Some(part) => gauge(sign, part, ink, state),
                None => icon(sign, 16.0, ink),
            },
            None => match named(state, sign, SMALL_ICON) {
                Some(found) => image(Some(found), SMALL_ICON, look),
                None => label(sign.clone(), state, ink),
            },
        };
        parts.push(if command.longest.is_some() {
            centred(sign).width(Length::Px(22.0))
        } else {
            sign
        });
    }
    if !output.text.is_empty() || command.longest.is_some() {
        let words = label(output.text.clone(), state, ink).at_most(260.0);
        parts.push(words.room_for(&command.longest));
    }
    let mut part = well(parts, state)
        .gap(6.0)
        .hover(look.raised)
        .tip(output.tip.clone());
    if let Some(click) = &command.click {
        part = part.on(Message::Start(click.clone()));
    }
    if let Some(click) = &command.right_click {
        part = part.on_right(Message::Start(click.clone()));
    }
    Some(part)
}

fn module(state: &State, name: &str, monitor: &str) -> Option<View> {
    let look = &state.look;
    Some(match name {
        "launcher" => single(Icon::LayoutGrid, look.accent, state)
            .on(Message::Toggle(Panel::Launcher))
            .on_right(Message::Launch(Mode::Run)),
        "apps" => apps(state)?,
        "system" => system(state),
        "title" => title(state, monitor)?,
        "workspaces" => workspaces(state, monitor),
        "privacy" => privacy(state),
        "media" => media(state, monitor)?,
        "focus" => focus(state),
        "theme" => theme(state),
        "profile" => profile(state)?,
        "sound" => sound(state),
        "connections" => connections(state)?,
        "battery" => battery(state)?,
        "tray" => tray(state),
        "clock" => clock(state),
        "notifications" => notifications(state),
        "power" => single(Icon::Power, look.text, state).on(Message::Toggle(Panel::Power)),
        _ => command(state, name)?,
    })
}

fn modules(state: &State, names: &[String], monitor: &str) -> View {
    let mut parts: Vec<View> = Vec::new();
    let mut together: Vec<View> = Vec::new();
    let close = |together: &mut Vec<View>, parts: &mut Vec<View>| {
        if !together.is_empty() {
            parts.push(
                row(std::mem::take(together))
                    .pad(0.0, 3.0)
                    .height(Length::Px(WELL))
                    .radius(11.0)
                    .fill(state.look.well()),
            );
        }
    };
    let is_shown = |name: &&String| state.config.bar.shows(name, monitor);
    for name in names.iter().filter(is_shown) {
        let is_small = TOGETHER.contains(&name.as_str()) && MODULES.contains(&name.as_str());
        if !is_small {
            close(&mut together, &mut parts);
        }
        if let Some(part) = module(state, name, monitor) {
            if is_small {
                together.push(part);
            } else {
                parts.push(part);
            }
        }
    }
    close(&mut together, &mut parts);
    row(parts).gap(7.0)
}

pub fn bar(state: &State, monitor: &str) -> View {
    let look = &state.look;
    let config = &state.config.bar;
    let is_focused = state
        .desktop
        .focused()
        .is_some_and(|focused| focused.name == monitor);
    let strength = if is_focused { 0.9 } else { 0.25 };
    let line = Fill::Across(look.accent.fade(strength), look.second.fade(strength));
    stack([
        thirds(
            modules(state, &config.left, monitor),
            modules(state, &config.centre, monitor),
            modules(state, &config.right, monitor),
        )
        .gap(14.0)
        .edges(0.0, 10.0, 1.0, 10.0),
        space()
            .wide()
            .height(Length::Px(if is_focused { 2.0 } else { 1.0 }))
            .fill(line)
            .place(Align::Start, Align::End),
    ])
    .wide()
    .height(Length::Px(config.height as f32))
    .fill(look.background.fade(config.opacity))
    .glass()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::desktop::{Monitor, Named, Workspace};
    use crate::look::Look;
    use crate::services::commands;
    use crate::services::media::Player;
    use crate::services::notes::Note;
    use crate::services::sound::Device;
    use crate::services::tray::Item;
    use crate::system::Disk;
    use zestshell_ui::{Board, Canvas, Fonts, Rect, Size};

    const SIZE: Size = Size::new(2560.0, 42.0);

    fn device() -> Device {
        let mut device = Device::default();
        device.volume = 0.07;
        device
    }

    fn state() -> State {
        let text = "[bar]\nright = [\"media\", \"tray\", \"privacy\", \"focus\", \"theme\", \"profile\", \"sound\", \"pad\", \"battery\", \"clock\", \"notifications\", \"power\"]\n[commands.pad]\nrun = \"a\"\nicon = \"gamepad-2\"\nclick = \"b\"\nlongest = \"100%\"\n";
        let (orders, _) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::read(text).unwrap(), Look::default(), orders);
        let named = |id: i64| Named {
            id,
            name: id.to_string(),
        };
        state.desktop.monitors = vec![Monitor {
            name: "A".into(),
            width: 2560,
            height: 1440,
            scale: 1.0,
            active_workspace: named(1),
            focused: true,
            ..Monitor::default()
        }];
        state.desktop.workspaces = (1..=3)
            .map(|id| Workspace {
                id,
                name: id.to_string(),
                monitor: "A".into(),
                ..Workspace::default()
            })
            .collect();
        state.system.memory_total = 64 << 30;
        state.system.memory = 9 << 30;
        state.system.temperature = Some(41.0);
        state.system.disks = vec![Disk {
            path: "/".into(),
            free: 111 << 30,
            total: 465 << 30,
        }];
        state.sound.outputs = vec![device()];
        state.sound.inputs = vec![device()];
        (state.sound.output, state.sound.input) = (Some(0), Some(0));
        state.battery = Some(Battery {
            part: 0.09,
            ..Battery::default()
        });
        state.profiles.active = "balanced".into();
        state.now = 1_798_441_860;
        state
    }

    fn places(state: &State, fonts: &mut Fonts) -> Vec<(String, Rect)> {
        let mut data = vec![0; SIZE.width as usize * SIZE.height as usize * 4];
        let mut canvas = Canvas::new(&mut data, 2560, 42, 1.0).unwrap();
        let mut board = Board::default();
        board.show(bar(state, "A"));
        board.draw(&mut canvas, SIZE, fonts, state.look.text);
        let parts = [
            Message::Toggle(Panel::Launcher),
            Message::Toggle(Panel::System),
            Message::Workspace(1),
            Message::Workspace(2),
            Message::Workspace(3),
            Message::ClickToFocus,
            Message::Appearance,
            Message::Profile,
            Message::Toggle(Panel::Control),
            Message::InputMute,
            Message::Start("b".into()),
            Message::Toggle(Panel::Calendar),
            Message::Toggle(Panel::Notes),
            Message::Toggle(Panel::Power),
        ];
        parts
            .into_iter()
            .map(|message| {
                let place = board.place_of(&message);
                let name = format!("{message:?}");
                let place = place.unwrap_or_else(|| panic!("{name} is not shown"));
                (name, place)
            })
            .collect()
    }

    #[test]
    fn nothing_moves_when_a_value_changes() {
        type Change = (&'static str, fn(&mut State));
        let changes: [Change; 18] = [
            ("a notification", |state| {
                state.notes.history = vec![Note::default()];
            }),
            ("many notifications", |state| {
                state.notes.history = vec![Note::default(); 120];
            }),
            ("no notifications", |state| state.notes.history.clear()),
            ("do not disturb", |state| state.notes.is_quiet = true),
            ("a busy processor", |state| state.system.cpu = 1.0),
            ("used memory", |state| state.system.memory = 63 << 30),
            ("a hot processor", |state| {
                state.system.temperature = Some(98.0);
            }),
            ("a full disk", |state| state.system.disks[0].free = 7 << 30),
            ("full volume", |state| state.sound.outputs[0].volume = 1.0),
            ("no sound output", |state| state.sound.output = None),
            ("a muted microphone", |state| {
                state.sound.inputs[0].is_muted = true;
            }),
            ("a used microphone", |state| {
                state.sound.recorders = vec!["a".into()];
            }),
            ("a shared screen", |state| state.desktop.casts = 1),
            ("a full battery", |state| {
                state.battery = Some(Battery {
                    part: 1.0,
                    ..Battery::default()
                });
            }),
            ("another workspace", |state| {
                state.desktop.monitors[0].active_workspace.id = 3;
            }),
            ("a song", |state| {
                state.players = vec![Player {
                    title: "Song".into(),
                    ..Player::default()
                }];
            }),
            ("a tray icon", |state| {
                state.tray = vec![Item {
                    needs_attention: true,
                    ..Item::default()
                }];
            }),
            ("a controller", |state| {
                let output = commands::read(r#"{"text":"85%","percentage":85}"#);
                state.outputs.insert("pad".into(), output);
            }),
        ];
        let mut fonts = Fonts::new(&Config::default().font);
        let mut state = state();
        let before = places(&state, &mut fonts);
        for (name, change) in changes {
            change(&mut state);
            assert_eq!(places(&state, &mut fonts), before, "{name}");
        }
        for days in 0..9 {
            state.now += days * 86_400 + 4_271;
            assert_eq!(places(&state, &mut fonts), before, "day {days}");
        }
        state.other_clock = true;
        assert_eq!(places(&state, &mut fonts), before, "the other clock");
    }
}
