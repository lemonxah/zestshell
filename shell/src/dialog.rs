use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use zestshell_common::lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Confirm,
    Login,
    Pairing,
    Secrets,
    Join,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmation {
    pub question: String,
    pub text: String,
    pub yes: String,
    pub no: String,
    pub seconds: u32,
    #[serde(default)]
    pub everywhere: bool,
}

impl Default for Confirmation {
    fn default() -> Self {
        Self {
            question: String::new(),
            text: String::new(),
            yes: "Yes".into(),
            no: "No".into(),
            seconds: 0,
            everywhere: false,
        }
    }
}

impl Confirmation {
    pub fn translated(mut self) -> Self {
        for text in [
            &mut self.question,
            &mut self.text,
            &mut self.yes,
            &mut self.no,
        ] {
            if let Some(known) = lang::known(text) {
                known.clone_into(text);
            }
        }
        self
    }
}

pub struct Confirm {
    pub id: u32,
    pub about: Confirmation,
    pub is_yes: bool,
    pub left: u32,
    until: Option<Instant>,
    asker: UnixStream,
}

impl Confirm {
    pub fn new(id: u32, about: Confirmation, asker: UnixStream, now: Instant) -> Self {
        let time = Duration::from_secs(about.seconds.into());
        Self {
            id,
            is_yes: true,
            left: about.seconds,
            until: (about.seconds > 0).then(|| now + time),
            about,
            asker,
        }
    }

    pub fn answer(mut self, is_yes: bool) {
        let _ = self.asker.write_all(if is_yes { b"y" } else { b"n" });
        let _ = self.asker.shutdown(Shutdown::Both);
    }

    pub fn is_over(&mut self, now: Instant) -> bool {
        let Some(until) = self.until else {
            return false;
        };
        let left = until.saturating_duration_since(now);
        self.left = left.as_secs() as u32 + u32::from(left.subsec_nanos() > 0);
        left.is_zero()
    }

    pub fn next(&self, now: Instant) -> Option<Instant> {
        let left = self.until?.saturating_duration_since(now);
        let part = Duration::from_nanos(left.subsec_nanos().into());
        let step = if part.is_zero() && !left.is_zero() {
            Duration::from_secs(1)
        } else {
            part
        };
        Some(now + step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_question_counts_down_to_its_end() {
        let (asker, mut answer) = UnixStream::pair().unwrap();
        let _watched = asker.try_clone().unwrap();
        let about = Confirmation {
            seconds: 2,
            ..Confirmation::default()
        };
        let start = Instant::now();
        let mut confirm = Confirm::new(1, about, asker, start);
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        assert_eq!(confirm.next(start), Some(after(1000)));
        assert!(!confirm.is_over(after(400)));
        assert_eq!(confirm.left, 2);
        assert_eq!(confirm.next(after(400)), Some(after(1000)));
        assert!(!confirm.is_over(after(1000)));
        assert_eq!(confirm.left, 1);
        assert!(confirm.is_over(after(2000)));
        confirm.answer(false);
        let mut text = String::new();
        answer.read_to_string(&mut text).unwrap();
        assert_eq!(text, "n");
    }

    #[test]
    fn a_question_without_a_time_stays() {
        let (asker, _answer) = UnixStream::pair().unwrap();
        let now = Instant::now();
        let mut confirm = Confirm::new(1, Confirmation::default(), asker, now);
        assert!(!confirm.is_over(now + Duration::from_secs(9999)));
        assert_eq!(confirm.next(now), None);
    }
}
