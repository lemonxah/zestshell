use super::{AGAIN, Event, Tell};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::MissedTickBehavior;
pub use zestshell_sound::{
    Card, Channel, Device, Kind, LOUDEST, Levels, Order, Port, Profile, Side, Sound, Stream, Thing,
};
use zestshell_sound::{Link, Problem};

const TOGETHER: Duration = Duration::from_millis(30);
const TICK: Duration = Duration::from_millis(40);

async fn serve(
    tell: &Tell,
    orders: &mut UnboundedReceiver<Order>,
    listens: &mut Option<Order>,
) -> Result<(), Problem> {
    let mut link = Link::open(c"zestshell").await?;
    let mut sound = link.read().await?;
    tell.tell(Event::Sound(sound.clone()));
    if let Some(order) = listens.clone() {
        link.follow(order, &mut sound).await?;
    }
    let mut ticks = tokio::time::interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut levels = Levels::new();
    let mut told = sound.clone();
    loop {
        let mut waiting = VecDeque::new();
        tokio::select! {
            order = orders.recv() => match order {
                Some(order) => waiting.push_back(order),
                None => return Ok(()),
            },
            changed = link.changed() => changed?,
            _ = ticks.tick(), if link.is_listening() || !levels.is_empty() => {
                let new = link.levels();
                if new != levels {
                    levels = new;
                    tell.tell(Event::Levels(levels.clone()));
                }
                continue;
            }
        }
        if waiting.is_empty() {
            tokio::time::sleep(TOGETHER).await;
        }
        while let Ok(order) = orders.try_recv() {
            match waiting.back_mut() {
                Some(last) if order.replaces(last) => *last = order,
                _ => waiting.push_back(order),
            }
        }
        let is_asked = !waiting.is_empty();
        for order in waiting {
            if matches!(order, Order::Listen { .. }) {
                *listens = Some(order.clone());
            }
            if let Err(error) = link.follow(order, &mut sound).await {
                tell.tell(Event::Problem(format!("Sound: {error}")));
            }
        }
        sound = link.read().await?;
        if is_asked || sound != told {
            told = sound.clone();
            tell.tell(Event::Sound(sound.clone()));
        }
    }
}

pub async fn run(tell: Tell, mut orders: UnboundedReceiver<Order>) {
    let mut last = String::new();
    let mut listens = None;
    loop {
        if let Err(error) = serve(&tell, &mut orders, &mut listens).await {
            let error = error.to_string();
            if error != last {
                eprintln!("zestshell: sound: {error}");
                last = error;
            }
            tell.tell(Event::Sound(Sound::default()));
            tell.tell(Event::Levels(Levels::new()));
        }
        if orders.is_closed() {
            return;
        }
        tokio::time::sleep(AGAIN).await;
    }
}
