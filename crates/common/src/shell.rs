use crate::files;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

pub fn socket() -> PathBuf {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    files::runtime().join(format!("zestshell-{}.sock", display.replace('/', "_")))
}

pub fn is_running() -> bool {
    UnixStream::connect(socket()).is_ok()
}
