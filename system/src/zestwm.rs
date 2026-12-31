use futures_util::StreamExt;
use serde_json::Value;
use std::future::Future;
use zbus::Connection;
use zestshell_settings_protocol::client;
use zestshell_settings_protocol::service::{Answer, Tell};
use zestshell_settings_protocol::{Changes, Description, Draw, Drawn, Page, Record};

const NAME: &str = "org.zest.Wm";
pub const ID: &str = "zestwm.";
pub const DISPLAYS: &str = "zestwm.displays.";
const MISSING: &str = "zestwm does not answer, so its pages are missing, such as Displays, Shortcuts and Windows. Run zwmctl restart, or log in again.";

fn wait<T>(work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(work)
}

async fn session() -> Result<Connection, String> {
    Connection::session().await.map_err(client::text)
}

fn marked(mut description: Description) -> Description {
    let mark = |id: &mut String| id.insert_str(0, ID);
    let problem = description.problem.take();
    for page in &mut description.pages {
        page.rename(&mark);
        page.problem.clone_from(&problem);
    }
    description
}

async fn follow(tell: Tell) -> Result<(), String> {
    let proxy = client::proxy(&session().await?, NAME).await?;
    let changes = proxy.receive_signal("Changed").await;
    let mut changes = changes.map_err(client::text)?;
    while changes.next().await.is_some() {
        tell.tell();
    }
    Ok(())
}

pub fn tell_changes(tell: Tell) {
    tokio::spawn(async move {
        if let Err(error) = follow(tell).await {
            eprintln!("zestshell-system: zestwm: {error}");
        }
    });
}

pub fn is_displays(page: &Page) -> bool {
    let mut fields = page.fields().peekable();
    fields.peek().is_some() && fields.all(|field| field.id.starts_with(DISPLAYS))
}

fn own(changes: &Changes) -> Changes {
    changes
        .iter()
        .filter_map(|(id, value)| Some((id.strip_prefix(ID)?.to_owned(), value.clone())))
        .collect()
}

pub fn describe() -> Result<Description, String> {
    let described = wait(async { client::describe(&session().await?, NAME).await });
    described.map(marked).map_err(|error| {
        eprintln!("zestshell-system: zestwm: {error}");
        MISSING.into()
    })
}

pub fn apply(changes: &Changes) -> Result<(), String> {
    let changes = own(changes);
    if changes.is_empty() {
        return Ok(());
    }
    wait(async { client::apply(&session().await?, NAME, &changes).await })
}

fn asked(mut draw: Draw) -> Result<Draw, String> {
    let id = draw.id.strip_prefix(ID);
    draw.id = id
        .ok_or_else(|| format!("{} is not drawn", draw.id))?
        .into();
    draw.changes = own(&draw.changes);
    Ok(draw)
}

fn answered(mut drawn: Drawn) -> Drawn {
    for values in [&mut drawn.values, &mut drawn.usual] {
        let own = std::mem::take(values).into_iter();
        *values = own.map(|(id, own)| (format!("{ID}{id}"), own)).collect();
    }
    drawn
}

pub fn ask(question: &Value) -> Result<Answer, String> {
    if Record::of(question).is_some() {
        let question = question.clone();
        return Ok(Box::new(move || {
            wait(async { client::ask(&session().await?, NAME, &question).await })
        }));
    }
    let draw = Draw::of(question).ok_or_else(|| format!("{question} is not known"))??;
    let question = asked(draw)?.question();
    Ok(Box::new(move || {
        let answer = wait(async { client::ask(&session().await?, NAME, &question).await })?;
        let drawn: Drawn = serde_json::from_value(answer).map_err(|error| error.to_string())?;
        serde_json::to_value(answered(drawn)).map_err(|error| error.to_string())
    }))
}

pub fn run(action: &str) -> Result<(), String> {
    wait(async { client::run(&session().await?, NAME, action).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::{
        Button, Choice, Field, Group, Item, Kind, Live, PROTOCOL, Tab,
    };

    #[test]
    fn themes_are_drawn_by_zestwm() {
        let live = Live {
            switches: vec!["glow.enabled".into()],
            ..Live::default()
        };
        let button = Button {
            id: "theme.new".into(),
            label: "New".into(),
            ..Button::default()
        };
        let themes = Choice::list(&[("glass", "Dynamic")]);
        let fields = vec![
            Field::windows("theme.preview", "Preview", live).drawn(),
            Field::choice("theme.name", "Theme", "glass", "glass", themes).drawn(),
            Field::buttons("theme.files", "Files", vec![button]),
        ];
        let glow = Field::toggle("glow.enabled", "Glow", true, false);
        let description = marked(Description {
            protocol: PROTOCOL,
            problem: None,
            pages: vec![
                Page::new("Themes", vec![Group::new("", fields)]),
                Page::new("Effects", vec![Group::new("", vec![glow])]),
            ],
        });
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let Kind::Buttons { buttons } = &description.field("zestwm.theme.files").unwrap().kind
        else {
            panic!("no buttons");
        };
        assert_eq!(buttons[0].id, "zestwm.theme.new");

        let draw = |id: &str| Draw {
            id: id.into(),
            changes: serde_json::from_value(
                json!({"zestwm.glow.enabled": true, "look.mode": "light"}),
            )
            .unwrap(),
            ..Draw::default()
        };
        let sent = asked(draw("zestwm.theme.name")).unwrap();
        assert_eq!(sent.id, "theme.name");
        assert_eq!(json!(sent.changes), json!({"glow.enabled": true}));
        assert!(asked(draw("look.mode")).is_err());
        assert!(ask(&json!({"say": 1})).is_err());
        let drawn = answered(Drawn {
            values: sent.changes,
            ..Drawn::default()
        });
        assert_eq!(json!(drawn.values), json!({"zestwm.glow.enabled": true}));
    }

    #[test]
    fn only_a_page_with_displays_is_one_of_displays() {
        let page = |id: &str| {
            let field = Field::toggle(id, "On", true, true);
            Page::new("A", vec![Group::new("", vec![field])])
        };
        assert!(is_displays(&page("zestwm.displays.A-1.on")));
        assert!(!is_displays(&page("zestwm.windows.gap")));
        assert!(!is_displays(&Page::new("Window rules", Vec::new())));
        let rule = Tab::new("", page("rule.mpv.float").groups);
        let mut rules = Page {
            items: vec![Item::new("rule.mpv", "mpv", vec![rule])],
            ..Page::new("Window rules", Vec::new())
        };
        rules.rename(&|id| id.insert_str(0, ID));
        assert_eq!(rules.items[0].id, "zestwm.rule.mpv");
        assert!(!is_displays(&rules));
    }

    #[test]
    fn a_mistake_in_the_file_of_zestwm_is_on_its_pages_only() {
        let description = marked(Description {
            protocol: PROTOCOL,
            problem: Some("a mistake".into()),
            pages: vec![Page::new("Windows", Vec::new())],
        });
        assert_eq!(description.problem, None);
        assert_eq!(description.pages[0].problem.as_deref(), Some("a mistake"));
    }

    #[test]
    fn changes_go_back_with_the_names_of_zestwm() {
        let gap = Field::number("windows.gap", "Gap", 12.0, 12.0, (0.0, 200.0, 1.0));
        let command = Field::text("commands.Super+E", "Super+E", "zestfiles", "");
        let groups = vec![Group::new("", vec![gap, command])];
        let description = marked(Description {
            protocol: PROTOCOL,
            problem: None,
            pages: vec![Page::new("Windows", groups)],
        });
        assert_eq!(description.mistakes(), Vec::<String>::new());
        let changes = json!({"zestwm.windows.gap": 20, "zestwm.commands.Super+E": null});
        let changes = serde_json::from_value(changes).unwrap();
        let mut changes = description.settled(changes).unwrap();
        changes.insert("sound.volume".into(), json!(5));
        let sent = json!({"windows.gap": 20, "commands.Super+E": ""});
        assert_eq!(serde_json::to_value(own(&changes)).unwrap(), sent);
    }
}
