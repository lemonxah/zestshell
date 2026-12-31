use crate::services::sound::{Kind, Levels, Order, Sound, Thing};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Playing,
    Recording,
    Outputs,
    Inputs,
    Cards,
}

impl Tab {
    pub const ALL: [Self; 5] = [
        Self::Playing,
        Self::Recording,
        Self::Outputs,
        Self::Inputs,
        Self::Cards,
    ];

    pub fn kind(self) -> Option<Kind> {
        match self {
            Self::Playing => Some(Kind::Player),
            Self::Recording => Some(Kind::Recorder),
            Self::Outputs => Some(Kind::Output),
            Self::Inputs => Some(Kind::Input),
            Self::Cards => None,
        }
    }

    pub fn count(self, sound: &Sound) -> usize {
        let Some(kind) = self.kind() else {
            return sound.cards.len();
        };
        let streams = sound.streams(kind).iter();
        sound.devices(kind).len() + streams.filter(|stream| !stream.is_virtual).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    Channels(Thing),
    Choice(Thing),
    Profiles(u32),
    Virtual,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mixer {
    pub tab: Tab,
    pub levels: Levels,
    open: Vec<Fold>,
}

impl Mixer {
    pub fn is_open(&self, fold: Fold) -> bool {
        self.open.contains(&fold)
    }

    pub fn turn(&mut self, fold: Fold) {
        if self.is_open(fold) {
            self.open.retain(|open| *open != fold);
        } else {
            self.open.push(fold);
        }
    }

    pub fn show(&mut self, tab: Tab) {
        self.tab = tab;
        self.levels.clear();
    }

    pub fn listens(&self) -> Order {
        Order::Listen {
            to: self.tab.kind(),
            all: self.is_open(Fold::Virtual),
        }
    }

    pub fn level(&self, thing: Thing) -> f32 {
        self.levels.get(&thing).copied().unwrap_or(0.0)
    }
}
