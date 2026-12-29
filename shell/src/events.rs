use jiff::civil::{Date, DateTime, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use std::collections::BTreeMap;
use zestshell_common::time::Day;

const DAY: i64 = 86_400;
const MOST_EVENTS: usize = 20_000;
const MOST_PERIODS: i32 = 20_000;
const LONGEST: usize = 200;

#[derive(Debug, Clone, PartialEq)]
enum Zone {
    Local,
    Named(TimeZone),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, PartialEq)]
struct Rule {
    every: Every,
    step: i32,
    count: Option<usize>,
    until: Option<(DateTime, bool)>,
    days: Vec<(i32, Weekday)>,
    month_days: Vec<i32>,
    months: Vec<i8>,
    places: Vec<i32>,
    first_day: Weekday,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    id: String,
    title: String,
    place: String,
    start: DateTime,
    zone: Zone,
    seconds: i64,
    is_whole_day: bool,
    rule: Option<Rule>,
    more: Vec<DateTime>,
    except: Vec<DateTime>,
    replaces: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shown {
    pub start: i64,
    pub end: i64,
    pub is_whole_day: bool,
    pub title: String,
    pub place: String,
    pub id: String,
}

struct Line {
    name: String,
    notes: Vec<(String, String)>,
    value: String,
}

fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

fn line(text: &str) -> Option<Line> {
    let mut quoted = false;
    let mut parts = vec![String::new()];
    let mut end = None;
    for (at, letter) in text.char_indices() {
        match letter {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                end = Some(at + 1);
                break;
            }
            ';' if !quoted => parts.push(String::new()),
            _ => parts.last_mut()?.push(letter),
        }
    }
    let mut parts = parts.into_iter();
    Some(Line {
        name: parts.next()?.to_uppercase(),
        notes: parts
            .filter_map(|part| {
                let (name, value) = part.split_once('=')?;
                Some((name.to_uppercase(), value.to_owned()))
            })
            .collect(),
        value: text[end?..].trim().to_owned(),
    })
}

fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') => plain.push(' '),
                Some(other) => plain.push(other),
                None => {}
            },
            _ => plain.push(letter),
        }
    }
    plain.trim().chars().take(LONGEST).collect()
}

fn zone(name: &str) -> Zone {
    if name.eq_ignore_ascii_case("utc") {
        return Zone::Named(TimeZone::UTC);
    }
    let parts: Vec<&str> = name.trim_matches('/').split('/').collect();
    (0..parts.len())
        .find_map(|from| TimeZone::get(&parts[from..].join("/")).ok())
        .map_or(Zone::Local, Zone::Named)
}

fn number<T: std::str::FromStr>(text: &str, from: usize, count: usize) -> Option<T> {
    text.get(from..from + count)?.parse().ok()
}

fn moment(text: &str) -> Option<(DateTime, bool, bool)> {
    let text = text.trim();
    let (year, month, day) = (
        number(text, 0, 4)?,
        number(text, 4, 2)?,
        number(text, 6, 2)?,
    );
    let date = Date::new(year, month, day).ok()?;
    let Some(time) = text.get(8..).and_then(|rest| rest.strip_prefix('T')) else {
        return Some((date.at(0, 0, 0, 0), true, false));
    };
    let (hour, minute): (i8, i8) = (number(time, 0, 2)?, number(time, 2, 2)?);
    let second: i8 = number(time, 4, 2).unwrap_or(0);
    let is_time = hour < 24 && minute < 60 && (0..=60).contains(&second);
    is_time.then(|| {
        let at = date.at(hour.max(0), minute.max(0), second.min(59), 0);
        (at, false, time.ends_with('Z'))
    })
}

fn placed(line: &Line, text: &str) -> Option<(DateTime, bool, Zone)> {
    let (at, is_whole_day, is_utc) = moment(text)?;
    let name = line.notes.iter().find(|(name, _)| name == "TZID");
    let zone = match name {
        _ if is_utc => Zone::Named(TimeZone::UTC),
        Some((_, name)) if !is_whole_day => zone(name),
        _ => Zone::Local,
    };
    Some((at, is_whole_day, zone))
}

fn length(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.trim_start_matches('+')),
    };
    let mut seconds = 0_i64;
    let mut digits = String::new();
    for letter in text.strip_prefix('P')?.chars() {
        let unit = match letter {
            '0'..='9' => {
                digits.push(letter);
                continue;
            }
            'T' => continue,
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        let count: i64 = digits.parse().ok()?;
        seconds = seconds.checked_add(count.checked_mul(unit)?)?;
        digits.clear();
    }
    Some(sign * seconds)
}

fn weekday(text: &str) -> Option<Weekday> {
    Some(match text {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}

fn numbers<T: std::str::FromStr>(text: &str) -> Vec<T> {
    text.split(',')
        .filter_map(|part| part.parse().ok())
        .collect()
}

fn rule(text: &str) -> Option<Rule> {
    let mut rule = Rule {
        every: Every::Day,
        step: 1,
        count: None,
        until: None,
        days: Vec::new(),
        month_days: Vec::new(),
        months: Vec::new(),
        places: Vec::new(),
        first_day: Weekday::Monday,
    };
    let mut every = None;
    for (name, value) in text.split(';').filter_map(|part| part.split_once('=')) {
        match name.to_uppercase().as_str() {
            "FREQ" => {
                every = Some(match value {
                    "DAILY" => Every::Day,
                    "WEEKLY" => Every::Week,
                    "MONTHLY" => Every::Month,
                    "YEARLY" => Every::Year,
                    _ => return None,
                });
            }
            "INTERVAL" => rule.step = value.parse().ok().filter(|step| *step > 0)?,
            "COUNT" => rule.count = Some(value.parse().ok()?),
            "UNTIL" => {
                let (at, is_day, is_utc) = moment(value)?;
                let at = if is_day {
                    at.date().at(23, 59, 59, 0)
                } else {
                    at
                };
                rule.until = Some((at, is_utc));
            }
            "BYDAY" => {
                rule.days = value
                    .split(',')
                    .filter_map(|day| {
                        let at = day.len().checked_sub(2)?;
                        let place = match day.get(..at)? {
                            "" => 0,
                            place => place.trim_start_matches('+').parse().ok()?,
                        };
                        Some((place, weekday(day.get(at..)?)?))
                    })
                    .collect();
            }
            "BYMONTHDAY" => rule.month_days = numbers(value),
            "BYMONTH" => rule.months = numbers(value),
            "BYSETPOS" => rule.places = numbers(value),
            "WKST" => rule.first_day = weekday(value)?,
            _ => {}
        }
    }
    rule.every = every?;
    Some(rule)
}

fn nth<T: Copy>(list: &[T], place: i32) -> Option<T> {
    let at = match place {
        1.. => usize::try_from(place - 1).ok()?,
        0 => return None,
        _ => list.len().checked_sub(usize::try_from(-place).ok()?)?,
    };
    list.get(at).copied()
}

impl Rule {
    fn is_month(&self, date: Date) -> bool {
        self.months.is_empty() || self.months.contains(&date.month())
    }

    fn in_span(&self, days: &[Date]) -> Vec<Date> {
        let mut found = Vec::new();
        for (place, weekday) in &self.days {
            let same: Vec<Date> = days
                .iter()
                .copied()
                .filter(|day| day.weekday() == *weekday)
                .collect();
            if *place == 0 {
                found.extend(same);
            } else {
                found.extend(nth(&same, *place));
            }
        }
        found
    }

    fn in_month(&self, first: Date, start: Date) -> Vec<Date> {
        let days: Vec<Date> = (1..=first.days_in_month())
            .filter_map(|day| Date::new(first.year(), first.month(), day).ok())
            .collect();
        if !self.month_days.is_empty() {
            let wanted = self.month_days.iter().filter_map(|day| nth(&days, *day));
            return wanted
                .filter(|day| {
                    let weekday = day.weekday();
                    self.days.is_empty() || self.days.iter().any(|(_, known)| *known == weekday)
                })
                .collect();
        }
        if self.days.is_empty() {
            return nth(&days, i32::from(start.day())).into_iter().collect();
        }
        self.in_span(&days)
    }

    fn period(&self, start: Date, at: i32) -> Option<Vec<Date>> {
        let step = at.checked_mul(self.step)?;
        let mut days = match self.every {
            Every::Day => {
                let day = start.checked_add(step.days()).ok()?;
                let last = i32::from(day.days_in_month()) + 1;
                let is_wanted = |wanted: &i32| {
                    let wanted = if *wanted < 0 { last + wanted } else { *wanted };
                    wanted == i32::from(day.day())
                };
                let fits = (self.days.is_empty()
                    || self.days.iter().any(|(_, known)| *known == day.weekday()))
                    && (self.month_days.is_empty() || self.month_days.iter().any(is_wanted));
                if fits { vec![day] } else { Vec::new() }
            }
            Every::Week => {
                let back = i32::from(self.first_day.until(start.weekday()));
                let first = start
                    .checked_add((step.checked_mul(7)? - back).days())
                    .ok()?;
                let own = [(0, start.weekday())];
                let days = if self.days.is_empty() {
                    &own[..]
                } else {
                    &self.days
                };
                days.iter()
                    .filter_map(|(_, day)| {
                        let after = i32::from(self.first_day.until(*day));
                        first.checked_add(after.days()).ok()
                    })
                    .collect()
            }
            Every::Month => {
                let first = start.first_of_month().checked_add(step.months()).ok()?;
                self.in_month(first, start)
            }
            Every::Year => {
                let year = i16::try_from(i32::from(start.year()).checked_add(step)?).ok()?;
                let first = Date::new(year, 1, 1).ok()?;
                let has_month = !self.months.is_empty() || !self.month_days.is_empty();
                if self.days.is_empty() || has_month {
                    let own = [start.month()];
                    let months = if self.months.is_empty() {
                        &own[..]
                    } else {
                        &self.months
                    };
                    months
                        .iter()
                        .filter_map(|month| Date::new(year, *month, 1).ok())
                        .flat_map(|first| self.in_month(first, start))
                        .collect()
                } else {
                    let count = i32::from(first.days_in_year());
                    let days = (0..count).filter_map(|day| first.checked_add(day.days()).ok());
                    self.in_span(&days.collect::<Vec<_>>())
                }
            }
        };
        days.retain(|day| self.is_month(*day));
        days.sort_unstable();
        days.dedup();
        if !self.places.is_empty() {
            let places = self.places.iter();
            let mut chosen: Vec<Date> = places.filter_map(|place| nth(&days, *place)).collect();
            chosen.sort_unstable();
            chosen.dedup();
            days = chosen;
        }
        Some(days)
    }

    fn first_period(&self, start: Date, from: Date) -> i32 {
        if self.count.is_some() || from <= start {
            return 0;
        }
        let days = (from.year() as i32 - start.year() as i32) * 365;
        let length = match self.every {
            Every::Day => 1,
            Every::Week => 7,
            Every::Month => 31,
            Every::Year => 366,
        };
        (days / length / self.step - 2).max(0)
    }
}

impl Event {
    fn zone(&self, own: &TimeZone) -> TimeZone {
        match &self.zone {
            Zone::Local => own.clone(),
            Zone::Named(zone) => zone.clone(),
        }
    }

    fn at(&self, moment: DateTime, own: &TimeZone) -> Option<i64> {
        let zoned = moment.to_zoned_datetime(self.zone(own)).ok()?;
        Some(zoned.timestamp().as_second())
    }

    fn starts(&self, from: Date, to: Date, own: &TimeZone) -> Vec<DateTime> {
        let mut starts = vec![self.start];
        starts.extend(&self.more);
        if let Some(rule) = &self.rule {
            let (first, time) = (self.start.date(), self.start.time());
            let until = rule.until.and_then(|(until, is_utc)| {
                if !is_utc {
                    return Some(until);
                }
                let until = until.to_zoned_datetime(TimeZone::UTC).ok()?;
                Some(until.with_time_zone(self.zone(own)).datetime())
            });
            let mut left = rule
                .count
                .map_or(usize::MAX, |count| count.saturating_sub(1));
            let skipped = rule.first_period(first, from);
            'periods: for at in skipped..skipped.saturating_add(MOST_PERIODS) {
                let Some(days) = rule.period(first, at) else {
                    break;
                };
                for day in days {
                    let start = day.to_datetime(time);
                    if start <= self.start {
                        continue;
                    }
                    if left == 0 || day > to || until.is_some_and(|until| start > until) {
                        break 'periods;
                    }
                    left -= 1;
                    starts.push(start);
                }
            }
        }
        starts.retain(|start| {
            let is_except = |except: &DateTime| {
                except == start || self.is_whole_day && except.date() == start.date()
            };
            !self.except.iter().any(is_except)
        });
        starts.sort_unstable();
        starts.dedup();
        starts
    }

    fn shown(&self, from: Date, to: Date, own: &TimeZone) -> Vec<Shown> {
        let edge = |date: Date| {
            let start = date.at(0, 0, 0, 0).to_zoned_datetime(own.clone()).ok()?;
            Some(start.timestamp().as_second())
        };
        let (Some(first), Some(last)) = (edge(from), to.tomorrow().ok().and_then(edge)) else {
            return Vec::new();
        };
        let days = self.seconds / DAY + 1;
        let early = from.checked_add((-days).days()).unwrap_or(from);
        let starts = self.starts(early, to, own).into_iter();
        starts
            .filter_map(|start| {
                let end = start.checked_add(self.seconds.seconds()).ok()?;
                let (start, end) = if self.is_whole_day {
                    (self.at(start, own)?, self.at(end, own)?)
                } else {
                    let start = self.at(start, own)?;
                    (start, start + self.seconds)
                };
                let is_there = start < last && (end > first || start >= first);
                is_there.then(|| Shown {
                    start,
                    end,
                    is_whole_day: self.is_whole_day,
                    title: self.title.clone(),
                    place: self.place.clone(),
                    id: self.id.clone(),
                })
            })
            .collect()
    }
}

#[derive(Default)]
struct Draft {
    id: String,
    title: String,
    place: String,
    start: Option<(DateTime, bool, Zone)>,
    end: Option<(DateTime, bool, Zone)>,
    length: Option<i64>,
    rule: Option<Rule>,
    more: Vec<DateTime>,
    except: Vec<(DateTime, Zone)>,
    replaces: Option<(DateTime, Zone)>,
    is_cancelled: bool,
}

fn instant(at: DateTime, zone: &Zone) -> Option<Timestamp> {
    let zone = match zone {
        Zone::Local => TimeZone::system(),
        Zone::Named(zone) => zone.clone(),
    };
    Some(at.to_zoned_datetime(zone).ok()?.timestamp())
}

fn moved(at: DateTime, from: &Zone, to: &Zone) -> DateTime {
    if from == to {
        return at;
    }
    let target = match to {
        Zone::Local => TimeZone::system(),
        Zone::Named(zone) => zone.clone(),
    };
    instant(at, from).map_or(at, |instant| instant.to_zoned_datetime(target).datetime())
}

impl Draft {
    fn hear(&mut self, line: &Line) {
        let first = |text: &str| placed(line, text);
        match line.name.as_str() {
            "UID" => self.id.clone_from(&line.value),
            "SUMMARY" => self.title = plain(&line.value),
            "LOCATION" => self.place = plain(&line.value),
            "DTSTART" => self.start = first(&line.value),
            "DTEND" => self.end = first(&line.value),
            "DURATION" => self.length = length(&line.value),
            "RRULE" => self.rule = rule(&line.value),
            "RDATE" => {
                let dates = line.value.split(',').filter_map(first);
                self.more.extend(dates.map(|(at, ..)| at));
            }
            "EXDATE" => {
                let dates = line.value.split(',').filter_map(first);
                self.except.extend(dates.map(|(at, _, zone)| (at, zone)));
            }
            "RECURRENCE-ID" => {
                self.replaces = first(&line.value).map(|(at, _, zone)| (at, zone));
            }
            "STATUS" => self.is_cancelled = line.value.eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }

    fn done(self) -> Option<Event> {
        let (start, is_whole_day, zone) = self.start?;
        let seconds = match (self.end, self.length) {
            (Some((end, ..)), _) if is_whole_day => {
                i64::from(start.date().until(end.date()).ok()?.get_days()) * DAY
            }
            (Some((end, _, end_zone)), _) => {
                instant(end, &end_zone)?.as_second() - instant(start, &zone)?.as_second()
            }
            (None, Some(length)) => length,
            (None, None) => 0,
        };
        let title = if self.title.is_empty() {
            "Event".into()
        } else {
            self.title
        };
        let except = self.except.into_iter();
        Some(Event {
            id: self.id,
            title,
            place: self.place,
            start,
            seconds: if is_whole_day {
                seconds.max(DAY)
            } else {
                seconds.max(0)
            },
            is_whole_day,
            rule: self.rule,
            more: self.more,
            except: except.map(|(at, from)| moved(at, &from, &zone)).collect(),
            replaces: self.replaces.and_then(|(at, zone)| instant(at, &zone)),
            zone,
        })
    }
}

pub fn read(text: &str) -> Vec<Event> {
    let mut events: Vec<Event> = Vec::new();
    let mut gone: Vec<(String, Timestamp)> = Vec::new();
    let mut draft: Option<Draft> = None;
    let mut inside = 0;
    for line in unfolded(text).iter().filter_map(|text| line(text)) {
        match (line.name.as_str(), line.value.to_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => draft = Some(Draft::default()),
            ("BEGIN", _) if draft.is_some() => inside += 1,
            ("END", "VEVENT") => {
                inside = 0;
                let Some(draft) = draft.take() else { continue };
                let is_cancelled = draft.is_cancelled;
                let Some(event) = draft.done() else { continue };
                gone.extend(event.replaces.map(|at| (event.id.clone(), at)));
                if !is_cancelled && events.len() < MOST_EVENTS {
                    events.push(event);
                }
            }
            ("END", _) if inside > 0 => inside -= 1,
            _ if inside == 0 => {
                if let Some(draft) = &mut draft {
                    draft.hear(&line);
                }
            }
            _ => {}
        }
    }
    for (id, at) in gone {
        let same = |event: &&mut Event| event.id == id && event.replaces.is_none();
        for event in events.iter_mut().filter(same) {
            let zone = event.zone(&TimeZone::system());
            event.except.push(at.to_zoned_datetime(zone).datetime());
        }
    }
    events
}

fn date(day: Day) -> Option<Date> {
    let (year, month) = (i16::try_from(day.year).ok()?, i8::try_from(day.month).ok()?);
    Date::new(year, month, i8::try_from(day.day).ok()?).ok()
}

fn between(events: &[Event], from: Date, to: Date, own: &TimeZone) -> Vec<Shown> {
    let mut shown: Vec<Shown> = events
        .iter()
        .flat_map(|event| event.shown(from, to, own))
        .collect();
    shown.sort_unstable();
    shown.dedup();
    shown
}

pub type Days = BTreeMap<u32, Vec<Shown>>;

fn by_day(events: &[Event], month: Day, own: &TimeZone) -> Days {
    let mut days = Days::new();
    let Some(first) = date(Day::new(month.year, month.month, 1)) else {
        return days;
    };
    for event in between(events, first, first.last_of_month(), own) {
        let day = |second: i64| {
            let at = Timestamp::from_second(second).ok()?;
            Some(at.to_zoned_datetime(own.clone()).datetime().date())
        };
        let last = event.start.max(event.end - 1);
        let (Some(start), Some(end)) = (day(event.start), day(last)) else {
            continue;
        };
        let start = start.max(first);
        let end = end.min(first.last_of_month());
        for at in start.day()..=end.day() {
            days.entry(at as u32).or_default().push(event.clone());
        }
    }
    for events in days.values_mut() {
        events.sort_by_key(|event| (!event.is_whole_day, event.start));
    }
    days
}

pub fn month(events: &[Event], month: Day) -> Days {
    by_day(events, month, &TimeZone::system())
}

pub fn soon(events: &[Event], now: i64, seconds: i64) -> Vec<Shown> {
    let own = TimeZone::system();
    let day = |second: i64| {
        let at = Timestamp::from_second(second).ok()?;
        Some(at.to_zoned_datetime(own.clone()).datetime().date())
    };
    let (Some(from), Some(to)) = (day(now), day(now + seconds)) else {
        return Vec::new();
    };
    let mut shown = between(events, from, to, &own);
    shown.retain(|event| {
        !event.is_whole_day && event.start > now - seconds && event.start <= now + seconds
    });
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calendar(lines: &str) -> Vec<Event> {
        read(&format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR",
            lines.replace('\n', "\r\n")
        ))
    }

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    fn dates(lines: &str, month: (i32, u32)) -> Vec<u32> {
        let events = calendar(lines);
        assert_eq!(events.len(), 1, "{lines}");
        by_day(&events, Day::new(month.0, month.1, 1), &berlin())
            .into_keys()
            .collect()
    }

    #[test]
    fn events_repeat_by_their_rule() {
        let start = "DTSTART;TZID=Europe/Berlin:20260105T093000\nDURATION:PT30M\nRRULE:";
        for (rule, month, wanted) in [
            ("FREQ=DAILY;COUNT=3", (2026, 1), vec![5, 6, 7]),
            (
                "FREQ=DAILY;INTERVAL=10;UNTIL=20260126",
                (2026, 1),
                vec![5, 15, 25],
            ),
            (
                "FREQ=WEEKLY;BYDAY=MO,WE",
                (2026, 2),
                vec![2, 4, 9, 11, 16, 18, 23, 25],
            ),
            ("FREQ=WEEKLY;INTERVAL=2", (2028, 1), vec![3, 17, 31]),
            ("FREQ=MONTHLY;BYDAY=-1FR", (2026, 5), vec![29]),
            ("FREQ=MONTHLY;BYDAY=2TU", (2026, 12), vec![8]),
            ("FREQ=MONTHLY;BYMONTHDAY=-1", (2028, 2), vec![29]),
            (
                "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
                (2026, 5),
                vec![29],
            ),
            ("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", (2030, 11), vec![28]),
            ("FREQ=YEARLY", (2030, 1), vec![5]),
            (
                "FREQ=DAILY;BYDAY=SA,SU",
                (2026, 1),
                vec![5, 10, 11, 17, 18, 24, 25, 31],
            ),
        ] {
            assert_eq!(dates(&format!("{start}{rule}"), month), wanted, "{rule}");
        }
        let last = "DTSTART:20260131T100000\nRRULE:FREQ=MONTHLY";
        assert_eq!(dates(last, (2026, 3)), [31]);
        assert!(dates(last, (2026, 4)).is_empty());
    }

    #[test]
    fn the_time_stays_the_same_in_summer_and_winter() {
        let events = calendar(
            "DTSTART;TZID=Europe/Berlin:20260320T100000\nDTEND;TZID=Europe/Berlin:20260320T110000\nRRULE:FREQ=WEEKLY",
        );
        let days = by_day(&events, Day::new(2026, 4, 1), &berlin());
        let hour = |second: i64| {
            let at = Timestamp::from_second(second).unwrap();
            at.to_zoned_datetime(berlin()).datetime().hour()
        };
        let event = &days[&3][0];
        assert_eq!((hour(event.start), hour(event.end)), (10, 11));
        let elsewhere = calendar("DTSTART:20260402T230000Z\nDURATION:PT1H");
        let days = by_day(&elsewhere, Day::new(2026, 4, 1), &berlin());
        assert_eq!(days.keys().collect::<Vec<_>>(), [&3]);
    }

    #[test]
    fn whole_days_end_before_the_last_date() {
        let trip =
            "SUMMARY:Trip\\, two\n  days\nDTSTART;VALUE=DATE:20260228\nDTEND;VALUE=DATE:20260302";
        assert_eq!(dates(trip, (2026, 2)), [28]);
        assert_eq!(dates(trip, (2026, 3)), [1]);
        let days = by_day(&calendar(trip), Day::new(2026, 3, 1), &berlin());
        assert_eq!(days[&1][0].title, "Trip, two days");
        assert!(days[&1][0].is_whole_day);
    }

    #[test]
    fn single_times_can_be_moved_or_left_out() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:Old\nDTSTART;TZID=Europe/Berlin:20260601T100000\nRRULE:FREQ=DAILY;COUNT=5\nEXDATE;TZID=Europe/Berlin:20260602T100000\nBEGIN:VALARM\nTRIGGER:-PT5M\nDESCRIPTION:x\nSUMMARY:Alarm\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20260603T080000Z\nSUMMARY:New\nDTSTART;TZID=Europe/Berlin:20260610T100000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID;TZID=Europe/Berlin:20260604T100000\nSTATUS:CANCELLED\nDTSTART;TZID=Europe/Berlin:20260604T100000\nEND:VEVENT\nEND:VCALENDAR";
        let days = by_day(&read(text), Day::new(2026, 6, 1), &berlin());
        let titles: Vec<(u32, &str)> = days
            .iter()
            .map(|(day, events)| (*day, events[0].title.as_str()))
            .collect();
        assert_eq!(titles, [(1, "Old"), (5, "Old"), (10, "New")]);
    }

    #[test]
    fn files_with_mistakes_are_read_as_far_as_possible() {
        for text in [
            "",
            "BEGIN:VEVENT",
            "BEGIN:VEVENT\nDTSTART:2026\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20261340T999999\nEND:VEVENT",
            "END:VEVENT\n:\n;;\n \nä",
        ] {
            assert!(read(text).is_empty(), "{text}");
        }
        let odd = calendar(
            "DTSTART;TZID=\"/x.org/2026/Europe/Berlin\":20260105T093000Z\nRRULE:FREQ=HOURLY\nDTEND:20250101T000000Z",
        );
        assert_eq!((odd.len(), odd[0].seconds, &odd[0].rule), (1, 0, &None));
        assert_eq!(zone("/x.org/2026/Europe/Berlin"), Zone::Named(berlin()));
        assert_eq!(zone("Nowhere/Town"), Zone::Local);
    }

    #[test]
    fn events_that_start_soon_are_told() {
        let events = calendar("SUMMARY:Call\nDTSTART:20260105T093000Z\nDURATION:PT1H");
        let start = events[0].at(events[0].start, &TimeZone::UTC).unwrap();
        assert_eq!(soon(&events, start - 600, 600).len(), 1);
        assert!(soon(&events, start - 601, 600).is_empty());
        assert!(soon(&events, start + 600, 600).is_empty());
    }
}
