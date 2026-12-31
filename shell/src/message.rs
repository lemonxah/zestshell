use crate::launcher::Mode;
use crate::links::Step;
use crate::mixer::{Fold, Tab};
use crate::services::Order;
use crate::services::notes::Reason;
use crate::services::sound::Thing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Launcher,
    Papers,
    Control,
    Calendar,
    Notes,
    System,
    Media,
    Menu,
    Power,
    Tiling,
    Shortcuts,
    Mixer,
}

impl Panel {
    pub fn is_modal(self) -> bool {
        matches!(
            self,
            Self::Launcher | Self::Papers | Self::Power | Self::Shortcuts
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Outputs,
    Inputs,
    Apps,
    Wifi,
    Bluetooth,
    Profiles,
    Lights,
    Vpn,
    Wired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Lock,
    Leave,
    Sleep,
    Restart,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Click,
    Right,
    Middle,
    Up,
    Down,
}

impl Press {
    pub fn is_wheel(self) -> bool {
        matches!(self, Self::Up | Self::Down)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Nothing,
    Close,
    Capture(String),
    Toggle(Panel),
    Control(Option<Section>),
    ShowTimers,
    AddTimer(i64),
    StopTimer(u32),
    StopRecording,
    Launch(Mode),
    Workspace(i64),
    Window(String),
    NextWorkspace(String, i64),
    NextLayout(String, i64),
    NextMode(String),
    TileLayout(String, &'static str),
    TileMode(String, &'static str),
    ClickToFocus,
    Appearance,
    KeepAwake,
    Night,
    Brightness(String),
    BrightnessStep(String, i32),
    Quiet,
    ClockFormat,
    TrayOpen,
    Start(String),
    StartApp(String),
    Press(String, Press),
    Order(Order),
    Profile,
    OutputVolume,
    InputVolume,
    AppVolume(u32),
    Volume(Thing),
    ChannelVolume(Thing, usize),
    MixerTab(Tab),
    MixerFold(Fold),
    OutputStep(i32),
    InputStep(i32),
    OutputMute,
    InputMute,
    Expand(Section),
    AskPassword(String),
    Join(Option<String>),
    Link(Step),
    Month(i32),
    PickDay(u32),
    ClearNotes,
    CloseNote(u32, Reason),
    ActNote(u32, String),
    OpenNote(u32),
    SubMenu(Vec<usize>),
    Row(usize),
    Rows(i32),
    Paper(usize),
    PaperRows(i32),
    PaperGroup(usize),
    PapersFor(String),
    PaperMonitor(Option<String>),
    RandomPaper,
    ShortcutRows(i32),
    Session(Session),
    Decide(bool),
    Account(usize),
}
