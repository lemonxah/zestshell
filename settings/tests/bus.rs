use futures_util::StreamExt;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, connection, fdo, interface};
use zestshell_settings::bus;
use zestshell_settings_protocol::{Changes, PATH};

const NAME: &str = "org.example.Login";

struct Bus {
    daemon: Child,
    address: String,
    folder: tempfile::TempDir,
}

struct Program {
    seen: Vec<String>,
    first: &'static [&'static str],
    problem: Option<&'static str>,
}

#[interface(name = "org.zest.Settings1")]
impl Program {
    fn describe(&self) -> String {
        let mut description: Value = serde_json::from_str(include_str!("login.json")).unwrap();
        if let Some(problem) = self.problem {
            description["problem"] = json!(problem);
        }
        for page in description["pages"].as_array_mut().unwrap() {
            let is_first = self.first.iter().any(|title| page["title"] == *title);
            page["first"] = json!(is_first);
        }
        description.to_string()
    }

    async fn apply(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        changes: String,
    ) -> fdo::Result<()> {
        if changes.contains("wrong") {
            return Err(fdo::Error::Failed("this is not a colour".into()));
        }
        self.seen.push(changes);
        Self::changed(&emitter).await?;
        Ok(())
    }

    fn run(&mut self, action: String) {
        self.seen.push(action);
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

impl Bus {
    fn start() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let config = folder.path().join("bus.conf");
        let rules = format!(
            "<busconfig><type>session</type><listen>unix:path={}</listen>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            folder.path().join("bus").display()
        );
        std::fs::write(&config, rules).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is needed for this test");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
            folder,
        }
    }

    fn register(&self, id: &str, bus: &str) -> PathBuf {
        let data = self.folder.path().join("data");
        let folder = data.join("zestshell/settings");
        std::fs::create_dir_all(&folder).unwrap();
        let text = format!("name = \"Login screen\"\nbus = \"{bus}\"\n");
        std::fs::write(folder.join(format!("{id}.toml")), text).unwrap();
        folder
    }

    async fn connect(&self) -> Connection {
        let builder = connection::Builder::address(self.address.as_str());
        builder.build().await.unwrap()
    }

    async fn serve(&self) -> Connection {
        self.serve_as(NAME).await
    }

    async fn serve_as(&self, name: &str) -> Connection {
        self.serve_with(name, None).await
    }

    async fn serve_first(&self, first: &'static [&'static str]) -> Connection {
        self.serve_program(NAME, first, None).await
    }

    async fn serve_with(&self, name: &str, problem: Option<&'static str>) -> Connection {
        self.serve_program(name, &[], problem).await
    }

    async fn serve_program(
        &self,
        name: &str,
        first: &'static [&'static str],
        problem: Option<&'static str>,
    ) -> Connection {
        let program = Program {
            seen: Vec::new(),
            first,
            problem,
        };
        connection::Builder::address(self.address.as_str())
            .serve_at(PATH, program)
            .name(name.to_owned())
            .build()
            .await
            .unwrap()
    }

    async fn ask(&self, words: &[&str]) -> Output {
        let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_zestshell-settings"));
        command
            .args(words)
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .env("XDG_DATA_HOME", self.folder.path().join("data"))
            .env("XDG_DATA_DIRS", Path::new("/nowhere"));
        command.output().await.unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[tokio::test]
async fn a_program_is_found_described_and_changed() {
    let daemon = Bus::start();
    let folder = daemon.register("login", NAME);
    daemon.register("gone", "org.example.Gone");
    let program = daemon.serve().await;
    let bus = daemon.connect().await;

    let listed = bus::list(&bus, &[folder]).await.unwrap();
    let names: Vec<_> = listed
        .places
        .iter()
        .map(|place| place.id.as_str())
        .collect();
    assert_eq!(names, ["login"]);

    let description = bus::describe(&bus, NAME).await.unwrap();
    assert_eq!(description.pages.len(), 3);

    let mut changed = Box::pin(bus::watch_on(bus.clone(), NAME));
    let first = tokio::time::timeout(Duration::from_millis(200), changed.next());
    assert!(first.await.is_err());
    let change = |value: &str| Changes::from([("text".to_owned(), json!(value))]);
    bus::apply(&bus, NAME, &change("#ffffff")).await.unwrap();
    let signal = tokio::time::timeout(Duration::from_secs(5), changed.next());
    assert_eq!(signal.await.unwrap(), Some(()));

    let error = bus::apply(&bus, NAME, &change("wrong")).await.unwrap_err();
    assert_eq!(error, "this is not a colour");
    bus::run(&bus, NAME, "preview").await.unwrap();
    let program = program.object_server().interface::<_, Program>(PATH);
    let program = program.await.unwrap();
    assert_eq!(
        program.get().await.seen,
        ["{\"text\":\"#ffffff\"}", "preview"]
    );

    let error = bus::describe(&bus, "org.example.Gone").await.unwrap_err();
    assert!(error.contains("org.example.Gone"), "{error}");
}

async fn seen(program: &Connection) -> Vec<String> {
    let program = program.object_server().interface::<_, Program>(PATH);
    program.await.unwrap().get().await.seen.clone()
}

#[tokio::test]
async fn the_pages_of_a_guest_are_in_the_section_of_its_host() {
    let daemon = Bus::start();
    let folder = daemon.register("login", NAME);
    let guest = "org.example.Lock";
    let text = format!("name = \"Lock\"\nbus = \"{guest}\"\nwithin = \"login\"\n");
    std::fs::write(folder.join("lock.toml"), text).unwrap();
    let host = daemon.serve().await;
    let lock = daemon.serve_as(guest).await;
    let bus = daemon.connect().await;
    let listed = bus::list(&bus, std::slice::from_ref(&folder))
        .await
        .unwrap();
    assert_eq!(listed.places.len(), 1);
    let place = &listed.places[0];

    let whole = bus::describe_place(&bus, place).await.unwrap();
    assert_eq!(whole.pages.len(), 3);
    assert_eq!(whole.problem, None);
    assert_eq!(whole.mistakes(), Vec::<String>::new());
    let id = format!("{guest}/text");
    assert!(whole.field("text").is_some() && whole.field(&id).is_some());

    let both = Changes::from([("text".into(), json!("a")), (id.clone(), json!("b"))]);
    bus::apply_to_place(&bus, place, &both).await.unwrap();
    let only = Changes::from([(id.clone(), json!("c"))]);
    bus::apply_to_place(&bus, place, &only).await.unwrap();
    bus::run_in_place(&bus, place, &format!("{guest}/preview"))
        .await
        .unwrap();
    assert_eq!(seen(&host).await, ["{\"text\":\"a\"}"]);
    assert_eq!(
        seen(&lock).await,
        ["{\"text\":\"b\"}", "{\"text\":\"c\"}", "preview"]
    );
    let wrong = Changes::from([(id, json!("wrong"))]);
    let error = bus::apply_to_place(&bus, place, &wrong).await.unwrap_err();
    assert_eq!(error, "this is not a colour");

    let text = String::from_utf8(daemon.ask(&["--list"]).await.stdout).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(daemon.ask(&["--check", "lock"]).await.status.success());

    drop(lock);
    let whole = bus::describe_place(&bus, place).await.unwrap();
    assert_eq!(whole.pages.len(), 3);
    assert!(whole.problem.unwrap().starts_with("Lock: "));
}

#[tokio::test]
async fn a_problem_of_the_host_is_on_every_page_and_that_of_a_guest_on_its_own() {
    let daemon = Bus::start();
    let folder = daemon.register("login", NAME);
    let guest = "org.example.Lock";
    let text = format!("name = \"Lock\"\nbus = \"{guest}\"\nwithin = \"login\"\n");
    std::fs::write(folder.join("lock.toml"), text).unwrap();
    let host = daemon.serve_with(NAME, Some("pages are missing")).await;
    let _lock = daemon.serve_with(guest, Some("a mistake")).await;
    let bus = daemon.connect().await;
    let listed = bus::list(&bus, std::slice::from_ref(&folder))
        .await
        .unwrap();
    let place = &listed.places[0];
    let whole = bus::describe_place(&bus, place).await.unwrap();
    assert_eq!(whole.problem.as_deref(), Some("pages are missing"));
    for page in &whole.pages {
        assert_eq!(page.problem.as_deref(), Some("a mistake"));
    }

    drop(host);
    let _host = daemon.serve().await;
    let whole = bus::describe_place(&bus, place).await.unwrap();
    assert_eq!(whole.problem, None);
}

#[tokio::test]
async fn pages_are_sorted_behind_the_first_ones() {
    let daemon = Bus::start();
    let folder = daemon.register("login", NAME);
    let bus = daemon.connect().await;
    let program = daemon.serve().await;
    let listed = bus::list(&bus, std::slice::from_ref(&folder))
        .await
        .unwrap();
    drop(program);
    let place = &listed.places[0];
    for (first, wanted) in [
        (&[][..], ["Keyboard and time", "Monitors", "Your look"]),
        (
            &["Your look", "Monitors"],
            ["Your look", "Monitors", "Keyboard and time"],
        ),
    ] {
        let program = daemon.serve_first(first).await;
        let whole = bus::describe_place(&bus, place).await.unwrap();
        let titles: Vec<&str> = whole.pages.iter().map(|page| page.title.as_str()).collect();
        assert_eq!(titles, wanted);
        drop(program);
    }
}

#[tokio::test]
async fn the_command_line_lists_and_checks() {
    let bus = Bus::start();
    bus.register("login", NAME);
    let _program = bus.serve().await;
    let listed = bus.ask(&["--list"]).await;
    let text = String::from_utf8(listed.stdout).unwrap();
    assert_eq!(text, format!("login\tLogin screen\t{NAME}\n"));
    let checked = bus.ask(&["--check", "login"]).await;
    assert!(checked.status.success(), "{checked:?}");
    let missing = bus.ask(&["--check", "clock"]).await;
    let text = String::from_utf8(missing.stderr).unwrap();
    assert!(!missing.status.success() && text.contains("clock has no settings here"));
}
