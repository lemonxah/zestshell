use super::power::proxy;
use super::{Event, Tell};
use crate::desktop;
use futures_util::StreamExt;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{sleep, timeout};
use zbus::{Connection, OwnedFd, Proxy};

const NAME: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const PATIENCE: Duration = Duration::from_secs(4);
const STEP: Duration = Duration::from_millis(50);
const MISSED: &str = "The screen was not locked before the computer went to sleep";

async fn hold(login: &Proxy<'_>, is_wanted: bool) -> zbus::Result<Option<OwnedFd>> {
    if !is_wanted {
        return Ok(None);
    }
    let words = ("sleep", "zestshell", "Lock the screen", "delay");
    login.call("Inhibit", &words).await.map(Some)
}

async fn is_locked() -> bool {
    tokio::task::spawn_blocking(desktop::is_locked)
        .await
        .unwrap_or(false)
}

async fn lock(tell: &Tell) -> bool {
    if is_locked().await {
        return true;
    }
    tell.tell(Event::Lock);
    let locked = async {
        while !is_locked().await {
            sleep(STEP).await;
        }
    };
    timeout(PATIENCE, locked).await.is_ok()
}

pub async fn run(tell: Tell, bus: Connection, mut wishes: UnboundedReceiver<bool>) {
    let mut follow = async || -> zbus::Result<()> {
        let login = proxy(&bus, NAME, PATH, "org.freedesktop.login1.Manager").await?;
        let mut sleeps = login.receive_signal("PrepareForSleep").await?;
        let mut is_wanted = false;
        let mut held = None;
        let mut was_locked = true;
        loop {
            tokio::select! {
                wish = wishes.recv() => {
                    let Some(wish) = wish else {
                        return Ok(());
                    };
                    if wish != is_wanted {
                        is_wanted = wish;
                        held = hold(&login, is_wanted).await?;
                    }
                }
                signal = sleeps.next() => {
                    let Some(signal) = signal else {
                        return Ok(());
                    };
                    let starts: bool = signal.body().deserialize()?;
                    if starts {
                        was_locked = !is_wanted || lock(&tell).await;
                        drop(held.take());
                    } else {
                        if !std::mem::replace(&mut was_locked, true) {
                            tell.tell(Event::Problem(MISSED.into()));
                        }
                        held = hold(&login, is_wanted).await?;
                    }
                }
            }
        }
    };
    if let Err(error) = follow().await {
        eprintln!("zestshell: sleep: {error}");
    }
}
