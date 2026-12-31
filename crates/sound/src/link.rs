use crate::{Card, Channel, Device, Kind, Order, Port, Profile, Sound, Stream, Thing};
use pulseaudio::protocol::port_info::{PortAvailable, PortInfo};
use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
use pulseaudio::protocol::{
    AuthParams, AuthReply, CardInfo, ChannelMap, ChannelVolume, Command, CommandReply,
    CreateRecordStreamReply, DESCRIPTOR_SIZE, MAX_VERSION, MoveStreamParams, Prop, Props,
    RecordStreamParams, SampleFormat, SampleSpec, ServerInfo, SetCardProfileParams,
    SetDeviceMuteParams, SetDeviceVolumeParams, SetPortParams, SetStreamMuteParams,
    SetStreamVolumeParams, SinkInfo, SinkInputInfo, SourceInfo, SourceOutputInfo, SubscriptionMask,
    Volume, read_command_message, read_reply_message, write_command_message,
};
use std::collections::HashMap;
use std::ffi::{CStr, CString, NulError};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use zestshell_common::files;

const MOST_BYTES: usize = 8 << 20;
const CONTROL: u32 = u32::MAX;
const FULL: f32 = 65536.0;
const PEAKS: u32 = 25;
const FALL: f32 = 0.08;
const MOST_METERS: usize = 40;
const MOST_TRIES: u8 = 5;
const OFFSET: u8 = b'r';
const METER: &CStr = c"org.zest.Shell.meter";
const METERS: [&str; 3] = [
    "org.zest.Shell.meter",
    "org.PulseAudio.pavucontrol",
    "org.gnome.VolumeControl",
];

pub type Problem = Box<dyn std::error::Error + Send + Sync>;
pub type Levels = HashMap<Thing, f32>;

enum Frame {
    Answer(u32, Vec<u8>),
    Refused(u32, String),
    Changed,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    name: Option<CString>,
    stream: Option<u32>,
}

struct Meter {
    thing: Thing,
    source: Source,
    channel: u32,
    peak: f32,
    level: f32,
}

pub struct Link {
    stream: UnixStream,
    version: u16,
    sequence: u32,
    received: Vec<u8>,
    has_changed: bool,
    listens: (Option<Kind>, bool),
    meters: Vec<Meter>,
    tries: HashMap<Thing, u8>,
}

fn socket() -> PathBuf {
    std::env::var("PULSE_SERVER")
        .ok()
        .and_then(|server| server.strip_prefix("unix:").map(PathBuf::from))
        .unwrap_or_else(|| files::runtime().join("pulse/native"))
}

fn cookie() -> Vec<u8> {
    [
        files::config_home().join("pulse/cookie"),
        files::home().join(".pulse-cookie"),
    ]
    .iter()
    .find_map(|path| std::fs::read(path).ok())
    .unwrap_or_else(|| vec![0; 256])
}

fn number(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn loudest(samples: &[u8]) -> f32 {
    let (samples, _) = samples.as_chunks();
    let samples = samples.iter().map(|it| f32::from_le_bytes(*it).abs());
    samples.filter(|it| it.is_finite()).fold(0.0, f32::max)
}

fn without_negative_offsets(bytes: &mut [u8]) {
    let mut at = DESCRIPTOR_SIZE;
    while at + 9 <= bytes.len() {
        if bytes[at] == OFFSET && bytes[at + 1..at + 4] == [0xff; 3] {
            bytes[at + 1..at + 9].fill(0);
            at += 8;
        }
        at += 1;
    }
}

impl Link {
    pub async fn open(name: &CStr) -> Result<Self, Problem> {
        Self::open_at(&socket(), name).await
    }

    pub(crate) async fn open_at(socket: &Path, name: &CStr) -> Result<Self, Problem> {
        let mut link = Self {
            stream: UnixStream::connect(socket).await?,
            version: MAX_VERSION,
            sequence: 0,
            received: Vec::new(),
            has_changed: false,
            listens: (None, false),
            meters: Vec::new(),
            tries: HashMap::new(),
        };
        let auth = Command::Auth(AuthParams {
            version: MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            cookie: cookie(),
        });
        let reply: AuthReply = link.ask(&auth).await?;
        link.version = reply.version.min(MAX_VERSION);
        let mut props = Props::new();
        props.set(Prop::ApplicationName, name);
        link.done(&Command::SetClientName(props)).await?;
        let wanted = SubscriptionMask::SINK
            | SubscriptionMask::SOURCE
            | SubscriptionMask::SINK_INPUT
            | SubscriptionMask::SOURCE_OUTPUT
            | SubscriptionMask::CARD
            | SubscriptionMask::SERVER;
        link.done(&Command::Subscribe(wanted)).await?;
        Ok(link)
    }

    async fn send(&mut self, command: &Command) -> Result<u32, Problem> {
        self.sequence = self.sequence.wrapping_add(1);
        let mut bytes = Vec::new();
        write_command_message(&mut bytes, self.sequence, command, self.version)?;
        self.stream.write_all(&bytes).await?;
        Ok(self.sequence)
    }

    async fn frame(&mut self) -> Result<Frame, Problem> {
        let bytes: Vec<u8> = loop {
            let received = &mut self.received;
            if received.len() >= DESCRIPTOR_SIZE {
                let length = number(received, 0) as usize;
                if length > MOST_BYTES {
                    return Err("a message is too long".into());
                }
                if received.len() >= DESCRIPTOR_SIZE + length {
                    break received.drain(..DESCRIPTOR_SIZE + length).collect();
                }
            }
            if self.stream.read_buf(received).await? == 0 {
                return Err("the sound server closed the connection".into());
            }
        };
        let channel = number(&bytes, 4);
        if channel != CONTROL {
            let mut meters = self.meters.iter_mut();
            if let Some(meter) = meters.find(|meter| meter.channel == channel) {
                meter.peak = meter.peak.max(loudest(&bytes[DESCRIPTOR_SIZE..]));
            }
            return Ok(Frame::Other);
        }
        let read = read_command_message(&mut Cursor::new(&bytes), self.version);
        let Ok((sequence, command)) = read else {
            return Ok(Frame::Other);
        };
        Ok(match command {
            Command::Reply => Frame::Answer(sequence, bytes),
            Command::Error(error) => Frame::Refused(sequence, format!("{error:?}")),
            Command::SubscribeEvent(_) => Frame::Changed,
            Command::RecordStreamKilled(channel) => {
                self.meters.retain(|meter| meter.channel != channel);
                Frame::Changed
            }
            _ => Frame::Other,
        })
    }

    async fn answer(&mut self, command: &Command) -> Result<Vec<u8>, Problem> {
        let wanted = self.send(command).await?;
        loop {
            match self.frame().await? {
                Frame::Answer(sequence, bytes) if sequence == wanted => return Ok(bytes),
                Frame::Refused(sequence, error) if sequence == wanted => {
                    return Err(error.into());
                }
                Frame::Changed => self.has_changed = true,
                _ => {}
            }
        }
    }

    async fn done(&mut self, command: &Command) -> Result<(), Problem> {
        self.answer(command).await.map(|_| ())
    }

    async fn ask<T: CommandReply>(&mut self, command: &Command) -> Result<T, Problem> {
        let bytes = self.answer(command).await?;
        let (_, reply) = read_reply_message(&mut Cursor::new(bytes), self.version)?;
        Ok(reply)
    }

    async fn ask_cards(&mut self) -> Result<Vec<CardInfo>, Problem> {
        let mut bytes = self.answer(&Command::GetCardInfoList).await?;
        if let Ok((_, cards)) = read_reply_message(&mut Cursor::new(&bytes), self.version) {
            return Ok(cards);
        }
        without_negative_offsets(&mut bytes);
        let read = read_reply_message(&mut Cursor::new(bytes), self.version);
        Ok(read.map(|(_, cards)| cards).unwrap_or_default())
    }

    pub async fn changed(&mut self) -> Result<(), Problem> {
        while !self.has_changed {
            self.has_changed = matches!(self.frame().await?, Frame::Changed);
        }
        self.has_changed = false;
        Ok(())
    }

    pub async fn read(&mut self) -> Result<Sound, Problem> {
        let server: ServerInfo = self.ask(&Command::GetServerInfo).await?;
        let sinks: Vec<SinkInfo> = self.ask(&Command::GetSinkInfoList).await?;
        let sources: Vec<SourceInfo> = self.ask(&Command::GetSourceInfoList).await?;
        let players: Vec<SinkInputInfo> = self.ask(&Command::GetSinkInputInfoList).await?;
        let recorders: Vec<SourceOutputInfo> = self.ask(&Command::GetSourceOutputInfoList).await?;
        let cards = self.ask_cards().await?;
        let sound = read(&server, &sinks, &sources, &players, &recorders, &cards);
        if self.listens.0.is_some() {
            self.measure(&sound).await?;
        }
        Ok(sound)
    }

    pub async fn follow(&mut self, order: Order, sound: &mut Sound) -> Result<(), Problem> {
        let before = sound.speaker().map(|device| device.index);
        sound.change(&order);
        match order {
            Order::Volume(thing, _) | Order::Channel(thing, ..) => {
                self.write_volume(thing, sound).await
            }
            Order::Mute(thing, mute) => self.done(&muting(thing, mute)).await,
            Order::Move(stream, device) => {
                let target = target(stream.kind, device, sound).ok_or("the device is not there")?;
                self.done(&moving(stream, target)).await
            }
            Order::Port(thing, name) => {
                let params = SetPortParams {
                    index: Some(thing.index),
                    name: None,
                    port_name: CString::new(name)?,
                };
                let is_input = thing.kind == Kind::Input;
                let command = if is_input {
                    Command::SetSourcePort(params)
                } else {
                    Command::SetSinkPort(params)
                };
                self.done(&command).await
            }
            Order::Profile(index, name) => {
                let params = SetCardProfileParams {
                    card_index: Some(index),
                    card_name: None,
                    profile_name: CString::new(name)?,
                };
                self.done(&Command::SetCardProfile(params)).await
            }
            Order::UseOutput(name) => {
                let name = CString::new(name)?;
                let follows = |stream: &&Stream| match stream.device {
                    Some(device) => Some(device.index) == before,
                    None => true,
                };
                let following = sound.apps.iter().filter(follows);
                let streams: Vec<u32> = following.map(|stream| stream.index).collect();
                for index in streams {
                    let stream = Thing::new(Kind::Player, index);
                    let _ = self.done(&moving(stream, name.clone())).await;
                }
                self.done(&Command::SetDefaultSink(name)).await
            }
            Order::UseInput(name) => {
                let name = CString::new(name)?;
                self.done(&Command::SetDefaultSource(name)).await
            }
            Order::Listen { to, all } => {
                self.listens = (to, all);
                self.tries.clear();
                self.measure(sound).await
            }
        }
    }

    async fn write_volume(&mut self, thing: Thing, sound: &Sound) -> Result<(), Problem> {
        let channels = sound.channels(thing);
        if channels.is_empty() {
            return Ok(());
        }
        let volume = raw(channels);
        let device = |volume| SetDeviceVolumeParams {
            device_index: Some(thing.index),
            device_name: None,
            volume,
        };
        let stream = |volume| SetStreamVolumeParams {
            index: thing.index,
            volume,
        };
        let command = match thing.kind {
            Kind::Output => Command::SetSinkVolume(device(volume)),
            Kind::Input => Command::SetSourceVolume(device(volume)),
            Kind::Player => Command::SetSinkInputVolume(stream(volume)),
            Kind::Recorder => Command::SetSourceOutputVolume(stream(volume)),
        };
        self.done(&command).await
    }

    async fn measure(&mut self, sound: &Sound) -> Result<(), Problem> {
        let wanted = measured(self.listens, sound);
        let (kept, gone) = std::mem::take(&mut self.meters)
            .into_iter()
            .partition(|meter| wanted.contains(&(meter.thing, meter.source.clone())));
        self.meters = kept;
        for meter in gone {
            let _ = self.done(&Command::DeleteRecordStream(meter.channel)).await;
        }
        for (thing, source) in wanted {
            let is_there = self.meters.iter().any(|meter| meter.thing == thing);
            let tries = self.tries.entry(thing).or_default();
            if is_there || *tries >= MOST_TRIES {
                continue;
            }
            *tries += 1;
            let command = Command::CreateRecordStream(metering(&source));
            let Ok(reply) = self.ask::<CreateRecordStreamReply>(&command).await else {
                continue;
            };
            self.meters.push(Meter {
                thing,
                source,
                channel: reply.channel,
                peak: 0.0,
                level: 0.0,
            });
        }
        Ok(())
    }

    pub fn is_listening(&self) -> bool {
        !self.meters.is_empty()
    }

    pub fn levels(&mut self) -> Levels {
        let levels = self.meters.iter_mut().map(|meter| {
            let peak = std::mem::take(&mut meter.peak).min(1.0).cbrt();
            meter.level = peak.max(meter.level - FALL).max(0.0);
            (meter.thing, (meter.level * 100.0).round() / 100.0)
        });
        levels.filter(|(_, level)| *level > 0.0).collect()
    }
}

fn muting(thing: Thing, mute: bool) -> Command {
    let device = SetDeviceMuteParams {
        device_index: Some(thing.index),
        device_name: None,
        mute,
    };
    let stream = SetStreamMuteParams {
        index: thing.index,
        mute,
    };
    match thing.kind {
        Kind::Output => Command::SetSinkMute(device),
        Kind::Input => Command::SetSourceMute(device),
        Kind::Player => Command::SetSinkInputMute(stream),
        Kind::Recorder => Command::SetSourceOutputMute(stream),
    }
}

fn moving(stream: Thing, target: CString) -> Command {
    let params = MoveStreamParams {
        index: Some(stream.index),
        device_index: None,
        device_name: Some(target),
    };
    if stream.kind == Kind::Recorder {
        Command::MoveSourceOutput(params)
    } else {
        Command::MoveSinkInput(params)
    }
}

fn target(stream: Kind, device: Thing, sound: &Sound) -> Option<CString> {
    let device_there = sound.device(device)?;
    let name = if stream == Kind::Recorder && device.kind == Kind::Output {
        device_there.monitor.as_ref()?
    } else {
        &device_there.name
    };
    written(name).ok()
}

fn written(name: &str) -> Result<CString, NulError> {
    CString::new(name)
}

fn measured((to, all): (Option<Kind>, bool), sound: &Sound) -> Vec<(Thing, Source)> {
    let Some(kind) = to else {
        return Vec::new();
    };
    let source = |name: Option<&String>, stream| Source {
        name: name.and_then(|name| written(name).ok()),
        stream,
    };
    let devices = sound.devices(kind).iter().filter_map(|device| {
        let name = match kind {
            Kind::Output => device.monitor.as_ref()?,
            _ => &device.name,
        };
        Some((Thing::new(kind, device.index), source(Some(name), None)))
    });
    let streams = sound.streams(kind).iter();
    let streams = streams.filter(|stream| all || !stream.is_virtual);
    let streams = streams.filter_map(|stream| {
        let device = stream.device;
        let known = device.and_then(|device| sound.device(device));
        let is_output = device.is_some_and(|device| device.kind == Kind::Output);
        let name = known.and_then(|known| {
            if is_output {
                known.monitor.as_ref()
            } else {
                Some(&known.name)
            }
        });
        let source = if kind == Kind::Player {
            source(name, Some(stream.index))
        } else {
            source(Some(name?), None)
        };
        Some((Thing::new(kind, stream.index), source))
    });
    devices.chain(streams).take(MOST_METERS).collect()
}

fn metering(source: &Source) -> RecordStreamParams {
    let mut props = Props::new();
    props.set(Prop::MediaName, c"Level");
    props.set(Prop::ApplicationId, METER);
    RecordStreamParams {
        sample_spec: SampleSpec {
            format: SampleFormat::Float32Le,
            channels: 1,
            sample_rate: PEAKS,
        },
        channel_map: ChannelMap::mono(),
        source_name: source.name.clone(),
        buffer_attr: BufferAttr {
            fragment_size: 4,
            ..BufferAttr::default()
        },
        flags: StreamFlags {
            peak_detect: true,
            adjust_latency: true,
            no_move: true,
            ..StreamFlags::default()
        },
        direct_on_input_index: source.stream,
        props,
        ..RecordStreamParams::default()
    }
}

fn read(
    server: &ServerInfo,
    sinks: &[SinkInfo],
    sources: &[SourceInfo],
    players: &[SinkInputInfo],
    recorders: &[SourceOutputInfo],
    cards: &[CardInfo],
) -> Sound {
    let place = |list: &[Device], name: Option<&CString>| {
        let name = name?.to_string_lossy();
        list.iter().position(|device| device.name == name)
    };
    let is_monitor = |source: &&SourceInfo| source.monitor_of_sink_index.is_some();
    let outputs: Vec<Device> = sinks
        .iter()
        .map(|sink| Device {
            index: sink.index,
            name: words(&sink.name),
            title: title(sink.description.as_deref(), &sink.name),
            is_muted: sink.muted,
            is_headset: is_headset(&sink.props),
            ports: sink.ports.iter().map(port).collect(),
            port: (!sink.ports.is_empty()).then_some(sink.active_port),
            monitor: sink.monitor_source_name.as_deref().map(words),
            card: sink.card_index,
            ..at(&sink.cvolume, &sink.channel_map)
        })
        .collect();
    let inputs: Vec<Device> = sources
        .iter()
        .filter(|source| !is_monitor(source))
        .map(|source| Device {
            index: source.index,
            name: words(&source.name),
            title: title(source.description.as_deref(), &source.name),
            is_muted: source.muted,
            is_headset: is_headset(&source.props),
            ports: source.ports.iter().map(port).collect(),
            port: (!source.ports.is_empty()).then_some(source.active_port),
            card: source.card_index,
            ..at(&source.cvolume, &source.channel_map)
        })
        .collect();
    let has = |list: &[Device], index| list.iter().any(|device| device.index == index);
    let recorded = |index: u32| {
        let mut monitors = sources.iter().filter(is_monitor);
        let monitor = monitors.find(|source| source.index == index);
        let sink = monitor.and_then(|source| source.monitor_of_sink_index);
        let output = sink.map(|sink| Thing::new(Kind::Output, sink));
        output.or_else(|| has(&inputs, index).then_some(Thing::new(Kind::Input, index)))
    };
    let apps = players
        .iter()
        .filter(|stream| stream.has_volume)
        .map(|stream| Stream {
            index: stream.index,
            is_muted: stream.muted,
            is_virtual: stream.client_index.is_none(),
            device: has(&outputs, stream.sink_index)
                .then_some(Thing::new(Kind::Output, stream.sink_index)),
            ..named(
                &stream.props,
                &stream.name,
                &at(&stream.cvolume, &stream.channel_map),
            )
        })
        .collect();
    let recorders = || recorders.iter().filter(|stream| !is_meter(&stream.props));
    let records = recorders()
        .map(|stream| Stream {
            index: stream.index,
            is_muted: stream.muted,
            is_virtual: stream.client_index.is_none(),
            device: recorded(stream.source_index),
            ..named(
                &stream.props,
                &stream.name,
                &at(&stream.cvolume, &stream.channel_map),
            )
        })
        .collect();
    let hears_an_output = |index| recorded(index).is_some_and(|it| it.kind == Kind::Output);
    let mut names: Vec<String> = recorders()
        .filter(|stream| !stream.corked && !hears_an_output(stream.source_index))
        .map(|stream| app(&stream.props, &stream.name))
        .collect();
    names.sort();
    names.dedup();
    Sound {
        output: place(&outputs, server.default_sink_name.as_ref()),
        input: place(&inputs, server.default_source_name.as_ref()),
        outputs,
        inputs,
        apps,
        records,
        recorders: names,
        cards: cards.iter().map(card).collect(),
    }
}

fn at(volume: &ChannelVolume, map: &ChannelMap) -> Device {
    let volumes = volume.channels().iter();
    let mut sides = map.into_iter();
    let channels: Vec<Channel> = volumes
        .map(|volume| Channel {
            side: sides.next().unwrap_or_default(),
            volume: volume.as_u32() as f32 / FULL,
        })
        .collect();
    Device {
        volume: crate::rounded(crate::loudness(&channels)),
        channels,
        ..Device::default()
    }
}

fn named(props: &Props, name: &CStr, level: &Device) -> Stream {
    let app = app(props, name);
    let title = property(props, Prop::MediaName).filter(|title| *title != app);
    Stream {
        title: title.unwrap_or_default(),
        icon: property(props, Prop::ApplicationIconName)
            .or_else(|| property(props, Prop::ApplicationProcessBinary)),
        app,
        volume: level.volume,
        channels: level.channels.clone(),
        ..Stream::default()
    }
}

fn port(port: &PortInfo) -> Port {
    Port {
        name: words(&port.name),
        title: title(port.description.as_deref(), &port.name),
        is_missing: port.available == PortAvailable::No,
    }
}

fn card(card: &CardInfo) -> Card {
    let profiles = card.profiles.iter().map(|profile| Profile {
        name: words(&profile.name),
        title: title(profile.description.as_deref(), &profile.name),
        is_missing: profile.available == 0,
    });
    let active = card.active_profile.as_ref();
    Card {
        index: card.index,
        name: words(&card.name),
        title: property(&card.props, Prop::DeviceDescription).unwrap_or_else(|| words(&card.name)),
        is_headset: is_headset(&card.props),
        profiles: profiles.collect(),
        profile: card.profiles.iter().position(|it| Some(&it.name) == active),
    }
}

fn words(name: &CStr) -> String {
    name.to_string_lossy().into_owned()
}

fn property(props: &Props, name: Prop) -> Option<String> {
    let bytes = props.get(name)?;
    let text = CStr::from_bytes_until_nul(bytes)
        .map_or_else(|_| String::from_utf8_lossy(bytes), CStr::to_string_lossy);
    Some(text.into_owned()).filter(|text| !text.is_empty())
}

fn app(props: &Props, name: &CStr) -> String {
    property(props, Prop::ApplicationName)
        .or_else(|| property(props, Prop::MediaName))
        .unwrap_or_else(|| words(name))
}

fn is_meter(props: &Props) -> bool {
    property(props, Prop::ApplicationId).is_some_and(|id| METERS.contains(&id.as_str()))
}

fn is_headset(props: &Props) -> bool {
    [Prop::DeviceFormFactor, Prop::DeviceIconName]
        .into_iter()
        .filter_map(|name| property(props, name))
        .any(|text| text.contains("head"))
}

fn title(description: Option<&CStr>, name: &CStr) -> String {
    words(description.unwrap_or(name))
}

fn raw(channels: &[Channel]) -> ChannelVolume {
    let mut volume = ChannelVolume::empty();
    for channel in channels {
        let raw = (channel.volume.clamp(0.0, crate::LOUDEST) * FULL).round() as u32;
        volume.push(Volume::from_u32_clamped(raw));
    }
    volume
}

#[cfg(test)]
mod tests;
