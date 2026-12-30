use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zestshell_common::shell;
use zestshell_settings_protocol::service::Tell;
use zestshell_settings_protocol::{Description, Kind, Page};

const KEEP: &str = "displays.keep";
const UNDO: &str = "displays.undo";
const QUESTION: &str = "Keep these display settings?";
const TEXT: &str = "This question is on every screen. If one of them is dark or garbled, wait: without an answer the old settings come back.";
const SECONDS: &str = "19";

#[derive(Default)]
struct Shown {
    number: u64,
    child: Option<Child>,
}

#[derive(Clone, Default)]
pub struct Trial {
    shown: Arc<Mutex<Shown>>,
    pub tell: Option<Tell>,
}

pub fn is_choice(id: &str) -> bool {
    id.ends_with(KEEP) || id.ends_with(UNDO)
}

pub fn is_open(description: &Description, prefix: &str) -> bool {
    let kind = description
        .field(&format!("{prefix}{KEEP}"))
        .map(|field| &field.kind);
    matches!(kind, Some(Kind::Action { disabled, .. }) if !disabled)
}

pub fn without_choices(pages: &mut [Page]) {
    for page in pages {
        page.groups.retain(|group| {
            group.fields.is_empty() || !group.fields.iter().all(|field| is_choice(&field.id))
        });
    }
}

fn question() -> Command {
    let mut question = Command::new("zestshell");
    question.args(["confirm", "--everywhere"]);
    question.args(["--yes", "Keep", "--no", "Go back now"]);
    question.args(["--seconds", SECONDS, "--text", TEXT, QUESTION]);
    question
}

impl Trial {
    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn close(&self) {
        let mut shown = self.shown();
        shown.number += 1;
        if let Some(mut child) = shown.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn ask(&self, answer: impl FnOnce(&str) -> Result<(), String> + Send + 'static) {
        self.close();
        if shell::is_running() {
            self.ask_with(question(), answer);
        }
    }

    fn ask_with(
        &self,
        mut question: Command,
        answer: impl FnOnce(&str) -> Result<(), String> + Send + 'static,
    ) {
        let child = question
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                eprintln!("zestshell-system: the question about the displays: {error}");
                return;
            }
        };
        let Some(mut said) = child.stdout.take() else {
            return;
        };
        let mut shown = self.shown();
        shown.child = Some(child);
        let number = shown.number;
        drop(shown);
        let own = self.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = said.read_to_string(&mut text);
            let mut shown = own.shown();
            if shown.number != number {
                return;
            }
            if let Some(mut child) = shown.child.take() {
                let _ = child.wait();
            }
            drop(shown);
            let done = match text.trim() {
                "yes" => answer(KEEP),
                "no" => answer(UNDO),
                _ => Ok(()),
            };
            if let Err(error) = done {
                eprintln!("zestshell-system: the displays: {error}");
            }
            if let Some(tell) = &own.tell {
                tell.tell();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;
    use zestshell_settings_protocol::{Field, Group, PROTOCOL};

    fn asked(trial: &Trial, script: &str) -> Receiver<String> {
        let (heard, hears) = channel();
        let mut question = Command::new("sh");
        question.args(["-c", script]);
        trial.ask_with(question, move |id| {
            heard.send(id.to_owned()).map_err(|error| error.to_string())
        });
        hears
    }

    #[test]
    fn the_answer_decides_about_the_displays() {
        let trial = Trial::default();
        for (script, wanted) in [
            ("echo yes", Some(KEEP)),
            ("echo no; exit 1", Some(UNDO)),
            ("exit 1", None),
        ] {
            let heard = asked(&trial, script).recv().ok();
            assert_eq!(heard.as_deref(), wanted, "{script}");
        }
    }

    #[test]
    fn an_older_question_does_not_count() {
        let trial = Trial::default();
        let old = asked(&trial, "exec sleep 20");
        trial.close();
        let new = asked(&trial, "echo yes");
        assert_eq!(new.recv().as_deref(), Ok(KEEP));
        assert!(old.recv_timeout(Duration::from_secs(5)).is_err());
    }

    #[test]
    fn the_choices_are_found_and_left_out() {
        let described = |prefix: &str, is_open| {
            let id = |name: &str| format!("{prefix}{name}");
            let choices = vec![
                Field::action(&id(KEEP), "Keep", "Keep").only_if(is_open),
                Field::action(&id(UNDO), "Undo", "Undo").only_if(is_open),
            ];
            let other = vec![Field::toggle(&id("displays.DP-1.on"), "In use", true, true)];
            let groups = vec![Group::new("New", choices), Group::new("DP-1", other)];
            Description {
                protocol: PROTOCOL,
                problem: None,
                pages: vec![Page::new("Displays", groups)],
            }
        };
        for prefix in ["", "zestwm."] {
            assert!(!is_open(&described(prefix, false), prefix));
            let mut description = described(prefix, true);
            assert!(is_open(&description, prefix));
            without_choices(&mut description.pages);
            assert_eq!(description.pages[0].groups.len(), 1);
            assert_eq!(description.pages[0].groups[0].fields.len(), 1);
        }
    }
}
