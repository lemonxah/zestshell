use super::launcher::{entry_line, position};
use super::words::{choice, tab};
use super::{SMALL, View, button, chip, quiet, sheet};
use crate::message::Message;
use crate::papers::{Asker, COLUMNS, Paper, Papers, ROWS};
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{
    Align, Icon, Length, Role, centred, column, icon, picture, row, space, stack, text,
};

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
        .role(Role::ListBoxOption)
        .name(paper.name())
        .about(if is_current { tr!("In use") } else { "" })
        .chosen(is_chosen)
        .focused(is_chosen)
        .passed()
        .key(format!("paper {place}"))
}

pub fn papers(state: &State) -> View {
    let look = &state.look;
    let Some(papers) = &state.papers else {
        return space();
    };
    let top = row([
        entry_line(state, &papers.query, tr!("Search wallpapers"), WIDTH - 48.0),
        button(Icon::Shuffle, look.text, look)
            .height(Length::Px(48.0))
            .width(Length::Px(40.0))
            .on(Message::RandomPaper)
            .name(tr!("Random wallpaper")),
    ])
    .gap(8.0);
    let groups = papers.groups.iter().enumerate().map(|(at, group)| {
        let words = format!("{}  {}", group.title, group.count);
        let is_on = at == papers.group;
        tab(chip(&words, is_on, look), is_on).on(Message::PaperGroup(at))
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
    let asker = papers.asker.as_ref().map(Asker::title);
    let title = asker.filter(|title| !title.is_empty());
    let mut monitors = vec![quiet(title.unwrap_or(tr!("Show on")), look)];
    let is_on = papers.monitor.is_none();
    let all = chip(tr!("All monitors"), is_on, look).on(Message::PaperMonitor(None));
    monitors.push(choice(all, is_on));
    let connected = state.desktop.monitors.iter();
    for name in papers.monitors(connected.map(|monitor| monitor.name.as_str())) {
        let is_on = papers.monitor.as_deref() == Some(name);
        let message = Message::PaperMonitor(Some(name.to_owned()));
        monitors.push(choice(chip(name, is_on, look), is_on).on(message));
    }
    monitors.push(space().wide());
    monitors.push(if papers.waits > 0 {
        quiet(tr!("Making thumbnails"), look)
    } else {
        let count = papers.len();
        quiet(count.to_string(), look).name(tr!("{} pictures", count))
    });
    let shown: Vec<usize> = papers.shown().collect();
    let height = CELL.1 * ROWS as f32 + GAP * (ROWS as f32 - 1.0);
    let grid = if shown.is_empty() {
        let words = if papers.papers.is_empty() {
            tr!(
                "There are no pictures in {}",
                state.config.wallpapers.folders.join(", ")
            )
        } else {
            tr!("Nothing was found").into()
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
            .role(Role::ListBox)
            .name(tr!("Wallpapers"))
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
        .on_scroll(Message::PaperRows(-1), Message::PaperRows(1)),
    ])
    .gap(12.0)
    .edges(18.0, 8.0, 18.0, 18.0);
    sheet(look, inside).radius(24.0)
}
