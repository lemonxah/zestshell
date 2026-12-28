use crate::config::Notifications;
use crate::services::notes::{Note, Urgency};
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

impl Notes {
    pub fn add(&mut self, note: Note, config: &Notifications, now: Instant) {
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
        if self.is_quiet && note.urgency != Urgency::Critical {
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
        notes.add(note(1), &config, now);
        notes.add(
            Note {
                urgency: Urgency::Critical,
                ..note(2)
            },
            &config,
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
        notes.add(note(1), &config, now);
        notes.add(note(2), &config, now);
        notes.add(
            Note {
                title: "new".into(),
                ..note(1)
            },
            &config,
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
        notes.add(note(1), &config, now);
        assert!(notes.toasts.is_empty() && notes.history.len() == 1);
        let critical = Note {
            urgency: Urgency::Critical,
            ..note(2)
        };
        notes.add(critical, &config, now);
        assert_eq!(notes.toasts.len(), 1);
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
        notes.add(transient, &config, now);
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
