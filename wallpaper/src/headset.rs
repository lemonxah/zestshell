use futures_util::StreamExt;
use zbus::fdo::DBusProxy;
use zbus::proxy::{Builder, CacheProperties};
use zbus::{Connection, Proxy};

const NAME: &str = "io.github.wivrn.Server";
const PATH: &str = "/io/github/wivrn/Server";
const CONNECTED: &str = "HeadsetConnected";
const STACK: usize = 1 << 20;

async fn proxy(bus: &Connection, interface: &'static str) -> zbus::Result<Proxy<'static>> {
    Builder::new(bus)
        .destination(NAME)
        .path(PATH)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

async fn follow(bus: &Connection, tell: &impl Fn(bool)) -> zbus::Result<()> {
    let server = proxy(bus, NAME).await?;
    let mut owners = server.receive_owner_changed().await?;
    let mut changes = proxy(bus, "org.freedesktop.DBus.Properties")
        .await?
        .receive_signal("PropertiesChanged")
        .await?;
    let mut is_running = DBusProxy::new(bus)
        .await?
        .name_has_owner(NAME.try_into()?)
        .await?;
    let mut was_connected = false;
    loop {
        let is_connected = is_running && server.get_property(CONNECTED).await.unwrap_or(false);
        if is_connected != was_connected {
            tell(is_connected);
            was_connected = is_connected;
        }
        tokio::select! {
            owner = owners.next() => match owner {
                Some(owner) => is_running = owner.is_some(),
                None => return Ok(()),
            },
            change = changes.next() => if change.is_none() {
                return Ok(());
            },
        }
    }
}

pub fn start(tell: impl Fn(bool) + Send + 'static) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    std::thread::Builder::new()
        .name("headset".into())
        .stack_size(STACK)
        .spawn(move || {
            let followed = runtime.block_on(async {
                let bus = Connection::session().await?;
                follow(&bus, &tell).await
            });
            if let Err(error) = followed {
                eprintln!("zestwall: VR headsets are not noticed: {error}");
            }
            tell(false);
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;
    use tokio::sync::mpsc::unbounded_channel;
    use tokio::time::timeout;
    use zbus::connection;

    const PATIENCE: Duration = Duration::from_secs(4);
    const QUIET: Duration = Duration::from_millis(200);

    struct Bus {
        daemon: Child,
        address: String,
    }

    impl Bus {
        fn new() -> Self {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon is needed for this test");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            let address = address.trim().to_owned();
            Self { daemon, address }
        }

        fn connect(&self) -> connection::Builder<'_> {
            connection::Builder::address(self.address.as_str())
        }

        async fn server(&self, is_connected: bool) -> Connection {
            self.connect()
                .serve_at(PATH, Server { is_connected })
                .name(NAME)
                .build()
                .await
                .unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    struct Server {
        is_connected: bool,
    }

    #[zbus::interface(name = "io.github.wivrn.Server")]
    impl Server {
        #[zbus(property)]
        fn headset_connected(&self) -> bool {
            self.is_connected
        }
    }

    async fn connect_headset(server: &Connection, is_connected: bool) {
        let place = server
            .object_server()
            .interface::<_, Server>(PATH)
            .await
            .unwrap();
        let mut inside = place.get_mut().await;
        inside.is_connected = is_connected;
        inside
            .headset_connected_changed(place.signal_emitter())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_headset_is_noticed_until_it_or_the_server_is_gone() {
        let bus = Bus::new();
        let client = bus.connect().build().await.unwrap();
        let (tell, mut told) = unbounded_channel();
        let tell = move |is_connected| tell.send(is_connected).unwrap();
        tokio::spawn(async move { follow(&client, &tell).await });
        assert!(timeout(QUIET, told.recv()).await.is_err());

        let server = bus.server(false).await;
        assert!(timeout(QUIET, told.recv()).await.is_err());
        for is_connected in [true, false, true] {
            connect_headset(&server, is_connected).await;
            let heard = timeout(PATIENCE, told.recv()).await.unwrap();
            assert_eq!(heard, Some(is_connected));
        }
        server.close().await.unwrap();
        assert_eq!(timeout(PATIENCE, told.recv()).await.unwrap(), Some(false));

        let _server = bus.server(true).await;
        assert_eq!(timeout(PATIENCE, told.recv()).await.unwrap(), Some(true));
    }
}
