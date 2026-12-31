use super::*;
use crate::Side;
use pulseaudio::protocol::port_info::{PortDirection, PortType};
use pulseaudio::protocol::{
    CardPortInfo, CardProfileInfo, SetCardProfileParams, write_ack_message, write_error,
    write_memblock, write_reply_message,
};
use std::cell::RefCell;
use std::rc::Rc;
use tokio::net::UnixListener;
use tokio::task::{LocalSet, spawn_local};

const NAME: &CStr = c"test";

fn text(words: &str) -> CString {
    CString::new(words).unwrap()
}

fn props(pairs: &[(Prop, &str)]) -> Props {
    let mut props = Props::new();
    for (name, value) in pairs {
        props.set(*name, text(value).as_c_str());
    }
    props
}

fn port_info(name: &str, available: PortAvailable) -> PortInfo {
    PortInfo {
        name: text(name),
        port_type: PortType::Unknown,
        description: Some(text(&name.to_uppercase())),
        dir: PortDirection::Output,
        priority: 1,
        available,
        availability_group: None,
    }
}

fn sink(index: u32, name: &str) -> SinkInfo {
    SinkInfo {
        channel_map: ChannelMap::stereo(),
        cvolume: ChannelVolume::norm(2),
        monitor_source_index: Some(100 + index),
        monitor_source_name: Some(text(&format!("{name}.monitor"))),
        name: text(name),
        ports: vec![
            port_info("speaker", PortAvailable::Unknown),
            port_info("phones", PortAvailable::No),
        ],
        active_port: 0,
        card_index: Some(7),
        ..SinkInfo::new_dummy(index)
    }
}

fn source(index: u32, name: &str, monitors: Option<u32>) -> SourceInfo {
    SourceInfo {
        index,
        name: text(name),
        channel_map: ChannelMap::mono(),
        cvolume: ChannelVolume::norm(1),
        monitor_of_sink_index: monitors,
        ..SourceInfo::default()
    }
}

fn player(index: u32, sink: u32) -> SinkInputInfo {
    SinkInputInfo {
        index,
        name: text("Song"),
        client_index: Some(3),
        sink_index: sink,
        channel_map: ChannelMap::stereo(),
        cvolume: ChannelVolume::norm(2),
        has_volume: true,
        volume_writable: true,
        props: props(&[(Prop::ApplicationName, "Player"), (Prop::MediaName, "Song")]),
        ..SinkInputInfo::default()
    }
}

fn recorder(index: u32, source: u32, id: &str) -> SourceOutputInfo {
    SourceOutputInfo {
        index,
        name: text("Call"),
        client_index: Some(3),
        source_index: source,
        channel_map: ChannelMap::mono(),
        cvolume: ChannelVolume::norm(1),
        has_volume: true,
        volume_writable: true,
        props: props(&[(Prop::ApplicationName, "Phone"), (Prop::ApplicationId, id)]),
        ..SourceOutputInfo::default()
    }
}

fn card_info(offset: u64) -> CardInfo {
    let profile = |name: &str, available| CardProfileInfo {
        name: text(name),
        description: Some(text(&name.to_uppercase())),
        priority: 1,
        available,
        num_sinks: 1,
        num_sources: 0,
    };
    CardInfo {
        index: 7,
        name: text("card"),
        props: props(&[(Prop::DeviceDescription, "Sound card")]),
        owner_module_index: None,
        driver: None,
        ports: vec![CardPortInfo {
            name: text("speaker"),
            port_type: PortType::Unknown,
            description: None,
            props: Props::new(),
            dir: PortDirection::Output,
            priority: 1,
            available: PortAvailable::Yes,
            availability_group: None,
            profiles: vec![text("stereo")],
            latency_offset: offset,
        }],
        profiles: vec![
            profile("off", 1),
            profile("stereo", 1),
            profile("surround", 0),
        ],
        active_profile: Some(text("stereo")),
    }
}

#[derive(Default)]
struct Server {
    heard: Vec<Command>,
    offset: u64,
    channels: u32,
}

impl Server {
    fn answer(&mut self, sequence: u32, command: Command) -> Vec<u8> {
        let mut bytes = Vec::new();
        let version = MAX_VERSION;
        macro_rules! reply {
            ($reply:expr) => {
                write_reply_message(&mut bytes, sequence, &$reply, version).unwrap()
            };
        }
        match command {
            Command::Auth(_) => reply!(AuthReply {
                version,
                use_memfd: false,
                use_shm: false,
            }),
            Command::GetServerInfo => reply!(ServerInfo {
                default_sink_name: Some(text("two")),
                default_source_name: Some(text("microphone")),
                ..ServerInfo::default()
            }),
            Command::GetSinkInfoList => reply!(vec![sink(1, "one"), sink(2, "two")]),
            Command::GetSourceInfoList => reply!(vec![
                source(5, "microphone", None),
                source(101, "one.monitor", Some(1)),
                source(102, "two.monitor", Some(2)),
            ]),
            Command::GetSinkInputInfoList => reply!(vec![
                player(20, 1),
                player(21, 2),
                SinkInputInfo {
                    client_index: None,
                    ..player(22, u32::MAX)
                },
            ]),
            Command::GetSourceOutputInfoList => reply!(vec![
                recorder(30, 5, "phone"),
                recorder(31, 102, "studio"),
                recorder(32, 5, METERS[0]),
                recorder(33, 5, METERS[1]),
            ]),
            Command::GetCardInfoList => reply!(vec![card_info(self.offset)]),
            Command::CreateRecordStream(_) => {
                self.channels += 1;
                let channel = self.channels;
                reply!(CreateRecordStreamReply {
                    channel,
                    stream_index: 40 + channel,
                    buffer_attr: BufferAttr::default(),
                    sample_spec: SampleSpec::default(),
                    channel_map: ChannelMap::mono(),
                    stream_latency: 0,
                    sink_index: 1,
                    sink_name: None,
                    suspended: false,
                    format: pulseaudio::protocol::FormatInfo::default(),
                });
                let mut samples = Vec::new();
                samples.extend(0.01_f32.to_le_bytes());
                samples.extend((-0.125_f32).to_le_bytes());
                write_memblock(&mut bytes, channel, &samples, 0).unwrap();
                self.heard.push(command);
            }
            Command::SetSinkPort(ref port) if port.port_name.as_bytes() == b"nothing" => {
                let error = pulseaudio::protocol::PulseError::NoEntity;
                write_error(&mut bytes, sequence, &error).unwrap();
            }
            Command::SetClientName(_) | Command::Subscribe(_) => {
                write_ack_message(&mut bytes, sequence).unwrap();
            }
            _ => {
                write_ack_message(&mut bytes, sequence).unwrap();
                self.heard.push(command);
            }
        }
        bytes
    }
}

async fn serve(mut stream: UnixStream, server: Rc<RefCell<Server>>) {
    let mut received = Vec::new();
    while stream.read_buf(&mut received).await.unwrap_or(0) > 0 {
        while received.len() >= DESCRIPTOR_SIZE
            && received.len() >= DESCRIPTOR_SIZE + number(&received, 0) as usize
        {
            let length = DESCRIPTOR_SIZE + number(&received, 0) as usize;
            let message: Vec<u8> = received.drain(..length).collect();
            let read = read_command_message(&mut Cursor::new(message), MAX_VERSION);
            let (sequence, command) = read.unwrap();
            let bytes = server.borrow_mut().answer(sequence, command);
            stream.write_all(&bytes).await.unwrap();
        }
    }
}

async fn with(offset: u64, work: impl AsyncFnOnce(Link, Rc<RefCell<Server>>)) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("native");
    let listener = UnixListener::bind(&path).unwrap();
    let server = Rc::new(RefCell::new(Server {
        offset,
        ..Server::default()
    }));
    let own = server.clone();
    let run = async move {
        spawn_local(async move {
            let (stream, _) = listener.accept().await.unwrap();
            serve(stream, own).await;
        });
        work(Link::open_at(&path, NAME).await.unwrap(), server).await;
    };
    LocalSet::new().run_until(run).await;
}

fn volumes(command: &Command) -> Vec<u32> {
    let volume = match command {
        Command::SetSinkVolume(params) | Command::SetSourceVolume(params) => &params.volume,
        Command::SetSinkInputVolume(params) | Command::SetSourceOutputVolume(params) => {
            &params.volume
        }
        other => panic!("{other:?} is not a volume"),
    };
    volume.channels().iter().map(Volume::as_u32).collect()
}

#[tokio::test]
async fn devices_streams_and_cards_are_read() {
    with(0, async |mut link, _| {
        let sound = link.read().await.unwrap();
        assert_eq!(sound.speaker().unwrap().name, "two");
        assert_eq!(sound.microphone().unwrap().name, "microphone");
        assert_eq!(sound.inputs.len(), 1);
        let ports = &sound.outputs[0].ports;
        assert_eq!((ports[0].is_missing, ports[1].is_missing), (false, true));
        assert_eq!(ports[1].title, "PHONES");
        assert_eq!(sound.outputs[0].port, Some(0));
        assert_eq!(sound.inputs[0].port, None);
        let sides: Vec<Side> = sound.outputs[0].channels.iter().map(|it| it.side).collect();
        assert_eq!(sides, [Side::FrontLeft, Side::FrontRight]);
        let players: Vec<_> = sound
            .apps
            .iter()
            .map(|it| (it.device, it.is_virtual))
            .collect();
        let output = |index| Some(Thing::new(Kind::Output, index));
        assert_eq!(
            players,
            [(output(1), false), (output(2), false), (None, true)]
        );
        assert_eq!(
            (&*sound.apps[0].app, &*sound.apps[0].title),
            ("Player", "Song")
        );
        let records: Vec<_> = sound.records.iter().map(|it| it.device).collect();
        assert_eq!(records, [Some(Thing::new(Kind::Input, 5)), output(2)]);
        assert_eq!(sound.recorders, ["Phone"]);
        let card = &sound.cards[0];
        assert_eq!((&*card.title, card.profile), ("Sound card", Some(1)));
        let missing: Vec<bool> = card.profiles.iter().map(|it| it.is_missing).collect();
        assert_eq!(missing, [false, false, true]);
    })
    .await;
}

#[tokio::test]
async fn a_card_with_a_negative_delay_is_read() {
    with((-50_000_i64) as u64, async |mut link, _| {
        let sound = link.read().await.unwrap();
        assert_eq!(sound.cards[0].profiles.len(), 3);
    })
    .await;
}

#[tokio::test]
async fn every_order_is_sent_as_its_command() {
    with(0, async |mut link, server| {
        let mut sound = link.read().await.unwrap();
        let output = Thing::new(Kind::Output, 1);
        let input = Thing::new(Kind::Input, 5);
        let player = Thing::new(Kind::Player, 20);
        let recorder = Thing::new(Kind::Recorder, 30);
        for order in [
            Order::Channel(output, 0, 0.5),
            Order::Channel(output, 1, 0.25),
            Order::Volume(output, 1.0),
            Order::Volume(input, 0.5),
            Order::Volume(player, 1.5),
            Order::Volume(recorder, 0.0),
        ] {
            link.follow(order, &mut sound).await.unwrap();
        }
        let heard: Vec<Vec<u32>> = server.borrow().heard.iter().map(volumes).collect();
        let wanted: [&[u32]; 6] = [
            &[32768, 65536],
            &[32768, 16384],
            &[65536, 32768],
            &[32768],
            &[98304, 98304],
            &[0],
        ];
        assert_eq!(heard, wanted);
        server.borrow_mut().heard.clear();
        for order in [
            Order::Mute(recorder, true),
            Order::Move(player, Thing::new(Kind::Output, 2)),
            Order::Move(recorder, Thing::new(Kind::Output, 2)),
            Order::Move(recorder, input),
            Order::Port(output, "phones".into()),
            Order::Port(input, "line".into()),
            Order::Profile(7, "off".into()),
            Order::UseInput("microphone".into()),
        ] {
            link.follow(order, &mut sound).await.unwrap();
        }
        let moved = |index, name: &str| MoveStreamParams {
            index: Some(index),
            device_index: None,
            device_name: Some(text(name)),
        };
        let port = |index, name: &str| SetPortParams {
            index: Some(index),
            name: None,
            port_name: text(name),
        };
        let wanted = [
            Command::SetSourceOutputMute(SetStreamMuteParams {
                index: 30,
                mute: true,
            }),
            Command::MoveSinkInput(moved(20, "two")),
            Command::MoveSourceOutput(moved(30, "two.monitor")),
            Command::MoveSourceOutput(moved(30, "microphone")),
            Command::SetSinkPort(port(1, "phones")),
            Command::SetSourcePort(port(5, "line")),
            Command::SetCardProfile(SetCardProfileParams {
                card_index: Some(7),
                card_name: None,
                profile_name: text("off"),
            }),
            Command::SetDefaultSource(text("microphone")),
        ];
        assert_eq!(server.borrow().heard, wanted);
        assert_eq!(sound.outputs[0].port, Some(1));
        assert_eq!(sound.cards[0].profile, Some(0));
        let refused = link.follow(Order::Port(output, "nothing".into()), &mut sound);
        assert_eq!(refused.await.unwrap_err().to_string(), "NoEntity");
    })
    .await;
}

#[tokio::test]
async fn streams_of_the_usual_output_follow_it_and_others_stay() {
    with(0, async |mut link, server| {
        let mut sound = link.read().await.unwrap();
        let order = Order::UseOutput("one".into());
        link.follow(order, &mut sound).await.unwrap();
        let heard = server.borrow();
        let moved = heard.heard.iter().filter_map(|command| match command {
            Command::MoveSinkInput(params) => params.index,
            _ => None,
        });
        assert_eq!(moved.collect::<Vec<_>>(), [21, 22]);
        assert_eq!(
            heard.heard.last(),
            Some(&Command::SetDefaultSink(text("one")))
        );
    })
    .await;
}

#[tokio::test]
async fn levels_are_measured_only_while_someone_listens() {
    with(0, async |mut link, server| {
        let mut sound = link.read().await.unwrap();
        assert!(!link.is_listening());
        let listen = |to, all| Order::Listen { to, all };
        let streams = |server: &Server| -> Vec<(Option<CString>, Option<u32>)> {
            let streams = server.heard.iter().filter_map(|command| match command {
                Command::CreateRecordStream(params) => {
                    assert!(params.flags.peak_detect && params.sample_spec.sample_rate == PEAKS);
                    assert!(is_meter(&params.props));
                    Some((params.source_name.clone(), params.direct_on_input_index))
                }
                _ => None,
            });
            streams.collect()
        };
        let order = listen(Some(Kind::Player), false);
        link.follow(order, &mut sound).await.unwrap();
        let one = (Some(text("one.monitor")), Some(20));
        let two = (Some(text("two.monitor")), Some(21));
        assert_eq!(streams(&server.borrow()), [one, two]);
        link.read().await.unwrap();
        let levels = link.levels();
        assert_eq!(levels[&Thing::new(Kind::Player, 20)], 0.5);
        assert_eq!(levels.len(), 2);
        assert_eq!(link.levels()[&Thing::new(Kind::Player, 20)], 0.42);
        assert_eq!(server.borrow().heard.len(), 2);

        server.borrow_mut().heard.clear();
        let order = listen(Some(Kind::Player), true);
        link.follow(order, &mut sound).await.unwrap();
        assert_eq!(streams(&server.borrow()), [(None, Some(22))]);

        server.borrow_mut().heard.clear();
        let order = listen(Some(Kind::Recorder), false);
        link.follow(order, &mut sound).await.unwrap();
        let heard = streams(&server.borrow());
        assert_eq!(
            heard,
            [
                (Some(text("microphone")), None),
                (Some(text("two.monitor")), None)
            ]
        );
        let is_gone = |command: &&Command| matches!(command, Command::DeleteRecordStream(_));
        assert_eq!(server.borrow().heard.iter().filter(is_gone).count(), 3);

        server.borrow_mut().heard.clear();
        link.follow(listen(None, false), &mut sound).await.unwrap();
        assert!(!link.is_listening() && link.levels().is_empty());
        assert_eq!(server.borrow().heard.iter().filter(is_gone).count(), 2);
    })
    .await;
}
