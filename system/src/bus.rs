use futures_util::StreamExt;
use std::collections::HashMap;
use std::time::Duration;
use zbus::proxy::{Builder, CacheProperties, Proxy};
use zbus::{Connection, DBusError, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant};
use zestshell_settings_protocol::service::Tell;

const TOGETHER: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_secs(8);

pub type Values = HashMap<String, OwnedVariant>;

pub fn words(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(words), _) if !words.is_empty() => words.clone(),
        zbus::Error::FDO(error) => match error.description() {
            Some(words) if !words.is_empty() => words.to_owned(),
            _ => error.to_string(),
        },
        other => other.to_string(),
    }
}

pub fn wait<T>(work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(work)
}

pub async fn system() -> Result<Connection, String> {
    Connection::system().await.map_err(|error| words(&error))
}

pub async fn proxy(
    bus: &Connection,
    name: &str,
    path: &str,
    interface: &str,
) -> zbus::Result<Proxy<'static>> {
    Builder::new(bus)
        .destination(name.to_owned())
        .path(path.to_owned())
        .interface(interface.to_owned())
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

pub async fn values(
    bus: &Connection,
    name: &str,
    path: &str,
    interface: &str,
) -> zbus::Result<Values> {
    let properties = proxy(bus, name, path, "org.freedesktop.DBus.Properties").await?;
    properties.call("GetAll", &(interface,)).await
}

pub fn text(values: &Values, key: &str) -> Option<String> {
    let text: &str = values.get(key)?.downcast_ref().ok()?;
    Some(text.to_owned())
}

pub fn truth(values: &Values, key: &str) -> Option<bool> {
    values.get(key)?.downcast_ref().ok()
}

pub fn number(values: &Values, key: &str) -> Option<u32> {
    values.get(key)?.downcast_ref().ok()
}

pub fn path(values: &Values, key: &str) -> Option<String> {
    let path = OwnedObjectPath::try_from(values.get(key)?.clone()).ok()?;
    Some(path.to_string()).filter(|path| path != "/")
}

pub fn paths(values: &Values, key: &str) -> Vec<String> {
    let paths = values
        .get(key)
        .cloned()
        .map(Vec::<OwnedObjectPath>::try_from);
    let paths = paths.and_then(Result::ok).unwrap_or_default();
    paths.iter().map(ToString::to_string).collect()
}

pub fn tables(values: &Values, key: &str) -> Vec<Values> {
    let tables = values.get(key).cloned().map(Vec::<Values>::try_from);
    tables.and_then(Result::ok).unwrap_or_default()
}

pub fn is_change(signal: &zbus::Message) -> bool {
    let header = signal.header();
    let interface = header.interface().map(|name| name.as_str());
    interface.is_some_and(|name| {
        name == "org.freedesktop.DBus.Properties" || name == "org.freedesktop.DBus.ObjectManager"
    })
}

pub fn follow(name: &'static str, tell: Tell, is_news: fn(&zbus::Message) -> bool) {
    tokio::spawn(async move {
        let Ok(bus) = Connection::system().await else {
            return;
        };
        let rule = MatchRule::builder().msg_type(zbus::message::Type::Signal);
        let Ok(rule) = rule.sender(name).build() else {
            return;
        };
        let Ok(mut signals) = MessageStream::for_match_rule(rule, &bus, None).await else {
            return;
        };
        while let Some(signal) = signals.next().await {
            if !signal.is_ok_and(|signal| is_news(&signal)) {
                continue;
            }
            let pause = tokio::time::sleep(TOGETHER);
            tokio::pin!(pause);
            loop {
                tokio::select! {
                    () = &mut pause => break,
                    signal = signals.next() => if signal.is_none() { return },
                }
            }
            tell.tell();
        }
    });
}

pub fn start(tell: Option<Tell>, work: impl Future<Output = ()> + Send + 'static) {
    let tell = move || {
        if let Some(tell) = &tell {
            tell.tell();
        }
    };
    tokio::runtime::Handle::current().spawn(async move {
        tokio::pin!(work);
        loop {
            tokio::select! {
                () = &mut work => break,
                () = tokio::time::sleep(TICK) => tell(),
            }
        }
        tell();
    });
}
