use crate::files;
use serde::Serialize;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

pub fn socket() -> PathBuf {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    files::runtime().join(format!("zestshell-{}.sock", display.replace('/', "_")))
}

pub fn is_running() -> bool {
    UnixStream::connect(socket()).is_ok()
}

pub fn send(request: &impl Serialize) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket())
        .map_err(|_| "zestshell is not running on this display".to_owned())?;
    let mut text = serde_json::to_string(request).map_err(|error| error.to_string())?;
    text.push('\n');
    let mut answer = String::new();
    stream
        .write_all(text.as_bytes())
        .and_then(|()| stream.read_to_string(&mut answer))
        .map_err(|error| error.to_string())?;
    match answer.split_at_checked(1) {
        Some(("y", rest)) => Ok(rest.to_owned()),
        Some(("e", rest)) => Err(rest.to_owned()),
        _ => Err(String::new()),
    }
}

pub fn tell(words: &[&str]) -> Result<String, String> {
    send(&serde_json::json!({ "Words": words }))
}
