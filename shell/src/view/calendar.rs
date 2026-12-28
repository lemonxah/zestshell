use super::{BODY, SMALL, View, button, heading, media, quiet};
use crate::message::Message;
use crate::state::State;
use zestshell_common::time::{Day, Time};
use zestshell_ui::{Align, Icon, Length, centred, column, row, space, text};

const CELL: f32 = 38.0;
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
    let shown = today.months_later(state.month);
    let starts_on_sunday = state.config.clock.week_starts_on_sunday;
    let mut parts = vec![
        column([
            text(now.format("%H:%M"), 34.0, look.text).weight(700),
            quiet(today.format("%A, %d %B %Y"), look),
        ])
        .gap(2.0),
        row([
            heading(&shown.format("%B %Y"), look).wide(),
            button(Icon::ChevronLeft, look.muted, look).on(Message::Month(-1)),
            button(Icon::CircleDot, look.muted, look).on(Message::Month(0)),
            button(Icon::ChevronRight, look.muted, look).on(Message::Month(1)),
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
                    if is_today {
                        cell(words).fill(look.glow())
                    } else {
                        cell(words)
                    }
                }
            }))
            .gap(3.0),
        );
    }
    parts.push(column(rows).gap(2.0));
    if !state.players.is_empty() {
        parts.push(space().wide().height(Length::Px(1.0)).fill(look.line()));
        parts.extend(media::player(state));
    }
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
