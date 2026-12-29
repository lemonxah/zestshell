use serde::{Deserialize, Serialize};
use zestshell_common::time::Time;

const DAY: i64 = 86_400;
const MOST: usize = 20;
const LONGEST: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    pub id: u32,
    pub title: String,
    pub start: i64,
    pub end: i64,
}

impl Timer {
    pub fn left(&self, now: i64) -> i64 {
        (self.end - now).max(0)
    }

    pub fn part(&self, now: i64) -> f32 {
        let whole = (self.end - self.start).max(1) as f32;
        self.left(now) as f32 / whole
    }
}

#[derive(Debug, Default)]
pub struct Timers {
    pub all: Vec<Timer>,
    last: u32,
}

pub fn clock(seconds: i64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn duration(text: &str) -> Option<i64> {
    let mut seconds = 0_i64;
    let mut number = String::new();
    let mut last = 0;
    for letter in text.chars() {
        if letter.is_ascii_digit() {
            number.push(letter);
            continue;
        }
        last = match letter {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(number.parse::<i64>().ok()?.checked_mul(last)?)?;
        number.clear();
    }
    if !number.is_empty() {
        let unit = match last {
            0 | 3600 => 60,
            60 => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(number.parse::<i64>().ok()?.checked_mul(unit)?)?;
    }
    (1..=7 * DAY).contains(&seconds).then_some(seconds)
}

pub fn end(text: &str, now: i64) -> Option<i64> {
    let text = text.trim().to_lowercase();
    if let Some(minute) = crate::config::minute_of_day(&text) {
        let own = i64::from(Time::at(now).minute_of_day()) * 60 + now.rem_euclid(60);
        let wait = (i64::from(minute) * 60 - own).rem_euclid(DAY);
        return Some(now + if wait == 0 { DAY } else { wait });
    }
    duration(&text).map(|seconds| now + seconds)
}

impl Timers {
    pub fn add(&mut self, title: &str, end: i64, now: i64) -> Result<u32, String> {
        if self.all.len() >= MOST {
            return Err(format!("there are already {MOST} timers"));
        }
        self.last = self.last.wrapping_add(1);
        self.all.push(Timer {
            id: self.last,
            title: title.trim().chars().take(LONGEST).collect(),
            start: now,
            end,
        });
        self.all.sort_by_key(|timer| timer.end);
        Ok(self.last)
    }

    pub fn stop(&mut self, id: u32) -> bool {
        let before = self.all.len();
        self.all.retain(|timer| timer.id != id);
        before != self.all.len()
    }

    pub fn over(&mut self, now: i64) -> Vec<Timer> {
        let due = self.all.partition_point(|timer| timer.end <= now);
        self.all.drain(..due).collect()
    }

    pub fn saved(&self) -> String {
        serde_json::to_string(&self.all).unwrap_or_default()
    }

    pub fn restore(&mut self, text: &str) {
        self.all = serde_json::from_str(text).unwrap_or_default();
        self.all.truncate(MOST);
        self.all.sort_by_key(|timer| timer.end);
        self.last = self.all.iter().map(|timer| timer.id).max().unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read() {
        for (text, seconds) in [
            ("10m", 600),
            ("25", 1500),
            ("90s", 90),
            ("1h30", 5400),
            ("1h", 3600),
            ("2m30", 150),
            ("1h2m3s", 3723),
            (" 5M ", 300),
        ] {
            assert_eq!(end(text, 1000), Some(1000 + seconds), "{text}");
        }
        for wrong in [
            "",
            "m",
            "0",
            "x",
            "5x",
            "3s4",
            "-5",
            "99999999999999999999h",
            "9999h",
        ] {
            assert_eq!(end(wrong, 1000), None, "{wrong}");
        }
        let now = 1_798_441_860;
        let at = end("23:59", now).unwrap();
        assert!(at > now && at <= now + DAY);
        assert_eq!(Time::at(at).format("%H:%M:%S"), "23:59:00");
    }

    #[test]
    fn timers_end_in_their_order_and_are_kept() {
        let mut timers = Timers::default();
        timers.add("tea", 500, 100).unwrap();
        let egg = timers.add("egg", 300, 100).unwrap();
        timers.add("late", 900, 100).unwrap();
        assert_eq!(timers.all[0].title, "egg");
        assert_eq!(
            (timers.all[0].left(200), timers.all[0].part(200)),
            (100, 0.5)
        );
        let mut other = Timers::default();
        other.restore(&timers.saved());
        assert_eq!(other.all, timers.all);
        assert!(other.add("new", 1000, 100).unwrap() > 3);
        assert!(timers.stop(egg) && !timers.stop(egg));
        let over: Vec<String> = timers.over(500).into_iter().map(|one| one.title).collect();
        assert_eq!(over, ["tea"]);
        assert_eq!(clock(59) + " " + &clock(3661), "0:59 1:01:01");
    }
}
