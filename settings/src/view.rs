use crate::app::{
    App, HIT, Message, Notice, Section, State, failure_id, find_id, hits_id, page_id,
};
use crate::fonts;
use crate::keys::Keys;
use crate::outline::{self, FIND, of_page, of_place, stop};
use crate::page::{AROUND, HEAD, WIDTH, dot, heading, page_view, small, soft};
use crate::palette::Palette;
use crate::search::Hit;
use crate::signs::{self, sign};
use crate::style;
use iced::widget::{
    Column, button, center, column, container, opaque, responsive, row, scrollable, space, stack,
    text, text_input,
};
use iced::{Alignment, Center, Element, Fill, Padding, Size};
use zestshell_common::tr;
use zestshell_ui::Icon;

const ONE_COLUMN: f32 = 720.0;
const SIDE: f32 = 264.0;
const BAR: f32 = 48.0;
const FIELD: f32 = 36.0;
const TWO_LINES: f32 = 34.0;
const COUNT: f32 = 100.0;
const OPTION: f32 = 180.0;
const ERROR: f32 = 140.0;
const SPARE: usize = 3;

pub fn view(app: &App) -> Element<'_, Message> {
    let frame = responsive(move |size| frame(app, size));
    Keys::new(frame, app, ONE_COLUMN).into()
}

fn frame(app: &App, size: Size) -> Element<'_, Message> {
    let palette = app.palette;
    let is_narrow = size.width < ONE_COLUMN;
    let width = if is_narrow {
        size.width
    } else {
        size.width - SIDE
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
    let input = text_input(tr!("Search all settings"), &app.search.words)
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
    stack![stop(FIND, input), glass, clear]
        .width(Fill)
        .height(FIELD)
        .into()
}

fn sidebar(app: &App) -> Element<'_, Message> {
    let palette = app.palette;
    let title = container(text(tr!("Settings")).size(20).font(fonts::heading())).padding([4, 10]);
    let lines = column![title, field(app), places(app)].spacing(12);
    container(lines)
        .width(SIDE)
        .height(Fill)
        .padding(12)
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
    let mut lines = Column::new().spacing(2);
    for (at, place) in app.places.iter().enumerate().filter(|_| app.is_ready) {
        let section = app.sections.get(&at);
        let is_changed = section.is_some_and(Section::has_changes);
        let is_chosen = at == app.chosen;
        let pages = section
            .filter(|section| is_chosen && section.has_pages())
            .and_then(|section| Some((section, &section.open()?.description.pages)));
        let look = if !is_chosen {
            Look::Usual
        } else if pages.is_some() {
            Look::Open
        } else {
            Look::Chosen
        };
        let icon = signs::of_program(&place.id);
        let line = entry(icon, &place.name, look, is_changed, palette);
        lines = lines.push(stop(of_place(at), line.on_press(Message::Choose(at))));
        let Some((section, pages)) = pages else {
            continue;
        };
        for (at, page) in pages.iter().enumerate() {
            let look = if at == section.page {
                Look::Chosen
            } else {
                Look::Usual
            };
            let icon = signs::of_page(&page.title);
            let line = entry(icon, &page.title, look, section.has_changes_on(at), palette);
            let line = container(stop(of_page(at), line.on_press(Message::Page(at))));
            lines = lines.push(line.padding(Padding::ZERO.left(18)));
        }
    }
    let places = scrollable(lines)
        .on_scroll(|_| Message::Rolled)
        .direction(style::slim())
        .style(style::scroll(palette))
        .width(Fill)
        .height(Fill);
    let mut parts = column![places].spacing(12);
    if app.section().is_some() {
        for mistake in &app.mistakes {
            parts = parts.push(small(mistake.as_str(), &palette));
        }
    }
    parts.into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Usual,
    Open,
    Chosen,
}

fn entry<'a>(
    icon: Icon,
    label: &'a str,
    look: Look,
    is_changed: bool,
    palette: Palette,
) -> button::Button<'a, Message> {
    let colour = if look == Look::Usual {
        palette.muted
    } else {
        palette.accent
    };
    let label = text(label).size(14).wrapping(text::Wrapping::None);
    let line = row![
        sign(icon, 18.0, colour),
        container(label).width(Fill).clip(true),
        dot(is_changed, palette)
    ];
    button(line.spacing(10).align_y(Center))
        .width(Fill)
        .padding([8, 10])
        .style(move |_, status| {
            let mut style = style::quiet(&palette, status, look == Look::Chosen);
            if look == Look::Open {
                style.text_color = palette.text;
            }
            style
        })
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
            let page = container(page_view(app, section, open, page, width))
                .width(Fill)
                .align_x(Center)
                .padding(AROUND);
            scrollable(page)
                .id(page_id())
                .on_scroll(|_| Message::Rolled)
                .direction(style::slim())
                .style(style::scroll(palette))
                .height(Fill)
                .into()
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
    let head = heading(Icon::Search, tr!("Results"), under, &palette);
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
        scrollable(container(Column::with_children(lines)).padding(Padding::ZERO.right(14)))
            .id(hits_id())
            .on_scroll(|seen| Message::Seen(seen.absolute_offset().y))
            .direction(style::slim())
            .style(style::scroll(palette))
            .width(Fill)
            .height(Fill)
            .into()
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
    let words = scrollable(container(text(error.as_str()).size(14)).width(Fill))
        .id(failure_id())
        .on_scroll(|_| Message::Rolled)
        .direction(style::slim())
        .style(style::scroll(palette));
    let line = row![
        sign(Icon::TriangleAlert, 20.0, palette.danger),
        container(words).width(Fill).max_height(ERROR),
        stop("close", soft(tr!("Close"), Some(Message::Dismiss), palette))
    ];
    let line = container(line.spacing(12).align_y(Center))
        .width(Fill)
        .max_width(WIDTH)
        .padding(12)
        .style(move |_| style::toast(&palette, palette.danger));
    let place = container(opaque(line))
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
