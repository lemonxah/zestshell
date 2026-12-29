use crate::{lang, tr};
use std::ffi::{CStr, CString};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

#[derive(Clone, Copy)]
pub struct Time(libc::tm, i64);

fn weekday(at: i32) -> (&'static str, &'static str) {
    match at {
        0 => (tr!("Sunday"), tr!("Sun")),
        1 => (tr!("Monday"), tr!("Mon")),
        2 => (tr!("Tuesday"), tr!("Tue")),
        3 => (tr!("Wednesday"), tr!("Wed")),
        4 => (tr!("Thursday"), tr!("Thu")),
        5 => (tr!("Friday"), tr!("Fri")),
        _ => (tr!("Saturday"), tr!("Sat")),
    }
}

fn month(at: i32) -> (&'static str, &'static str) {
    match at {
        0 => (tr!("January"), tr!("Jan")),
        1 => (tr!("February"), tr!("Feb")),
        2 => (tr!("March"), tr!("Mar")),
        3 => (tr!("April"), tr!("Apr")),
        4 => (tr!("May"), tr!("May")),
        5 => (tr!("June"), tr!("Jun")),
        6 => (tr!("July"), tr!("Jul")),
        7 => (tr!("August"), tr!("Aug")),
        8 => (tr!("September"), tr!("Sep")),
        9 => (tr!("October"), tr!("Oct")),
        10 => (tr!("November"), tr!("Nov")),
        _ => (tr!("December"), tr!("Dec")),
    }
}

fn named(format: &str, day: i32, at: i32) -> String {
    let (day, month) = (weekday(day), month(at));
    let mut full = String::with_capacity(format.len() + 16);
    let mut letters = format.chars();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            full.push(letter);
            continue;
        }
        match letters.next() {
            Some('A') => full.push_str(day.0),
            Some('a') => full.push_str(day.1),
            Some('B') => full.push_str(month.0),
            Some('b' | 'h') => full.push_str(month.1),
            other => {
                full.push('%');
                full.extend(other);
            }
        }
    }
    full
}

pub fn seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

#[allow(unsafe_code)]
pub fn use_language() {
    unsafe { libc::setlocale(libc::LC_TIME, c"".as_ptr()) };
}

pub fn until_next(step: u64) -> Duration {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let step = step.max(1);
    let next = (now.as_secs() / step + 1) * step;
    Duration::from_secs(next)
        .saturating_sub(now)
        .max(Duration::from_millis(5))
}

impl Time {
    #[allow(unsafe_code)]
    pub fn at(seconds: i64) -> Self {
        let clock = seconds as libc::time_t;
        let mut parts = unsafe { std::mem::zeroed::<libc::tm>() };
        unsafe {
            libc::tzset();
            libc::localtime_r(&raw const clock, &raw mut parts);
        }
        Self(parts, seconds)
    }

    pub fn now() -> Self {
        Self::at(seconds())
    }

    pub fn seconds(&self) -> i64 {
        self.1
    }

    pub fn day(&self) -> Day {
        Day {
            year: self.0.tm_year + 1900,
            month: self.0.tm_mon as u32 + 1,
            day: self.0.tm_mday as u32,
        }
    }

    pub fn minute_of_day(&self) -> u32 {
        (self.0.tm_hour * 60 + self.0.tm_min) as u32
    }

    #[allow(unsafe_code)]
    pub fn format(&self, format: &str) -> String {
        let format = if lang::is_chosen() {
            named(format, self.0.tm_wday, self.0.tm_mon)
        } else {
            format.to_owned()
        };
        let Ok(format) = CString::new(format) else {
            return String::new();
        };
        let mut buffer = [0_u8; 256];
        let written = unsafe {
            libc::strftime(
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                format.as_ptr(),
                &raw const self.0,
            )
        };
        if written == 0 {
            return String::new();
        }
        CStr::from_bytes_until_nul(&buffer)
            .map(|text| text.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

impl Day {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    pub fn weekday(self) -> u32 {
        let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(self.month as usize - 1) % 12];
        let year = if self.month < 3 {
            self.year - 1
        } else {
            self.year
        };
        let sum = year + year.div_euclid(4) - year.div_euclid(100)
            + year.div_euclid(400)
            + shift
            + self.day as i32;
        (sum + 6).rem_euclid(7) as u32
    }

    pub fn length_of_month(self) -> u32 {
        match self.month {
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    pub fn months_later(self, count: i32) -> Self {
        let months = self.year * 12 + self.month as i32 - 1 + count;
        Self::new(months.div_euclid(12), months.rem_euclid(12) as u32 + 1, 1)
    }

    #[allow(unsafe_code)]
    pub fn format(self, format: &str) -> String {
        let mut parts = unsafe { std::mem::zeroed::<libc::tm>() };
        parts.tm_year = self.year - 1900;
        parts.tm_mon = self.month as i32 - 1;
        parts.tm_mday = self.day as i32;
        parts.tm_wday = (self.weekday() as i32 + 1) % 7;
        Time(parts, 0).format(format)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_know_their_week_and_month() {
        assert_eq!(Day::new(2026, 12, 28).weekday(), 0);
        assert_eq!(Day::new(2024, 2, 29).weekday(), 3);
        assert_eq!(Day::new(2000, 1, 1).weekday(), 5);
        assert_eq!(Day::new(2024, 2, 1).length_of_month(), 29);
        assert_eq!(Day::new(2100, 2, 1).length_of_month(), 28);
        assert_eq!(Day::new(2026, 12, 9).months_later(1), Day::new(2027, 1, 1));
        assert_eq!(Day::new(2026, 1, 9).months_later(-1), Day::new(2025, 12, 1));
        assert_eq!(Day::new(2026, 12, 28).format("%a %d %b"), "Mon 28 Dec");
    }

    #[test]
    fn a_chosen_language_names_the_days_and_months() {
        assert_eq!(
            named("%a %A, %d. %b %B", 1, 11),
            "Mon Monday, %d. Dec December"
        );
        assert_eq!(named("100%% %H:%M %", 0, 0), "100%% %H:%M %");
    }

    #[test]
    fn times_are_written() {
        let time = Time::at(0);
        assert!(time.day().year == 1970 || time.day().year == 1969);
        assert_eq!(time.format("%M").len(), 2);
        assert!(until_next(60) <= Duration::from_secs(60));
    }
}
