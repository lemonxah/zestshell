use futures_util::StreamExt;
use serde_json::Value;
use std::future::Future;
use zbus::Connection;
use zestshell_settings_protocol::client;
use zestshell_settings_protocol::service::{Answer, Tell};
use zestshell_settings_protocol::{Changes, Description, Draw, Drawn, Kind, Page};

const NAME: &str = "org.zest.Wm";
pub const ID: &str = "zestwm.";
pub const DISPLAYS: &str = "zestwm.displays.";
const THEME: &str = "zestwm.theme.name";

fn wait<T>(work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(work)
        .map_err(|error| format!("zestwm: {error}"))
}

async fn session() -> Result<Connection, String> {
    Connection::session().await.map_err(client::text)
}

fn marked(mut description: Description) -> Description {
    let groups = description
        .pages
        .iter_mut()
        .flat_map(|page| &mut page.groups);
    let mark = |id: &mut String| id.insert_str(0, ID);
    for field in groups.flat_map(|group| &mut group.fields) {
        mark(&mut field.id);
        match &mut field.kind {
            Kind::Windows { live } => {
                live.fields.values_mut().for_each(mark);
                live.switches.iter_mut().for_each(mark);
            }
            Kind::Buttons { buttons } => {
                for button in buttons {
                    mark(&mut button.id);
                    button.opens.iter_mut().for_each(mark);
                    button.sets.iter_mut().for_each(|sets| mark(&mut sets.id));
                }
            }
            _ => {}
        }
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
    let mut fields = page.groups.iter().flat_map(|group| &group.fields);
    fields.all(|field| field.id.starts_with(DISPLAYS))
}

pub fn is_themes(page: &Page) -> bool {
    page.fields().any(|field| field.id == THEME)
}

fn own(changes: &Changes) -> Changes {
    changes
        .iter()
        .filter_map(|(id, value)| Some((id.strip_prefix(ID)?.to_owned(), value.clone())))
        .collect()
}

pub fn describe() -> Result<Description, String> {
    wait(async { client::describe(&session().await?, NAME).await }).map(marked)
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
    let values = std::mem::take(&mut drawn.values).into_iter();
    drawn.values = values.map(|(id, own)| (format!("{ID}{id}"), own)).collect();
    drawn
}

pub fn ask(question: &Value) -> Result<Answer, String> {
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
    use zestshell_settings_protocol::{Button, Choice, Field, Group, Live, PROTOCOL};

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
        let is_themes: Vec<bool> = description.pages.iter().map(is_themes).collect();
        assert_eq!(is_themes, [true, false]);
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
