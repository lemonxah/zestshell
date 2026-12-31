use crate::zestwm;
use serde_json::Value;
use std::collections::BTreeMap;
use zestshell_common::files;
use zestshell_settings_protocol::{Changes, Field, Group, Kind, Live, Page};

const PREVIEW: &str = "effects.preview";
const TIP: &str =
    "Sizes are as on the screen. The window with focus is see-through here to show the blur.";
const OWN: [&str; 3] = ["shadow.", "glow.", "blur."];
const OTHERS: [&str; 2] = ["windows.", "gradient."];

fn role(id: &str, starts: &[&str]) -> Option<String> {
    let role = id.strip_prefix(zestwm::ID)?;
    let is_known = starts.iter().any(|start| role.starts_with(start));
    is_known.then(|| role.to_owned())
}

pub fn picture(wallpapers: &toml::Table) -> Option<Value> {
    let own = wallpapers.get("monitors").and_then(toml::Value::as_table);
    let own = own.into_iter().flat_map(toml::Table::values);
    let every = wallpapers.get("background").into_iter().chain(own);
    let mut paths = every.filter_map(|path| path.as_str().map(files::expand));
    paths.find_map(|path| Some(path.to_str()?.into()))
}

pub fn with_preview(mut pages: Vec<Page>, wallpapers: &toml::Table) -> Vec<Page> {
    let fields = pages.iter().flat_map(Page::fields);
    let others = fields.filter_map(|field| Some((role(&field.id, &OTHERS)?, field.value.clone())));
    let mut values: Changes = others.collect();
    values.extend(picture(wallpapers).map(|picture| ("picture".to_owned(), picture)));
    for page in &mut pages {
        let own = page.fields();
        let own = own.filter_map(|field| Some((role(&field.id, &OWN)?, field.id.clone())));
        let own: BTreeMap<String, String> = own.collect();
        let has_one = page
            .fields()
            .any(|field| matches!(field.kind, Kind::Windows { .. }));
        if own.is_empty() || has_one {
            continue;
        }
        let live = Live {
            values: values.clone(),
            fields: own,
            tip: Some(TIP.into()),
            ..Live::default()
        };
        let preview = Field::windows(PREVIEW, "Preview", live);
        page.groups.insert(0, Group::new("", vec![preview]));
        page.columns = true;
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::{Description, PROTOCOL};

    #[test]
    fn the_effects_have_a_preview() {
        let toggle = |id: &str| Field::toggle(&format!("zestwm.{id}"), "A", true, true);
        let windows = vec![toggle("windows.rounding"), toggle("terminal")];
        let effects = vec![toggle("shadow.enabled"), toggle("panels.plain")];
        let pages = vec![
            Page::new("Windows", vec![Group::new("Look", windows)]),
            Page::new("Effects", vec![Group::new("Shadows", effects)]),
        ];
        let wallpapers = "[monitors]\nA-1 = \"/a.png\"\n".parse().unwrap();
        let pages = with_preview(pages, &wallpapers);
        assert!(!pages[0].columns && pages[1].columns);
        assert_eq!(pages[0].groups.len(), 1);
        let Kind::Windows { live } = &pages[1].groups[0].fields[0].kind else {
            panic!("no preview");
        };
        assert_eq!(
            json!(live.fields),
            json!({"shadow.enabled": "zestwm.shadow.enabled"})
        );
        assert_eq!(
            json!(live.values),
            json!({"picture": "/a.png", "windows.rounding": true})
        );
        let description = Description {
            protocol: PROTOCOL,
            problem: None,
            pages,
        };
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let sent = serde_json::to_vec(&description).unwrap();
        assert_eq!(Description::read(&sent).unwrap(), description);
    }
}
