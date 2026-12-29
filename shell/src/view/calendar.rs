use super::{BODY, SMALL, View, button, chip, heading, quiet};
use crate::message::Message;
use crate::state::State;
use crate::timers;
use zestshell_common::time::{Day, Time};
use zestshell_common::tr;
use zestshell_ui::{
    Align, Icon, Length, Live, Node, centred, column, icon, row, scroll, space, stack, text,
};

const CELL: f32 = 38.0;
const EVENT: f32 = 36.0;
const SHOWN_EVENTS: f32 = 3.0;
const MOST_WEEKS: usize = 6;

pub fn weeks(month: Day, starts_on_sunday: bool) -> Vec<[Option<u32>; 7]> {
    let shift = u32::from(starts_on_sunday);
    let first = (Day::new(month.year, month.month, 1).weekday() + shift) % 7;
    let mut weeks = vec![[None; 7]];
    let mut at = first as usize;
    for day in 1..=month.length_of_month() {
        if at == 7 {
            weeks.push([None; 7]);
            at = 0;
        }
        if let Some(week) = weeks.last_mut() {
            week[at] = Some(day);
        }
        at += 1;
    }
    weeks
}

pub fn calendar(state: &State) -> Vec<View> {
    let look = &state.look;
    let now = Time::at(state.now);
    let today = now.day();
    let shown = state.shown_month();
    let has_events = !state.config.calendars.sources.is_empty();
    let starts_on_sunday = state.config.clock.week_starts_on_sunday;
    let mut parts = vec![
        column([
            text(now.format("%H:%M"), 34.0, look.text).weight(700),
            quiet(today.format(tr!("%A, %d %B %Y")), look),
        ])
        .gap(2.0),
        row([
            heading(&shown.format("%B %Y"), look)
                .live(Live::Polite)
                .wide(),
            button(Icon::ChevronLeft, look.muted, look)
                .on(Message::Month(-1))
                .name(tr!("Previous month")),
            button(Icon::CircleDot, look.muted, look)
                .on(Message::Month(0))
                .name(tr!("This month")),
            button(Icon::ChevronRight, look.muted, look)
                .on(Message::Month(1))
                .name(tr!("Next month")),
        ])
        .wide(),
    ];
    let cell = |child: View| {
        centred(child)
            .width(Length::Px(CELL))
            .height(Length::Px(30.0))
            .radius(10.0)
    };
    let first_monday = Day::new(2024, 1, 1);
    let names = (0..7).map(|at| {
        let day = first_monday.day + at + if starts_on_sunday { 6 } else { 0 };
        let name = Day::new(2024, 1, day).format("%a");
        cell(text(name.chars().take(2).collect::<String>(), SMALL, look.muted).weight(600))
    });
    let mut rows = vec![row(names.collect::<Vec<_>>()).gap(3.0)];
    let mut weeks = weeks(shown, starts_on_sunday);
    weeks.resize(MOST_WEEKS, [None; 7]);
    for week in weeks {
        rows.push(
            row(week.map(|day| match day {
                None => cell(space()),
                Some(day) => {
                    let is_today = state.month == 0 && day == today.day;
                    let ink = if is_today { look.on_accent } else { look.text };
                    let words = text(day.to_string(), BODY, ink)
                        .weight(if is_today { 700 } else { 500 })
                        .align(Align::Middle);
                    let words = match (is_today, state.days.contains_key(&day)) {
                        (true, true) => words.name(tr!("{}, today, has events", day)),
                        (true, false) => words.name(tr!("{}, today", day)),
                        (false, true) => words.name(tr!("{}, has events", day)),
                        (false, false) => words,
                    };
                    let mut layers = vec![words.place(Align::Middle, Align::Middle)];
                    if state.days.contains_key(&day) {
                        let mark = space()
                            .width(Length::Px(4.0))
                            .height(Length::Px(4.0))
                            .radius(2.0)
                            .fill(if is_today {
                                look.on_accent
                            } else {
                                look.accent
                            });
                        let mark = column([mark]).edges(0.0, 0.0, 3.0, 0.0);
                        layers.push(mark.place(Align::Middle, Align::End));
                    }
                    let cell = stack(layers)
                        .width(Length::Px(CELL))
                        .height(Length::Px(30.0))
                        .radius(10.0);
                    let cell = if is_today {
                        cell.fill(look.glow())
                    } else {
                        cell
                    };
                    if !has_events {
                        cell
                    } else if day == state.picked_day {
                        cell.border(look.accent, 1.5)
                    } else {
                        let cell = cell.on(Message::PickDay(day));
                        if is_today {
                            cell
                        } else {
                            cell.hover(look.raised)
                        }
                    }
                }
            }))
            .gap(3.0),
        );
    }
    parts.push(column(rows).gap(2.0));
    parts.push(space().wide().height(Length::Px(1.0)).fill(look.line()));
    if has_events {
        parts.push(events(state));
        parts.push(space().wide().height(Length::Px(1.0)).fill(look.line()));
    }
    parts.extend(timers(state));
    parts
}

fn events(state: &State) -> View {
    let look = &state.look;
    let month = state.shown_month();
    let day = Day::new(month.year, month.month, state.picked_day.max(1));
    let known = state.days.get(&state.picked_day);
    let rows = known.into_iter().flatten().map(|event| {
        let mut about = if event.is_whole_day {
            tr!("All day").to_owned()
        } else {
            let time = |second| Time::at(second).format("%H:%M");
            format!("{} – {}", time(event.start), time(event.end))
        };
        if !event.place.is_empty() {
            about = format!("{about}  ·  {}", event.place);
        }
        let words = [
            text(&event.title, BODY, look.text).weight(600),
            quiet(about, look),
        ];
        row([
            space()
                .width(Length::Px(3.0))
                .height(Length::Px(30.0))
                .radius(1.5)
                .fill(look.accent),
            column(words).wide(),
        ])
        .gap(10.0)
        .height(Length::Px(EVENT))
        .wide()
    });
    let mut rows: Vec<View> = rows.collect();
    if rows.is_empty() {
        rows.push(row([quiet(tr!("No events"), look)]).height(Length::Px(EVENT)));
    }
    let rows = column(rows).gap(2.0).wide();
    column([
        heading(&day.format(tr!("%A, %d %B")), look),
        scroll("events", rows).height(Length::Px(SHOWN_EVENTS * (EVENT + 2.0) - 2.0)),
    ])
    .gap(6.0)
    .wide()
}

fn timers(state: &State) -> Vec<View> {
    let look = &state.look;
    let chips = [
        (tr!("5 min"), 300),
        (tr!("10 min"), 600),
        (tr!("25 min"), 1500),
        (tr!("1 h"), 3600),
    ];
    let chips = chips.map(|(label, seconds)| {
        chip(label, false, look)
            .on(Message::AddTimer(seconds))
            .name(tr!("Start a timer, {}", label))
    });
    let mut parts = vec![
        row([
            icon(Icon::Timer, 16.0, look.muted),
            space().wide(),
            row(chips).gap(6.0),
        ])
        .wide(),
    ];
    let rows = state.timers.all.iter().map(|timer| {
        let left = timers::clock(timer.left(state.now));
        let name = if timer.title.is_empty() {
            tr!("Until {}", Time::at(timer.end).format("%H:%M"))
        } else {
            timer.title.clone()
        };
        row([
            Node::ring(timer.part(state.now), 18.0, 3.0, look.accent, look.track()),
            text(&name, BODY, look.text).weight(600).wide(),
            quiet(left, look).room_for(["0:00:00"]).align(Align::End),
            button(Icon::X, look.muted, look)
                .on(Message::StopTimer(timer.id))
                .tip(tr!("Stop the timer"))
                .name(tr!("Stop the timer, {}", name)),
        ])
        .gap(10.0)
        .height(Length::Px(32.0))
        .wide()
        .key(format!("timer {}", timer.id))
    });
    parts.extend(rows);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_start_on_the_right_weekday() {
        let month = Day::new(2026, 12, 28);
        let from_monday = weeks(month, false);
        assert_eq!(from_monday[0][1], Some(1));
        assert_eq!(from_monday.last().unwrap()[3], Some(31));
        let from_sunday = weeks(month, true);
        assert_eq!(from_sunday[0][2], Some(1));
        let february = weeks(Day::new(2027, 2, 1), false);
        assert_eq!(february.len(), 4);
    }
}
