use zestshell_settings_protocol::{Description, Field, Group, Kind};

const BETWEEN: &str = " › ";
const GROUP: u32 = 10;
const PAGE: u32 = 20;
const OPTION: u32 = 30;
const HELP: u32 = 40;
const PROGRAM: u32 = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Words {
    shown: String,
    plain: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    id: String,
    label: Words,
    group: Words,
    page: Words,
    help: String,
    options: Vec<Words>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub place: usize,
    pub id: String,
    pub label: String,
    pub page: String,
    pub option: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    pub words: String,
    pub hits: Vec<Hit>,
    pub marked: usize,
    pub top: f32,
}

impl Search {
    pub fn is_on(&self) -> bool {
        !self.words.trim().is_empty()
    }
}

fn without_accent(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        letter => letter,
    }
}

pub fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|letter| !('\u{300}'..='\u{36f}').contains(letter))
        .map(without_accent)
        .collect()
}

impl Words {
    fn new(shown: &str) -> Self {
        Self {
            shown: shown.to_owned(),
            plain: plain(shown),
        }
    }
}

fn options(field: &Field) -> Vec<Words> {
    let (choices, unset) = match &field.kind {
        Kind::Choice { options, unset } => (options.as_slice(), unset.as_deref()),
        Kind::Several { options } | Kind::List { options, .. } => (options.as_slice(), None),
        Kind::Font { unset, .. } => (&[][..], unset.as_deref()),
        Kind::Action { button, .. } => (&[][..], Some(button.as_str())),
        Kind::Buttons { buttons } => {
            return buttons
                .iter()
                .map(|button| Words::new(&button.label))
                .collect();
        }
        Kind::Form { buttons, .. } => {
            return buttons
                .iter()
                .map(|button| Words::new(&button.label))
                .collect();
        }
        Kind::Monitors { monitors, .. } => {
            let names = monitors.iter().flat_map(|monitor| {
                let label = monitor.label.as_deref();
                std::iter::once(monitor.name.as_str()).chain(label)
            });
            return names.map(Words::new).collect();
        }
        _ => (&[][..], None),
    };
    let labels = choices.iter().map(|choice| choice.label.as_str());
    unset.into_iter().chain(labels).map(Words::new).collect()
}

pub fn index(description: &Description) -> Vec<Entry> {
    let mut entries = Vec::new();
    for page in &description.pages {
        let path = match &page.under {
            Some(under) => &[under, BETWEEN, &page.title].concat(),
            None => &page.title,
        };
        let mut add = |above: &[&str], group: &Group| {
            let title = group.title.as_deref().unwrap_or_default();
            let names = above.iter().chain([&title]).copied();
            let names: Vec<&str> = names.filter(|name| !name.is_empty()).collect();
            let names = names.join(BETWEEN);
            let fields = group.fields.iter().filter(|field| !is_empty_fact(field));
            entries.extend(fields.map(|field| Entry {
                id: field.id.clone(),
                label: Words::new(&field.label),
                group: Words::new(&names),
                page: Words::new(path),
                help: plain(field.help.as_deref().unwrap_or_default()),
                options: options(field),
            }));
        };
        page.groups.iter().for_each(|group| add(&[], group));
        for item in &page.items {
            for tab in &item.tabs {
                let above = [item.title.as_str(), &tab.title];
                tab.groups.iter().for_each(|group| add(&above, group));
            }
        }
    }
    entries
}

fn is_empty_fact(field: &Field) -> bool {
    matches!(field.kind, Kind::Fact) && field.value.as_str().is_none_or(str::is_empty)
}

fn fit(text: &str, word: &str) -> Option<u32> {
    if text.starts_with(word) {
        return Some(0);
    }
    let mut is_inside = false;
    for (at, _) in text.match_indices(word) {
        let before = text[..at].chars().next_back();
        if before.is_some_and(|letter| !letter.is_alphanumeric()) {
            return Some(1);
        }
        is_inside = true;
    }
    is_inside.then_some(2)
}

impl Entry {
    fn rank<'a>(&'a self, program: &str, words: &[&str]) -> Option<(u32, Option<&'a str>)> {
        let mut total = 0;
        let mut option = None;
        for word in words {
            let within = |text: &str, far: u32| fit(text, word).map(|rank| far + rank);
            let best = within(&self.label.plain, 0)
                .or_else(|| within(&self.group.plain, GROUP))
                .or_else(|| within(&self.page.plain, PAGE));
            let best = best.or_else(|| {
                let ranked = self
                    .options
                    .iter()
                    .filter_map(|known| Some((fit(&known.plain, word)?, known)));
                let (rank, known) = ranked.min_by_key(|(rank, _)| *rank)?;
                option.get_or_insert(known.shown.as_str());
                Some(OPTION + rank)
            });
            total += best
                .or_else(|| within(&self.help, HELP))
                .or_else(|| within(program, PROGRAM))?;
        }
        Some((total, option))
    }

    fn path(&self, program: &str) -> String {
        [program, &self.page.shown, &self.group.shown]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(BETWEEN)
    }
}

pub fn find<'a>(
    places: impl Iterator<Item = (usize, &'a str, &'a [Entry])>,
    words: &str,
) -> Vec<Hit> {
    let words = plain(words);
    let words: Vec<&str> = words.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (place, program, entries) in places {
        let name = plain(program);
        for entry in entries {
            if let Some((rank, option)) = entry.rank(&name, &words) {
                let hit = Hit {
                    place,
                    id: entry.id.clone(),
                    label: entry.label.shown.clone(),
                    page: entry.page.shown.clone(),
                    option: option.map(str::to_owned),
                    path: entry.path(program),
                };
                found.push((rank, hit));
            }
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, hit)| hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn described() -> Vec<Entry> {
        let options =
            json!([{"value": "fr", "label": "Français"}, {"value": "ru", "label": "Russian"}]);
        let text = json!({"protocol": 1, "pages": [
            {"title": "Keyboard", "groups": [{"title": "Typing", "fields": [
                {"id": "layout", "label": "Layout", "type": "choice", "value": "fr", "options": options},
                {"id": "delay", "label": "Delay", "help": "Time before a key repeats", "type": "toggle", "value": false},
            ]}]},
            {"title": "Mouse", "groups": [{"fields": [
                {"id": "speed", "label": "Pointer speed", "type": "toggle", "value": false},
                {"id": "show", "label": "Show the layout", "type": "action", "button": "Open"},
            ]}]},
        ]});
        index(&Description::read(text.to_string().as_bytes()).unwrap())
    }

    fn found(words: &str) -> Vec<String> {
        let entries = described();
        let hits = find([(3, "System", entries.as_slice())].into_iter(), words);
        assert!(hits.iter().all(|hit| hit.place == 3));
        hits.into_iter().map(|hit| hit.id).collect()
    }

    #[test]
    fn labels_come_first_and_every_word_must_fit() {
        assert_eq!(found("layout"), ["layout", "show"]);
        assert_eq!(found("LAY sh"), ["show"]);
        assert_eq!(found("mouse speed"), ["speed"]);
        assert_eq!(found("repeats"), ["delay"]);
        assert_eq!(found("typing"), ["layout", "delay"]);
        assert_eq!(found("key"), ["layout", "delay"]);
        assert_eq!(found("open"), ["show"]);
        assert_eq!(found("system").len(), 4);
        assert_eq!(found("system pointer"), ["speed"]);
        for nothing in ["", "  ", "layout nothing"] {
            assert!(found(nothing).is_empty(), "{nothing:?}");
        }
    }

    #[test]
    fn accents_and_capitals_do_not_matter() {
        assert_eq!(plain("Éléphant Ångström Łódź"), "elephant angstrom lodz");
        assert_eq!(plain("e\u{301}te\u{301}"), "ete");
        for words in ["francais", "FRANÇAIS", "franç"] {
            assert_eq!(found(words), ["layout"], "{words}");
        }
    }

    #[test]
    fn a_result_names_its_place_and_the_option() {
        let entries = described();
        let hits = find([(0, "System", entries.as_slice())].into_iter(), "russ");
        assert_eq!(hits[0].path, "System › Keyboard › Typing");
        assert_eq!(hits[0].option.as_deref(), Some("Russian"));
        let hits = find([(0, "System", entries.as_slice())].into_iter(), "speed");
        assert_eq!(hits[0].path, "System › Mouse");
        assert_eq!(hits[0].option, None);
    }
}
