use super::secrets::{Field, Request};
use crate::secret::Secret;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use zeroize::Zeroizing;

const LONGEST: u64 = 1 << 20;

#[derive(Debug, Clone)]
pub struct Places {
    pub plugins: Vec<PathBuf>,
    pub programs: Vec<PathBuf>,
}

impl Default for Places {
    fn default() -> Self {
        let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect();
        Self {
            plugins: paths(&["/etc/NetworkManager/VPN", "/usr/lib/NetworkManager/VPN"]),
            programs: paths(&["/usr/libexec", "/usr/lib", "/usr/lib/NetworkManager"]),
        }
    }
}

pub type Known = Vec<(String, Zeroizing<String>)>;

#[derive(Default)]
pub struct Found {
    pub text: String,
    pub fields: Vec<Field>,
    pub known: Known,
}

pub enum Said {
    Nothing,
    Cancelled,
    Found(Found),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Plugin {
    program: PathBuf,
    has_fields: bool,
    takes_hints: bool,
}

type Groups = Vec<(String, HashMap<String, String>)>;

fn plain(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            text.push(letter);
            continue;
        }
        match letters.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some(other) => text.push(other),
            None => {}
        }
    }
    text
}

fn groups(text: &str) -> Groups {
    let mut groups = Groups::new();
    for line in text.lines() {
        let line = line.trim_start();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.trim_end().strip_suffix(']'))
        {
            groups.push((name.to_owned(), HashMap::new()));
        } else if !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
            && let Some((_, values)) = groups.last_mut()
        {
            let value = plain(value.trim_start());
            values.insert(key.trim_end().to_owned(), value);
        }
    }
    groups
}

fn is_true(values: &HashMap<String, String>, key: &str) -> bool {
    values
        .get(key)
        .is_some_and(|value| matches!(value.trim(), "true" | "1" | "yes"))
}

fn plugin(places: &Places, service: &str) -> Option<Plugin> {
    let files = places.plugins.iter().flat_map(|folder| {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        files.map(|file| file.path())
    });
    files
        .filter(|file| file.extension().is_some_and(|ending| ending == "name"))
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .find_map(|text| {
            let groups = groups(&text);
            let group = |name: &str| {
                let found = groups.iter().find(|(known, _)| known == name)?;
                Some(&found.1)
            };
            let about = group("VPN Connection")?;
            if about.get("service").is_none_or(|known| known != service) {
                return None;
            }
            let window = group("GNOME")?;
            let program = window.get("auth-dialog")?;
            let folders = places.programs.iter();
            Some(Plugin {
                program: folders
                    .map(|folder| folder.join(program))
                    .find(|program| program.is_file())?,
                has_fields: is_true(window, "supports-external-ui-mode"),
                takes_hints: is_true(window, "supports-hints"),
            })
        })
}

fn asked(text: &str) -> Option<Found> {
    let groups = groups(text);
    let ((first, about), rest) = groups.split_first()?;
    if first != "VPN Plugin UI" {
        return None;
    }
    let mut found = Found {
        text: about.get("Description").cloned().unwrap_or_default(),
        ..Found::default()
    };
    for (key, values) in rest {
        let value = values.get("Value").map_or("", String::as_str);
        if is_true(values, "ShouldAsk") {
            let label = values.get("Label").filter(|label| !label.is_empty());
            let mut typed = Secret::default();
            typed.add(value);
            found.fields.push(Field {
                key: key.clone(),
                label: label.unwrap_or(key).trim_end_matches(':').to_owned(),
                is_shown: !is_true(values, "IsSecret") || is_true(values, "ForceEcho"),
                value: typed,
            });
        } else if !value.is_empty() {
            let value = Zeroizing::new(value.to_owned());
            found.known.push((key.clone(), value));
        }
    }
    Some(found)
}

fn entered(text: &str) -> Found {
    let mut found = Found::default();
    let mut lines = text.lines();
    while let Some(key) = lines.next().filter(|key| !key.is_empty()) {
        let value = lines.next().unwrap_or_default().to_owned();
        found.known.push((key.to_owned(), Zeroizing::new(value)));
    }
    found
}

fn input(request: &Request) -> Zeroizing<String> {
    let mut text = Zeroizing::new(String::new());
    let mut add = |kind: &str, key: &str, value: &str| {
        for (name, words) in [("KEY", key), ("VAL", value)] {
            for (at, line) in words.split('\n').enumerate() {
                if at == 0 {
                    text.push_str(&format!("{kind}_{name}"));
                }
                text.push('=');
                text.push_str(line);
                text.push('\n');
            }
        }
        text.push('\n');
    };
    for (key, value) in &request.data {
        add("DATA", key, value);
    }
    for (key, value) in &request.secrets {
        add("SECRET", key, value);
    }
    text.push_str("DONE\nQUIT\n");
    text
}

async fn talk(program: &mut Command, input: &str) -> std::io::Result<Option<Zeroizing<String>>> {
    let mut child = program
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut text = Zeroizing::new(String::new());
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    if let Some(mut stdin) = stdin {
        let _ = stdin.write_all(input.as_bytes()).await;
    }
    if let Some(stdout) = stdout {
        stdout.take(LONGEST).read_to_string(&mut text).await?;
    }
    let is_done = child.wait().await?.success();
    Ok(is_done.then_some(text))
}

fn command(plugin: &Plugin, request: &Request) -> Command {
    let mut command = Command::new(&plugin.program);
    command
        .args(["-u", &request.uuid, "-n", &request.name])
        .args(["-s", &request.service, "-i"]);
    if plugin.has_fields {
        command.arg("--external-ui-mode");
    }
    if request.is_again {
        command.arg("-r");
    }
    if plugin.takes_hints {
        for hint in &request.hints {
            command.args(["-t", hint]);
        }
    }
    command
}

pub async fn ask(places: &Places, request: &Request) -> Said {
    let Some(plugin) = plugin(places, &request.service) else {
        return Said::Nothing;
    };
    let said = talk(&mut command(&plugin, request), &input(request)).await;
    let text = said.unwrap_or_else(|error| {
        eprintln!("zestshell: {}: {error}", plugin.program.display());
        None
    });
    if plugin.has_fields {
        let found = text.and_then(|text| asked(&text));
        return found.map_or(Said::Nothing, Said::Found);
    }
    let found = text.map(|text| entered(&text)).unwrap_or_default();
    if found.known.is_empty() {
        Said::Cancelled
    } else {
        Said::Found(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    const ASKED: &str = "[VPN Plugin UI]\nVersion=2\nDescription=Log in to\\s“Work”.\n\n\
        [password]\nValue=\nLabel=Password:\nIsSecret=true\nShouldAsk=true\nForceEcho=false\n\n\
        [code]\nValue=12\nLabel=\nIsSecret=true\nShouldAsk=true\nForceEcho=true\n\n\
        [cert-pass]\nValue=pear\nLabel=Certificate\nIsSecret=true\nShouldAsk=false\n\n\
        [other]\nValue=\nShouldAsk=false\n";

    fn request() -> Request {
        Request {
            name: "Work".into(),
            uuid: "u-1".into(),
            service: "org.example.tunnel".into(),
            data: vec![("user".into(), "ann\nlee".into())],
            hints: vec!["password".into()],
            is_again: true,
            ..Request::default()
        }
    }

    fn places(folder: &Path, about: &str, script: &str) -> Places {
        let program = folder.join("ask");
        std::fs::write(&program, format!("#!/bin/sh\n{script}")).unwrap();
        std::fs::set_permissions(&program, PermissionsExt::from_mode(0o700)).unwrap();
        let text = format!(
            "[VPN Connection]\nname=tunnel\nservice=org.example.tunnel\n\n[GNOME]\nauth-dialog=ask\n{about}"
        );
        std::fs::write(folder.join("tunnel.name"), text).unwrap();
        Places {
            plugins: vec!["/nothing".into(), folder.to_owned()],
            programs: vec!["/nothing".into(), folder.to_owned()],
        }
    }

    #[test]
    fn the_fields_of_a_plugin_are_read() {
        let found = asked(ASKED).unwrap();
        assert_eq!(found.text, "Log in to “Work”.");
        let fields: Vec<(&str, &str, bool, &str)> = found
            .fields
            .iter()
            .map(|field| {
                let (key, label) = (field.key.as_str(), field.label.as_str());
                (key, label, field.is_shown, field.value.text())
            })
            .collect();
        let password = ("password", "Password", false, "");
        assert_eq!(fields, [password, ("code", "code", true, "12")]);
        assert_eq!(found.known.len(), 1);
        assert_eq!(found.known[0].1.as_str(), "pear");
        assert!(asked("[password]\nValue=\n").is_none());
        assert!(asked("").is_none());
    }

    #[tokio::test]
    async fn a_plugin_is_told_the_settings_and_asked_for_its_fields() {
        let folder = tempfile::tempdir().unwrap();
        let script = "cat > \"$0.input\"; echo \"$@\" > \"$0.words\"\n\
            printf '[VPN Plugin UI]\\nVersion=2\\n[password]\\nShouldAsk=true\\n'";
        let about = "supports-external-ui-mode=true\nsupports-hints=true\n";
        let places = places(folder.path(), about, script);
        let Said::Found(found) = ask(&places, &request()).await else {
            panic!("nothing was found");
        };
        assert_eq!(found.fields.len(), 1);
        let read = |name: &str| std::fs::read_to_string(folder.path().join(name)).unwrap();
        let input = "DATA_KEY=user\nDATA_VAL=ann\n=lee\n\nDONE\nQUIT\n";
        assert_eq!(read("ask.input"), input);
        let words = "-u u-1 -n Work -s org.example.tunnel -i --external-ui-mode -r -t password\n";
        assert_eq!(read("ask.words"), words);
        let other = Request {
            service: "org.example.other".into(),
            ..Request::default()
        };
        assert!(matches!(ask(&places, &other).await, Said::Nothing));
    }

    #[tokio::test]
    async fn a_plugin_with_its_own_window_gives_the_answers() {
        let folder = tempfile::tempdir().unwrap();
        let script = "printf 'cookie\\n%0600d\\ngwcert\\nab\\n\\n\\n' 7";
        let known = places(folder.path(), "", script);
        let Said::Found(found) = ask(&known, &request()).await else {
            panic!("nothing was found");
        };
        assert!(found.fields.is_empty());
        assert_eq!(found.known[0].1.len(), 600);
        assert_eq!(found.known[1].0, "gwcert");
        let closed = places(folder.path(), "", "exit 1");
        assert!(matches!(ask(&closed, &request()).await, Said::Cancelled));
    }
}
