use super::{AGAIN, Event, Tell};
use pulseaudio::protocol::{
    AuthParams, AuthReply, ChannelVolume, Command, CommandReply, DESCRIPTOR_SIZE, MAX_VERSION,
    MoveStreamParams, Prop, Props, ServerInfo, SetDeviceMuteParams, SetDeviceVolumeParams,
    SetStreamMuteParams, SetStreamVolumeParams, SinkInfo, SinkInputInfo, SourceInfo,
    SourceOutputInfo, SubscriptionMask, Volume, read_command_message, read_reply_message,
    write_command_message,
};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::mpsc::UnboundedReceiver;
use zestshell_common::files;

const MOST_BYTES: usize = 8 << 20;
const TOGETHER: Duration = Duration::from_millis(30);
const CONTROL: u32 = u32::MAX;
const FULL: f32 = 65536.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub index: u32,
    pub name: String,
    pub title: String,
    pub volume: f32,
    pub is_muted: bool,
    channels: usize,
    pub is_headset: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stream {
    pub index: u32,
    pub app: String,
    pub icon: Option<String>,
    pub volume: f32,
    pub is_muted: bool,
    channels: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sound {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub output: Option<usize>,
    pub input: Option<usize>,
    pub apps: Vec<Stream>,
    pub recorders: Vec<String>,
}

impl Sound {
    pub fn speaker(&self) -> Option<&Device> {
        self.outputs.get(self.output?)
    }

    pub fn microphone(&self) -> Option<&Device> {
        self.inputs.get(self.input?)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    OutputVolume(f32),
    OutputMute(bool),
    InputVolume(f32),
    InputMute(bool),
    UseOutput(String),
    UseInput(String),
    AppVolume(u32, f32),
    AppMute(u32, bool),
}

struct Link {
    stream: UnixStream,
    version: u16,
    sequence: u32,
    received: Vec<u8>,
    has_changed: bool,
}

type Problem = Box<dyn std::error::Error>;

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

enum Frame {
    Answer(u32, Vec<u8>),
    Refused(u32, String),
    Changed,
    Other,
}

impl Link {
    async fn open() -> Result<Self, Problem> {
        let mut link = Self {
            stream: UnixStream::connect(socket()).await?,
            version: MAX_VERSION,
            sequence: 0,
            received: Vec::new(),
            has_changed: false,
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
        props.set(Prop::ApplicationName, c"zestshell");
        link.done(&Command::SetClientName(props)).await?;
        let wanted = SubscriptionMask::SINK
            | SubscriptionMask::SOURCE
            | SubscriptionMask::SINK_INPUT
            | SubscriptionMask::SOURCE_OUTPUT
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
        let number = |bytes: &[u8], at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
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
        if number(&bytes, 4) != CONTROL {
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

    async fn read(&mut self) -> Result<Sound, Problem> {
        let server: ServerInfo = self.ask(&Command::GetServerInfo).await?;
        let sinks: Vec<SinkInfo> = self.ask(&Command::GetSinkInfoList).await?;
        let sources: Vec<SourceInfo> = self.ask(&Command::GetSourceInfoList).await?;
        let inputs: Vec<SinkInputInfo> = self.ask(&Command::GetSinkInputInfoList).await?;
        let outputs: Vec<SourceOutputInfo> = self.ask(&Command::GetSourceOutputInfoList).await?;
        let monitors: Vec<u32> = sources
            .iter()
            .filter(|source| source.monitor_of_sink_index.is_some())
            .map(|source| source.index)
            .collect();
        let place = |list: &[Device], name: Option<&CString>| {
            let name = name?.to_string_lossy();
            list.iter().position(|device| device.name == name)
        };
        let speakers: Vec<Device> = sinks
            .iter()
            .map(|sink| Device {
                index: sink.index,
                name: sink.name.to_string_lossy().into_owned(),
                title: title(sink.description.as_deref(), &sink.name),
                volume: loudness(&sink.cvolume),
                is_muted: sink.muted,
                channels: sink.cvolume.channels().len(),
                is_headset: is_headset(&sink.props),
            })
            .collect();
        let microphones: Vec<Device> = sources
            .iter()
            .filter(|source| source.monitor_of_sink_index.is_none())
            .map(|source| Device {
                index: source.index,
                name: source.name.to_string_lossy().into_owned(),
                title: title(source.description.as_deref(), &source.name),
                volume: loudness(&source.cvolume),
                is_muted: source.muted,
                channels: source.cvolume.channels().len(),
                is_headset: is_headset(&source.props),
            })
            .collect();
        Ok(Sound {
            output: place(&speakers, server.default_sink_name.as_ref()),
            input: place(&microphones, server.default_source_name.as_ref()),
            outputs: speakers,
            inputs: microphones,
            apps: inputs
                .iter()
                .filter(|stream| stream.has_volume)
                .map(|stream| Stream {
                    index: stream.index,
                    app: app(&stream.props, &stream.name),
                    icon: property(&stream.props, Prop::ApplicationIconName)
                        .or_else(|| property(&stream.props, Prop::ApplicationProcessBinary)),
                    volume: loudness(&stream.cvolume),
                    is_muted: stream.muted,
                    channels: stream.cvolume.channels().len(),
                })
                .collect(),
            recorders: {
                let mut names: Vec<String> = outputs
                    .iter()
                    .filter(|stream| !stream.corked && !monitors.contains(&stream.source_index))
                    .filter(|stream| !is_meter(&stream.props))
                    .map(|stream| app(&stream.props, &stream.name))
                    .collect();
                names.sort();
                names.dedup();
                names
            },
        })
    }

    async fn follow(&mut self, order: Order, sound: &mut Sound) -> Result<(), Problem> {
        let speaker = sound
            .speaker()
            .map(|device| (device.index, device.channels));
        let microphone = sound
            .microphone()
            .map(|device| (device.index, device.channels));
        let stream = |index: u32| {
            sound
                .apps
                .iter()
                .find(|stream| stream.index == index)
                .map(|stream| stream.channels)
        };
        let device_volume = |(index, channels), volume| SetDeviceVolumeParams {
            device_index: Some(index),
            device_name: None,
            volume: channels_at(channels, volume),
        };
        let device_mute = |(index, _), mute| SetDeviceMuteParams {
            device_index: Some(index),
            device_name: None,
            mute,
        };
        let command = match order {
            Order::OutputVolume(volume) => {
                speaker.map(|device| Command::SetSinkVolume(device_volume(device, volume)))
            }
            Order::InputVolume(volume) => {
                microphone.map(|device| Command::SetSourceVolume(device_volume(device, volume)))
            }
            Order::OutputMute(mute) => {
                speaker.map(|device| Command::SetSinkMute(device_mute(device, mute)))
            }
            Order::InputMute(mute) => {
                microphone.map(|device| Command::SetSourceMute(device_mute(device, mute)))
            }
            Order::AppVolume(index, volume) => stream(index).map(|channels| {
                Command::SetSinkInputVolume(SetStreamVolumeParams {
                    index,
                    volume: channels_at(channels, volume),
                })
            }),
            Order::AppMute(index, mute) => Some(Command::SetSinkInputMute(SetStreamMuteParams {
                index,
                mute,
            })),
            Order::UseOutput(name) => {
                let name = CString::new(name)?;
                for index in sound.apps.iter().map(|stream| stream.index) {
                    let _ = self
                        .done(&Command::MoveSinkInput(MoveStreamParams {
                            index: Some(index),
                            device_index: None,
                            device_name: Some(name.clone()),
                        }))
                        .await;
                }
                Some(Command::SetDefaultSink(name))
            }
            Order::UseInput(name) => Some(Command::SetDefaultSource(CString::new(name)?)),
        };
        if let Some(command) = command {
            self.done(&command).await?;
        }
        Ok(())
    }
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
        .unwrap_or_else(|| name.to_string_lossy().into_owned())
}

fn is_meter(props: &Props) -> bool {
    property(props, Prop::ApplicationId)
        .is_some_and(|id| id == "org.PulseAudio.pavucontrol" || id == "org.gnome.VolumeControl")
}

fn is_headset(props: &Props) -> bool {
    [Prop::DeviceFormFactor, Prop::DeviceIconName]
        .into_iter()
        .filter_map(|name| property(props, name))
        .any(|text| text.contains("head"))
}

fn title(description: Option<&CStr>, name: &CStr) -> String {
    description.unwrap_or(name).to_string_lossy().into_owned()
}

fn loudness(volume: &ChannelVolume) -> f32 {
    let most = volume.channels().iter().map(Volume::as_u32).max();
    (most.unwrap_or(0) as f32 / FULL * 100.0).round() / 100.0
}

fn channels_at(count: usize, volume: f32) -> ChannelVolume {
    let raw = (volume.clamp(0.0, 1.5) * FULL).round() as u32;
    let mut channels = ChannelVolume::empty();
    for _ in 0..count.max(1) {
        channels.push(Volume::from_u32_clamped(raw));
    }
    channels
}

fn is_same_kind(one: &Order, other: &Order) -> bool {
    match (one, other) {
        (Order::AppVolume(one, _), Order::AppVolume(other, _)) => one == other,
        (Order::OutputVolume(_), Order::OutputVolume(_))
        | (Order::InputVolume(_), Order::InputVolume(_)) => true,
        _ => false,
    }
}

async fn serve(tell: &Tell, orders: &mut UnboundedReceiver<Order>) -> Result<(), Problem> {
    let mut link = Link::open().await?;
    let mut sound = link.read().await?;
    tell.tell(Event::Sound(sound.clone()));
    loop {
        let mut waiting = VecDeque::new();
        if !std::mem::take(&mut link.has_changed) {
            tokio::select! {
                order = orders.recv() => match order {
                    Some(order) => waiting.push_back(order),
                    None => return Ok(()),
                },
                frame = link.frame() => if !matches!(frame?, Frame::Changed) {
                    continue;
                },
            }
        }
        if waiting.is_empty() {
            tokio::time::sleep(TOGETHER).await;
        }
        while let Ok(order) = orders.try_recv() {
            match waiting.back_mut() {
                Some(last) if is_same_kind(last, &order) => *last = order,
                _ => waiting.push_back(order),
            }
        }
        for order in waiting {
            if let Err(error) = link.follow(order, &mut sound).await {
                tell.tell(Event::Problem(format!("Sound: {error}")));
            }
        }
        let new = link.read().await?;
        if new != sound {
            sound = new;
            tell.tell(Event::Sound(sound.clone()));
        }
    }
}

pub async fn run(tell: Tell, mut orders: UnboundedReceiver<Order>) {
    let mut last = String::new();
    loop {
        if let Err(error) = serve(&tell, &mut orders).await {
            let error = error.to_string();
            if error != last {
                eprintln!("zestshell: sound: {error}");
                last = error;
            }
            tell.tell(Event::Sound(Sound::default()));
        }
        if orders.is_closed() {
            return;
        }
        tokio::time::sleep(AGAIN).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_are_the_same_after_writing_and_reading() {
        for volume in [0.0, 0.05, 0.37, 1.0, 1.5] {
            let channels = channels_at(2, volume);
            assert_eq!(channels.channels().len(), 2);
            assert_eq!(loudness(&channels), volume);
        }
        assert_eq!(loudness(&channels_at(0, 9.0)), 1.5);
    }

    #[test]
    fn only_volumes_of_the_same_thing_replace_each_other() {
        assert!(is_same_kind(
            &Order::OutputVolume(0.1),
            &Order::OutputVolume(0.2)
        ));
        assert!(!is_same_kind(
            &Order::AppVolume(1, 0.1),
            &Order::AppVolume(2, 0.1)
        ));
        assert!(!is_same_kind(
            &Order::OutputMute(true),
            &Order::OutputMute(false)
        ));
    }
}
