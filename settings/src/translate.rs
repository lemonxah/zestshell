use zestshell_common::{files, lang, tables};
use zestshell_settings_protocol::{Choice, Description, Field, Group, Kind, Page, Registration};

const WITH_A_NAME: [&str; 2] = ["Suggested: {}", "{}, not connected"];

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

fn text(text: &mut String) {
    let known = lang::known(text).map(str::to_owned);
    let known = known.or_else(|| with_name(text));
    if let Some(known) = known.or_else(|| with_number(text)) {
        *text = known;
    }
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
        }
    }
}

fn field(field: &mut Field) {
    text(&mut field.label);
    maybe(&mut field.help);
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
        Kind::Several { options: all } => options(all),
        Kind::List { options: all, add } => {
            options(all);
            maybe(add);
        }
        Kind::Action { button, .. } => text(button),
        _ => {}
    }
}

fn group(group: &mut Group) {
    maybe(&mut group.title);
    maybe(&mut group.note);
    group.fields.iter_mut().for_each(field);
}

fn page(page: &mut Page) {
    text(&mut page.title);
    maybe(&mut page.note);
    page.groups.iter_mut().for_each(group);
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
        let page = Page::new("Wallpaper and colours", vec![group]);
        let mut whole = Description {
            pages: vec![page],
            ..Description::default()
        };
        description(&mut whole);
        lang::choose(Some("en"));
        assert_eq!(whole.pages[0].title, "Hintergrund und Farben");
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
