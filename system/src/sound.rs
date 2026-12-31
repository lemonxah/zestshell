use crate::{bus, percent};
use serde_json::Value;
use std::ffi::CStr;
use std::time::Duration;
use zestshell_common::shell;
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Button, Changes, Choice, Field, Group, Page};
use zestshell_sound::{Card, Device, Kind, LOUDEST, Link, Order, Problem, Sound, Thing};

const ID: &str = "sound.";
const NAME: &CStr = c"zestshell-system";
const LONGEST: Duration = Duration::from_secs(10);
const TOGETHER: Duration = Duration::from_millis(500);
const AGAIN: Duration = Duration::from_secs(10);
const SIDES: [(Kind, &str); 2] = [(Kind::Output, "sink"), (Kind::Input, "source")];

fn id(part: &str, what: &str, name: &str) -> String {
    format!("{ID}{part}.{what}.{name}")
}

fn part_of(kind: Kind) -> &'static str {
    let known = SIDES.into_iter().find(|(known, _)| *known == kind);
    known.map_or("", |(_, part)| part)
}

fn usual(sound: &Sound, kind: Kind) -> Option<&Device> {
    let known = match kind {
        Kind::Input => sound.microphone(),
        _ => sound.speaker(),
    };
    known.or(sound.devices(kind).first())
}

fn labelled(title: &str, is_missing: bool, missing: &str) -> String {
    if is_missing {
        format!("{title} · {missing}")
    } else {
        title.to_owned()
    }
}

fn levels(device: &Device, part: &str) -> Vec<Field> {
    let id = |what: &str| id(part, what, &device.name);
    let most = f64::from(LOUDEST) * 100.0;
    let volume = f64::from(device.volume * 100.0).round().clamp(0.0, most);
    let volume = Field::number(&id("volume"), "Volume", volume, volume, (0.0, most, 1.0)).unit("%");
    let balance = device.balance().map(|balance| {
        let balance = f64::from(balance * 100.0).round();
        Field::number(
            &id("balance"),
            "Balance",
            balance,
            0.0,
            (-100.0, 100.0, 5.0),
        )
        .unit("%")
        .help("Below 0 the left side is louder, above 0 the right one.")
    });
    let muted = Field::toggle(&id("mute"), "Muted", device.is_muted, false);
    let fields = [Some(volume), Some(muted), balance];
    fields.into_iter().flatten().collect()
}

fn side(sound: &Sound, kind: Kind) -> Option<Group> {
    let part = part_of(kind);
    let chosen = format!("{ID}{part}.device");
    let devices = sound.devices(kind);
    let options = devices.iter();
    let options = options.map(|device| Choice::new(&device.name, &device.title));
    let own = &usual(sound, kind)?.name;
    let mut fields = vec![Field::choice(&chosen, "Device", own, "", options.collect())];
    for device in devices {
        fields.extend(levels(device, part).into_iter().map(|field| {
            let mut field = field.when(&chosen, &[&device.name]);
            if let Some(when) = &mut field.when {
                when.hides = true;
            }
            field
        }));
    }
    let title = if kind == Kind::Input {
        "Input"
    } else {
        "Output"
    };
    Some(Group::new(title, fields))
}

fn ports(sound: &Sound, card: &Card) -> Vec<Field> {
    let of = |kind: Kind| {
        let devices = sound.devices(kind).iter();
        let own = devices.filter(|one| one.card == Some(card.index) && !one.ports.is_empty());
        let own: Vec<&Device> = own.collect();
        let is_alone = own.len() == 1;
        let label = if kind == Kind::Input {
            "Input port"
        } else {
            "Output port"
        };
        own.into_iter().map(move |device| {
            let options = device.ports.iter().map(|port| {
                let label = labelled(&port.title, port.is_missing, "Not plugged in");
                Choice::new(&port.name, label)
            });
            let port = device.port.and_then(|at| device.ports.get(at));
            let port = port.map_or("", |port| port.name.as_str());
            let id = id(part_of(kind), "port", &device.name);
            if is_alone {
                Field::choice(&id, label, port, "", options.collect())
            } else {
                Field::choice(&id, &device.title, port, "", options.collect())
                    .named()
                    .help(label)
            }
        })
    };
    of(Kind::Output).chain(of(Kind::Input)).collect()
}

fn hardware(sound: &Sound, card: &Card) -> Group {
    let options = card.profiles.iter().map(|profile| {
        let label = labelled(&profile.title, profile.is_missing, "Not available");
        Choice::new(&profile.name, label)
    });
    let active = card.profile.and_then(|at| card.profiles.get(at));
    let active = active.map_or("", |profile| profile.name.as_str());
    let id = id("card", "profile", &card.name);
    let mut fields = vec![
        Field::choice(&id, "Profile", active, "", options.collect())
            .help("Which outputs and inputs the device has."),
    ];
    fields.extend(ports(sound, card));
    Group::new(&card.title, fields).named()
}

fn described(sound: &Sound, has_mixer: bool) -> Option<Page> {
    let sides = SIDES.into_iter();
    let mut groups: Vec<Group> = sides.filter_map(|(kind, _)| side(sound, kind)).collect();
    groups.extend(sound.cards.iter().map(|card| hardware(sound, card)));
    if groups.is_empty() {
        return None;
    }
    Some(Page {
        buttons: vec![Button::new("sound.mixer", "Open the mixer").only_if(has_mixer)],
        ..Page::new("Sound", groups)
    })
}

fn with<T>(work: impl AsyncFnOnce(&mut Link) -> Result<T, Problem>) -> Result<T, String> {
    bus::wait(async {
        let work = async { work(&mut Link::open(NAME).await?).await };
        match tokio::time::timeout(LONGEST, work).await {
            Ok(done) => done.map_err(|error| format!("Sound: {error}")),
            Err(_) => Err("The sound server does not answer".into()),
        }
    })
}

pub fn page() -> Option<Page> {
    let sound = with(async |link| link.read().await).ok()?;
    described(&sound, shell::is_running())
}

fn order(sound: &Sound, id: &str, value: &Value) -> Option<Vec<Order>> {
    let (part, rest) = id.split_once('.')?;
    let (what, name) = rest.split_once('.').unwrap_or((rest, ""));
    let text = value.as_str().unwrap_or_default().to_owned();
    if part == "card" {
        let card = sound.cards.iter().find(|card| card.name == name)?;
        return Some(vec![Order::Profile(card.index, text)]);
    }
    let (kind, _) = SIDES.into_iter().find(|(_, known)| *known == part)?;
    if what == "device" {
        return Some(vec![match kind {
            Kind::Input => Order::UseInput(text),
            _ => Order::UseOutput(text),
        }]);
    }
    let mut devices = sound.devices(kind).iter();
    let device = devices.find(|device| device.name == name)?;
    let thing = Thing::new(kind, device.index);
    let part = percent(value) as f32 / 100.0;
    Some(match what {
        "volume" => vec![Order::Volume(thing, part)],
        "mute" => vec![Order::Mute(thing, value == true)],
        "port" => vec![Order::Port(thing, text)],
        "balance" => {
            let channels = device.balanced(part).into_iter();
            let channels = channels.map(|(at, volume)| Order::Channel(thing, at, volume));
            channels.collect()
        }
        _ => return None,
    })
}

fn orders(sound: &Sound, changes: &Changes) -> Result<Vec<Order>, String> {
    let own = changes.iter();
    let own = own.filter_map(|(id, value)| Some((id.strip_prefix(ID)?, value)));
    let (cards, devices): (Vec<_>, Vec<_>) = own.partition(|(id, _)| id.starts_with("card."));
    let mut all = Vec::new();
    for (id, value) in devices.into_iter().chain(cards) {
        all.extend(order(sound, id, value).ok_or("The device is not there any more")?);
    }
    Ok(all)
}

pub fn apply(changes: &Changes) -> Result<(), String> {
    if !changes.keys().any(|id| id.starts_with(ID)) {
        return Ok(());
    }
    with(async |link| {
        let mut sound = link.read().await?;
        for order in orders(&sound, changes)? {
            link.follow(order, &mut sound).await?;
        }
        Ok(())
    })
}

pub fn run(name: &str) -> Result<(), String> {
    match name {
        "mixer" => shell::tell(&["mixer"]).map(drop),
        _ => Err(format!("{name} is not known")),
    }
}

fn without_streams(sound: Sound) -> Sound {
    Sound {
        outputs: sound.outputs,
        inputs: sound.inputs,
        output: sound.output,
        input: sound.input,
        cards: sound.cards,
        ..Sound::default()
    }
}

async fn follow(tell: &Tell, known: &mut Option<Sound>) -> Result<(), Problem> {
    let mut link = Link::open(NAME).await?;
    loop {
        let new = Some(without_streams(link.read().await?));
        if known.is_some() && *known != new {
            tell.tell();
        }
        *known = new;
        link.changed().await?;
        tokio::time::sleep(TOGETHER).await;
    }
}

pub fn connect(tell: Tell) {
    tokio::spawn(async move {
        let mut known = Some(Sound::default());
        while follow(&tell, &mut known).await.is_err() {
            tokio::time::sleep(AGAIN).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::Kind as Shown;
    use zestshell_sound::{Channel, Port, Profile, Side};

    fn port(name: &str, title: &str, is_missing: bool) -> Port {
        Port {
            name: name.into(),
            title: title.into(),
            is_missing,
        }
    }

    fn device(index: u32, name: &str, sides: &[(Side, f32)]) -> Device {
        let channels = sides.iter();
        let channels = channels.map(|&(side, volume)| Channel { side, volume });
        let loudest = sides.iter().map(|(_, volume)| *volume);
        Device {
            index,
            name: name.into(),
            title: format!("Title of {name}"),
            volume: loudest.fold(0.0, f32::max),
            channels: channels.collect(),
            ..Device::default()
        }
    }

    fn sound() -> Sound {
        let stereo = [(Side::FrontLeft, 0.8), (Side::FrontRight, 0.4)];
        let mut speakers = device(4, "alsa_output.pci-0000_00.stereo", &stereo);
        speakers.card = Some(9);
        speakers.ports = vec![
            port("speaker", "Speakers", false),
            port("headphones", "Headphones", true),
        ];
        speakers.port = Some(0);
        let profile = |name: &str, is_missing| Profile {
            name: name.into(),
            title: format!("Title of {name}"),
            is_missing,
        };
        Sound {
            outputs: vec![device(3, "null.sink", &[(Side::Mono, 1.2)]), speakers],
            inputs: vec![device(5, "mic", &[(Side::Mono, 0.5)])],
            output: Some(1),
            input: Some(0),
            cards: vec![Card {
                index: 9,
                name: "alsa_card.pci-0000_00".into(),
                title: "Built-in".into(),
                profiles: vec![profile("stereo", false), profile("hdmi", true)],
                profile: Some(0),
                ..Card::default()
            }],
            ..Sound::default()
        }
    }

    fn fields(page: &Page) -> Vec<&Field> {
        page.all_groups().flat_map(|group| &group.fields).collect()
    }

    fn field<'a>(page: &'a Page, id: &str) -> &'a Field {
        let fields = fields(page);
        let found = fields.into_iter().find(|field| field.id == id);
        found.unwrap_or_else(|| panic!("{id} is not there"))
    }

    fn labels(field: &Field) -> Vec<&str> {
        let Shown::Choice { options, .. } = &field.kind else {
            panic!("{} is not a choice", field.id);
        };
        options.iter().map(|option| option.label.as_str()).collect()
    }

    fn followed(changes: serde_json::Value) -> Result<Vec<Order>, String> {
        orders(&sound(), &serde_json::from_value(changes).unwrap())
    }

    const SPEAKERS: &str = "alsa_output.pci-0000_00.stereo";

    #[test]
    fn the_page_shows_devices_ports_and_profiles() {
        let page = described(&sound(), true).unwrap();
        let titles = page.all_groups().filter_map(|group| group.title.as_deref());
        assert_eq!(titles.collect::<Vec<_>>(), ["Output", "Input", "Built-in"]);
        assert_eq!(field(&page, "sound.sink.device").value, SPEAKERS);
        let volume = field(&page, &format!("sound.sink.volume.{SPEAKERS}"));
        assert_eq!(volume.value, 80.0);
        let balance = field(&page, &format!("sound.sink.balance.{SPEAKERS}"));
        assert_eq!(balance.value, -50.0);
        let port = field(&page, &format!("sound.sink.port.{SPEAKERS}"));
        assert_eq!(port.value, "speaker");
        assert_eq!(labels(port), ["Speakers", "Headphones · Not plugged in"]);
        let profile = field(&page, "sound.card.profile.alsa_card.pci-0000_00");
        assert_eq!(profile.value, "stereo");
        assert_eq!(
            labels(profile),
            ["Title of stereo", "Title of hdmi · Not available"]
        );
        let all = fields(&page);
        assert!(all.iter().all(|it| it.id != "sound.sink.balance.null.sink"));
    }

    #[test]
    fn only_the_chosen_device_has_its_values_on_the_page() {
        let page = described(&sound(), true).unwrap();
        for name in ["null.sink", SPEAKERS] {
            let volume = field(&page, &format!("sound.sink.volume.{name}"));
            let when = volume.when.as_ref().unwrap();
            assert!(when.hides);
            assert_eq!(when.id, "sound.sink.device");
            assert_eq!(when.values, [name]);
        }
    }

    #[test]
    fn the_mixer_needs_the_shell() {
        for is_running in [true, false] {
            let page = described(&sound(), is_running).unwrap();
            let [button] = page.buttons.as_slice() else {
                panic!("the button of the mixer is not there");
            };
            assert_eq!(button.id, "sound.mixer");
            assert_eq!(button.disabled, !is_running);
        }
        assert!(described(&Sound::default(), true).is_none());
        assert!(run("nothing").is_err());
    }

    #[test]
    fn changes_become_orders_and_profiles_are_last() {
        let speakers = Thing::new(Kind::Output, 4);
        let mic = Thing::new(Kind::Input, 5);
        let volume = format!("sound.sink.volume.{SPEAKERS}");
        let port = format!("sound.sink.port.{SPEAKERS}");
        let orders = followed(json!({
            "sound.card.profile.alsa_card.pci-0000_00": "hdmi",
            "sound.sink.device": "null.sink",
            "sound.source.mute.mic": true,
            volume: 150,
            port: "headphones",
            "night.on": true,
        }))
        .unwrap();
        assert_eq!(orders.len(), 5);
        assert_eq!(orders.last(), Some(&Order::Profile(9, "hdmi".into())));
        for wanted in [
            Order::UseOutput("null.sink".into()),
            Order::Mute(mic, true),
            Order::Volume(speakers, 1.5),
            Order::Port(speakers, "headphones".into()),
        ] {
            assert!(orders.contains(&wanted), "{wanted:?}");
        }
    }

    #[test]
    fn the_balance_sets_both_channels() {
        let speakers = Thing::new(Kind::Output, 4);
        let id = format!("sound.sink.balance.{SPEAKERS}");
        let orders = followed(json!({ id: 50 })).unwrap();
        assert_eq!(
            orders,
            [
                Order::Channel(speakers, 0, 0.4),
                Order::Channel(speakers, 1, 0.8)
            ]
        );
    }

    #[test]
    fn a_device_that_is_gone_is_an_error() {
        assert!(followed(json!({ "sound.sink.volume.gone": 20 })).is_err());
        assert!(followed(json!({ "sound.card.profile.gone": "off" })).is_err());
    }
}
