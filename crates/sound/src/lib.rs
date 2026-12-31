mod link;

pub use link::{Levels, Link, Problem};
pub use pulseaudio::protocol::ChannelPosition as Side;

pub const LOUDEST: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Output,
    Input,
    Player,
    Recorder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Thing {
    pub kind: Kind,
    pub index: u32,
}

impl Thing {
    pub fn new(kind: Kind, index: u32) -> Self {
        Self { kind, index }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Channel {
    pub side: Side,
    pub volume: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    pub title: String,
    pub is_missing: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    pub index: u32,
    pub name: String,
    pub title: String,
    pub volume: f32,
    pub is_muted: bool,
    pub channels: Vec<Channel>,
    pub is_headset: bool,
    pub ports: Vec<Port>,
    pub port: Option<usize>,
    pub monitor: Option<String>,
    pub card: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stream {
    pub index: u32,
    pub app: String,
    pub title: String,
    pub icon: Option<String>,
    pub volume: f32,
    pub is_muted: bool,
    pub channels: Vec<Channel>,
    pub device: Option<Thing>,
    pub is_virtual: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub title: String,
    pub is_missing: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    pub index: u32,
    pub name: String,
    pub title: String,
    pub is_headset: bool,
    pub profiles: Vec<Profile>,
    pub profile: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sound {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub output: Option<usize>,
    pub input: Option<usize>,
    pub apps: Vec<Stream>,
    pub records: Vec<Stream>,
    pub recorders: Vec<String>,
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Volume(Thing, f32),
    Channel(Thing, usize, f32),
    Mute(Thing, bool),
    Move(Thing, Thing),
    Port(Thing, String),
    Profile(u32, String),
    UseOutput(String),
    UseInput(String),
    Listen { to: Option<Kind>, all: bool },
}

impl Order {
    pub fn replaces(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Volume(one, _), Self::Volume(other, _)) => one == other,
            (Self::Channel(one, at, _), Self::Channel(other, before, _)) => {
                (one, at) == (other, before)
            }
            (Self::Listen { .. }, Self::Listen { .. }) => true,
            _ => false,
        }
    }
}

struct Level<'a> {
    volume: &'a mut f32,
    is_muted: &'a mut bool,
    channels: &'a mut Vec<Channel>,
}

fn rounded(volume: f32) -> f32 {
    (volume * 100.0).round() / 100.0
}

fn loudness(channels: &[Channel]) -> f32 {
    channels.iter().map(|one| one.volume).fold(0.0, f32::max)
}

impl Level<'_> {
    fn set(&mut self, volume: f32) {
        let volume = volume.clamp(0.0, LOUDEST);
        let most = loudness(self.channels);
        for channel in self.channels.iter_mut() {
            channel.volume = if most > 0.0 {
                channel.volume / most * volume
            } else {
                volume
            };
        }
        *self.volume = rounded(volume);
    }

    fn set_channel(&mut self, at: usize, volume: f32) {
        if let Some(channel) = self.channels.get_mut(at) {
            channel.volume = volume.clamp(0.0, LOUDEST);
            *self.volume = rounded(loudness(self.channels));
        }
    }
}

impl Device {
    pub fn balance(&self) -> Option<f32> {
        let [left, right] = self.pair()?.map(|at| self.channels[at].volume);
        let most = left.max(right);
        Some(if most > 0.0 {
            (right - left) / most
        } else {
            0.0
        })
    }

    fn pair(&self) -> Option<[usize; 2]> {
        let at = |side: Side| self.channels.iter().position(|one| one.side == side);
        let pair = [at(Side::FrontLeft)?, at(Side::FrontRight)?];
        (self.channels.len() == 2).then_some(pair)
    }

    pub fn balanced(&self, balance: f32) -> Vec<(usize, f32)> {
        let Some([left, right]) = self.pair() else {
            return Vec::new();
        };
        let balance = balance.clamp(-1.0, 1.0);
        let most = loudness(&self.channels);
        vec![
            (left, most * (1.0 - balance.max(0.0))),
            (right, most * (1.0 + balance.min(0.0))),
        ]
    }
}

impl Sound {
    pub fn speaker(&self) -> Option<&Device> {
        self.outputs.get(self.output?)
    }

    pub fn microphone(&self) -> Option<&Device> {
        self.inputs.get(self.input?)
    }

    pub fn devices(&self, kind: Kind) -> &[Device] {
        match kind {
            Kind::Output => &self.outputs,
            Kind::Input => &self.inputs,
            Kind::Player | Kind::Recorder => &[],
        }
    }

    pub fn streams(&self, kind: Kind) -> &[Stream] {
        match kind {
            Kind::Player => &self.apps,
            Kind::Recorder => &self.records,
            Kind::Output | Kind::Input => &[],
        }
    }

    pub fn device(&self, thing: Thing) -> Option<&Device> {
        let mut devices = self.devices(thing.kind).iter();
        devices.find(|device| device.index == thing.index)
    }

    pub fn stream(&self, thing: Thing) -> Option<&Stream> {
        let mut streams = self.streams(thing.kind).iter();
        streams.find(|stream| stream.index == thing.index)
    }

    pub fn channels(&self, thing: Thing) -> &[Channel] {
        let device = self.device(thing).map(|device| &device.channels);
        let channels = device.or_else(|| self.stream(thing).map(|stream| &stream.channels));
        channels.map_or(&[], Vec::as_slice)
    }

    fn device_mut(&mut self, thing: Thing) -> Option<&mut Device> {
        let devices = match thing.kind {
            Kind::Output => &mut self.outputs,
            Kind::Input => &mut self.inputs,
            Kind::Player | Kind::Recorder => return None,
        };
        devices.iter_mut().find(|one| one.index == thing.index)
    }

    fn stream_mut(&mut self, thing: Thing) -> Option<&mut Stream> {
        let streams = match thing.kind {
            Kind::Player => &mut self.apps,
            Kind::Recorder => &mut self.records,
            Kind::Output | Kind::Input => return None,
        };
        streams.iter_mut().find(|one| one.index == thing.index)
    }

    fn level(&mut self, thing: Thing) -> Option<Level<'_>> {
        match thing.kind {
            Kind::Output | Kind::Input => self.device_mut(thing).map(|device| Level {
                volume: &mut device.volume,
                is_muted: &mut device.is_muted,
                channels: &mut device.channels,
            }),
            Kind::Player | Kind::Recorder => self.stream_mut(thing).map(|stream| Level {
                volume: &mut stream.volume,
                is_muted: &mut stream.is_muted,
                channels: &mut stream.channels,
            }),
        }
    }

    pub fn change(&mut self, order: &Order) {
        match order {
            Order::Volume(thing, volume) => {
                if let Some(mut level) = self.level(*thing) {
                    level.set(*volume);
                }
            }
            Order::Channel(thing, at, volume) => {
                if let Some(mut level) = self.level(*thing) {
                    level.set_channel(*at, *volume);
                }
            }
            Order::Mute(thing, is_muted) => {
                if let Some(level) = self.level(*thing) {
                    *level.is_muted = *is_muted;
                }
            }
            Order::Move(stream, device) => {
                if let Some(stream) = self.stream_mut(*stream) {
                    stream.device = Some(*device);
                }
            }
            Order::Port(thing, name) => {
                if let Some(device) = self.device_mut(*thing) {
                    device.port = device.ports.iter().position(|port| port.name == *name);
                }
            }
            Order::Profile(index, name) => {
                if let Some(card) = self.cards.iter_mut().find(|card| card.index == *index) {
                    card.profile = card.profiles.iter().position(|one| one.name == *name);
                }
            }
            Order::UseOutput(name) => {
                self.output = self.outputs.iter().position(|one| one.name == *name);
            }
            Order::UseInput(name) => {
                self.input = self.inputs.iter().position(|one| one.name == *name);
            }
            Order::Listen { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEAKER: Thing = Thing {
        kind: Kind::Output,
        index: 4,
    };

    fn sound(volumes: &[f32]) -> Sound {
        let sides = [Side::FrontLeft, Side::FrontRight, Side::Lfe];
        let channels = volumes.iter().zip(sides);
        let device = Device {
            index: 4,
            name: "speaker".into(),
            channels: channels
                .map(|(volume, side)| Channel {
                    side,
                    volume: *volume,
                })
                .collect(),
            ..Device::default()
        };
        Sound {
            outputs: vec![device],
            ..Sound::default()
        }
    }

    fn volumes(sound: &Sound) -> Vec<f32> {
        let channels = sound.channels(SPEAKER).iter();
        channels.map(|one| rounded(one.volume)).collect()
    }

    #[test]
    fn a_volume_keeps_the_balance() {
        let mut sound = sound(&[0.8, 0.4]);
        sound.change(&Order::Volume(SPEAKER, 0.4));
        assert_eq!(volumes(&sound), [0.4, 0.2]);
        assert_eq!(sound.outputs[0].volume, 0.4);
        sound.change(&Order::Volume(SPEAKER, 9.0));
        assert_eq!(volumes(&sound), [1.5, 0.75]);
        sound.change(&Order::Volume(SPEAKER, 0.0));
        sound.change(&Order::Volume(SPEAKER, 0.5));
        assert_eq!(volumes(&sound), [0.5, 0.5]);
    }

    #[test]
    fn a_channel_is_changed_alone_and_the_loudest_one_is_the_volume() {
        let mut sound = sound(&[0.8, 0.4]);
        sound.change(&Order::Channel(SPEAKER, 0, 0.1));
        assert_eq!(volumes(&sound), [0.1, 0.4]);
        assert_eq!(sound.outputs[0].volume, 0.4);
        sound.change(&Order::Channel(SPEAKER, 7, 1.0));
        assert_eq!(volumes(&sound), [0.1, 0.4]);
    }

    #[test]
    fn a_balance_is_the_same_after_writing_and_reading() {
        for balance in [-1.0, -0.35, 0.0, 0.5, 1.0] {
            let mut sound = sound(&[0.6, 0.6]);
            for (at, volume) in sound.outputs[0].balanced(balance) {
                sound.change(&Order::Channel(SPEAKER, at, volume));
            }
            let device = &sound.outputs[0];
            assert_eq!(rounded(device.balance().unwrap()), balance);
            assert_eq!(device.volume, 0.6);
        }
        assert_eq!(sound(&[0.6]).outputs[0].balance(), None);
        assert_eq!(sound(&[0.6, 0.6, 0.6]).outputs[0].balance(), None);
    }

    #[test]
    fn only_volumes_of_the_same_thing_replace_each_other() {
        let other = Thing::new(Kind::Player, 4);
        let volume = |thing| Order::Volume(thing, 0.1);
        let channel = |at| Order::Channel(SPEAKER, at, 0.1);
        assert!(volume(SPEAKER).replaces(&Order::Volume(SPEAKER, 0.2)));
        assert!(!volume(SPEAKER).replaces(&volume(other)));
        assert!(channel(0).replaces(&Order::Channel(SPEAKER, 0, 0.9)));
        assert!(!channel(0).replaces(&channel(1)));
        assert!(!channel(0).replaces(&volume(SPEAKER)));
        let mute = |is_on| Order::Mute(SPEAKER, is_on);
        assert!(!mute(true).replaces(&mute(false)));
    }
}
