use crate::files;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn replaced(program: PathBuf) -> PathBuf {
    let new = program
        .as_os_str()
        .as_bytes()
        .strip_suffix(b" (deleted)")
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .filter(|path| path.is_file());
    new.unwrap_or(program)
}

pub fn own_program() -> std::io::Result<PathBuf> {
    std::env::current_exe().map(replaced)
}

pub fn start(command: &str) -> Result<(), String> {
    let status = Command::new("setsid")
        .args(["-f", "sh", "-c", command])
        .current_dir(files::home())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("setsid: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command} does not start"))
    }
}

pub fn output(program: &str, words: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let problem = String::from_utf8_lossy(&output.stderr);
    let problem = problem
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("it failed");
    Err(format!("{program}: {problem}"))
}

pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_after_an_update() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("a program");
        let deleted = PathBuf::from(format!("{} (deleted)", program.display()));
        assert_eq!(replaced(deleted.clone()), deleted);
        std::fs::write(&program, "").unwrap();
        assert_eq!(replaced(deleted), program);
        assert_eq!(replaced(program.clone()), program);
    }
}
