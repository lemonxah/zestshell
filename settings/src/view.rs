use crate::app::{App, HIT, Message, Notice, Section, State, failure_id, find_id, hits_id};
use crate::fling::fling;
use crate::fonts;
use crate::keys::Keys;
use crate::outline::{self, FIND, of_page, of_place, stop};
use crate::page::{AROUND, DOT, HEAD, WIDTH, dot, heading, page_view, small, soft};
use crate::palette::Palette;
use crate::search::Hit;
use crate::shadow;
use crate::signs::{self, sign};
use crate::style;
use iced::widget::{
    Column, button, center, column, container, opaque, responsive, row, scrollable, space, stack,
    text, text_input,
};
use iced::{Alignment, Center, Color, Element, Fill, Padding, Shadow, Shrink, Size, Vector};
use zestshell_common::{lang, tr};
use zestshell_ui::Icon;

const ONE_COLUMN: f32 = 720.0;
const SIDE: f32 = 236.0;
const EDGE: f32 = 12.0;
const INSET: f32 = 10.0;
const SIGN: f32 = 16.0;
const LABEL: f32 = 14.0;
const SLACK: f32 = 2.0;
const WIDEST: [&str; 6] = [
    "Apps & startup",
    "Keyboard and mouse",
    "Light and power",
    "Time and language",
    "Window rules",
    "Workspaces",
];
const BAR: f32 = 48.0;
const FIELD: f32 = 36.0;
const TWO_LINES: f32 = 34.0;
const COUNT: f32 = 100.0;
const OPTION: f32 = 180.0;
const ERROR: f32 = 140.0;
const SPARE: usize = 3;
const SHADOW: Shadow = Shadow {
    color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
    offset: Vector::new(0.0, 4.0),
    blur_radius: 16.0,
};

pub fn side() -> f32 {
    let widths = WIDEST.map(|title| fonts::width(lang::known(title).unwrap_or(title), LABEL));
    let label = widths.into_iter().fold(0.0, f32::max).ceil() + SLACK;
    let around = 2.0 * EDGE + 4.0 * INSET + SIGN + DOT;
    SIDE.max(around + label)
}

fn one_column(app: &App) -> f32 {
    ONE_COLUMN - SIDE + app.side
}

pub fn view(app: &App) -> Element<'_, Message> {
    let frame = responsive(move |size| frame(app, size));
    Keys::new(frame, app, one_column(app)).into()
}

fn frame(app: &App, size: Size) -> Element<'_, Message> {
    let palette = app.palette;
    let is_narrow = size.width < one_column(app);
    let width = if is_narrow {
        size.width
    } else {
        size.width - app.side
    };
    let cover = if app.search.is_on() {
        Some(results(app))
    } else {
        (is_narrow && app.shows_menu).then(|| menu(app))
    };
    let cover = cover.map(|cover| {
        let cover = container(cover).width(Fill).height(Fill);
        opaque(cover.style(move |_| style::plain(palette.background, palette.text)))
    });
    let section = app.section();
    let main = section.map_or_else(|| nothing(app), |section| page(app, section, width));
    let main = stack![main, cover, section.and_then(|one| failure(one, palette))];
    let body = column![
        main.width(Fill).height(Fill),
        section.map(|section| bar(section, palette))
    ];
    let body = container(body)
        .width(Fill)
        .height(Fill)
        .style(move |_| style::plain(palette.background, palette.text));
    if is_narrow {
        column![top(app), body].into()
    } else {
        row![sidebar(app), body].into()
    }
}

fn nothing(app: &App) -> Element<'_, Message> {
    let palette = &app.palette;
    let (title, words) = outline::nothing(app);
    let mut lines = column![text(title).size(18), small(words, palette)]
        .spacing(8)
        .align_x(Center);
    for mistake in &app.mistakes {
        lines = lines.push(small(mistake.as_str(), palette));
    }
    center(lines).padding(40).into()
}

fn field(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let input = text_input(tr!("Search"), &app.search.words)
        .id(find_id())
        .on_input(Message::Seek)
        .size(14)
        .padding(Padding::from([9, 34]))
        .style(move |_, status| style::input(&palette, status, false));
    let glass = container(sign(Icon::Search, 16.0, palette.muted)).center(FIELD);
    let clear = app.search.is_on().then(|| {
        let clear = button(center(sign(Icon::X, 14.0, palette.muted)))
            .width(FIELD - 10.0)
            .height(FIELD - 10.0)
            .padding(0)
            .style(move |_, status| style::quiet(&palette, status, false))
            .on_press(Message::Leave);
        container(stop("clear", clear))
            .width(Fill)
            .height(Fill)
            .padding(5)
            .align_x(Alignment::End)
    });
    let hint = (!app.search.is_on()).then(|| {
        let hint = small(tr!("Ctrl F"), &palette).size(11).width(Shrink);
        container(hint)
            .width(Fill)
            .height(Fill)
            .padding([0, 12])
            .align_x(Alignment::End)
            .align_y(Center)
    });
    stack![stop(FIND, input), glass, clear, hint]
        .width(Fill)
        .height(FIELD)
        .into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let title = container(text(tr!("Settings")).size(20).font(fonts::heading())).padding([4, 10]);
    let lines = column![title, field(app), places(app)].spacing(12);
    container(lines)
        .width(app.side)
        .height(Fill)
        .padding(EDGE)
        .style(move |_| style::plain(palette.surface, palette.text))
        .into()
}

fn top(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let is_open = app.shows_menu && !app.search.is_on();
    let icon = if is_open { Icon::X } else { Icon::Menu };
    let button = button(center(sign(icon, 18.0, palette.text)))
        .width(FIELD)
        .height(FIELD)
        .padding(0)
        .style(move |_, status| style::soft(&palette, status))
        .on_press(Message::Menu);
    let news = container(dot(app.has_news(), palette))
        .width(FIELD)
        .padding(5)
        .align_x(Alignment::End);
    container(row![stack![stop("menu", button), news], field(app)].spacing(10))
        .width(Fill)
        .padding([10.0, AROUND])
        .style(move |_| style::plain(palette.surface, palette.text))
        .into()
}

fn menu(app: &App) -> Element<'_, Message> {
    container(places(app)).padding([16.0, AROUND]).into()
}

fn places(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let mut lines = Column::new().spacing(16);
    let mut others = Vec::new();
    let part = |name: &str, own| {
        let name = small(name.to_owned(), &palette).size(12);
        let name = container(name).padding(Padding::from([0.0, INSET]).bottom(4));
        column![name].extend(own).spacing(1)
    };
    for (at, place, section) in app.programs() {
        let open = section.open();
        let open = open.filter(|open| !open.description.pages.is_empty());
        let is_here = at == app.chosen;
        let Some(open) = open.filter(|_| !app.is_tabbed(at)) else {
            let icon = signs::of_program(&place.id);
            let line = entry(icon, &place.name, is_here, section.has_changes(), palette);
            others.push(stop(of_place(at), line.on_press(Message::Choose(at))));
            continue;
        };
        let pages = open.description.entries().map(|mut tabs| {
            let page = tabs.start;
            let is_chosen = is_here && tabs.contains(&section.page);
            let is_changed = tabs.any(|page| section.has_changes_on(page));
            let name = open.description.pages[page].entry();
            let line = entry(signs::of_page(name), name, is_chosen, is_changed, palette);
            let press = Message::Page(at, page);
            stop(of_page(at, page), line.on_press(press))
        });
        lines = lines.push(part(&place.name, pages.collect()));
    }
    if !others.is_empty() {
        lines = lines.push(part(tr!("Other programs"), others));
    }
    let places = fling(
        scrollable(lines)
            .on_scroll(|_| Message::Rolled)
            .direction(style::slim())
            .style(style::scroll(palette))
            .width(Fill)
            .height(Fill),
    );
    let mut parts = column![places].spacing(12);
    if app.section().is_some() {
        for mistake in &app.mistakes {
            parts = parts.push(small(mistake.as_str(), &palette));
        }
    }
    parts.into()
}

fn entry<'a>(
    icon: Icon,
    label: &'a str,
    is_chosen: bool,
    is_changed: bool,
    palette: Palette,
) -> button::Button<'a, Message> {
    let colour = if is_chosen {
        palette.accent
    } else {
        palette.muted
    };
    let label = text(label)
        .size(LABEL)
        .color(palette.text)
        .wrapping(text::Wrapping::None);
    let line = row![
        sign(icon, SIGN, colour),
        container(label).width(Fill).clip(true),
        dot(is_changed, palette)
    ];
    button(line.spacing(INSET).align_y(Center))
        .width(Fill)
        .padding([5.0, INSET])
        .style(move |_, status| style::quiet(&palette, status, is_chosen))
}

fn page<'a>(app: &'a App, section: &'a Section, width: f32) -> Element<'a, Message> {
    let palette = app.palette;
    match &section.state {
        State::Loading => center(small(tr!("Loading"), &palette)).into(),
        State::Broken(error) => {
            let lines = column![
                text(tr!("These settings cannot be shown")).size(18),
                small(error.as_str(), &palette),
                stop(
                    "again",
                    soft(tr!("Try again"), Some(Message::Reload), palette)
                ),
            ];
            center(lines.spacing(12).align_x(Center)).padding(40).into()
        }
        State::Open(open) => {
            let Some(page) = open.description.pages.get(section.page) else {
                return center(small(tr!("There are no settings"), &palette)).into();
            };
            page_view(app, section, open, page, width)
        }
    }
}

fn results(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let hits = &app.search.hits;
    let under = outline::extent(app);
    let count = text(outline::count(hits.len()))
        .size(14)
        .color(palette.muted);
    let count = count.width(COUNT).align_x(Alignment::End);
    let head = heading(tr!("Results"), Some(under), &palette);
    let list = responsive(move |size| {
        if hits.is_empty() {
            let words = small(tr!("No setting has these words"), &palette);
            return container(words).padding([8, 0]).into();
        }
        let first = ((app.search.top / HIT) as usize).saturating_sub(SPARE);
        let first = first.min(hits.len());
        let most = (size.height / HIT) as usize + 2 * SPARE;
        let last = (first + most).min(hits.len());
        let lines = hits.iter().enumerate().take(last).skip(first);
        let lines = lines.map(|(at, hit)| result(app, at, hit));
        let room = |lines: usize| Element::from(space().height(lines as f32 * HIT));
        let lines = std::iter::once(room(first))
            .chain(lines)
            .chain([room(hits.len() - last)]);
        fling(
            scrollable(container(Column::with_children(lines)).padding(Padding::ZERO.right(14)))
                .id(hits_id())
                .on_scroll(|seen| Message::Seen(seen.absolute_offset().y))
                .direction(style::slim())
                .style(style::scroll(palette))
                .width(Fill)
                .height(Fill),
        )
    });
    let parts = column![row![head, count].height(HEAD).align_y(Center), list];
    let parts = parts.spacing(16).max_width(WIDTH).width(Fill);
    container(parts)
        .width(Fill)
        .align_x(Center)
        .padding(Padding::from(AROUND).bottom(0))
        .into()
}

fn result<'a>(app: &'a App, at: usize, hit: &'a Hit) -> Element<'a, Message> {
    let palette = app.palette;
    let is_marked = at == app.search.marked;
    let line = |words: text::Text<'a>| {
        container(words.wrapping(text::Wrapping::None))
            .width(Fill)
            .clip(true)
    };
    let words = column![
        line(text(hit.label.as_str()).size(15)),
        line(small(hit.path.as_str(), &palette))
    ];
    let option = hit.option.as_deref().map(|option| {
        let option = small(option, &palette).wrapping(text::Wrapping::None);
        container(option).max_width(OPTION).clip(true)
    });
    let colour = if is_marked {
        palette.accent
    } else {
        palette.muted
    };
    let line = row![
        sign(signs::of_page(&hit.page), 20.0, colour),
        words.spacing(2).width(Fill),
        option
    ];
    button(line.spacing(14).height(Fill).align_y(Center))
        .width(Fill)
        .height(HIT)
        .padding([0, 12])
        .on_press(Message::Jump(at))
        .style(move |_, status| style::quiet_line(&palette, status, is_marked))
        .into()
}

fn failure(section: &Section, palette: Palette) -> Option<Element<'_, Message>> {
    let Some(Notice::Failed(error)) = &section.notice else {
        return None;
    };
    let words = fling(
        scrollable(container(text(error.as_str()).size(14)).width(Fill))
            .id(failure_id())
            .on_scroll(|_| Message::Rolled)
            .direction(style::slim())
            .style(style::scroll(palette)),
    );
    let line = row![
        sign(Icon::TriangleAlert, 20.0, palette.danger),
        container(words).width(Fill).max_height(ERROR),
        stop("close", soft(tr!("Close"), Some(Message::Dismiss), palette))
    ];
    let line = container(line.spacing(12).align_y(Center))
        .width(Fill)
        .padding(12)
        .style(move |_| style::banner(&palette, palette.danger));
    let line = stack![line].push_under(shadow::below(style::RADIUS, SHADOW));
    let place = container(opaque(container(line).max_width(WIDTH)))
        .width(Fill)
        .height(Fill)
        .align_x(Center)
        .align_y(Alignment::End)
        .padding([12.0, AROUND]);
    Some(place.into())
}

fn bar(section: &Section, palette: Palette) -> Element<'_, Message> {
    let open = section.open();
    let count = open.map_or(0, |open| open.changes.len());
    let can_apply = open.is_some_and(|open| open.can_apply());
    let words = text(outline::status(section));
    let words = match &section.notice {
        _ if open.is_none() || section.saving => words,
        Some(Notice::Saved) if count == 0 => words.color(palette.success),
        _ if count == 0 => words.color(palette.muted),
        _ if !can_apply => words.color(palette.warning),
        _ => words,
    };
    let is_free = !section.saving;
    let words = container(words.size(13).line_height(1.3))
        .width(Fill)
        .height(TWO_LINES)
        .align_y(Center)
        .clip(true);
    let discard = (is_free && count > 0).then_some(Message::Discard);
    let apply = button(text(tr!("Apply")).size(14))
        .padding([6, 18])
        .style(move |_, status| style::strong(&palette, status))
        .on_press_maybe((is_free && can_apply).then_some(Message::Apply));
    let discard = stop("discard", soft(tr!("Discard"), discard, palette));
    let line = row![words, discard, stop("apply", apply)]
        .spacing(10)
        .height(Fill)
        .align_y(Center);
    let edge = container(space()).width(Fill).height(1);
    column![
        edge.style(move |_| style::hairline(&palette)),
        container(line)
            .width(Fill)
            .height(BAR)
            .padding([0.0, AROUND])
            .style(move |_| style::plain(palette.surface, palette.text))
    ]
    .into()
}
