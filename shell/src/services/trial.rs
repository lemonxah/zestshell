use std::collections::BTreeMap;
use std::os::unix::process::ExitStatusExt;
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use zestshell_common::command::Printed;

const PATIENCE: Duration = Duration::from_secs(10);
const LAST: Duration = Duration::from_millis(300);
const MOST: u64 = 64 << 10;

#[derive(Debug, Clone, Default)]
pub struct Board(Arc<Mutex<BTreeMap<String, Printed>>>);

impl Board {
    fn set(&self, name: &str, printed: Printed) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(name.to_owned(), printed);
    }

    pub fn write(&self, name: &str, raw: &str) {
        let raw = raw.chars().take(MOST as usize / 4).collect();
        self.set(
            name,
            Printed {
                raw,
                ..Printed::default()
            },
        );
    }

    pub fn end(&self, name: &str, ended: ExitStatus) {
        self.set(name, over(String::new(), ended));
    }

    pub fn wipe(&self, name: &str) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(name);
    }

    pub fn read(&self, name: &str) -> Option<Printed> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(name).cloned()
    }
}

fn over(raw: String, ended: ExitStatus) -> Printed {
    Printed {
        raw,
        code: ended.code().or_else(|| ended.signal().map(|by| 128 + by)),
        failed: !ended.success(),
    }
}

struct Group(Option<rustix::process::Pid>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
    }
}

async fn all(from: impl tokio::io::AsyncRead + Unpin) -> String {
    let mut bytes = Vec::new();
    let _ = from.take(MOST).read_to_end(&mut bytes).await;
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

async fn attempt(command: &str, stays: bool) -> Result<Printed, String> {
    let mut child = tokio::process::Command::new("sh")
        .args(["-c", command])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let id = child.id().and_then(|id| i32::try_from(id).ok());
    let _group = Group(id.and_then(rustix::process::Pid::from_raw));
    let (Some(output), Some(problems)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("the command has no output".into());
    };
    let problems = tokio::spawn(all(problems));
    let printed = if stays {
        let mut lines = BufReader::new(output.take(MOST)).lines();
        let first = lines.next_line().await.ok().flatten();
        if let Some(first) = first {
            return Ok(Printed {
                raw: first.trim().to_owned(),
                ..Printed::default()
            });
        }
        String::new()
    } else {
        all(output).await
    };
    let ended = child.wait().await.map_err(|error| error.to_string())?;
    if ended.success() || !(stays || printed.is_empty()) {
        return Ok(Printed {
            raw: printed,
            ..Printed::default()
        });
    }
    let problems = tokio::time::timeout(LAST, problems).await;
    let problems = problems.ok().and_then(Result::ok).unwrap_or_default();
    let last = problems
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty());
    Ok(over(last.unwrap_or_default().to_owned(), ended))
}

pub fn run(command: &str, stays: bool) -> Result<Printed, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async {
        let attempt = tokio::time::timeout(PATIENCE, attempt(command, stays)).await;
        attempt.unwrap_or_else(|_| {
            Ok(Printed {
                failed: true,
                ..Printed::default()
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_tells_what_it_printed() {
        let printed = run("echo a; echo b", false).unwrap();
        assert_eq!((printed.raw.as_str(), printed.failed), ("a\nb", false));
        let printed = run("echo a; sleep 60", true).unwrap();
        assert_eq!((printed.raw.as_str(), printed.failed), ("a", false));
        let printed = run("true", true).unwrap();
        assert_eq!(printed, Printed::default());
    }

    #[test]
    fn a_command_that_fails_tells_its_last_words_and_its_code() {
        for stays in [true, false] {
            let printed = run("echo first >&2; echo why >&2; exit 2", stays).unwrap();
            let wanted = Printed {
                raw: "why".into(),
                code: Some(2),
                failed: true,
            };
            assert_eq!(printed, wanted);
        }
        let printed = run("not-a-program-at-all", false).unwrap();
        assert_eq!((printed.code, printed.failed), (Some(127), true));
    }

    #[test]
    fn everything_a_trial_started_is_ended() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("id");
        let command = format!("sleep 60 & echo $! > {}; echo a; wait", file.display());
        assert_eq!(run(&command, true).unwrap().raw, "a");
        let id = std::fs::read_to_string(&file).unwrap();
        let id = id.trim();
        let is_there = || {
            let state = std::fs::read_to_string(format!("/proc/{id}/stat"));
            state.is_ok_and(|state| !state.contains(") Z "))
        };
        for _ in 0..100 {
            if !is_there() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{id} still runs");
    }

    #[test]
    fn the_board_keeps_the_last_line() {
        let board = Board::default();
        assert_eq!(board.read("a"), None);
        board.write("a", "1");
        board.write("a", "2");
        assert_eq!(board.read("a").unwrap().raw, "2");
        board.wipe("a");
        assert_eq!(board.read("a"), None);
    }
}
