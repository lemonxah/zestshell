use super::launcher::{entry_line, position};
use super::{SMALL, View, button, chip, quiet, sheet};
use crate::message::Message;
use crate::papers::{COLUMNS, Paper, Papers, ROWS};
use crate::state::State;
use zestshell_ui::{Align, Icon, Length, centred, column, icon, picture, row, space, stack, text};

const CELL: (f32, f32) = (216.0, 135.0);
const GAP: f32 = 12.0;
const WIDTH: f32 = CELL.0 * COLUMNS as f32 + GAP * (COLUMNS as f32 - 1.0);

fn cell(state: &State, papers: &Papers, place: usize, paper: &Paper) -> View {
    let look = &state.look;
    let is_chosen = place == papers.chosen;
    let is_current = papers.current.as_ref() == Some(&paper.path);
    let shown = match papers.picture(paper) {
        Some(found) => picture(found, CELL.0, CELL.1).radius(14.0),
        None => centred(icon(Icon::Image, 26.0, look.muted.fade(0.5)))
            .width(Length::Px(CELL.0))
            .height(Length::Px(CELL.1))
            .radius(14.0)
            .fill(look.well()),
    };
    let mut layers = vec![shown];
    let mut signs = Vec::new();
    if paper.is_moving() {
        signs.push(if paper.is_film() {
            Icon::Video
        } else {
            Icon::Play
        });
    }
    if is_current {
        signs.push(Icon::Check);
    }
    if !signs.is_empty() {
        let signs = signs.into_iter().map(|sign| icon(sign, 13.0, look.text));
        layers.push(
            row([row(signs)
                .gap(6.0)
                .pad(5.0, 7.0)
                .radius(9.0)
                .fill(look.background.fade(0.8))])
            .pad(8.0, 8.0)
            .place(Align::End, Align::Start),
        );
    }
    if is_chosen {
        layers.push(
            row([text(paper.name(), SMALL, look.text)
                .weight(600)
                .at_most(CELL.0 - 40.0)])
            .pad(4.0, 9.0)
            .radius(9.0)
            .fill(look.background.fade(0.85))
            .place(Align::Middle, Align::End),
        );
        layers.push(
            space()
                .width(Length::Px(CELL.0))
                .height(Length::Px(CELL.1))
                .radius(14.0)
                .border(look.accent, 3.0),
        );
    }
    stack(layers)
        .width(Length::Px(CELL.0))
        .height(Length::Px(CELL.1))
        .on(Message::Paper(place))
}

pub fn papers(state: &State) -> View {
    let look = &state.look;
    let Some(papers) = &state.papers else {
        return space();
    };
    let top = row([
        entry_line(state, &papers.query, "Search wallpapers", WIDTH - 48.0),
        button(Icon::Shuffle, look.text, look)
            .height(Length::Px(48.0))
            .width(Length::Px(40.0))
            .on(Message::RandomPaper),
    ])
    .gap(8.0);
    let groups = papers.groups.iter().enumerate().map(|(at, group)| {
        chip(
            &format!("{}  {}", group.title, group.count),
            at == papers.group,
            look,
        )
        .on(Message::PaperGroup(at))
    });
    let mut lines: Vec<Vec<View>> = vec![Vec::new()];
    let mut used = 0.0;
    for (chip, group) in groups.zip(&papers.groups) {
        let width = 46.0 + 7.5 * group.title.chars().count() as f32;
        if used + width > WIDTH {
            lines.push(Vec::new());
            used = 0.0;
        }
        used += width;
        if let Some(line) = lines.last_mut() {
            line.push(chip);
        }
    }
    let groups = column(lines.into_iter().map(|line| row(line).gap(6.0))).gap(6.0);
    let mut monitors = vec![quiet("Show on", look)];
    monitors
        .push(chip("All monitors", papers.monitor.is_none(), look).on(Message::PaperMonitor(None)));
    for monitor in &state.desktop.monitors {
        let is_on = papers.monitor.as_ref() == Some(&monitor.name);
        monitors.push(
            chip(&monitor.name, is_on, look).on(Message::PaperMonitor(Some(monitor.name.clone()))),
        );
    }
    monitors.push(space().wide());
    monitors.push(quiet(
        if papers.waits > 0 {
            "Making thumbnails".into()
        } else {
            papers.len().to_string()
        },
        look,
    ));
    let shown: Vec<usize> = papers.shown().collect();
    let height = CELL.1 * ROWS as f32 + GAP * (ROWS as f32 - 1.0);
    let grid = if shown.is_empty() {
        let words = if papers.papers.is_empty() {
            format!(
                "There are no pictures in {}",
                state.config.wallpapers.folders.join(", ")
            )
        } else {
            "Nothing was found".into()
        };
        centred(quiet(words, look))
            .width(Length::Px(WIDTH))
            .height(Length::Px(height))
    } else {
        let rows = shown.chunks(COLUMNS).map(|places| {
            row(places
                .iter()
                .filter_map(|place| Some(cell(state, papers, *place, papers.at(*place)?))))
            .gap(GAP)
        });
        column(rows.collect::<Vec<_>>())
            .gap(GAP)
            .width(Length::Px(WIDTH))
            .height(Length::Px(height))
    };
    let inside = column([
        top,
        groups,
        row(monitors).gap(6.0).width(Length::Px(WIDTH)),
        row([
            grid,
            position(state, papers.first, ROWS, papers.rows(), height),
        ])
        .gap(8.0)
        .on_wheel(Message::PaperRows(-1), Message::PaperRows(1)),
    ])
    .gap(12.0)
    .edges(18.0, 8.0, 18.0, 18.0);
    sheet(look, inside).radius(24.0)
}
