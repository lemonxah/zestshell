use futures_util::StreamExt;
use std::future::Future;
use zbus::Connection;
use zestshell_settings_protocol::client;
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Changes, Description, Page};

const NAME: &str = "org.zest.Wm";
pub const ID: &str = "zestwm.";
pub const DISPLAYS: &str = "zestwm.displays.";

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
    for field in groups.flat_map(|group| &mut group.fields) {
        field.id.insert_str(0, ID);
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

pub fn run(action: &str) -> Result<(), String> {
    wait(async { client::run(&session().await?, NAME, action).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zestshell_settings_protocol::{Field, Group, PROTOCOL};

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
