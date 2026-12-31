use super::words::{choice, device_words, tray_name, workspace_name, workspace_state};
use super::{SMALL_ICON, View, gibibytes, image, named, of_window, side, volume_icon};
use crate::config::{Bar, Edge, Labels, Style};
use crate::desktop::Window;
use crate::dress::Dress;
use crate::launcher::Mode;
use crate::look::Look;
use crate::message::{Message, Panel, Press, Section};
use crate::services::commands::Output;
use crate::services::notes::Urgency;
use crate::services::power::Battery;
use crate::services::tray::Order as Tray;
use crate::services::vpn::{self, Link};
use crate::services::{Order, bluetooth, media, network};
use crate::state::State;
use crate::system::amount;
use crate::{tiling, timers};
use zestshell_common::time::Time;
use zestshell_common::{lang, tr};
use zestshell_hue::Mode as Appearance;
use zestshell_ui::{
    Align, Colour, Icon, Length, Node, Role, centred, column, icon, picture, row, space, stack,
    text, thirds, thirds_down, wave,
};

const APART: f32 = 5.0;
const PAD: f32 = 4.0;
const SIDE: f32 = 8.0;
const SLOT: f32 = 30.0;
const GAUGE: f32 = 22.0;
const SIGN: f32 = 16.0;
const SHIELD: f32 = 10.0;
const COVER: f32 = 22.0;
const WINDOW: f32 = 170.0;
const BETWEEN: f32 = 2.0;
const RECORDING: Colour = Colour::new(0xff, 0x45, 0x4d, 0xff);
pub const ALONE: [&str; 5] = ["title", "media", "clock", "activity", "privacy"];
pub const FIRST: [&str; 1] = ["quick"];

struct Strip<'a> {
    state: &'a State,
    monitor: &'a str,
    is_upright: bool,
    is_focused: bool,
    room: f32,
    look: Look,
    dress: Dress,
}

fn dot(colour: Colour, size: f32) -> View {
    space()
        .width(Length::Px(size))
        .height(Length::Px(size))
        .radius(size / 2.0)
        .fill(colour)
}

impl<'a> Strip<'a> {
    fn new(state: &'a State, monitor: &'a str) -> Self {
        let bar = &state.config.bar;
        let around = match bar.style {
            Style::Solid => 12.0,
            Style::Islands | Style::Groups | Style::Parts => APART + 2.0 * PAD,
        };
        let focused = state.desktop.focused();
        let dress = bar.dress(&state.look);
        Self {
            state,
            monitor,
            is_upright: bar.place.is_upright(),
            is_focused: focused.is_some_and(|focused| focused.name == monitor),
            room: (bar.thickness() as f32 - around).max(16.0),
            look: dress.worn(&state.look),
            dress,
        }
    }

    fn line(&self, parts: Vec<View>, gap: f32) -> View {
        if self.is_upright {
            let parts = parts.into_iter();
            column(parts.map(|part| part.place(Align::Middle, Align::Middle))).gap(gap)
        } else {
            row(parts).gap(gap)
        }
    }

    fn sized(&self, view: View, along: f32) -> View {
        let (along, room) = (Length::Px(along), Length::Px(self.room));
        if self.is_upright {
            view.width(room).height(along)
        } else {
            view.width(along).height(room)
        }
    }

    fn across(&self, view: View) -> View {
        if self.is_upright {
            view.width(Length::Px(self.room))
        } else {
            view.height(Length::Px(self.room))
        }
    }

    fn padded(&self, view: View, by: f32) -> View {
        if self.is_upright {
            view.pad(by, 0.0)
        } else {
            view.pad(0.0, by)
        }
    }

    fn part(&self, child: View, along: f32) -> View {
        self.sized(centred(child), along)
            .radius(10.0)
            .hover(self.look.raised)
    }

    fn button(&self, sign: Icon, ink: Colour) -> View {
        self.part(icon(sign, 16.0, ink), SLOT)
    }

    fn label(&self, words: impl Into<String>, colour: Colour) -> View {
        text(words, self.state.config.bar.text_size, colour).weight(600)
    }

    fn percent(&self, part: f32, colour: Colour) -> View {
        self.label(format!("{:.0}%", part * 100.0), colour)
            .room_for(["100%"])
    }

    fn gauge(&self, sign: Icon, part: f32, colour: Colour) -> View {
        let look = &self.look;
        stack([
            Node::ring(part, GAUGE, 2.5, colour, look.track()).place(Align::Middle, Align::Middle),
            icon(sign, 11.0, look.text).place(Align::Middle, Align::Middle),
        ])
        .width(Length::Px(GAUGE))
        .height(Length::Px(GAUGE))
    }

    fn launcher(&self) -> View {
        let look = &self.look;
        let is_open = self.state.is_open(Panel::Launcher);
        let ink = if is_open { look.on_accent } else { look.accent };
        let part = self
            .button(Icon::LayoutGrid, ink)
            .on(Message::Toggle(Panel::Launcher))
            .on_right(Message::Launch(Mode::Run))
            .name(tr!("Launcher"))
            .opened(is_open);
        if is_open {
            part.fill(look.glow())
        } else {
            part
        }
    }

    fn system(&self) -> View {
        let (state, look, system) = (self.state, &self.look, &self.state.system);
        let has_numbers = state.config.system.numbers && !self.is_upright;
        let mut parts = Vec::new();
        let mut tips = Vec::new();
        let mut add = |sign, part, colour, words: View, tip: String| {
            let gauge = self.gauge(sign, part, colour);
            parts.push(if has_numbers {
                row([gauge, words]).gap(6.0)
            } else {
                gauge
            });
            tips.push(tip);
        };
        let ink = look.text;
        for disk in &system.disks {
            let part = disk.used();
            let free = amount(disk.free);
            let tip = tr!("{}: {} of {} free", disk.path, free, amount(disk.total));
            let words = self.label(free, ink).room_for(["000G", "0.0T"]);
            add(disk.icon(), part, look.level(part, 0.8, 0.9), words, tip);
        }
        let part = system.memory as f32 / system.memory_total.max(1) as f32;
        let used = format!("{:.1}G", gibibytes(system.memory));
        let total = format!("{:.1}G", gibibytes(system.memory_total));
        let tip = tr!("Memory: {} of {}", used, total);
        let words = self.label(used, ink).room_for([total]);
        let colour = look.level(part, 0.75, 0.85);
        add(Icon::MemoryStick, part, colour, words, tip);
        if let Some(degrees) = system.temperature {
            let part = degrees / 100.0;
            let hottest = state.config.system.hottest / 100.0;
            let colour = look.level(part, hottest - 0.1, hottest);
            let words = self.label(format!("{degrees:.0}°"), ink).room_for(["00°"]);
            let tip = tr!("Temperature: {} °C", degrees.round());
            add(Icon::Thermometer, part, colour, words, tip);
        }
        let colour = look.level(system.cpu, 0.75, 0.9);
        let words = self.percent(system.cpu, ink);
        let tip = tr!("Processor: {}%", (system.cpu * 100.0).round());
        add(Icon::Cpu, system.cpu, colour, words, tip);
        let gap = if has_numbers { 12.0 } else { 6.0 };
        let inside = self.across(self.padded(self.line(parts, gap), 7.0));
        inside
            .radius(10.0)
            .hover(look.raised)
            .on(Message::Toggle(Panel::System))
            .tip(tips.join("\n"))
            .name(tr!("System"))
            .opened(state.is_open(Panel::System))
    }

    fn window(&self, window: &Window) -> View {
        let (state, look) = (self.state, &self.look);
        let has_focus = state.desktop.window.address == window.address;
        let (ink, line) = if window.is_aside {
            (look.muted.fade(0.6), None)
        } else if has_focus {
            (look.text, Some(look.accent))
        } else {
            (look.muted, Some(look.muted.fade(0.6)))
        };
        let words: String = window.name().chars().take(160).collect();
        let sign = image(
            of_window(state, &window.class, SMALL_ICON),
            SMALL_ICON,
            look,
        );
        let inside = if self.is_upright {
            sign.place(Align::Middle, Align::Middle)
        } else {
            let label = text(words.clone(), state.config.bar.text_size, ink).weight(500);
            row([sign, label])
                .gap(8.0)
                .edges(0.0, 6.0, 0.0, 6.0)
                .place(Align::Start, Align::Middle)
        };
        let mut layers = vec![inside];
        layers.extend(line.map(|ink| {
            let line = space().radius(1.0).fill(ink);
            let (long, thin) = (Length::Px(14.0), Length::Px(2.0));
            if self.is_upright {
                line.width(thin)
                    .height(long)
                    .place(Align::Start, Align::Middle)
            } else {
                line.width(long)
                    .height(thin)
                    .place(Align::Middle, Align::End)
            }
        }));
        let part = stack(layers);
        let part = if self.is_upright {
            self.sized(part, SLOT)
        } else {
            self.across(part.wide())
        };
        let part = if has_focus {
            part.fill(look.muted.fade(0.28))
        } else {
            part.hover(look.raised)
        };
        let part = part
            .radius(10.0)
            .on(Message::Window(window.address.clone()))
            .name(words.clone())
            .key(format!("window {}", window.address));
        if window.is_aside {
            let place = tr!("Put aside");
            part.tip(format!("{words}\n{place}")).about(place)
        } else {
            part.tip(words)
        }
    }

    fn windows(&self) -> Option<View> {
        let windows = self.state.desktop.listed(self.monitor);
        let count = windows.len() as f32;
        let parts = windows.into_iter().map(|window| self.window(window));
        let list = self.line(parts.collect(), BETWEEN);
        let list = if self.is_upright {
            list
        } else {
            list.width(Length::UpTo(count * (WINDOW + BETWEEN) - BETWEEN))
        };
        (count > 0.0).then(|| list.name(tr!("Windows")).role(Role::Group))
    }

    fn title(&self) -> Option<View> {
        let windows = self.windows();
        if self.state.desktop.is_stacked(self.monitor) {
            return windows;
        }
        match (windows, self.shown_title()) {
            (Some(windows), Some(title)) => Some(self.line(vec![windows, title], 8.0)),
            (windows, title) => windows.or(title),
        }
    }

    fn shown_title(&self) -> Option<View> {
        let state = self.state;
        let (words, class) = state.desktop.title(self.monitor)?;
        let sign = image(of_window(state, class, SMALL_ICON), SMALL_ICON, &self.look);
        let words: String = words.chars().take(160).collect();
        if self.is_upright {
            return Some(self.sized(centred(sign), SLOT).tip(words));
        }
        let label = text(words.clone(), state.config.bar.text_size, self.look.muted)
            .weight(500)
            .at_most(320.0);
        Some(
            self.across(row([sign, label]).gap(8.0))
                .edges(0.0, 8.0, 0.0, 6.0)
                .tip(words),
        )
    }

    fn workspaces(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let config = &state.config.workspaces;
        let slots = state.desktop.slots(self.monitor, config);
        let (mark, on_mark) = if self.is_focused {
            (look.glow(), look.on_accent)
        } else {
            (look.muted.fade(0.28).into(), look.text)
        };
        let pills = slots.into_iter().map(|slot| {
            let ink = if slot.is_active {
                on_mark
            } else if slot.is_urgent {
                look.background
            } else if slot.is_used {
                look.text
            } else {
                look.muted.fade(0.55)
            };
            let words = match config.labels {
                Labels::Name => slot.name.clone(),
                Labels::Place => slot.place.to_string(),
                Labels::Dots => String::new(),
                Labels::Apps => slot.name.clone(),
            };
            let shows_app = config.labels == Labels::Apps && slot.is_used;
            let inside = if config.labels == Labels::Dots {
                dot(ink, 6.0)
            } else if shows_app {
                image(of_window(state, &slot.class, SMALL_ICON), SMALL_ICON, look)
            } else {
                text(words, state.config.bar.text_size, ink)
                    .weight(700)
                    .align(Align::Middle)
            };
            let mut layers = Vec::new();
            if slot.is_active {
                let here = space()
                    .width(Length::Fill(1.0))
                    .height(Length::Fill(1.0))
                    .radius(10.0)
                    .fill(mark);
                layers.push(if config.all_screens {
                    here
                } else {
                    here.glides("workspace")
                });
            }
            let is_long = slot.name.chars().count() > 2 && config.labels == Labels::Name;
            let is_long = is_long && !self.is_upright;
            let inside = inside.place(Align::Middle, Align::Middle);
            layers.push(if is_long {
                row([inside]).pad(0.0, 10.0)
            } else {
                inside
            });
            let pill = stack(layers).radius(10.0);
            let pill = if is_long {
                self.across(pill)
            } else {
                self.sized(pill, SLOT)
            };
            let pill = if slot.is_urgent && !slot.is_active {
                pill.fill(look.danger)
            } else if slot.is_active {
                pill
            } else {
                pill.hover(look.raised)
            };
            choice(pill, slot.is_active)
                .on(Message::Workspace(slot.id))
                .name(workspace_name(&slot))
                .about(workspace_state(&slot))
                .key(format!("workspace {}", slot.id))
        });
        self.line(pills.collect(), 2.0)
            .on_wheel(
                Message::NextWorkspace(self.monitor.to_owned(), -1),
                Message::NextWorkspace(self.monitor.to_owned(), 1),
            )
            .name(tr!("Workspaces"))
            .role(Role::RadioGroup)
    }

    fn tiling(&self) -> Option<View> {
        let workspace = self.state.desktop.workspace_on(self.monitor)?;
        let (sign, words) = tiling::style(tiling::name(workspace))?;
        let next = |step| Message::NextLayout(self.monitor.to_owned(), step);
        Some(
            self.button(sign, self.look.text)
                .on(Message::Toggle(Panel::Tiling))
                .on_right(Message::NextMode(self.monitor.to_owned()))
                .on_wheel(next(-1), next(1))
                .tip(words)
                .name(tr!("Tiling style"))
                .about(words)
                .opened(self.state.is_open(Panel::Tiling)),
        )
    }

    fn privacy(&self) -> Option<View> {
        let (state, look) = (self.state, &self.look);
        let mut parts = Vec::new();
        if !state.sound.recorders.is_empty() {
            let is_off = state.sound.microphone().is_none_or(|one| one.is_muted);
            let (sign, ink) = if is_off {
                (Icon::MicOff, look.muted)
            } else {
                (Icon::Mic, look.warning)
            };
            let programs = state.sound.recorders.join(", ");
            let tip = if is_off {
                tr!("The microphone is off and used by {}", programs)
            } else {
                tr!("The microphone is used by {}", programs)
            };
            parts.push(
                self.button(sign, ink)
                    .on(Message::InputMute)
                    .tip(tip)
                    .name(tr!("Microphone in use"))
                    .toggled(!is_off),
            );
        }
        if !state.cameras.is_empty() {
            let programs = state.cameras.join(", ");
            let part = self.button(Icon::Webcam, look.warning);
            parts.push(part.tip(tr!("The camera is used by {}", programs)));
        }
        if state.desktop.casts > 0 {
            let part = self.button(Icon::ScreenShare, look.warning);
            parts.push(part.tip(tr!("The screen is shared")));
        }
        (!parts.is_empty()).then(|| self.line(parts, 0.0))
    }

    fn media(&self) -> Option<View> {
        let (state, look) = (self.state, &self.look);
        let player = state.players.first()?;
        let words = if player.artist.is_empty() {
            player.title.clone()
        } else {
            format!("{}  ·  {}", player.title, player.artist)
        };
        if words.is_empty() {
            return None;
        }
        let art = state.art.as_ref().and_then(|(_, art)| art.clone());
        let cover = match art {
            Some(art) => picture(art, COVER, COVER).radius(7.0),
            None => centred(icon(Icon::Music, 13.0, look.accent))
                .width(Length::Px(COVER))
                .height(Length::Px(COVER))
                .radius(7.0)
                .fill(look.well()),
        };
        let order = |order| Message::Order(Order::Media(player.name.clone(), order));
        let bars = wave(15.0, 13.0, look.accent, player.is_playing);
        let part = if self.is_upright {
            self.sized(centred(cover), SLOT)
        } else {
            let is_wide = state
                .desktop
                .monitor(self.monitor)
                .is_none_or(|monitor| monitor.room() > 2200.0);
            let most = if is_wide { 190.0 } else { 110.0 };
            let label = self.label(words.clone(), look.text).width(Length::Px(most));
            self.across(row([cover, label, bars]).gap(9.0))
                .edges(0.0, 9.0, 0.0, 4.0)
        };
        Some(
            part.radius(10.0)
                .hover(look.raised)
                .on(Message::Toggle(Panel::Media))
                .on_middle(order(media::Order::PlayPause))
                .on_wheel(order(media::Order::Previous), order(media::Order::Next))
                .tip(words)
                .name(tr!("Media"))
                .opened(state.is_open(Panel::Media)),
        )
    }

    fn activity(&self) -> Option<View> {
        let (state, look) = (self.state, &self.look);
        let mut parts = Vec::new();
        let words = |seconds: i64, ink: Colour| {
            let room = if seconds >= 3600 { "0:00:00" } else { "00:00" };
            self.label(timers::clock(seconds), ink).room_for([room])
        };
        if let Some(since) = state.recording {
            let mut inside = vec![dot(RECORDING, 9.0)];
            if !self.is_upright {
                inside.push(words((state.now - since).max(0), look.text));
            }
            let part = self.across(self.padded(self.line(inside, 8.0), 9.0));
            parts.push(
                part.radius(10.0)
                    .hover(look.raised)
                    .on(Message::StopRecording)
                    .tip(tr!("The screen is recorded. A click stops it"))
                    .name(tr!("Stop the recording")),
            );
        }
        if let Some(timer) = state.timers.all.first() {
            let ring = self.gauge(Icon::Timer, timer.part(state.now), look.accent);
            let mut inside = vec![ring];
            if !self.is_upright {
                inside.push(words(timer.left(state.now), look.text));
            }
            let end = Time::at(timer.end).format("%H:%M");
            let name = if timer.title.is_empty() {
                tr!("Timer")
            } else {
                &timer.title
            };
            let part = self.across(self.padded(self.line(inside, 7.0), 6.0));
            parts.push(
                part.radius(10.0)
                    .hover(look.raised)
                    .on(Message::ShowTimers)
                    .tip(tr!("{}, until {}", name, end))
                    .name(tr!("Timer")),
            );
        }
        if let Some(event) = state.soon.first() {
            let minutes = (event.start - state.now + 59) / 60;
            let when = if minutes > 0 {
                tr!("{} min", minutes)
            } else {
                tr!("now").into()
            };
            let mut inside = vec![icon(Icon::CalendarDays, 15.0, look.accent)];
            if !self.is_upright {
                inside.push(self.label(event.title.clone(), look.text).at_most(150.0));
                inside.push(
                    self.label(&when, look.muted)
                        .room_for([tr!("{} min", "00").as_str(), tr!("now")]),
                );
            }
            let from = Time::at(event.start).format("%H:%M");
            let part = self.across(self.padded(self.line(inside, 8.0), 9.0));
            parts.push(
                part.radius(10.0)
                    .hover(look.raised)
                    .on(Message::ShowTimers)
                    .tip(format!("{}, {from}\n{}", event.title, event.place)),
            );
        }
        (!parts.is_empty()).then(|| self.line(parts, 2.0))
    }

    fn sound(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let speaker = state.sound.speaker();
        let microphone = state.sound.microphone();
        let is_quiet = speaker.is_none_or(|device| device.is_muted);
        let ink = if is_quiet { look.muted } else { look.text };
        let mut parts = vec![icon(volume_icon(speaker), 16.0, ink)];
        if !self.is_upright {
            parts.push(match speaker {
                Some(device) => self.percent(device.volume, ink),
                None => self.label("", ink).room_for(["100%"]),
            });
        }
        let output = self
            .across(self.padded(self.line(parts, 6.0), 7.0))
            .radius(10.0)
            .hover(look.raised)
            .on(Message::Control(Some(Section::Outputs)))
            .on_right(Message::OutputMute)
            .on_middle(super::mixer::opener(state))
            .on_wheel(Message::OutputStep(1), Message::OutputStep(-1))
            .tip(
                speaker.map_or(tr!("There is no sound output").into(), |device| {
                    device.title.clone()
                }),
            )
            .name(device_words(tr!("Volume"), speaker));
        let is_off = microphone.is_none_or(|device| device.is_muted);
        let (sign, ink) = if is_off {
            (Icon::MicOff, look.danger)
        } else {
            (Icon::Mic, look.text)
        };
        let input = self
            .button(sign, ink)
            .on(Message::InputMute)
            .on_wheel(Message::InputStep(1), Message::InputStep(-1))
            .tip(
                microphone.map_or(tr!("There is no microphone").into(), |device| {
                    device.title.clone()
                }),
            )
            .name(device_words(tr!("Microphone"), microphone));
        self.line(vec![output, input], 0.0)
    }

    fn connections(&self) -> Option<View> {
        let state = self.state;
        let (network, bluetooth) = (&state.network, &state.bluetooth);
        let mut parts = Vec::new();
        if network.is_there {
            let (sign, ink, tip) = network_state(state, &self.look);
            let sign = guarded(state, &self.look, icon(sign, SIGN, ink), |ink| ink);
            let part = self.part(sign, SLOT).tip(tip).name(tr!("Network"));
            parts.push(if network.has_wifi {
                part.on(Message::Control(Some(Section::Wifi)))
                    .on_right(Message::Order(Order::Network(network::Order::Wifi(
                        !network.wifi_is_on,
                    ))))
            } else {
                part.on(Message::Control(Some(Section::Vpn)))
            });
        }
        if bluetooth.is_there {
            let (sign, ink, tip) = bluetooth_state(state, &self.look);
            parts.push(
                self.button(sign, ink)
                    .on(Message::Control(Some(Section::Bluetooth)))
                    .on_right(Message::Order(Order::Bluetooth(bluetooth::Order::Power(
                        !bluetooth.is_on,
                    ))))
                    .tip(tip)
                    .name("Bluetooth"),
            );
        }
        (!parts.is_empty()).then(|| self.line(parts, 0.0))
    }

    fn battery(&self) -> Option<View> {
        let state = self.state;
        let battery = state.battery.as_ref()?;
        let ink = battery_ink(&self.look, battery);
        let mut parts = vec![icon(battery_icon(battery), 17.0, ink)];
        if !self.is_upright {
            parts.push(self.percent(battery.part, ink));
        }
        Some(
            self.across(self.padded(self.line(parts, 6.0), 7.0))
                .radius(10.0)
                .hover(self.look.raised)
                .on(Message::Control(None))
                .tip(battery_words(battery))
                .name(tr!("Battery, {}%", (battery.part * 100.0).round())),
        )
    }

    fn devices(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let levels = state.devices.iter();
        let lowest = levels
            .filter_map(|device| Some((device, device.part?)))
            .min_by(|one, other| one.1.total_cmp(&other.1));
        let Some((lowest, level)) = lowest else {
            return self
                .button(Icon::Mouse, look.muted.fade(0.5))
                .tip(tr!("No device tells its battery level"));
        };
        let config = &state.config.batteries;
        let part = |percent: u32| percent as f32 / 100.0;
        let ink = if level <= part(config.critical) {
            look.danger
        } else if level <= part(config.low) {
            look.warning
        } else {
            look.accent
        };
        let tips: Vec<String> = state.devices.iter().map(charge_words).collect();
        self.part(
            self.gauge(super::device_icon(lowest.kind), level, ink),
            SLOT,
        )
        .on(Message::Control(None))
        .tip(tips.join("\n"))
        .name(tr!("Batteries of devices"))
    }

    fn quick(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let is_open = state.is_open(Panel::Control);
        let on_glow = |ink: Colour| if is_open { look.on_accent } else { ink };
        let mut signs = Vec::new();
        let mut tips = Vec::new();
        if state.network.is_there {
            let (sign, ink, tip) = network_state(state, &self.look);
            signs.push(guarded(
                state,
                &self.look,
                icon(sign, SIGN, on_glow(ink)),
                on_glow,
            ));
            tips.push(tip);
        }
        if state.bluetooth.is_there {
            let (sign, ink, tip) = bluetooth_state(state, &self.look);
            signs.push(icon(sign, 16.0, on_glow(ink)));
            tips.push(tip);
        }
        let speaker = state.sound.speaker();
        let is_quiet = speaker.is_none_or(|device| device.is_muted);
        let ink = on_glow(if is_quiet { look.muted } else { look.text });
        let volume = icon(volume_icon(speaker), 16.0, ink);
        signs.push(if self.is_upright {
            volume
        } else {
            let words = match speaker {
                Some(device) => self.percent(device.volume, ink),
                None => self.label("", ink).room_for(["100%"]),
            };
            row([volume, words]).gap(5.0)
        });
        tips.push(
            speaker.map_or(tr!("There is no sound output").into(), |device| {
                let percent = (device.volume * 100.0).round();
                if device.is_muted {
                    tr!("{}, {}%, muted", device.title, percent)
                } else {
                    format!("{}, {percent}%", device.title)
                }
            }),
        );
        if let Some(battery) = &state.battery {
            let ink = on_glow(battery_ink(&self.look, battery));
            signs.push(icon(battery_icon(battery), 17.0, ink));
            let percent = (battery.part * 100.0).round();
            tips.push(tr!("Battery: {}%, {}", percent, battery_words(battery)));
        }
        tips.extend(state.devices.iter().map(charge_words));
        signs.push(icon(Icon::SlidersHorizontal, 15.0, on_glow(look.accent)));
        let part = self
            .across(self.padded(self.line(signs, 10.0), 10.0))
            .radius(10.0)
            .on(Message::Toggle(Panel::Control))
            .on_right(Message::Start(state.config.programs.settings.clone()))
            .on_middle(Message::OutputMute)
            .on_wheel(Message::OutputStep(1), Message::OutputStep(-1))
            .tip(tips.join("\n"))
            .name(tr!("Quick settings"))
            .opened(is_open);
        if is_open {
            part.fill(look.glow())
        } else {
            part.fill(look.accent.fade(0.16))
                .hover(look.accent.fade(0.3))
        }
    }

    fn profile(&self) -> Option<View> {
        let active = &self.state.profiles.active;
        (!active.is_empty()).then(|| {
            self.button(profile_icon(active), self.look.text)
                .on(Message::Profile)
                .tip(tr!("Power profile: {}", profile_name(active)))
                .name(tr!("Power profile"))
        })
    }

    fn focus(&self) -> View {
        let look = &self.look;
        let (sign, ink, tip) = if self.state.desktop.click_to_focus {
            (Icon::Focus, look.accent, tr!("A click focuses windows"))
        } else {
            (
                Icon::MousePointer2,
                look.text,
                tr!("Windows under the pointer have the focus"),
            )
        };
        self.button(sign, ink)
            .on(Message::ClickToFocus)
            .tip(tip)
            .name(tr!("Click to focus"))
            .toggled(self.state.desktop.click_to_focus)
    }

    fn theme(&self) -> View {
        let (sign, tip) = match self.state.appearance {
            Appearance::Dark => (Icon::Moon, tr!("Dark. A click changes to light")),
            Appearance::Light => (Icon::Sun, tr!("Light. A click changes to dark")),
        };
        self.button(sign, self.look.text)
            .on(Message::Appearance)
            .on_right(Message::Toggle(Panel::Papers))
            .tip(tip)
            .name(tr!("Dark colours"))
            .toggled(self.state.appearance == Appearance::Dark)
    }

    fn tray(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let is_empty = state.tray.is_empty();
        let sign = match (state.tray_is_open, self.is_upright) {
            (true, false) => Icon::ChevronRight,
            (false, false) => Icon::ChevronLeft,
            (true, true) => Icon::ChevronDown,
            (false, true) => Icon::ChevronUp,
        };
        let ink = look.muted.fade(if is_empty { 0.4 } else { 1.0 });
        let mut layers = vec![icon(sign, 13.0, ink).place(Align::Middle, Align::Middle)];
        if !state.tray_is_open && state.tray.iter().any(|item| item.needs_attention) {
            layers.push(dot(look.accent, 6.0).place(Align::End, Align::Start));
        }
        let arrow = self.sized(stack(layers), 18.0).radius(8.0);
        let mut parts = vec![if is_empty {
            arrow.tip(tr!("There are no tray icons"))
        } else {
            arrow
                .hover(look.raised)
                .on(Message::TrayOpen)
                .name(tr!("Tray icons"))
                .opened(state.tray_is_open)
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
            let part = self
                .part(image(picture, SMALL_ICON, look), 28.0)
                .on(order(Tray::Click(address(), 0, 0)))
                .on_middle(order(Tray::MiddleClick(address(), 0, 0)))
                .on_right(order(Tray::OpenMenu(address(), 0, 0)))
                .on_wheel(
                    order(Tray::Scroll(address(), -120)),
                    order(Tray::Scroll(address(), 120)),
                )
                .tip(item.title.clone())
                .name(tray_name(item))
                .key(format!("tray {}", item.address))
                .appears(format!("tray {}", item.address));
            parts.push(if item.needs_attention {
                part.fill(look.accent.fade(0.25))
            } else {
                part
            });
        }
        self.line(parts, 0.0)
    }

    fn clock(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let now = Time::at(state.now);
        let inside = if self.is_upright {
            let big = |format: &str| {
                text(now.format(format), 16.0, look.text)
                    .weight(700)
                    .align(Align::Middle)
                    .width(Length::Px(self.room))
            };
            let day = text(now.format("%d %b"), 9.5, look.muted)
                .align(Align::Middle)
                .width(Length::Px(self.room));
            column([big("%H"), big("%M"), day]).pad(5.0, 0.0)
        } else {
            let format = if state.other_clock {
                &state.config.clock.other_format
            } else {
                &state.config.clock.format
            };
            let words = self
                .label(now.format(format), look.text)
                .weight(700)
                .align(Align::Middle)
                .room_for(&state.clock_samples);
            self.across(row([words])).pad(0.0, 12.0)
        };
        inside
            .radius(10.0)
            .hover(look.raised)
            .on(Message::Toggle(Panel::Calendar))
            .on_right(Message::ClockFormat)
            .name(now.format(tr!("%H:%M, %A, %d %B")))
            .opened(state.is_open(Panel::Calendar))
    }

    fn notifications(&self) -> View {
        let (state, look) = (self.state, &self.look);
        let count = state.notes.history.len();
        let is_critical = state
            .notes
            .history
            .iter()
            .any(|note| note.urgency == Urgency::Critical);
        let why_quiet = state.why_quiet();
        let (sign, ink) = if why_quiet.is_some() {
            (Icon::BellOff, look.muted)
        } else if count > 0 {
            let ink = if is_critical {
                look.danger
            } else {
                look.accent
            };
            (Icon::Bell, ink)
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
                    .edges(1.0, 1.0, 0.0, 0.0)
                    .place(Align::End, Align::Start),
            );
        }
        let words = match count {
            0 => tr!("There are no notifications").into(),
            1 => tr!("1 notification").into(),
            _ => tr!("{} notifications", count),
        };
        self.sized(stack(layers), 36.0)
            .radius(10.0)
            .hover(look.raised)
            .on(Message::Toggle(Panel::Notes))
            .on_right(Message::Quiet)
            .tip(why_quiet.map_or(words.clone(), |why| format!("{words}\n{why}")))
            .name(tr!("Notifications"))
            .opened(state.is_open(Panel::Notes))
    }

    fn apps(&self) -> Option<View> {
        let (state, look) = (self.state, &self.look);
        let pinned = &state.config.apps.pinned;
        let parts = pinned.iter().map(|id| {
            let (name, sign) = state.pinned.get(id).map_or_else(
                || (id.clone(), id.clone()),
                |app| (app.name.clone(), app.icon.clone()),
            );
            self.part(image(named(state, &sign, 20.0), 20.0, look), SLOT)
                .on(Message::StartApp(id.clone()))
                .tip(name)
        });
        (!pinned.is_empty()).then(|| self.line(parts.collect(), 1.0))
    }

    fn command(&self, name: &str) -> Option<View> {
        let state = self.state;
        let command = state.config.commands.get(name)?;
        let nothing = Output::default();
        let output = state.outputs.get(name).unwrap_or(&nothing);
        let is_empty = command.is_empty(output);
        if is_empty && command.longest.is_none() {
            return None;
        }
        let look = &self.look;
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
        let sign = command.sign(output);
        let has_sign = sign.is_some();
        if let Some(sign) = sign {
            let sign = match Icon::named(sign) {
                Some(sign) => match output.part {
                    Some(part) => self.gauge(sign, part, ink),
                    None => icon(sign, 16.0, ink),
                },
                None => match named(state, sign, SMALL_ICON) {
                    Some(found) => image(Some(found), SMALL_ICON, look),
                    None => self.label(sign.to_owned(), ink),
                },
            };
            parts.push(if command.longest.is_some() || command.icons.is_some() {
                centred(sign)
                    .width(Length::Px(GAUGE))
                    .height(Length::Px(GAUGE))
            } else {
                sign
            });
        }
        let words = command.words(name, output);
        let called = format!("{name} {}", words.trim());
        let has_words = !words.is_empty() || command.longest.is_some();
        if has_words && !(self.is_upright && has_sign) {
            let words = self.label(words, ink).at_most(260.0);
            parts.push(words.room_for(&command.longest));
        }
        let mut part = self
            .across(self.padded(self.line(parts, 6.0), 7.0))
            .radius(10.0)
            .hover(look.raised)
            .tip(command.tip(output))
            .name(called.trim_end());
        let does = |press| {
            let is_used = command.on(press).is_some();
            is_used.then(|| Message::Press(name.to_owned(), press))
        };
        if let Some(click) = does(Press::Click) {
            part = part.on(click);
        }
        if let Some(click) = does(Press::Right) {
            part = part.on_right(click);
        }
        if let Some(click) = does(Press::Middle) {
            part = part.on_middle(click);
        }
        let (up, down) = (does(Press::Up), does(Press::Down));
        if up.is_some() || down.is_some() {
            let or_nothing = |wheel: Option<Message>| wheel.unwrap_or(Message::Nothing);
            part = part.on_wheel(or_nothing(up), or_nothing(down));
        }
        Some(part)
    }

    fn module(&self, name: &str) -> Option<View> {
        let look = &self.look;
        Some(match name {
            "launcher" => self.launcher(),
            "apps" => self.apps()?,
            "system" => self.system(),
            "title" => self.title()?,
            "workspaces" => self.workspaces(),
            "tiling" => self.tiling()?,
            "privacy" => self.privacy()?,
            "media" => self.media()?,
            "focus" => self.focus(),
            "theme" => self.theme(),
            "profile" => self.profile()?,
            "sound" => self.sound(),
            "connections" => self.connections()?,
            "battery" => self.battery()?,
            "devices" => self.devices(),
            "quick" => self.quick(),
            "activity" => self.activity()?,
            "tray" => self.tray(),
            "clock" => self.clock(),
            "notifications" => self.notifications(),
            "power" => self
                .button(Icon::Power, look.text)
                .on(Message::Toggle(Panel::Power))
                .name(tr!("Power"))
                .opened(self.state.is_open(Panel::Power)),
            _ => self.command(name)?,
        })
    }

    fn island(&self, name: &str, parts: Vec<View>) -> View {
        let bar = &self.state.config.bar;
        let inside = self.line(parts, 4.0);
        let island = if bar.style != Style::Solid {
            self.dress.on(inside.pad(PAD, PAD))
        } else {
            inside
        };
        if ALONE.contains(&name) && name != "clock" {
            island.appears(name)
        } else if name == "clock" {
            island.pivot().glides(name)
        } else {
            island.glides(name)
        }
    }

    fn islands(&self, names: &[&str]) -> View {
        let mut islands = Vec::new();
        let mut open: Option<(&str, Vec<View>)> = None;
        let mut was_alone = true;
        let style = self.state.config.bar.style;
        for name in names {
            let Some(part) = self.module(name) else {
                continue;
            };
            let is_alone = ALONE.contains(name);
            let is_new = match style {
                Style::Groups => false,
                Style::Parts => true,
                _ => is_alone || was_alone || FIRST.contains(name),
            };
            if is_new && let Some((first, parts)) = open.take() {
                islands.push(self.island(first, parts));
            }
            open.get_or_insert_with(|| (name, Vec::new())).1.push(part);
            was_alone = is_alone;
        }
        if let Some((first, parts)) = open {
            islands.push(self.island(first, parts));
        }
        self.line(islands, 6.0)
    }
}

fn guarded(state: &State, look: &Look, sign: View, ink: impl Fn(Colour) -> Colour) -> View {
    let mut layers = vec![sign.place(Align::Middle, Align::Middle)];
    let mut links = vpn::active(&state.network.vpns).peekable();
    if links.peek().is_some() {
        let is_on = links.any(|vpn| vpn.link == Link::On);
        let colour = ink(if is_on { look.accent } else { look.muted });
        let shield = stack([
            icon(Icon::Shield, SHIELD, colour).place(Align::Middle, Align::Middle),
            space()
                .width(Length::Px(SHIELD * 0.6))
                .height(Length::Px(SHIELD * 0.6))
                .radius(2.0)
                .fill(colour)
                .place(Align::Middle, Align::Middle),
        ]);
        let corner = SIGN + 3.0;
        layers.push(
            stack([shield
                .width(Length::Px(SHIELD))
                .height(Length::Px(SHIELD))
                .place(Align::End, Align::End)])
            .width(Length::Px(corner))
            .height(Length::Px(corner)),
        );
    }
    stack(layers)
        .width(Length::Px(SIGN))
        .height(Length::Px(SIGN))
}

fn network_state(state: &State, look: &Look) -> (Icon, Colour, String) {
    let (sign, ink, mut tip) = link_state(state, look);
    for vpn in vpn::active(&state.network.vpns) {
        let line = if vpn.link == Link::On {
            format!("\nVPN: {}", vpn.name)
        } else {
            format!("\nVPN: {}, {}", vpn.name, tr!("connecting"))
        };
        tip.push_str(&line);
    }
    (sign, ink, tip)
}

fn link_state(state: &State, look: &Look) -> (Icon, Colour, String) {
    let network = &state.network;
    if let Some(wired) = &network.wired {
        let tip = tr!("{} is connected", wired);
        (Icon::EthernetPort, look.text, tip)
    } else if let Some(point) = &network.wifi {
        let tip = format!("{}, {}%", point.name, point.strength);
        (wifi_icon(point.strength), look.text, tip)
    } else if network.is_connecting {
        (Icon::WifiLow, look.muted, tr!("Connecting").into())
    } else {
        (Icon::WifiOff, look.muted, tr!("Not connected").into())
    }
}

fn bluetooth_state(state: &State, look: &Look) -> (Icon, Colour, String) {
    let bluetooth = &state.bluetooth;
    let names: Vec<String> = bluetooth
        .connected()
        .map(|device| match device.battery {
            Some(battery) => format!("{}, {battery}%", device.name),
            None => device.name.clone(),
        })
        .collect();
    if !bluetooth.is_on {
        (
            Icon::BluetoothOff,
            look.muted,
            tr!("Bluetooth is off").into(),
        )
    } else if names.is_empty() {
        let tip = tr!("No Bluetooth device is connected").into();
        (Icon::Bluetooth, look.text, tip)
    } else {
        (Icon::BluetoothConnected, look.accent, names.join("\n"))
    }
}

pub fn charge_words(device: &crate::services::power::Charge) -> String {
    let Some(part) = device.part else {
        return format!("{}: {}", device.name, tr!("Charging"));
    };
    let percent = (part * 100.0).round();
    if device.is_charging {
        tr!("{}: {}%, charging", device.name, percent)
    } else {
        format!("{}: {percent}%", device.name)
    }
}

fn battery_ink(look: &Look, battery: &Battery) -> Colour {
    if battery.is_charging {
        look.success
    } else if battery.part <= 0.15 {
        look.danger
    } else if battery.part <= 0.3 {
        look.warning
    } else {
        look.text
    }
}

pub fn wifi_icon(strength: u8) -> Icon {
    match strength {
        0..=20 => Icon::WifiZero,
        21..=45 => Icon::WifiLow,
        46..=70 => Icon::WifiHigh,
        _ => Icon::Wifi,
    }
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
        tr!("Full").into()
    } else if battery.seconds <= 0 {
        if battery.is_charging {
            tr!("Charging").into()
        } else {
            tr!("On battery").into()
        }
    } else if battery.is_charging {
        tr!("Full in {}", time)
    } else {
        tr!("{} left", time)
    }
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
    let name: String = letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    });
    lang::known(&name).map_or(name, str::to_owned)
}

pub fn bar(state: &State, monitor: &str) -> View {
    let config = &state.config.bar;
    let strip = Strip::new(state, monitor);
    let mut known: Vec<&str> = Vec::new();
    let mut lists = [&config.centre, &config.left, &config.right].map(|names| {
        let names: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| config.shows(name, monitor) && !known.contains(name))
            .collect();
        known.extend(&names);
        strip.islands(&names)
    });
    let [centre, first, last] = &mut lists;
    let take = |view: &mut View| std::mem::replace(view, space());
    let parts = [take(first), take(centre), take(last)];
    let is_solid = config.style == Style::Solid;
    let apart = if is_solid { 0.0 } else { APART };
    let [first, centre, last] = parts;
    let whole = if strip.is_upright {
        thirds_down(first, centre, last)
    } else {
        thirds(first, centre, last)
    };
    let (top, right, bottom, left) = match config.place {
        Edge::Top => (apart, SIDE, 0.0, SIDE),
        Edge::Bottom => (0.0, SIDE, apart, SIDE),
        Edge::Left => (SIDE, 0.0, SIDE, apart),
        Edge::Right => (SIDE, apart, SIDE, 0.0),
    };
    let whole = whole.gap(12.0).edges(top, right, bottom, left);
    let whole = if is_solid {
        surface(whole, &strip.dress, config.place)
    } else {
        whole
    };
    beside_glow(whole, strip.dress.spill(), config)
}

fn surface(inside: View, dress: &Dress, place: Edge) -> View {
    let whole = inside
        .fill(dress.fill())
        .glow(dress.halo(), dress.glow)
        .pane(dress.blur);
    if dress.border <= 0.0 {
        return whole;
    }
    let line = space().fill(dress.line);
    let line = if place.is_upright() {
        line.width(Length::Px(dress.border))
            .height(Length::Fill(1.0))
    } else {
        line.wide().height(Length::Px(dress.border))
    };
    let (across, up) = match place {
        Edge::Top => (Align::Start, Align::End),
        Edge::Left => (Align::End, Align::Start),
        Edge::Bottom | Edge::Right => (Align::Start, Align::Start),
    };
    stack([whole, line.place(across, up)])
}

fn beside_glow(whole: View, spill: f32, config: &Bar) -> View {
    if spill <= 0.0 {
        return whole;
    }
    let thick = Length::Px(config.thickness() as f32);
    let spill = Length::Px(spill);
    if config.place.is_upright() {
        let whole = whole.width(thick).height(Length::Fill(1.0));
        let beside = space().width(spill);
        row(match config.place {
            Edge::Left => [whole, beside],
            _ => [beside, whole],
        })
    } else {
        let whole = whole.height(thick).width(Length::Fill(1.0));
        let beside = space().height(spill);
        column(match config.place {
            Edge::Top => [whole, beside],
            _ => [beside, whole],
        })
    }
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

    #[test]
    fn a_glowing_bar_is_as_long_as_the_screen() {
        for style in ["solid", "groups", "islands", "parts"] {
            for (place, (x, y)) in [
                ("top", (595, 2)),
                ("bottom", (595, 48)),
                ("left", (2, 595)),
                ("right", (48, 595)),
            ] {
                let text = format!(
                    "[bar]\nplace = \"{place}\"\nstyle = \"{style}\"\nheight = 40\nwidth = 40\n[bar.look]\npreset = \"neon\"\n"
                );
                let config = Config::read(&text).unwrap();
                let (orders, _) = tokio::sync::mpsc::unbounded_channel();
                let state = State::bare(config, Look::default(), orders);
                let is_upright = ["left", "right"].contains(&place);
                let (wide, high): (u32, u32) = if is_upright { (50, 600) } else { (600, 50) };
                let mut pixels = vec![0; (wide * high * 4) as usize];
                let mut board = Board::default();
                board.show(bar(&state, "A"));
                let mut canvas = Canvas::new(&mut pixels, wide, high, 1.0).unwrap();
                let size = Size::new(wide as f32, high as f32);
                let mut fonts = Fonts::new("sans-serif");
                board.draw(&mut canvas, size, &mut fonts, Look::default().text);
                let at = ((y * wide + x) * 4 + 3) as usize;
                assert_eq!(pixels[at] > 150, style == "solid", "{style} {place}");
            }
        }
    }

    fn device() -> Device {
        Device {
            volume: 0.07,
            ..Device::default()
        }
    }

    const PAD_COMMAND: &str =
        "[commands.pad]\nrun = \"a\"\nicon = \"gamepad-2\"\nclick = \"b\"\nlongest = \"100%\"\n";
    const MODERN: &str = "[bar]\nright = [\"privacy\", \"tray\", \"system\", \"pad\", \"devices\", \"quick\", \"notifications\", \"power\"]\n";
    const UPRIGHT: &str = "[bar]\nplace = \"left\"\nright = [\"privacy\", \"tray\", \"system\", \"pad\", \"quick\", \"notifications\"]\n";
    const PARTED: &str = "[bar]\nstyle = \"solid\"\ncentre = [\"workspaces\", \"tiling\"]\nleft = [\"launcher\", \"system\"]\nright = [\"media\", \"tray\", \"focus\", \"theme\", \"profile\", \"sound\", \"pad\", \"battery\", \"clock\", \"notifications\"]\n[system]\nnumbers = true\n";

    fn state(text: &str) -> State {
        let text = format!("{text}{PAD_COMMAND}");
        let (orders, _) = tokio::sync::mpsc::unbounded_channel();
        let mut state = State::bare(Config::read(&text).unwrap(), Look::default(), orders);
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
                mode: "tiled".into(),
                layout: "split".into(),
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
        let is_upright = state.config.bar.place.is_upright();
        let size = if is_upright {
            Size::new(52.0, 1440.0)
        } else {
            Size::new(2560.0, 42.0)
        };
        let mut data = vec![0; size.width as usize * size.height as usize * 4];
        let (width, height) = (size.width as u32, size.height as u32);
        let mut canvas = Canvas::new(&mut data, width, height, 1.0).unwrap();
        let mut board = Board::default();
        board.show(bar(state, "A"));
        board.draw(&mut canvas, size, fonts, state.look.text);
        let parts = [
            Message::Toggle(Panel::Launcher),
            Message::Toggle(Panel::System),
            Message::Workspace(1),
            Message::Workspace(2),
            Message::Workspace(3),
            Message::Toggle(Panel::Tiling),
            Message::ClickToFocus,
            Message::Appearance,
            Message::Profile,
            Message::Toggle(Panel::Control),
            Message::Control(Some(Section::Outputs)),
            Message::Control(None),
            Message::InputMute,
            Message::Press("pad".into(), Press::Click),
            Message::Toggle(Panel::Calendar),
            Message::Toggle(Panel::Notes),
            Message::Toggle(Panel::Power),
        ];
        let places: Vec<(String, Rect)> = parts
            .into_iter()
            .filter_map(|message| Some((format!("{message:?}"), board.place_of(&message)?)))
            .collect();
        assert!(places.len() >= 8, "{places:?}");
        places
    }

    #[test]
    fn the_clock_is_in_the_middle_of_the_monitor() {
        let mut fonts = Fonts::new("sans-serif");
        for (text, middle) in [(MODERN, 1280.0), (UPRIGHT, 720.0)] {
            let mut state = state(text);
            state.players = vec![Player {
                title: "Song".into(),
                ..Player::default()
            }];
            let places = places(&state, &mut fonts);
            let name = format!("{:?}", Message::Toggle(Panel::Calendar));
            let clock = places.iter().find(|(known, _)| *known == name).unwrap().1;
            let at = if text == UPRIGHT {
                clock.y + clock.height / 2.0
            } else {
                clock.x + clock.width / 2.0
            };
            assert!((at - middle).abs() <= 1.0, "{clock:?}");
        }
    }

    #[test]
    fn the_style_decides_which_parts_share_a_ground() {
        let fonts = &mut Fonts::new("sans-serif");
        let mut grounds = |style: &str| {
            let text = format!(
                "[bar]\nstyle = \"{style}\"\nleft = [\"launcher\", \"workspaces\"]\ncentre = [\"clock\"]\nright = [\"theme\", \"quick\", \"power\"]\n"
            );
            let state = state(&text);
            let mut board = Board::default();
            board.show(bar(&state, "A"));
            let mut data = vec![0; 2560 * 42 * 4];
            let mut canvas = Canvas::new(&mut data, 2560, 42, 1.0).unwrap();
            let size = Size::new(2560.0, 42.0);
            board.draw(&mut canvas, size, fonts, state.look.text);
            let mut places: Vec<Rect> = board.glass().map(|(place, _)| place).collect();
            places.sort_by(|one, other| one.x.total_cmp(&other.x));
            let ends = places.windows(2);
            ends.for_each(|two| assert!(two[0].x + two[0].width < two[1].x, "{style}: {two:?}"));
            places.len()
        };
        assert_eq!(["groups", "parts"].map(&mut grounds), [3, 6]);
        assert!(grounds("islands") > 3);
    }

    #[test]
    fn windows_keep_their_places_in_the_bar() {
        let fonts = &mut Fonts::new("sans-serif");
        for (place, count) in [("top", 3), ("top", 40), ("left", 3)] {
            let text = format!(
                "[bar]\nplace = \"{place}\"\nleft = [\"launcher\", \"title\"]\ncentre = [\"workspaces\"]\n"
            );
            let mut state = state(&text);
            state.desktop.workspaces[0].mode = "stacked".into();
            state.desktop.windows = (1..=count)
                .map(|id| Window {
                    address: format!("0x{id:x}"),
                    title: "Name".repeat(id),
                    workspace: Named {
                        id: 1,
                        name: "1".into(),
                    },
                    ..Window::default()
                })
                .collect();
            let is_upright = state.config.bar.place.is_upright();
            let mut placed = |state: &State| -> Vec<Rect> {
                let (width, height) = if is_upright { (52, 1440) } else { (2560, 42) };
                let mut data = vec![0; width as usize * height as usize * 4];
                let mut canvas = Canvas::new(&mut data, width, height, 1.0).unwrap();
                let mut board = Board::default();
                board.show(bar(state, "A"));
                let size = Size::new(width as f32, height as f32);
                board.draw(&mut canvas, size, fonts, state.look.text);
                let windows = (1..=count).map(|id| Message::Window(format!("0x{id:x}")));
                let mut places: Vec<Rect> = windows
                    .filter_map(|message| board.place_of(&message))
                    .collect();
                places.extend(board.place_of(&Message::Workspace(1)));
                places
            };
            let before = placed(&state);
            assert_eq!(before.len(), count + 1);
            let gap = |two: &[Rect]| {
                if is_upright {
                    two[1].y - two[0].y - two[0].height
                } else {
                    two[1].x - two[0].x - two[0].width
                }
            };
            assert!(before.windows(2).all(|two| gap(two) >= 1.9), "{before:?}");
            state.desktop.windows[0].title = "A much longer title than before".into();
            state.desktop.windows[1].title.clear();
            assert_eq!(placed(&state), before, "other titles");
            state.desktop.window.address = "0x2".into();
            assert_eq!(placed(&state), before, "focus");
            (
                state.desktop.windows[2].is_aside,
                state.desktop.windows[2].came_from,
            ) = (true, 1);
            assert_eq!(placed(&state), before, "a hidden window");
        }
    }

    #[test]
    fn the_tiling_style_is_only_shown_when_it_is_known() {
        let mut fonts = Fonts::new("sans-serif");
        let mut state = state("");
        let name = format!("{:?}", Message::Toggle(Panel::Tiling));
        let mut is_shown = |state: &State| {
            let places = places(state, &mut fonts);
            places.iter().any(|(known, _)| *known == name)
        };
        assert!(is_shown(&state));
        state.desktop.workspaces[0].mode.clear();
        assert!(!is_shown(&state));
    }

    #[test]
    fn one_button_opens_the_quick_settings() {
        let state = state(MODERN);
        let mut board = Board::default();
        board.show(bar(&state, "A"));
        let mut data = vec![0; 2560 * 42 * 4];
        let mut canvas = Canvas::new(&mut data, 2560, 42, 1.0).unwrap();
        let size = Size::new(2560.0, 42.0);
        let fonts = &mut Fonts::new("sans-serif");
        board.draw(&mut canvas, size, fonts, state.look.text);
        let place = board.place_of(&Message::Toggle(Panel::Control)).unwrap();
        assert!(place.width > 90.0 && place.height >= 28.0, "{place:?}");
        for at in 0..(place.width as usize) {
            board.point(place.x + at as f32, place.y + 14.0);
            board.press(zestshell_ui::Button::Left);
            let told = board.release(zestshell_ui::Button::Left);
            let wanted = zestshell_ui::Told::Do(Message::Toggle(Panel::Control));
            assert_eq!(told, [wanted]);
        }
    }

    #[test]
    fn the_icon_of_an_own_part_changes_without_moving_the_others() {
        let mut fonts = Fonts::new(&Config::default().font);
        let own = "[commands.vpn]\nrun = \"a\"\nlongest = \"none\"\nicons = { on = \"shield-check\", default = \"shield\" }\n[commands.shot]\nicon = \"camera\"\nclick = \"c\"\nwheel-up = \"d\"\n";
        for place in ["top", "left"] {
            let bar = format!(
                "[bar]\nplace = \"{place}\"\nright = [\"vpn\", \"shot\", \"tray\", \"pad\", \"quick\", \"notifications\"]\n{own}"
            );
            let mut state = state(&bar);
            let before = places(&state, &mut fonts);
            let lines = [
                r#"{"text":"on","alt":"on"}"#,
                r#"{"text":"off","alt":"off","percentage":40}"#,
                r#"{"text":"","alt":""}"#,
            ];
            for line in lines {
                state.outputs.insert("vpn".into(), commands::read(line));
                assert_eq!(places(&state, &mut fonts), before, "{line}, {place}");
            }
        }
    }

    #[test]
    fn a_vpn_moves_nothing_and_is_named_in_the_tip() {
        let mut fonts = Fonts::new(&Config::default().font);
        for text in [MODERN, UPRIGHT, PARTED] {
            let mut state = state(text);
            state.network.is_there = true;
            state.network.has_wifi = true;
            state.network.wired = Some("Wired".into());
            let mut vpn = vpn::Vpn {
                name: "Work".into(),
                ..vpn::Vpn::default()
            };
            state.network.vpns = vec![vpn.clone()];
            let before = places(&state, &mut fonts);
            assert_eq!(network_state(&state, &state.look).2, "Wired is connected");
            for (link, words) in [(Link::Connecting, "Work, connecting"), (Link::On, "Work")] {
                vpn.link = link;
                state.network.vpns = vec![vpn.clone()];
                assert_eq!(places(&state, &mut fonts), before);
                let tip = format!("Wired is connected\nVPN: {words}");
                assert_eq!(network_state(&state, &state.look).2, tip);
            }
        }
    }

    #[test]
    fn nothing_moves_when_a_value_changes() {
        type Change = (&'static str, fn(&mut State));
        let changes: [Change; 25] = [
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
            ("another layout", |state| {
                state.desktop.workspaces[0].layout = "scroll".into();
            }),
            ("a workspace with tabs", |state| {
                state.desktop.workspaces[0].mode = "tabbed".into();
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
            ("a recording and a timer", |state| {
                state.recording = Some(state.now - 4000);
                state.timers.add("tea", state.now + 90, state.now).unwrap();
            }),
            ("a camera", |state| state.cameras = vec!["obs".into()]),
            ("a low mouse", |state| {
                state.devices = vec![crate::services::power::Charge {
                    part: Some(0.04),
                    ..Default::default()
                }];
            }),
            ("the open quick settings", |state| {
                state.open(Panel::Control, Some("A".into()), None);
            }),
            ("a game over the whole screen", |state| {
                state.config.notifications.quiet_in_fullscreen = true;
                state.notes.is_quiet = false;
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
        for text in [MODERN, UPRIGHT, PARTED] {
            let mut state = state(text);
            let before = places(&state, &mut fonts);
            let places = |state: &State, fonts: &mut Fonts| {
                let mut now = places(state, fonts);
                now.retain(|(name, _)| before.iter().any(|(known, _)| known == name));
                now
            };
            for (name, change) in changes {
                change(&mut state);
                assert_eq!(places(&state, &mut fonts), before, "{name}, {text}");
            }
            for days in 0..9 {
                state.now += days * 86_400 + 4_271;
                state.timers.all[0].end = state.now + 50;
                assert_eq!(places(&state, &mut fonts), before, "day {days}");
            }
            state.other_clock = true;
            assert_eq!(places(&state, &mut fonts), before, "the other clock");
        }
    }
}
