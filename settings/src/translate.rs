use zestshell_common::{files, lang, tables};
use zestshell_settings_protocol::{
    Button, Choice, Description, Field, Group, Input, Item, Kind, Page, Registration, Typed,
};

const WITH_A_NAME: [&str; 7] = [
    "Suggested: {}",
    "{}, not connected",
    "{} (native)",
    "Picture on {}",
    "Same as {}",
    "Parts on {}",
    "Parts of {}",
];

pub fn use_language() {
    let file = files::config().join("shell.toml");
    let table = tables::read(&file).ok().and_then(|text| text.parse().ok());
    let chosen = table.and_then(|table: toml::Table| {
        let language = table.get("language")?.as_str()?;
        Some(language.to_owned())
    });
    lang::choose(chosen.as_deref());
}

fn with_number(text: &str) -> Option<String> {
    let start = text.find(|letter: char| letter.is_ascii_digit())?;
    let rest = &text[start..];
    let length = rest
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(rest.len());
    let (number, rest) = rest.split_at(length);
    let known = lang::known(&format!("{}{{}}{rest}", &text[..start]))?;
    Some(lang::fill(known, &[&number]))
}

fn with_name(text: &str) -> Option<String> {
    WITH_A_NAME.into_iter().find_map(|pattern| {
        let (start, end) = pattern.split_once("{}")?;
        let name = text.strip_prefix(start)?.strip_suffix(end)?;
        Some(lang::fill(lang::known(pattern)?, &[&name]))
    })
}

fn in_parts(text: &str) -> Option<String> {
    for between in ["\n", " · "] {
        if text.contains(between) {
            let parts: Vec<String> = text.split(between).map(translated).collect();
            return Some(parts.join(between));
        }
    }
    let (name, value) = text.split_once(": ")?;
    let name = lang::known(name)?;
    Some(format!("{name}: {}", translated(value)))
}

fn translated(text: &str) -> String {
    let known = lang::known(text).map(str::to_owned);
    known
        .or_else(|| in_parts(text))
        .or_else(|| with_name(text))
        .or_else(|| with_number(text))
        .unwrap_or_else(|| text.to_owned())
}

fn text(text: &mut String) {
    *text = translated(text);
}

fn maybe(words: &mut Option<String>) {
    if let Some(words) = words {
        text(words);
    }
}

fn options(options: &mut [Choice]) {
    for option in options {
        if option.picture.is_none() {
            text(&mut option.label);
            maybe(&mut option.group);
        }
        maybe(&mut option.note);
    }
}

fn input(input: &mut Input) {
    text(&mut input.label);
    maybe(&mut input.help);
    maybe(&mut input.hint);
    if let Typed::Choice { options: all } = &mut input.kind {
        options(all);
    }
}

fn field(field: &mut Field) {
    if !field.named {
        text(&mut field.label);
    }
    maybe(&mut field.help);
    maybe(&mut field.hint);
    maybe(&mut field.second);
    if let Some(free) = &mut field.free {
        maybe(&mut free.unit);
    }
    match &mut field.kind {
        Kind::Font { unset, .. } => maybe(unset),
        Kind::Number { unit, .. } => maybe(unit),
        Kind::Choice {
            options: all,
            unset,
        } => {
            options(all);
            maybe(unset);
        }
        Kind::Several { options: all } | Kind::Share { options: all, .. } => options(all),
        Kind::Form {
            note,
            about,
            problem,
            inputs,
            buttons: all,
            ..
        } => {
            [note, about, problem].into_iter().for_each(maybe);
            inputs.iter_mut().for_each(input);
            buttons(all);
        }
        Kind::Fact => {
            if let Some(words) = field.value.as_str() {
                field.value = translated(words).into();
            }
        }
        Kind::List { options: all, add } => {
            options(all);
            maybe(add);
        }
        Kind::Monitors {
            live: Some(live), ..
        } => {
            maybe(&mut live.tip);
            if let Some(card) = &mut live.card {
                text(&mut card.ask);
                card.views.iter_mut().for_each(|view| text(&mut view.label));
                buttons(card.button.as_mut_slice());
            }
        }
        Kind::Windows { live } => maybe(&mut live.tip),
        Kind::Action { button, .. } => text(button),
        Kind::Buttons { buttons: all } => buttons(all),
        _ => {}
    }
}

fn group(group: &mut Group) {
    if !group.named {
        maybe(&mut group.title);
    }
    maybe(&mut group.note);
    group.fields.iter_mut().for_each(field);
}

fn buttons(buttons: &mut [Button]) {
    for button in buttons {
        text(&mut button.label);
        maybe(&mut button.other);
    }
}

fn item(item: &mut Item) {
    if !item.named {
        text(&mut item.title);
    }
    maybe(&mut item.state);
    maybe(&mut item.about);
    buttons(&mut item.buttons);
    for step in &mut item.steps {
        text(&mut step.label);
        text(&mut step.value);
    }
    for tab in &mut item.tabs {
        text(&mut tab.title);
    }
}

fn page(page: &mut Page) {
    text(&mut page.title);
    maybe(&mut page.under);
    maybe(&mut page.note);
    buttons(&mut page.buttons);
    page.items.iter_mut().for_each(item);
    let screens = page.bars.iter_mut().flat_map(|bars| &mut bars.screens);
    screens.for_each(|screen| maybe(&mut screen.place));
    let strips = page.strip.iter_mut();
    for strip in strips {
        strip
            .samples
            .values_mut()
            .for_each(|sample| maybe(&mut sample.text));
        buttons(strip.makes.as_mut_slice());
    }
    let acts = page.own.iter_mut().filter_map(|own| own.undo.as_mut());
    acts.for_each(|undo| text(&mut undo.label));
    page.all_groups_mut().for_each(group);
}

pub fn place(mut place: Registration) -> Registration {
    text(&mut place.name);
    place
}

pub fn description(description: &mut Description) {
    description.pages.iter_mut().for_each(page);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_description_is_translated_and_its_values_stay() {
        lang::choose(Some("de_DE.UTF-8"));
        for (words, wanted) in [
            ("Devices · AA:BB:CC", "Geräte · AA:BB:CC"),
            (
                "Devices: Paired devices\n12: 5",
                "Geräte: Gekoppelte Geräte\n12: 5",
            ),
            ("Nothing known: Devices", "Nothing known: Devices"),
        ] {
            assert_eq!(translated(words), wanted);
        }
        let help = "0 turns it off.";
        let options = vec![
            Choice::new("top", "Top"),
            Choice::new("Files", "Files").picture(Some("/icon.svg".into())),
            Choice::new("x", "Something else"),
            Choice::new("DP-9", "DP-9, not connected"),
        ];
        let kind = Kind::Choice {
            options,
            unset: Some("The largest monitor".into()),
        };
        let choice = Field::new("place", "Place", json!("top"), json!("top"), kind);
        let toggle = Field::toggle("go", "Go to workspace 12", true, true).help(help);
        let keys = Field::text("keys", "Keys", "", "").help("Suggested: Super+m");
        let group = Group::new("Size", vec![choice, toggle, keys]);
        let device = Field::toggle("mouse", "Mouse", true, true).named();
        let device = Group::new("Keyboard", vec![device.help("Connected")]).named();
        let page = Page::new("Wallpaper and colours", vec![group, device]);
        let mut whole = Description {
            pages: vec![page],
            ..Description::default()
        };
        description(&mut whole);
        lang::choose(Some("en"));
        assert_eq!(whole.pages[0].title, "Hintergrund und Farben");
        let device = &whole.pages[0].groups[1];
        assert_eq!(device.title.as_deref(), Some("Keyboard"));
        assert_eq!(device.fields[0].label, "Mouse");
        assert_eq!(device.fields[0].help.as_deref(), Some("Verbunden"));
        let fields = &whole.pages[0].groups[0].fields;
        assert_eq!(fields[0].label, "Ort");
        assert_eq!(fields[0].value, json!("top"));
        let Kind::Choice { options, unset } = &fields[0].kind else {
            panic!("not a choice")
        };
        let labels: Vec<&str> = options.iter().map(|one| one.label.as_str()).collect();
        let missing = "DP-9, nicht verbunden";
        assert_eq!(labels, ["Oben", "Files", "Something else", missing]);
        assert_eq!(fields[2].help.as_deref(), Some("Vorschlag: Super+m"));
        assert_eq!(options[0].value, "top");
        assert_eq!(unset.as_deref(), Some("Der größte Bildschirm"));
        assert_eq!(fields[1].label, "Zur Arbeitsfläche 12");
        assert_eq!(fields[1].help.as_deref(), Some("0 schaltet es aus."));
    }
}
