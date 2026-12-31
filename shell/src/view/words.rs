use super::{Place, View, links};
use crate::desktop::Slot;
use crate::dialog::Dialog;
use crate::message::{Message, Panel, Section};
use crate::services::notes::Note;
use crate::services::sound::Device;
use crate::services::tray::Item;
use crate::state::{Osd, State};
use zestshell_common::tr;
use zestshell_ui::{Icon, Role};

pub fn window(state: &State, place: &Place) -> Option<(Role, String)> {
    let known = match place {
        Place::Bar(_) => (Role::Toolbar, tr!("Bar").into()),
        Place::Popup(panel, ..) => (Role::Dialog, panel_name(*panel).into()),
        Place::Dialog(dialog, _) => (Role::Dialog, question(state, *dialog)),
        Place::Toasts(_) => (Role::Pane, tr!("New notifications").into()),
        Place::Osd(_) => (Role::Pane, tr!("Message").into()),
        Place::Name(name) => (Role::Pane, name.clone()),
        Place::Catcher(_) | Place::Shade(_) | Place::Tip(..) => return None,
    };
    Some(known)
}

pub fn panel_name(panel: Panel) -> &'static str {
    match panel {
        Panel::Launcher => tr!("Launcher"),
        Panel::Papers => tr!("Wallpapers"),
        Panel::Control => tr!("Quick settings"),
        Panel::Calendar => tr!("Calendar"),
        Panel::Notes => tr!("Notifications"),
        Panel::System => tr!("System"),
        Panel::Media => tr!("Media"),
        Panel::Menu => tr!("Menu"),
        Panel::Power => tr!("Power"),
        Panel::Tiling => tr!("Tiling style"),
        Panel::Shortcuts => tr!("Shortcuts"),
        Panel::Mixer => tr!("Mixer"),
    }
}

fn question(state: &State, dialog: Dialog) -> String {
    let question = match dialog {
        Dialog::Confirm => state.confirm.as_ref().map(|it| it.about.question.clone()),
        Dialog::Login => None,
        _ => links::title(state, dialog),
    };
    question.unwrap_or_else(|| tr!("Password").into())
}

pub fn section_name(section: Section) -> &'static str {
    match section {
        Section::Outputs => tr!("Sound outputs"),
        Section::Inputs => tr!("Microphones"),
        Section::Apps => tr!("Volume of apps"),
        Section::Wifi => tr!("Wi-Fi networks"),
        Section::Bluetooth => tr!("Bluetooth devices"),
        Section::Profiles => tr!("Power profiles"),
        Section::Lights => tr!("Brightness of all monitors"),
        Section::Vpn => "VPN",
        Section::Wired => tr!("Network"),
    }
}

pub fn osd_words(osd: &Osd) -> String {
    let about = match osd.icon {
        _ if osd.part.is_none() => return osd.title.clone(),
        Icon::Sun => tr!("Brightness"),
        Icon::Mic | Icon::MicOff => tr!("Microphone"),
        _ => tr!("Volume"),
    };
    format!("{about}: {}", osd.title)
}

pub fn note_words(note: &Note) -> String {
    let words = [&note.app, &note.title, &note.body];
    let words: Vec<&str> = words
        .into_iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    if words.is_empty() {
        tr!("Notification").into()
    } else {
        words.join(", ")
    }
}

pub fn device_words(name: &str, device: Option<&Device>) -> String {
    match device {
        None => tr!("{}, not there", name),
        Some(device) if device.is_muted => tr!("{}, muted", name),
        Some(device) => format!("{name}, {}%", (device.volume * 100.0).round()),
    }
}

pub fn tray_name(item: &Item) -> String {
    let names = [&item.title, &item.id, &item.icon];
    let name = names.into_iter().find(|name| !name.trim().is_empty());
    name.map_or_else(|| tr!("Tray icon").into(), Clone::clone)
}

pub fn workspace_name(slot: &Slot) -> String {
    let name = if slot.name.trim().is_empty() {
        slot.place.to_string()
    } else {
        slot.name.clone()
    };
    tr!("Workspace {}", name)
}

pub fn workspace_state(slot: &Slot) -> &'static str {
    if slot.is_urgent {
        tr!("Needs attention")
    } else if slot.is_used {
        ""
    } else {
        tr!("Empty")
    }
}

pub fn choice(view: View, is_on: bool) -> View {
    view.role(Role::RadioButton).toggled(is_on)
}

pub fn tab(view: View, is_on: bool) -> View {
    view.role(Role::Tab).chosen(is_on)
}

pub fn switch(view: View, message: &Message, is_on: bool) -> View {
    match message {
        Message::Nothing => view.role(Role::Label).passed(),
        Message::Toggle(_) | Message::Profile => view,
        _ => view.toggled(is_on),
    }
}
