use super::{Place, build, window};
use crate::config::{Config, MODULES};
use crate::desktop::{Monitor, Named, Workspace};
use crate::dialog::{Confirmation, Dialog};
use crate::launcher::{Launcher, Mode, Question};
use crate::links::Form;
use crate::look::Look;
use crate::message::{Panel, Section};
use crate::mixer::{Fold, Tab};
use crate::papers::{Paper, Papers};
use crate::services::bluetooth::Device as Headset;
use crate::services::commands::Output;
use crate::services::join::{Method, Security};
use crate::services::light::{Light, Way};
use crate::services::media::Player;
use crate::services::network::Point;
use crate::services::notes::{Note, Urgency};
use crate::services::pairing::{Ask, Pairing};
use crate::services::polkit::{Login, Prompt, Remark, User};
use crate::services::power::{Battery, Charge};
use crate::services::secrets::{Asked, Field};
use crate::services::sound::{Card, Channel, Device, Kind, Port, Profile, Side, Stream, Thing};
use crate::services::tray::{Check, Entry, Item, Menu};
use crate::services::vpn::{Link, Vpn};
use crate::shortcuts::Shortcuts;
use crate::state::State;
use crate::system::Disk;
use accesskit::{Action, Node as Known, TreeId, TreeInfo, TreeUpdate};
use accesskit_consumer::Tree;
use std::os::unix::net::UnixStream;
use std::time::Instant;
use zestshell_ui::{Board, Fonts, Frame, Icon, Role, Size};

const PANELS: [Panel; 12] = [
    Panel::Launcher,
    Panel::Papers,
    Panel::Control,
    Panel::Calendar,
    Panel::Notes,
    Panel::System,
    Panel::Media,
    Panel::Menu,
    Panel::Power,
    Panel::Tiling,
    Panel::Shortcuts,
    Panel::Mixer,
];

const SECTIONS: [Section; 9] = [
    Section::Outputs,
    Section::Inputs,
    Section::Apps,
    Section::Wifi,
    Section::Bluetooth,
    Section::Profiles,
    Section::Lights,
    Section::Vpn,
    Section::Wired,
];

const ACTIONS: [Action; 7] = [
    Action::Click,
    Action::Focus,
    Action::ShowContextMenu,
    Action::SetValue,
    Action::Increment,
    Action::Expand,
    Action::Collapse,
];

fn empty(text: &str) -> State {
    let (orders, _) = tokio::sync::mpsc::unbounded_channel();
    let mut state = State::bare(Config::read(text).unwrap(), Look::default(), orders);
    state.now = 1_798_441_860;
    state
}

fn device(title: &str) -> Device {
    let port = |name: &str, is_missing| Port {
        name: name.into(),
        title: name.into(),
        is_missing,
    };
    Device {
        title: title.into(),
        name: title.into(),
        volume: 0.4,
        channels: channels(0.4),
        ports: vec![port("Front", false), port("Rear", true)],
        port: Some(0),
        monitor: Some(format!("{title}.monitor")),
        card: Some(1),
        ..Device::default()
    }
}

fn channels(volume: f32) -> Vec<Channel> {
    let sides = [Side::FrontLeft, Side::FrontRight].into_iter();
    sides.map(|side| Channel { side, volume }).collect()
}

fn stream(index: u32, app: &str, device: Thing) -> Stream {
    Stream {
        index,
        app: app.into(),
        title: "Song".into(),
        volume: 0.5,
        channels: channels(0.5),
        device: Some(device),
        ..Stream::default()
    }
}

fn note(id: u32) -> Note {
    Note {
        id,
        app: "Mail".into(),
        title: format!("Letter {id}"),
        body: "From the bank".into(),
        actions: vec![("open".into(), "Open".into())],
        ..Note::default()
    }
}

fn entry(id: i32, label: &str, check: Option<Check>, children: Vec<Entry>) -> Entry {
    Entry::Item {
        id,
        label: label.into(),
        is_enabled: true,
        check,
        icon: None,
        children,
    }
}

fn login(prompt: Option<Prompt>) -> Login {
    let user = |id: u32| User {
        id,
        name: format!("user{id}"),
        label: format!("User {id}"),
    };
    Login {
        id: 1,
        message: "A password is needed".into(),
        users: vec![user(1), user(2)],
        prompt,
        ..Login::default()
    }
}

fn fill_desktop(state: &mut State) {
    let named = |id: i64| Named {
        id,
        name: id.to_string(),
    };
    let monitor = |name: &str| Monitor {
        name: name.into(),
        width: 2560,
        height: 1440,
        scale: 1.0,
        active_workspace: named(1),
        focused: name == "A",
        ..Monitor::default()
    };
    state.desktop.monitors = vec![monitor("A"), monitor("B")];
    state.desktop.casts = 1;
    state.desktop.workspaces = (1..=3)
        .map(|id| Workspace {
            id,
            name: id.to_string(),
            monitor: "A".into(),
            windows: u32::from(id == 1),
            title: "Editor".into(),
            mode: "tiled".into(),
            layout: "split".into(),
            ..Workspace::default()
        })
        .collect();
    state.system.memory_total = 64 << 30;
    state.system.temperature = Some(41.0);
    state.system.disks = vec![Disk {
        path: "/".into(),
        free: 111 << 30,
        total: 465 << 30,
    }];
}

fn fill_devices(state: &mut State) {
    state.sound.outputs = vec![device("Speaker"), device("Headphones")];
    state.sound.outputs[1].index = 1;
    state.sound.inputs = vec![device("Microphone")];
    (state.sound.output, state.sound.input) = (Some(0), Some(0));
    let output = Thing::new(Kind::Output, 0);
    state.sound.apps = vec![stream(0, "Player", output)];
    state.sound.records = vec![
        stream(1, "Call", Thing::new(Kind::Input, 0)),
        stream(2, "Recorder", output),
    ];
    let profile = |name: &str, is_missing| Profile {
        name: name.into(),
        title: name.into(),
        is_missing,
    };
    state.sound.cards = vec![Card {
        index: 1,
        title: "Sound card".into(),
        profiles: vec![profile("Stereo", false), profile("Surround", true)],
        profile: Some(0),
        ..Card::default()
    }];
    state.sound.recorders = vec!["Call".into()];
    state.cameras = vec!["Call".into()];
    state.battery = Some(Battery::default());
    state.devices = vec![Charge {
        name: "Mouse".into(),
        part: Some(0.5),
        ..Charge::default()
    }];
    state.profiles.active = "balanced".into();
    state.profiles.names = vec!["balanced".into(), "performance".into()];
    let light = |monitor: &str| Light {
        monitor: monitor.into(),
        part: 0.5,
        way: Way::Lamp,
    };
    state.lights = vec![light("A"), light("B")];
    state.has_gamma = true;
}

fn fill_connections(state: &mut State) {
    let point = |name: &str, is_active: bool| Point {
        name: name.into(),
        strength: 70,
        is_secure: true,
        is_active,
        is_known: false,
        needs_login: name == "Office",
    };
    let network = &mut state.network;
    (network.is_there, network.has_wifi, network.wifi_is_on) = (true, true, true);
    network.wired = Some("Cable".into());
    network.points = vec![
        point("Home", true),
        point("Cafe", false),
        point("Office", false),
    ];
    let vpn = |name: &str, link: Link| Vpn {
        path: format!("/{name}"),
        name: name.into(),
        link,
        was_last: false,
    };
    network.vpns = vec![vpn("Work", Link::On), vpn("Travel", Link::Off)];
    let headset = |name: &str, is_paired: bool| Headset {
        path: format!("/{name}"),
        name: name.into(),
        is_paired,
        ..Headset::default()
    };
    let bluetooth = &mut state.bluetooth;
    (bluetooth.is_there, bluetooth.is_on) = (true, true);
    bluetooth.devices = vec![headset("Headset", true), headset("Watch", false)];
}

pub fn full(text: &str) -> State {
    let mut state = empty(text);
    fill_desktop(&mut state);
    fill_devices(&mut state);
    fill_connections(&mut state);
    let player = |name: &str| Player {
        name: name.into(),
        app: name.into(),
        title: "Song".into(),
        has_next: true,
        has_previous: true,
        ..Player::default()
    };
    state.players = vec![player("one"), player("two")];
    state.tray = vec![
        Item {
            address: "a".into(),
            title: "Chat".into(),
            needs_attention: true,
            ..Item::default()
        },
        Item {
            address: "b".into(),
            ..Item::default()
        },
    ];
    state.menu = Some(Menu {
        address: "a".into(),
        entries: vec![
            entry(1, "Show", None, Vec::new()),
            Entry::Line,
            entry(2, "Sound", Some(Check::Box(true)), Vec::new()),
            entry(3, "Away", Some(Check::Radio(false)), Vec::new()),
            entry(4, "More", None, vec![entry(5, "Deeper", None, Vec::new())]),
        ],
    });
    state.recording = Some(state.now - 20);
    state.timers.add("", state.now + 60, state.now).unwrap();
    state.timers.add("Tea", state.now + 90, state.now).unwrap();
    let now = Instant::now();
    let config = state.config.notifications.clone();
    state.notes.add(note(1), &config, false, now);
    let alarm = Note {
        urgency: Urgency::Critical,
        ..Note::default()
    };
    state
        .notes
        .add(Note { id: 2, ..alarm }, &config, false, now);
    let paper = |name: &str| Paper {
        path: name.into(),
        modified: 0,
        size: 0,
        group: "Hills".into(),
    };
    let papers = vec![paper("/one.png"), paper("/two.mp4")];
    state.papers = Some(Papers::new(papers, Some("/one.png".into())));
    state.shortcuts = Some(Shortcuts::usual());
    state.launcher = Some(Launcher::ask(Question {
        prompt: "Colour".into(),
        message: "Choose one".into(),
        choices: vec!["Red".into(), "Blue".into()],
        ..Question::default()
    }));
    state
}

struct Reader {
    fonts: Fonts,
    seen: usize,
}

impl Reader {
    fn new() -> Self {
        Self {
            fonts: Fonts::new("sans-serif"),
            seen: 0,
        }
    }

    fn read(&mut self, state: &State, place: &Place) -> Vec<Known> {
        let (role, title) = window(state, place).unwrap();
        assert!(!title.is_empty(), "{place:?}");
        let mut board = Board::default();
        board.show(build(state, place));
        let frame = Frame {
            name: "window",
            title: &title,
            role,
            at: (0.0, 0.0),
            size: Size::new(2560.0, 1440.0),
            scale: 1.0,
        };
        let outline = board.outline(&frame, &mut self.fonts);
        let nodes: Vec<Known> = outline.nodes.iter().map(|(_, node)| node.clone()).collect();
        for node in &nodes {
            let does = ACTIONS.iter().any(|action| node.supports_action(*action));
            let name = node.label().or(node.value()).unwrap_or_default();
            let is_named = name.chars().any(char::is_alphanumeric);
            assert!(
                !does || is_named,
                "a node of {place:?} has no name: {node:?}"
            );
            self.seen += usize::from(does);
        }
        let update = TreeUpdate {
            nodes: outline.nodes,
            tree: Some(TreeInfo::new(outline.id)),
            tree_id: TreeId::ROOT,
            focus: outline.focus.unwrap_or(outline.id),
        };
        assert!(Tree::new(update, true).state().focus().is_some());
        nodes
    }

    fn popup(&mut self, state: &State, panel: Panel) -> Vec<Known> {
        self.read(state, &Place::Popup(panel, "A".into(), None, 1))
    }
}

fn folds(state: &State) -> Vec<Fold> {
    let kinds = [Kind::Output, Kind::Input, Kind::Player, Kind::Recorder];
    let things = kinds.into_iter().flat_map(|kind| {
        let devices = state.sound.devices(kind).iter().map(|one| one.index);
        let streams = state.sound.streams(kind).iter().map(|one| one.index);
        let all: Vec<u32> = devices.chain(streams).collect();
        all.into_iter().map(move |index| Thing::new(kind, index))
    });
    things
        .flat_map(|thing| [Fold::Channels(thing), Fold::Choice(thing)])
        .chain([Fold::Profiles(1), Fold::Virtual])
        .collect()
}

fn names(nodes: &[Known]) -> Vec<&str> {
    let named = nodes.iter().skip(1);
    named.filter_map(|node| node.label()).collect()
}

fn bar(more: &str) -> String {
    let mut modules = MODULES.to_vec();
    modules.push("pad");
    format!(
        "[bar]\nleft = []\ncentre = []\nright = {modules:?}\n{more}\n\
         [apps]\npinned = [\"editor\"]\n\
         [commands.pad]\nrun = \"a\"\nicon = \"gamepad-2\"\nclick = \"b\"\nlongest = \"100%\"\n"
    )
}

#[test]
fn every_control_of_the_bar_has_a_name() {
    let mut reader = Reader::new();
    let place = Place::Bar("A".into());
    for label in ["name", "place", "dots", "apps"] {
        for more in ["", "place = \"left\"", "style = \"solid\""] {
            let text = bar(more) + &format!("[workspaces]\nlabels = \"{label}\"\n");
            for mut state in [empty(&text), full(&text)] {
                for is_open in [true, false] {
                    state.tray_is_open = is_open;
                    reader.read(&state, &place);
                }
                let output = Output {
                    text: "\u{f00c}".into(),
                    ..Output::default()
                };
                state.outputs.insert("pad".into(), output);
                reader.read(&state, &place);
            }
        }
    }
    assert!(reader.seen > 1000, "{}", reader.seen);
}

#[test]
fn the_parts_of_the_bar_have_short_names() {
    let nodes = Reader::new().read(&full(&bar("")), &Place::Bar("A".into()));
    let names = names(&nodes);
    for name in [
        "Launcher",
        "editor",
        "Workspace 1",
        "Quick settings",
        "Notifications",
        "Chat",
        "Tray icon",
        "System",
        "Media",
        "Power",
        "Volume, 40%",
        "Dark colours",
        "pad",
    ] {
        assert!(names.contains(&name), "{name} is not in {names:?}");
    }
    let quick = nodes.iter().find(|it| it.label() == Some("Quick settings"));
    let about = quick.and_then(Known::description).unwrap();
    assert!(about.contains("Speaker, 40%"), "{about}");
}

#[test]
fn every_control_of_every_panel_has_a_name() {
    let mut reader = Reader::new();
    for mut state in [empty(""), full("")] {
        for panel in PANELS {
            reader.popup(&state, panel);
        }
        for section in SECTIONS {
            state.section = Some(section);
            reader.popup(&state, Panel::Control);
        }
        for tab in Tab::ALL {
            state.mixer.show(tab);
            for fold in folds(&state) {
                state.mixer.turn(fold);
                reader.popup(&state, Panel::Mixer);
            }
        }
        state.password = Some(("Cafe".into(), "secret".into()));
        state.bluetooth.is_searching = true;
        state.sound.outputs.clear();
        (state.sound.output, state.sound.input) = (None, None);
        state.section = Some(Section::Wifi);
        reader.popup(&state, Panel::Control);
        state.menu_path = vec![4];
        reader.popup(&state, Panel::Menu);
        for player in &mut state.players {
            (player.is_playing, player.has_next) = (true, false);
        }
        reader.popup(&state, Panel::Media);
        if let Some(launcher) = &mut state.launcher {
            launcher.mode = Mode::Apps;
            launcher.sum = Some("42".into());
        }
        reader.popup(&state, Panel::Launcher);
        state.launcher = Some(Launcher::open(Mode::Emoji, ""));
        let nodes = reader.popup(&state, Panel::Launcher);
        let options = nodes
            .iter()
            .filter(|node| node.role() == Role::ListBoxOption);
        assert!(options.count() > 20);
    }
    assert!(reader.seen > 300, "{}", reader.seen);
}

#[test]
fn every_control_of_a_dialog_has_a_name() {
    let mut reader = Reader::new();
    let mut state = full("");
    let (asker, _answer) = UnixStream::pair().unwrap();
    let about = Confirmation {
        question: "Keep these display settings?".into(),
        seconds: 20,
        ..Confirmation::default()
    };
    state.confirm(about, asker);
    let nodes = reader.read(&state, &Place::Dialog(Dialog::Confirm, "A".into()));
    assert_eq!(nodes[0].label(), Some("Keep these display settings?"));
    let hidden = |is_shown| Prompt {
        text: "Password".into(),
        is_shown,
    };
    for prompt in [None, Some(hidden(false)), Some(hidden(true))] {
        state.login = Some(login(prompt));
        reader.read(&state, &Place::Dialog(Dialog::Login, "A".into()));
        let login = state.login.as_mut().unwrap();
        login.is_stopped = true;
        login.remark = Some(Remark {
            text: "That was wrong".into(),
            is_error: true,
        });
        let nodes = reader.read(&state, &Place::Dialog(Dialog::Login, "A".into()));
        let live = nodes.iter().find(|node| node.live().is_some()).unwrap();
        assert_eq!(live.value(), Some("That was wrong"));
    }
}

#[test]
fn every_control_of_a_connection_dialog_has_a_name() {
    let mut reader = Reader::new();
    let mut state = full("");
    for name in [None, Some("Office".to_owned())] {
        for security in [Security::Open, Security::Personal, Security::Enterprise] {
            let title = match (&name, security) {
                (None, _) => "Hidden network",
                (Some(_), Security::Enterprise) => "Log in to Office",
                (Some(_), _) => "Connect to Office",
            };
            for method in [Method::Peap, Method::Ttls, Method::Tls] {
                for is_waiting in [false, true] {
                    let mut form = Form::new(name.clone());
                    (form.join.security, form.join.method) = (security, method);
                    form.join.password.add("secret");
                    form.is_waiting = is_waiting;
                    state.links.form = Some(form);
                    let place = Place::Dialog(Dialog::Join, "A".into());
                    let nodes = reader.read(&state, &place);
                    assert_eq!(nodes[0].label(), Some(title));
                    assert!(!format!("{nodes:?}").contains("secret"));
                }
            }
        }
    }
    let field = |label: &str, is_shown: bool| Field {
        label: label.into(),
        is_shown,
        ..Field::default()
    };
    state.links.asked = Some(Asked {
        name: "Work".into(),
        is_vpn: true,
        fields: vec![field("Password", false), field("Code", true)],
        ..Asked::default()
    });
    let nodes = reader.read(&state, &Place::Dialog(Dialog::Secrets, "A".into()));
    assert_eq!(nodes[0].label(), Some("Password for Work"));
    let kinds: Vec<Role> = nodes
        .iter()
        .map(Known::role)
        .filter(|role| matches!(role, Role::PasswordInput | Role::TextInput))
        .collect();
    assert_eq!(kinds, [Role::PasswordInput, Role::TextInput]);
}

#[test]
fn a_pairing_tells_its_code() {
    let mut reader = Reader::new();
    let mut state = full("");
    for (ask, code) in [
        (Ask::Pin, None),
        (Ask::Passkey, None),
        (Ask::ShownPin("0042".into()), Some("0 0 4 2")),
        (Ask::ShownPasskey(12, 2), Some("0 0 0 0 1 2")),
        (Ask::Same(123_456), Some("1 2 3 4 5 6")),
        (Ask::Pair, None),
        (Ask::Service("Calls".into()), None),
    ] {
        state.links.pairing = Some(Pairing {
            id: 1,
            device: "/a".into(),
            name: "Keyboard".into(),
            ask,
            is_own: true,
        });
        let place = Place::Dialog(Dialog::Pairing, "A".into());
        let nodes = reader.read(&state, &place);
        assert!(nodes[0].label().unwrap().contains("Keyboard"));
        if let Some(code) = code {
            assert!(nodes.iter().any(|node| node.value() == Some(code)));
        }
    }
}

#[test]
fn a_password_is_not_told() {
    let mut state = full("");
    state.password = Some(("Cafe".into(), "secret".into()));
    state.section = Some(Section::Wifi);
    let mut reader = Reader::new();
    let mut nodes = reader.popup(&state, Panel::Control);
    state.secret.add("secret");
    state.login = Some(login(Some(Prompt::default())));
    nodes.extend(reader.read(&state, &Place::Dialog(Dialog::Login, "A".into())));
    let fields: Vec<&Known> = nodes
        .iter()
        .filter(|node| node.role() == Role::PasswordInput)
        .collect();
    assert_eq!(fields.len(), 2);
    assert!(fields.iter().all(|field| field.value() == Some("••••••")));
    assert!(!format!("{nodes:?}").contains("secret"));
}

#[test]
fn notes_and_the_volume_are_announced() {
    use zestshell_ui::Live;
    let mut reader = Reader::new();
    let mut state = full("");
    let nodes = reader.read(&state, &Place::Toasts("A".into()));
    let live: Vec<_> = nodes
        .iter()
        .filter(|node| node.role() == Role::Alert)
        .map(|node| (node.label().unwrap(), node.live().unwrap()))
        .collect();
    let wanted = [
        ("Notification", Live::Assertive),
        ("Mail, Letter 1, From the bank", Live::Polite),
    ];
    assert_eq!(live, wanted);
    state.now += 3600;
    let later = reader.read(&state, &Place::Toasts("A".into()));
    assert_eq!(names(&later), names(&nodes));
    for (icon, title, part, words) in [
        (Icon::Volume2, "45%", Some(0.45), "Volume: 45%"),
        (Icon::Sun, "20%", Some(0.2), "Brightness: 20%"),
        (Icon::Clipboard, "Copied", None, "Copied"),
    ] {
        state.show_osd(icon, title.into(), part);
        let nodes = reader.read(&state, &Place::Osd("A".into()));
        assert_eq!(nodes[1].label(), Some(words));
        assert_eq!(nodes[1].live(), Some(Live::Polite));
    }
}

#[test]
fn every_battery_is_in_the_quick_settings() {
    let mut state = full("");
    state.devices = ["Headset 7", "Mouse 5"]
        .map(|name| Charge {
            name: name.into(),
            part: Some(0.5),
            ..Charge::default()
        })
        .into();
    state.section = None;
    let nodes = Reader::new().popup(&state, Panel::Control);
    let shown: Vec<String> = nodes
        .iter()
        .filter_map(Known::value)
        .map(Into::into)
        .collect();
    assert!(
        shown.iter().any(|name| name == "Headset 7") && shown.iter().any(|name| name == "Mouse 5"),
        "{shown:?}"
    );
}

#[test]
fn no_kind_of_panel_is_left_out() {
    let known = |panel: Panel| match panel {
        Panel::Launcher
        | Panel::Papers
        | Panel::Control
        | Panel::Calendar
        | Panel::Notes
        | Panel::System
        | Panel::Media
        | Panel::Menu
        | Panel::Power
        | Panel::Tiling
        | Panel::Shortcuts
        | Panel::Mixer => PANELS.contains(&panel),
    };
    assert!(PANELS.into_iter().all(known));
    let known = |section: Section| match section {
        Section::Outputs
        | Section::Inputs
        | Section::Apps
        | Section::Wifi
        | Section::Bluetooth
        | Section::Profiles
        | Section::Lights
        | Section::Vpn
        | Section::Wired => SECTIONS.contains(&section),
    };
    assert!(SECTIONS.into_iter().all(known));
}
