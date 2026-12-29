use crate::config::{Notifications, Showing};
use crate::services::notes::{Note, Urgency};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const WITH_PICTURE: usize = 20;

pub struct Toast {
    pub note: Note,
    pub until: Option<Instant>,
}

#[derive(Default)]
pub struct Notes {
    pub toasts: Vec<Toast>,
    pub history: Vec<Note>,
    pub is_quiet: bool,
    pub is_held: bool,
    own: u32,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    app: String,
    icon: String,
    entry: Option<String>,
    title: String,
    body: String,
    is_critical: bool,
    time: i64,
}

fn lasts(note: &Note, config: &Notifications) -> Option<Duration> {
    if note.urgency == Urgency::Critical || note.milliseconds == 0 {
        return None;
    }
    let usual = if note.urgency == Urgency::Low {
        config.low_seconds
    } else {
        config.seconds
    };
    Some(if note.milliseconds > 0 {
        Duration::from_millis(note.milliseconds as u64).max(Duration::from_secs(1))
    } else {
        Duration::from_secs(usual.max(1))
    })
}

pub fn programs(saved: &str) -> Vec<String> {
    let saved: Vec<Saved> = serde_json::from_str(saved).unwrap_or_default();
    let mut names: Vec<String> = saved.into_iter().map(|note| note.app).collect();
    names.sort();
    names.dedup();
    names
}

impl Notes {
    pub fn own_id(&mut self) -> u32 {
        self.own = self.own.wrapping_add(1) % (u32::MAX / 2);
        u32::MAX - self.own
    }

    pub fn saved(&self) -> String {
        let saved = self.history.iter().map(|note| Saved {
            app: note.app.clone(),
            icon: note.icon.clone(),
            entry: note.entry.clone(),
            title: note.title.clone(),
            body: note.body.clone(),
            is_critical: note.urgency == Urgency::Critical,
            time: note.time,
        });
        serde_json::to_string(&saved.collect::<Vec<_>>()).unwrap_or_default()
    }

    pub fn restore(&mut self, text: &str, most: usize) {
        let saved: Vec<Saved> = serde_json::from_str(text).unwrap_or_default();
        for saved in saved.into_iter().take(most) {
            let id = self.own_id();
            self.history.push(Note {
                id,
                app: saved.app,
                icon: saved.icon,
                entry: saved.entry,
                title: saved.title,
                body: saved.body,
                urgency: if saved.is_critical {
                    Urgency::Critical
                } else {
                    Urgency::Normal
                },
                time: saved.time,
                ..Note::default()
            });
        }
    }

    pub fn add(&mut self, note: Note, config: &Notifications, is_busy: bool, now: Instant) {
        let names = [note.entry.as_deref(), Some(note.app.as_str())];
        let showing = config.of(names.into_iter().flatten());
        if showing == Showing::Nothing {
            return;
        }
        self.history.retain(|known| known.id != note.id);
        if !note.is_transient {
            self.history.insert(0, note.clone());
            self.history.truncate(config.kept);
            for old in self.history.iter_mut().skip(WITH_PICTURE) {
                old.picture = None;
            }
        }
        let shown = self
            .toasts
            .iter()
            .position(|toast| toast.note.id == note.id);
        let is_quiet = self.is_quiet || is_busy;
        let is_kept_away = is_quiet && note.urgency != Urgency::Critical;
        if showing == Showing::List || is_kept_away && showing != Showing::Always {
            if let Some(shown) = shown {
                self.toasts.remove(shown);
            }
            return;
        }
        let toast = Toast {
            until: lasts(&note, config).map(|time| now + time),
            note,
        };
        match shown {
            Some(shown) => self.toasts[shown] = toast,
            None => self.toasts.insert(0, toast),
        }
        self.toasts.truncate(config.most.max(1));
    }

    pub fn expire(&mut self, now: Instant) -> Vec<u32> {
        if self.is_held {
            return Vec::new();
        }
        let mut gone = Vec::new();
        self.toasts.retain(|toast| {
            let stays = toast.until.is_none_or(|until| until > now);
            if !stays && toast.note.is_transient {
                gone.push(toast.note.id);
            }
            stays
        });
        gone
    }

    pub fn hold(&mut self, held: bool, now: Instant) {
        if self.is_held && !held {
            let soon = now + Duration::from_secs(2);
            for toast in &mut self.toasts {
                toast.until = toast.until.map(|until| until.max(soon));
            }
        }
        self.is_held = held;
    }

    pub fn next(&self) -> Option<Instant> {
        self.toasts.iter().filter_map(|toast| toast.until).min()
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.toasts.len() + self.history.len();
        self.toasts.retain(|toast| toast.note.id != id);
        self.history.retain(|note| note.id != id);
        before != self.toasts.len() + self.history.len()
    }

    pub fn hide(&mut self, id: u32) {
        self.toasts.retain(|toast| toast.note.id != id);
    }

    pub fn find(&self, id: u32) -> Option<&Note> {
        self.toasts
            .iter()
            .map(|toast| &toast.note)
            .chain(&self.history)
            .find(|note| note.id == id)
    }

    pub fn clear(&mut self) -> Vec<u32> {
        self.toasts.clear();
        std::mem::take(&mut self.history)
            .into_iter()
            .map(|note| note.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32) -> Note {
        Note {
            id,
            milliseconds: -1,
            ..Note::default()
        }
    }

    #[test]
    fn notes_leave_the_screen_and_stay_in_the_list() {
        let (config, now) = (Notifications::default(), Instant::now());
        let mut notes = Notes::default();
        notes.add(note(1), &config, false, now);
        notes.add(
            Note {
                urgency: Urgency::Critical,
                ..note(2)
            },
            &config,
            false,
            now,
        );
        let later = now + Duration::from_secs(60);
        assert_eq!(notes.next(), Some(now + Duration::from_secs(8)));
        assert!(notes.expire(later).is_empty());
        assert_eq!(notes.toasts.len(), 1);
        assert_eq!(notes.history.len(), 2);
        assert!(notes.remove(2) && !notes.remove(2));
        assert_eq!(notes.clear(), [1]);
    }

    #[test]
    fn a_new_version_replaces_the_old_one() {
        let (config, now) = (Notifications::default(), Instant::now());
        let mut notes = Notes::default();
        notes.add(note(1), &config, false, now);
        notes.add(note(2), &config, false, now);
        notes.add(
            Note {
                title: "new".into(),
                ..note(1)
            },
            &config,
            false,
            now,
        );
        assert_eq!(notes.toasts.len(), 2);
        assert_eq!(notes.toasts[1].note.title, "new");
        assert_eq!(notes.history[0].title, "new");
    }

    #[test]
    fn do_not_disturb_keeps_all_but_critical_ones_away() {
        let (config, now) = (Notifications::default(), Instant::now());
        let mut notes = Notes {
            is_quiet: true,
            ..Notes::default()
        };
        notes.add(note(1), &config, false, now);
        assert!(notes.toasts.is_empty() && notes.history.len() == 1);
        let critical = Note {
            urgency: Urgency::Critical,
            ..note(2)
        };
        notes.add(critical, &config, false, now);
        assert_eq!(notes.toasts.len(), 1);
    }

    #[test]
    fn an_app_can_be_left_out_or_always_shown() {
        let text = "[notifications.apps]\na = \"nothing\"\nb = \"list\"\nc = \"always\"\n";
        let config = crate::config::Config::read(text).unwrap().notifications;
        let from = |id: u32, app: &str| Note {
            app: app.into(),
            ..note(id)
        };
        let now = Instant::now();
        let mut notes = Notes::default();
        for (id, app) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
            notes.add(from(id, app), &config, true, now);
        }
        let shown: Vec<u32> = notes.toasts.iter().map(|toast| toast.note.id).collect();
        let kept: Vec<u32> = notes.history.iter().map(|note| note.id).collect();
        assert_eq!((shown, kept), (vec![3], vec![4, 3, 2]));
    }

    #[test]
    fn the_list_is_there_again_after_a_restart() {
        let (config, now) = (Notifications::default(), Instant::now());
        let mut notes = Notes::default();
        notes.add(
            Note {
                title: "first".into(),
                actions: vec![("a".into(), "b".into())],
                urgency: Urgency::Critical,
                ..note(1)
            },
            &config,
            false,
            now,
        );
        notes.add(note(2), &config, false, now);
        let mut later = Notes::default();
        later.restore(&notes.saved(), 10);
        assert_eq!(later.history.len(), 2);
        assert_eq!(later.history[1].title, "first");
        assert_eq!(later.history[1].urgency, Urgency::Critical);
        assert!(later.history[1].actions.is_empty());
        assert!(later.history.iter().all(|note| note.id > u32::MAX / 2));
        assert_ne!(later.history[0].id, later.history[1].id);
        later.restore("nonsense", 10);
        assert_eq!(later.history.len(), 2);
    }

    #[test]
    fn notes_under_the_pointer_wait() {
        let (config, now) = (Notifications::default(), Instant::now());
        let mut notes = Notes::default();
        let transient = Note {
            is_transient: true,
            milliseconds: 1000,
            ..note(1)
        };
        notes.add(transient, &config, false, now);
        assert!(notes.history.is_empty());
        notes.hold(true, now);
        let later = now + Duration::from_secs(5);
        assert!(notes.expire(later).is_empty());
        assert_eq!(notes.toasts.len(), 1);
        notes.hold(false, later);
        notes.expire(later);
        assert_eq!(notes.toasts.len(), 1);
        assert_eq!(notes.expire(later + Duration::from_secs(3)), [1]);
    }
}
