use crate::app::{Form, Message, field_id, press};
use crate::columns::{BROAD, COLUMN, GAP, beside, fitting, wide};
use crate::dashed::dashed;
use crate::fonts;
use crate::outline::{of_button, of_entry, of_field, stop};
use crate::own::{
    Act, BATTERY, COPY, EVERY, FEWEST, ICON, ICONS, LONGEST, MOST, MOUSE, NAME, Own, PLACE, REMOVE,
    RUN, Slot, TEST, TEXT, TIP, WAYS, WHEN, Way, pasted,
};
use crate::page::{AROUND, Frame, Look, choice, dot, line, small};
use crate::signs::{ring, sign};
use crate::spread::{self, Cell, cells};
use crate::strip::Order;
use crate::style;
use iced::mouse::ScrollDelta;
use iced::widget::{
    Column, Row, button, center, column, container, mouse_area, row, slider, space, text,
    text_editor, text_input, toggler,
};
use iced::{Alignment, Center, Color, Element, Fill, Length, Shrink};
use zestshell_common::command::{Fault, Module, Signs, waybar};
use zestshell_common::tr;
use zestshell_settings_protocol::{Field, Group, Input, Item, Kind};
use zestshell_ui::Icon;

pub const PART: &str = "own part";
pub const AGAIN: &str = "own again";
pub const LIVE: &str = "own live";
pub const TRY: &str = "own try";
pub const MORE: &str = "own more";
pub const LESS: &str = "own less";
pub const ADD_STATE: &str = "own add state";
pub const GRID: [&str; 30] = [
    "gamepad-2",
    "battery-low",
    "battery-medium",
    "battery-full",
    "battery-charging",
    "battery-warning",
    "cpu",
    "memory-stick",
    "hard-drive",
    "gauge",
    "thermometer",
    "activity",
    "cloud",
    "sun",
    "moon",
    "music",
    "headphones",
    "mic",
    "bell",
    "mail",
    "globe",
    "wifi",
    "bluetooth",
    "keyboard",
    "coffee",
    "terminal",
    "plug",
    "zap",
    "download",
    "power",
];
const ACROSS: usize = 6;
const CELL: f32 = 38.0;
const CHIP: f32 = 52.0;
const STATE: f32 = 116.0;
const SEND: f32 = 200.0;
const BAR: f32 = 46.0;
const OWN: f32 = 32.0;
const INNER: f32 = 32.0;
const NARROW: f32 = 760.0;
const INPUT: f32 = 36.0;
const STEP: f32 = 62.0;
const PRINTED: f32 = 78.0;
const NOTE: f32 = 12.0;
const NOTE_LINE: f32 = 17.0;
const SPACE: f32 = 6.0;
const BETWEEN: f32 = 18.0;
const GAUGE: f32 = 22.0;
const LETTERS: f32 = 14.0;
const FACT: f32 = 118.0;
const MOST_WORDS: f32 = 260.0;
const FORM: f32 = 300.0;
const PASTE: f32 = 220.0;
const FOUND: f32 = 172.0;
const KEY: f32 = 96.0;

pub fn of_slot(slot: Slot) -> String {
    match slot {
        Slot::One => "own icon".to_owned(),
        Slot::At(at) => format!("own icon {at}"),
    }
}

pub fn of_sign(name: &str) -> String {
    format!("own sign {name}")
}

pub fn of_state(at: usize) -> String {
    format!("own state {at}")
}

pub fn of_drop(at: usize) -> String {
    format!("own drop {at}")
}

pub fn of_way(way: Way) -> String {
    format!("own way {way:?}")
}

pub fn of_hold(role: &str, is_on: bool) -> String {
    format!("own hold {role} {is_on}")
}

pub fn way_words(way: Way) -> &'static str {
    match way {
        Way::One => tr!("One"),
        Way::Steps => tr!("By percentage"),
        Way::States => tr!("By state"),
    }
}

pub fn step_words(at: usize, count: usize) -> String {
    let end = |at: usize| (at * 100).div_ceil(count);
    if at + 1 < count {
        format!("<{}%", end(at + 1))
    } else {
        format!("{}%+", end(at))
    }
}

pub fn test_words(own: Own<'_>) -> String {
    match own.bench.test {
        Some(percent) => tr!("Testing with {}%", percent),
        None => tr!("Test another value").to_owned(),
    }
}

pub fn percent(own: Own<'_>) -> u8 {
    let live = own.output().part.map(|part| (part * 100.0).round() as u8);
    own.bench.test.or(live).unwrap_or(50)
}

pub fn run_words(own: Own<'_>) -> &'static str {
    if own.bench.is_running {
        tr!("It runs now.")
    } else if !own.is_trying() {
        tr!("Nothing runs while you type.")
    } else if own.can_try() {
        tr!("Press Enter to try it.")
    } else if own.failed().is_some() {
        tr!("It failed, see above.")
    } else {
        tr!("It works.")
    }
}

pub fn printed_title(own: Own<'_>) -> &'static str {
    if !own.has_command() {
        tr!("No command")
    } else if own.failed().is_some() {
        tr!("What went wrong")
    } else if own.trial().is_some() {
        tr!("What it printed")
    } else {
        tr!("The last line it printed")
    }
}

pub fn printed_words(own: Own<'_>) -> (String, String) {
    if !own.has_command() {
        let words = tr!("This part is a button. It shows its icon and its text.");
        return (words.to_owned(), String::new());
    }
    let trial = own.trial();
    let saved = own.saved(RUN);
    let command = trial.map_or(saved, |trial| &trial.command);
    let printed = trial.map(|trial| &trial.printed);
    let Some(printed) = printed.or(own.bench.printed.as_ref()) else {
        return (tr!("Nothing yet.").to_owned(), tr!("From {}", command));
    };
    let words = if printed.raw.is_empty() {
        tr!("It printed nothing.").to_owned()
    } else {
        printed.raw.clone()
    };
    if !printed.failed {
        return (words, tr!("From {}", command));
    }
    let end = match printed.code {
        Some(code) => tr!("Exit code {}.", code),
        None => tr!("It took more than 10 seconds.").to_owned(),
    };
    let keeps = command != saved && !saved.is_empty();
    let keeps = keeps.then(|| tr!("The bar keeps using {}.", saved));
    let words_of_end = [Some(end), keeps].into_iter().flatten();
    (words, words_of_end.collect::<Vec<_>>().join(" "))
}

pub fn facts(own: Own<'_>) -> [(&'static str, String, bool); 4] {
    let output = own.shown();
    let is_test = own.bench.test.is_some() && own.has_command();
    let signs = own.signs();
    let words = own.face(signs.as_ref()).words(own.name(), &output);
    let part = output.part.map(|part| format!("{:.0}", part * 100.0));
    let own_tip = own.word(TIP);
    let tip = if own_tip.is_empty() {
        &output.tip
    } else {
        own_tip
    };
    [
        (tr!("Text"), words, is_test),
        (tr!("Percentage"), part.unwrap_or_default(), is_test),
        (tr!("State"), output.state().to_owned(), false),
        (tr!("Under pointer"), tip.to_owned(), false),
    ]
}

pub fn icon_words(own: Own<'_>) -> String {
    let icon = own.word(ICON);
    match own.way() {
        Way::Steps => {
            tr!("Lowest to highest. Drag the test slider above to check them.").to_owned()
        }
        Way::States if icon.is_empty() => {
            tr!("Matched with the state the command sends. Any other state shows no icon.")
                .to_owned()
        }
        Way::States => tr!(
            "Matched with the state the command sends. Any other state shows {}.",
            icon
        ),
        Way::One if icon.is_empty() => {
            tr!("Choose one with the button, or type a name or a sign.").to_owned()
        }
        Way::One if Icon::named(icon).is_some() => tr!("A built-in icon.").to_owned(),
        Way::One => {
            tr!("Not a built-in icon. The bar takes it from the icon theme, or shows it as text.")
                .to_owned()
        }
    }
}

pub fn room_words(own: Own<'_>) -> &'static str {
    if own.holds(LONGEST) {
        tr!("Its width is fixed, so its neighbours don't move.")
    } else {
        tr!("Its neighbours move when it comes and goes.")
    }
}

pub fn found(words: &str) -> Option<Result<Module, &'static str>> {
    if words.trim().is_empty() {
        return None;
    }
    Some(waybar(words).map_err(|fault| match fault {
        Fault::Unfinished => {
            tr!("This isn't complete yet. Paste the whole module, with its last }.")
        }
        Fault::Empty => {
            tr!("This has no command, text or click, so it isn't a custom module.")
        }
    }))
}

pub fn found_name(module: &Module) -> &str {
    let name = module.name.trim();
    if name.is_empty() { tr!("part") } else { name }
}

pub fn found_rows(module: &Module) -> Vec<(&'static str, String)> {
    let key = |key: &str| module.keys.get(key).cloned();
    let run = key("run");
    let when = run.as_ref().map(|_| match key("every").as_deref() {
        None => tr!("Keeps running").to_owned(),
        Some("0") => tr!("Once").to_owned(),
        Some(every) => tr!("Every {} seconds", every),
    });
    let icons = key("icons").and_then(|icons| Signs::read(&icons).ok().flatten());
    let icons = icons.map(|icons| match icons {
        Signs::Steps(steps) => tr!("{}, by percentage", steps.len()),
        Signs::States(states) => tr!("{}, by state", states.len()),
    });
    let run = run.unwrap_or_else(|| tr!("None, a button").to_owned());
    let rows = [
        (tr!("Command"), Some(run)),
        (tr!("When"), when),
        (tr!("Icons"), icons),
        (tr!("Click"), key("click")),
    ];
    let rows = rows.into_iter();
    rows.filter_map(|(name, words)| Some((name, words?)))
        .collect()
}

fn clipped<'a>(words: text::Text<'a>) -> Element<'a, Message> {
    let words = words.wrapping(text::Wrapping::None);
    container(words).width(Fill).clip(true).into()
}

fn note<'a>(words: impl text::IntoFragment<'a>, colour: Color) -> text::Text<'a> {
    text(words).size(NOTE).line_height(1.4).color(colour)
}

fn lines(words: &str, room: f32) -> f32 {
    (fonts::width(words, NOTE) / (room * 0.9)).ceil().max(1.0) * NOTE_LINE
}

fn glyph<'a>(name: &str, side: f32, colour: Color) -> Element<'a, Message> {
    match Icon::named(name) {
        Some(icon) => sign(icon, side, colour).into(),
        None => {
            let letters: String = name.chars().take(3).collect();
            let letters = text(letters).size(13).font(fonts::heading()).color(colour);
            letters.wrapping(text::Wrapping::None).into()
        }
    }
}

fn inputs(field: &Field) -> &[Input] {
    match &field.kind {
        Kind::Form { inputs, .. } => inputs,
        _ => &[],
    }
}

impl<'a> Look<'a> {
    fn own_of(&self, item: &'a Item) -> Own<'a> {
        Own {
            open: self.open,
            item,
            bench: &self.section.bench,
        }
    }

    fn act(&self, act: Act) -> Option<Message> {
        self.is_free.then_some(Message::Own(act))
    }

    pub fn own(self, item: &'a Item, width: f32) -> Element<'a, Message> {
        let room = (width - 2.0 * AROUND).min(BROAD);
        let look = self.with(Frame::Column, room);
        let whole = column![look.head()]
            .extend(look.notes())
            .push(look.chips(item));
        let whole = if item.adds {
            whole.push(look.adding(item, room))
        } else {
            let own = look.own_of(item);
            whole.push(look.trying(own)).push(look.shape(own, room))
        };
        Self::framed(whole.spacing(22), BROAD, look.palette)
    }

    fn chips(&self, chosen: &'a Item) -> Element<'a, Message> {
        let palette = self.palette;
        let chips = self.page.items.iter().map(|item| {
            let is_chosen = item.id == chosen.id;
            let own = self.own_of(item);
            let ink = if is_chosen {
                palette.accent
            } else {
                palette.muted
            };
            let icon = item.sign.as_deref().unwrap_or("terminal");
            let title = if item.adds { &item.title } else { own.name() };
            let state = item.state.as_deref();
            let least = if state.is_some() { STATE } else { 0.0 };
            let long = state.map_or(0.0, |state| fonts::width(state, NOTE));
            let long = long.max(fonts::width(&item.title, 14.0)).ceil() + 2.0;
            let title = clipped(text(title).size(14).color(palette.text));
            let state = state.map(|state| small(state, &palette).size(NOTE));
            let is_changed = self.open.has_changes_in(self.page, item);
            let face = row![
                glyph(icon, 20.0, ink),
                column![title, state].spacing(1).width(long.max(least)),
                dot(is_changed, palette)
            ];
            let adds = item.adds;
            let chip = button(face.spacing(10).height(Fill).align_y(Center))
                .height(CHIP)
                .padding([0, 14])
                .style(move |_, status| {
                    let mut style = style::cell(&palette, status, is_chosen);
                    if adds {
                        style.border.color = Color::TRANSPARENT;
                    }
                    style
                })
                .on_press(Message::Item(item.id.clone()));
            let chip = stop(of_entry(&item.id), chip);
            if adds {
                dashed(chip, ink, style::RADIUS)
            } else {
                chip
            }
        });
        let chips = Row::with_children(chips).spacing(8);
        chips.wrap().vertical_spacing(8.0).into()
    }

    fn placed(
        &self,
        field: &'a Field,
        parts: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let is_lit = self.app.is_lit(&field.id);
        let parts = container(parts)
            .width(Fill)
            .style(move |_| style::lit(&palette, is_lit));
        container(parts).id(field_id(&field.id)).width(Fill).into()
    }

    fn block(
        &self,
        own: Own<'a>,
        role: &'static str,
        parts: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        match own.field(role) {
            Some(field) => self.placed(field, parts),
            None => parts.into(),
        }
    }

    fn caption(&self, own: Own<'a>, role: &'static str) -> Element<'a, Message> {
        let palette = self.palette;
        let Some(field) = own.field(role) else {
            return space().into();
        };
        let can = own.can_go_back(role);
        let words = row![
            text(field.label.as_str()).size(14).color(palette.text),
            dot(can, palette)
        ];
        let back = button(center(sign(Icon::Undo2, 14.0, palette.accent)))
            .width(22)
            .height(22)
            .padding(0)
            .style(move |_, status| style::reset(&palette, status))
            .on_press_maybe(self.act(Act::Back(role)));
        let back = can.then(|| stop(of_field(&field.id, "reset"), back));
        row![
            container(words.spacing(8).align_y(Center)).width(Fill),
            container(back).width(22).height(22)
        ]
        .align_y(Center)
        .into()
    }

    fn words_of(
        &self,
        own: Own<'a>,
        role: &'static str,
        can: bool,
    ) -> text_input::TextInput<'a, Message> {
        let palette = self.palette;
        let field = own.field(role);
        let id = field.map(|field| of_field(&field.id, "control"));
        let hint = field.and_then(|field| field.hint.as_deref());
        let is_wrong = field.is_some_and(|field| self.open.is_wrong(field));
        let write = move |words: String| Message::Own(Act::Write(role, words));
        let look = if can { palette } else { palette.dim() };
        text_input(hint.unwrap_or_default(), own.word(role))
            .id(id.unwrap_or_default())
            .on_input_maybe((self.is_free && can).then_some(write))
            .size(14)
            .padding([9, 12])
            .style(move |_, status| style::input(&look, status, is_wrong))
    }

    fn typed(&self, own: Own<'a>, role: &'static str, can: bool) -> Element<'a, Message> {
        let id = own.field(role).map(|field| of_field(&field.id, "control"));
        stop(id.unwrap_or_default(), self.words_of(own, role, can))
    }

    fn cross(&self, id: String, act: Option<Act>) -> Element<'a, Message> {
        let palette = self.palette;
        let ink = if act.is_some() {
            palette.muted
        } else {
            style::fade(palette.muted, 0.35)
        };
        let cross = button(center(sign(Icon::X, 14.0, ink)))
            .width(32)
            .height(INPUT)
            .padding(0)
            .style(move |_, status| style::quiet(&palette, status, false))
            .on_press_maybe(act.and_then(|act| self.act(act)));
        stop(id, cross)
    }

    fn extra(&self, id: String, label: String, act: Act) -> Element<'a, Message> {
        let palette = self.palette;
        let extra = button(text(label).size(13))
            .padding([8.5, 12.0])
            .style(move |_, status| style::quiet(&palette, status, false))
            .on_press_maybe(self.act(act));
        dashed(stop(id, extra), palette.muted, style::RADIUS)
    }

    fn link(&self, label: &'a str, message: Option<Message>) -> Element<'a, Message> {
        let palette = self.palette;
        button(text(label).size(13))
            .padding([4, 8])
            .style(move |_, status| style::reset(&palette, status))
            .on_press_maybe(message)
            .into()
    }
}

impl<'a> Look<'a> {
    fn trying(&self, own: Own<'a>) -> Element<'a, Message> {
        let palette = self.palette;
        let inside = self.room - INNER;
        let is_narrow = inside < NARROW;
        let half = if is_narrow {
            inside
        } else {
            (inside - GAP) / 2.0
        };
        let (printed, read) = (self.printed(own, half), self.read_from(own, half));
        let halves: Element<'a, Message> = if is_narrow {
            column![printed, read].spacing(16).into()
        } else {
            let halves = row![printed, read];
            halves.spacing(GAP).into()
        };
        let parts = column![self.place(own, is_narrow), self.bar(own, inside), halves];
        container(parts.spacing(16).width(Fill))
            .padding(INNER / 2.0)
            .style(move |_| style::panel(&palette))
            .into()
    }

    fn place(&self, own: Own<'a>, is_narrow: bool) -> Element<'a, Message> {
        let palette = self.palette;
        let Some(field) = own.field(PLACE) else {
            return space().into();
        };
        let Kind::Choice { options, .. } = &field.kind else {
            return space().into();
        };
        let label = text(field.label.as_str()).size(14).color(palette.text);
        let room = spread::width(options);
        let segments = self.spread(field, options.iter().collect(), options.len(), room);
        let segments = container(segments).width(room);
        let value = own.word(PLACE);
        let chosen = options.iter().find(|option| option.value == value);
        let help = chosen.and_then(|option| option.note.as_deref());
        let help = note(help.unwrap_or_default(), palette.muted);
        let help = container(help)
            .width(Fill)
            .height(2.0 * NOTE_LINE)
            .align_y(Center)
            .clip(true);
        let line = row![label, segments].spacing(10).align_y(Center);
        let parts: Element<'a, Message> = if is_narrow {
            column![line, help].spacing(6).into()
        } else {
            row![line, help].spacing(16).align_y(Center).into()
        };
        self.placed(field, parts)
    }

    fn part(&self, own: Own<'a>) -> (f32, Element<'a, Message>) {
        let palette = self.palette;
        let output = own.shown();
        let signs = own.signs();
        let face = own.face(signs.as_ref());
        let is_empty = face.is_empty(&output);
        let longest = Some(own.word(LONGEST)).filter(|words| !words.is_empty());
        let is_gone = is_empty && longest.is_none();
        let has = |class: &str| output.classes.iter().any(|known| known == class);
        let ink = if is_empty {
            style::fade(palette.muted, 0.6)
        } else if has("critical") || has("urgent") {
            palette.danger
        } else if has("warning") {
            palette.warning
        } else if has("charging") || has("active") {
            palette.accent
        } else {
            palette.text
        };
        let mut parts = Row::new().spacing(6).align_y(Center);
        let mut wide = 2.0 * 10.0;
        if let Some(name) = face.sign(&output) {
            let icon: Element<'a, Message> = match output.part {
                Some(part) if Icon::named(name).is_some() => iced::widget::stack![
                    ring(part, GAUGE, 2.5, ink),
                    center(glyph(name, 11.0, palette.text))
                ]
                .width(GAUGE)
                .height(GAUGE)
                .into(),
                _ => container(glyph(name, 16.0, ink)).center_y(GAUGE).into(),
            };
            wide += GAUGE + 6.0;
            parts = parts.push(icon);
        }
        let words = if is_gone {
            tr!("hidden now").to_owned()
        } else {
            face.words(own.name(), &output)
        };
        let room = longest.map_or(0.0, |words| fonts::width(words, LETTERS) * 1.05);
        let long = fonts::width(&words, LETTERS) * 1.05;
        let long = long.max(room).ceil().min(MOST_WORDS);
        if long > 0.0 {
            wide += long;
            let words = text(words).size(LETTERS).font(fonts::heading()).color(ink);
            let words = words.wrapping(text::Wrapping::None);
            parts = parts.push(container(words).width(long).clip(true));
        }
        let is_solid = own.is_in_bar() && !is_gone;
        let face = container(parts)
            .center_y(OWN)
            .padding([0, 10])
            .style(move |_| style::placed(&palette, is_solid));
        let face: Element<'a, Message> = if is_solid {
            face.into()
        } else {
            dashed(face, palette.accent, style::RADIUS)
        };
        let would = |role: &'static str| Message::Own(Act::Press(role));
        let wheel = move |delta| {
            let (ScrollDelta::Lines { y, .. } | ScrollDelta::Pixels { y, .. }) = delta;
            would(if y < 0.0 { MOUSE[4] } else { MOUSE[3] })
        };
        let face = mouse_area(face)
            .on_press(would(MOUSE[0]))
            .on_right_press(would(MOUSE[1]))
            .on_middle_press(would(MOUSE[2]))
            .on_scroll(wheel);
        (wide, stop(PART, face))
    }

    fn bar(&self, own: Own<'a>, inside: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let gap = 10.0;
        let room = inside - 24.0;
        let strips = self.open.description.pages.iter();
        let strip = strips.filter_map(|page| page.strip.as_ref()).next();
        let order = strip.map(|strip| Order::of(self.open, strip));
        let zones = order.map(Order::zones).unwrap_or_default();
        let place = own.word(PLACE);
        let is_same = place == own.saved(PLACE);
        let zone = match place {
            "left" => 0,
            "centre" => 1,
            _ => 2,
        };
        let title = own.item.title.as_str();
        let at = zones[zone].iter().position(|part| *part == title);
        let at = at.filter(|_| is_same && own.is_in_bar());
        let mut shown: [Vec<(f32, Element<'a, Message>)>; 3] = [const { Vec::new() }; 3];
        for (parts, shown) in zones.iter().zip(&mut shown) {
            for part in parts.iter().filter(|part| **part != title) {
                let Some(order) = order else { continue };
                let (wide, faces) = self.brief(order, part);
                let face = Row::with_children(faces).spacing(6).align_y(Center);
                shown.push((wide, face.into()));
            }
        }
        let (own_wide, face) = self.part(own);
        let middle = if zone == 1 { own_wide + gap } else { 0.0 };
        let sum = |parts: &[(f32, Element<'a, Message>)]| {
            parts.iter().map(|(wide, _)| wide + gap).sum::<f32>()
        };
        let most = room / 3.0;
        while sum(&shown[1]) > most {
            shown[1].pop();
        }
        let side = (room - sum(&shown[1]) - middle) / 2.0 - 2.0 * gap;
        let own_at = |one: usize| if zone == one { own_wide + gap } else { 0.0 };
        while sum(&shown[0]) + own_at(0) > side && !shown[0].is_empty() {
            shown[0].pop();
        }
        while sum(&shown[2]) + own_at(2) > side && !shown[2].is_empty() {
            shown[2].remove(0);
        }
        let count = shown[zone].len();
        let at = at.map_or(count, |at| {
            let cut = zones[zone].len().saturating_sub(1).saturating_sub(count);
            let at = if zone == 2 {
                at.saturating_sub(cut)
            } else {
                at
            };
            at.min(count)
        });
        shown[zone].insert(at, (own_wide, face));
        let [left, centre, right] = shown.map(|parts| {
            let parts = parts.into_iter().map(|(_, part)| part);
            Row::with_children(parts).spacing(gap).align_y(Center)
        });
        let bar = row![
            container(left).width(Fill),
            centre,
            container(right).width(Fill).align_x(Alignment::End)
        ];
        container(bar.spacing(gap).align_y(Center))
            .width(Fill)
            .center_y(BAR)
            .padding([0, 12])
            .style(move |_| style::well(&palette))
            .into()
    }

    fn printed(&self, own: Own<'a>, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let is_bad = own.failed().is_some();
        let (words, end) = printed_words(own);
        let title = text(printed_title(own)).size(14).color(palette.text);
        let again = own.again().map(|command| Act::Try(command.to_owned()));
        let again = self.link(tr!("Run again"), again.and_then(|act| self.act(act)));
        let ink = if is_bad {
            palette.danger
        } else {
            palette.muted
        };
        let words_ink = if is_bad { palette.danger } else { palette.text };
        let words = text(words)
            .size(13)
            .color(words_ink)
            .wrapping(text::Wrapping::WordOrGlyph);
        let words = container(words)
            .width(Fill)
            .height(PRINTED)
            .padding([10, 12])
            .clip(true)
            .style(move |_| style::printed(&palette, is_bad));
        let end = container(note(end, ink)).height(2.0 * NOTE_LINE).clip(true);
        column![
            row![container(title).width(Fill), stop(AGAIN, again)]
                .height(28)
                .align_y(Center),
            words,
            end
        ]
        .spacing(SPACE)
        .width(room)
        .into()
    }

    fn read_from(&self, own: Own<'a>, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let title = text(tr!("What the bar reads from it"))
            .size(14)
            .color(palette.text);
        let count = ((room + 16.0) / (FACT + 16.0)) as usize;
        let count = if count >= 4 { 4 } else { 2 };
        let mut facts = facts(own).into_iter().map(|(name, value, is_test)| {
            let ink = if is_test {
                palette.warning
            } else {
                palette.text
            };
            let value = if value.is_empty() {
                "–".to_owned()
            } else {
                value
            };
            let value = text(value).size(14).line_height(1.35).color(ink);
            column![note(name, palette.muted), value]
                .width(Fill)
                .height(17.0 + 38.0)
                .clip(true)
                .into()
        });
        let mut rows = Column::new().spacing(6);
        for _ in 0..4 / count {
            let cells: Vec<Element<'a, Message>> = facts.by_ref().take(count).collect();
            rows = rows.push(Row::with_children(cells).spacing(16));
        }
        let can = self.is_free && own.has_command();
        let look = if can { palette } else { palette.dim() };
        let long = [
            tr!("Test another value").to_owned(),
            tr!("Testing with {}%", 100),
        ];
        let long = long.map(|words| fonts::width(&words, NOTE));
        let label = note(test_words(own), look.muted);
        let label = label.wrapping(text::Wrapping::None);
        let label = container(label).width(long[0].max(long[1]).ceil() + 4.0);
        let bar = slider(0..=100, percent(own), |percent| {
            Message::Own(Act::Test(percent))
        });
        let bar = stop(of_field(TEST, "control"), bar.style(style::rail(look)));
        let live = own.bench.test.map(|_| Act::Live);
        let live = self.link(tr!("Back to live"), live.and_then(|act| self.act(act)));
        let test = row![label, container(bar).width(Fill), stop(LIVE, live)];
        column![
            container(title).center_y(28),
            rows,
            test.spacing(10).align_y(Center)
        ]
        .spacing(SPACE)
        .width(room)
        .into()
    }
}

impl<'a> Look<'a> {
    fn shape(&self, own: Own<'a>, room: f32) -> Element<'a, Message> {
        let count = fitting(room, COLUMN);
        let room = wide(room, count);
        let [runs, this, looks, mouse] = [
            self.with_title(own, RUN, self.runs(own, room)),
            self.with_title(own, NAME, self.this(own, room)),
            self.with_title(own, ICON, self.looks(own, room)),
            self.with_title(own, MOUSE[0], self.mouse(own, room)),
        ];
        let columns = match count {
            1 => vec![vec![runs, this, looks, mouse]],
            2 => vec![vec![runs, this], vec![looks, mouse]],
            _ => vec![vec![runs, this], vec![looks], vec![mouse]],
        };
        beside(columns, GAP)
    }

    fn with_title(
        &self,
        own: Own<'a>,
        role: &str,
        parts: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let head = own.group(role).map(|group| self.top_of(group, true));
        let parts = Column::with_children(parts).spacing(BETWEEN);
        column![head, parts].spacing(14).width(Fill).into()
    }

    fn runs(&self, own: Own<'a>, room: f32) -> Vec<Element<'a, Message>> {
        let palette = self.palette;
        let command = own.word(RUN).trim().to_owned();
        let attempt = self.act(Act::Try(command)).filter(|_| own.can_try());
        let words = self.words_of(own, RUN, true);
        let words = words.on_submit_maybe(attempt.clone());
        let id = own.field(RUN).map(|field| of_field(&field.id, "control"));
        let attempt = button(text(tr!("Try")).size(14).font(fonts::heading()))
            .padding([9, 16])
            .style(move |_, status| style::strong(&palette, status))
            .on_press_maybe(attempt);
        let line = row![
            container(stop(id.unwrap_or_default(), words)).width(Fill),
            stop(TRY, attempt)
        ];
        let is_bad = own.is_trying() && !own.can_try() && own.failed().is_some();
        let ink = if is_bad {
            palette.danger
        } else {
            palette.muted
        };
        let help = container(note(run_words(own), ink))
            .height(NOTE_LINE)
            .clip(true);
        let command = column![self.caption(own, RUN), line.spacing(8), help];
        let mut parts = vec![self.block(own, RUN, command.spacing(SPACE))];
        let can = own.has_command();
        if let Some(field) = own.field(WHEN) {
            let look = self.usable(can);
            let when = column![self.caption(own, WHEN), look.segments(field, room)];
            parts.push(self.placed(field, when.spacing(SPACE)));
        }
        if let Some(field) = own.field(EVERY) {
            let look = self.usable(can).of(field);
            let every = choice(self.open, field, None, look.is_free, look.palette);
            let every = column![self.caption(own, EVERY), every];
            parts.push(self.placed(field, every.spacing(SPACE)));
        }
        parts
    }

    fn usable(&self, can: bool) -> Self {
        if can {
            return *self;
        }
        Self {
            is_free: false,
            palette: self.palette.dim(),
            ..*self
        }
    }

    fn this(&self, own: Own<'a>, room: f32) -> Vec<Element<'a, Message>> {
        let palette = self.palette;
        let name = column![self.caption(own, NAME), self.typed(own, NAME, true)];
        let mut parts = vec![self.block(own, NAME, name.spacing(SPACE))];
        if let Some(field) = own.field(BATTERY) {
            let is_on = own.holds(BATTERY);
            let set = |on: bool| Message::Own(Act::Hold(BATTERY, on));
            let switch = toggler(is_on)
                .on_toggle_maybe(self.is_free.then_some(set))
                .size(22)
                .style(style::switch(palette));
            let help = field.help.as_deref().unwrap_or_default();
            let help = container(note(help, palette.muted)).width(room - 60.0);
            let head = row![
                column![self.caption(own, BATTERY), help].width(Fill),
                stop(of_field(&field.id, "switch"), switch)
            ];
            let battery = column![head.spacing(12), self.typed(own, BATTERY, is_on)];
            parts.push(self.placed(field, battery.spacing(8)));
        }
        let acts = [COPY, REMOVE].into_iter().filter_map(|role| {
            let field = own.field(role)?;
            let Kind::Action { button: label, .. } = &field.kind else {
                return None;
            };
            let is_bad = role == REMOVE;
            let act = button(text(label.as_str()).size(14))
                .padding([10, 16])
                .style(move |_, status| {
                    if is_bad {
                        style::danger(&palette, status)
                    } else {
                        style::soft(&palette, status)
                    }
                })
                .on_press_maybe(self.is_free.then(|| Message::Run(field.id.clone())));
            let act = stop(of_field(&field.id, "control"), act);
            Some(container(act).id(field_id(&field.id)).into())
        });
        let acts = Row::with_children(acts).spacing(10);
        parts.push(acts.wrap().vertical_spacing(8.0).into());
        parts
    }

    fn looks(&self, own: Own<'a>, room: f32) -> Vec<Element<'a, Message>> {
        let palette = self.palette;
        let plain = |role: &'static str| {
            let help = own.field(role).and_then(|field| field.help.as_deref());
            let help = help.map(|help| note(help, palette.muted));
            let parts = column![self.caption(own, role), self.typed(own, role, true), help];
            self.block(own, role, parts.spacing(SPACE))
        };
        vec![
            self.icons(own, room),
            plain(TEXT),
            plain(TIP),
            self.room_of(own, room),
        ]
    }

    fn room_of(&self, own: Own<'a>, room: f32) -> Element<'a, Message> {
        let look = self.usable(own.has_command());
        let palette = look.palette;
        let keeps = own.holds(LONGEST);
        let cells = [(true, tr!("Keep its place")), (false, tr!("Hide it"))];
        let cells = cells.map(|(is_on, label)| Cell {
            id: of_hold(LONGEST, is_on),
            label,
            sign: None,
            is_chosen: keeps == is_on,
            press: look.act(Act::Hold(LONGEST, is_on)),
        });
        let ways = spread::cells(cells.into(), 2, room, palette);
        let ink = if keeps {
            palette.text
        } else {
            palette.dim().text
        };
        let label = text(tr!("Room for")).size(14).color(ink);
        let words = look.typed(own, LONGEST, keeps && look.is_free);
        let line = row![label, container(words).width(Fill)].spacing(10);
        let help = note(room_words(own), palette.muted);
        let parts = column![self.caption(own, LONGEST), ways, line.align_y(Center), help];
        self.block(own, LONGEST, parts.spacing(SPACE))
    }

    fn slot(&self, own: Own<'a>, slot: Slot, name: &str) -> button::Button<'a, Message> {
        let palette = self.palette;
        let is_open = own.bench.slot == Some(slot);
        button(center(glyph(name, 20.0, palette.text)))
            .width(INPUT)
            .height(INPUT)
            .padding(0)
            .style(move |_, status| style::cell(&palette, status, is_open))
            .on_press_maybe(self.act(Act::Slot(slot)))
    }

    fn icons(&self, own: Own<'a>, room: f32) -> Element<'a, Message> {
        let palette = self.palette;
        let way = own.way();
        let ways = WAYS.map(|one| Cell {
            id: of_way(one),
            label: way_words(one),
            sign: None,
            is_chosen: way == one,
            press: self.act(Act::Way(one)),
        });
        let ways = cells(ways.into(), WAYS.len(), room, palette);
        let shown = match way {
            Way::One => {
                let slot = self.slot(own, Slot::One, own.word(ICON));
                let words = self.typed(own, ICON, true);
                row![stop(of_slot(Slot::One), slot), container(words).width(Fill)]
                    .spacing(8)
                    .into()
            }
            Way::Steps => self.steps_of(own),
            Way::States => self.states_of(own),
        };
        let help = note(icon_words(own), palette.muted);
        let grid = own.bench.slot.map(|slot| self.grid(own, slot));
        let parts = column![self.caption(own, ICON), ways, shown, help, grid];
        let icons = self.block(own, ICONS, parts.spacing(8));
        self.block(own, ICON, icons)
    }

    fn steps_of(&self, own: Own<'a>) -> Element<'a, Message> {
        let palette = self.palette;
        let pairs = own.pairs();
        let count = pairs.len();
        let part = own.shown().part;
        let now = part.map(|part| Signs::step(count, part));
        let steps = pairs.into_iter().enumerate().map(|(at, (_, name))| {
            let slot = Slot::At(at);
            let is_open = own.bench.slot == Some(slot);
            let is_now = now == Some(at);
            let ink = if is_now {
                palette.accent
            } else {
                palette.muted
            };
            let label = note(step_words(at, count), ink);
            let face = column![glyph(&name, 20.0, palette.text), label];
            let step = button(center(face.spacing(4).align_x(Center)))
                .width(Fill)
                .height(STEP)
                .padding(0)
                .style(move |_, status| style::cell(&palette, status, is_open))
                .on_press_maybe(self.act(Act::Slot(slot)));
            container(stop(of_slot(slot), step)).width(Fill).into()
        });
        let act = |id: &'static str, icon: &'static str, can: bool, act: Act| {
            let ink = if can {
                palette.text
            } else {
                style::fade(palette.muted, 0.35)
            };
            let act = button(center(text(icon).size(14).color(ink)))
                .width(34)
                .height(28)
                .padding(0)
                .style(move |_, status| style::soft(&palette, status))
                .on_press_maybe(self.act(act).filter(|_| can));
            stop(id, act)
        };
        let tools = column![
            act(MORE, "+", count < MOST, Act::More),
            act(LESS, "−", count > FEWEST, Act::Less)
        ];
        let steps = Row::with_children(steps).spacing(6);
        row![steps.width(Fill), tools.spacing(6)].spacing(6).into()
    }

    fn states_of(&self, own: Own<'a>) -> Element<'a, Message> {
        let palette = self.palette;
        let pairs = own.pairs();
        let count = pairs.len();
        let known: Vec<String> = pairs.iter().map(|(state, _)| state.clone()).collect();
        let rows = pairs.into_iter().enumerate().map(|(at, (state, name))| {
            let slot = Slot::At(at);
            let twins = known.iter().filter(|one| **one == state).count();
            let is_wrong = state.is_empty() || twins > 1;
            let write = move |words| Message::Own(Act::State(at, words));
            let words = text_input(tr!("State, such as charging"), &state)
                .id(of_state(at))
                .on_input_maybe(self.is_free.then_some(write))
                .size(14)
                .padding([9, 12])
                .style(move |_, status| style::input(&palette, status, is_wrong));
            let gone = (count > 1).then_some(Act::DropState(at));
            row![
                stop(of_slot(slot), self.slot(own, slot, &name)),
                container(stop(of_state(at), words)).width(Fill),
                self.cross(of_drop(at), gone)
            ]
            .spacing(6)
            .into()
        });
        let add = tr!("Add a state").to_owned();
        let add = self.extra(ADD_STATE.to_owned(), add, Act::AddState);
        let rows = Column::with_children(rows).spacing(6);
        column![rows, add].spacing(8).into()
    }

    fn grid(&self, own: Own<'a>, slot: Slot) -> Element<'a, Message> {
        let palette = self.palette;
        let pairs = own.pairs();
        let now = match slot {
            Slot::One => own.word(ICON).to_owned(),
            Slot::At(at) => pairs.into_iter().nth(at).unwrap_or_default().1,
        };
        let rows = GRID.chunks(ACROSS).map(|names| {
            let names = names.iter().map(|name| {
                let is_chosen = now == *name;
                let ink = if is_chosen {
                    palette.accent
                } else {
                    palette.text
                };
                let cell = button(center(glyph(name, 18.0, ink)))
                    .width(Fill)
                    .height(CELL)
                    .padding(0)
                    .style(move |_, status| style::segment(&palette, status, is_chosen))
                    .on_press_maybe(self.act(Act::Sign(name)));
                container(stop(of_sign(name), cell)).width(Fill).into()
            });
            Row::with_children(names).spacing(4).into()
        });
        container(Column::with_children(rows).spacing(4))
            .padding(8)
            .width(Fill)
            .style(move |_| style::well(&palette))
            .into()
    }

    fn mouse(&self, own: Own<'a>, room: f32) -> Vec<Element<'a, Message>> {
        let palette = self.palette;
        let shown = MOUSE.into_iter().filter(|role| own.holds(role));
        let shown = shown.filter_map(|role| {
            let field = own.field(role)?;
            let head = row![
                sign(Icon::Mouse, 18.0, palette.accent),
                container(self.caption(own, role)).width(Fill)
            ];
            let line = row![
                container(self.typed(own, role, true)).width(Fill),
                self.cross(of_hold(role, false), Some(Act::Hold(role, false)))
            ];
            let parts = column![head.spacing(8).align_y(Center), line.spacing(4)];
            Some(self.placed(field, parts.spacing(SPACE)))
        });
        let mut parts: Vec<Element<'a, Message>> = shown.collect();
        let rest = MOUSE.into_iter().filter(|role| !own.holds(role));
        let rest = rest.filter_map(|role| {
            let field = own.field(role)?;
            let label = format!("+ {}", field.label);
            let extra = self.extra(of_hold(role, true), label, Act::Hold(role, true));
            Some(container(extra).id(field_id(&field.id)).into())
        });
        let rest = Row::with_children(rest).spacing(8);
        parts.push(rest.wrap().vertical_spacing(8.0).into());
        let help = tr!("Try them on the part in the bar above. It tells you what would run.");
        let high = lines(help, room);
        parts.push(container(note(help, palette.muted)).height(high).into());
        parts
    }
}

impl<'a> Look<'a> {
    fn word_in(&self, input: &'a Input) -> &'a str {
        let form = self.section.form.as_ref();
        form.map_or(input.value.as_str(), |form| form.word(input))
    }

    fn can_send(&self, field: &'a Field) -> bool {
        let empty = Form::default();
        let form = self.section.form.as_ref().unwrap_or(&empty);
        self.is_free && form.can_send(inputs(field))
    }

    fn adding(&self, item: &'a Item, room: f32) -> Element<'a, Message> {
        let count = fitting(room, FORM).min(2);
        let own = wide(room, count);
        let groups = item.groups().flat_map(|group: &'a Group| &group.fields);
        let forms = groups.filter(|field| matches!(field.kind, Kind::Form { .. }));
        let paste = pasted(item).map(|(field, _)| field.id.as_str());
        let mut columns: Vec<Vec<Element<'a, Message>>> = Vec::new();
        columns.resize_with(count, Vec::new);
        for (at, field) in forms.enumerate() {
            let title = text(field.label.as_str()).size(13);
            let head = column![title, line(self.palette)].spacing(8);
            let parts = if paste == Some(field.id.as_str()) {
                self.pasting(field)
            } else {
                self.scratch(field)
            };
            let parts = column![head, parts].spacing(16).width(own);
            columns[at.min(count - 1)].push(self.placed(field, parts));
        }
        beside(columns, GAP)
    }

    fn send(
        &self,
        field: &'a Field,
        label: String,
        can: bool,
        width: Length,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let Kind::Form { buttons, .. } = &field.kind else {
            return space().into();
        };
        let Some(one) = buttons.first() else {
            return space().into();
        };
        let send = press(one, Some(&field.id)).filter(|_| can);
        let label = text(label).size(14).font(fonts::heading());
        let label = label.wrapping(text::Wrapping::None).width(width).center();
        let send = button(label)
            .padding([11, 20])
            .width(width)
            .clip(true)
            .style(move |_, status| style::strong(&palette, status))
            .on_press_maybe(send);
        container(stop(of_button(&field.id, one), send))
            .width(Shrink)
            .into()
    }

    fn scratch(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let mut parts = Column::new().spacing(BETWEEN);
        for input in inputs(field) {
            let id = of_field(&field.id, &format!("input {}", input.id));
            let write = move |words| Message::Type(input.id.clone(), words);
            let hint = input.hint.as_deref().unwrap_or_default();
            let words = text_input(hint, self.word_in(input))
                .id(id.clone())
                .on_input_maybe(self.is_free.then_some(write))
                .on_submit(Message::Send(field.id.clone()))
                .size(14)
                .padding([9, 12])
                .style(move |_, status| style::input(&palette, status, false));
            let label = text(input.label.as_str()).size(14).color(palette.text);
            let help = input.help.as_deref();
            let help = help.map(|help| note(help, palette.muted));
            parts = parts.push(column![label, stop(id, words), help].spacing(SPACE));
        }
        let Kind::Form { buttons, .. } = &field.kind else {
            return parts.into();
        };
        let label = buttons.first().map(|one| one.label.clone());
        let send = self.send(
            field,
            label.unwrap_or_default(),
            self.can_send(field),
            Shrink,
        );
        parts.push(send).into()
    }

    fn pasting(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let Some(input) = inputs(field).iter().find(|one| one.tall) else {
            return space().into();
        };
        let id = of_field(&field.id, &format!("input {}", input.id));
        let is_free = self.is_free;
        let mut words = text_editor(&self.section.bench.paste)
            .id(id.clone())
            .placeholder(input.label.as_str())
            .height(PASTE)
            .size(13)
            .padding(12)
            .style(move |_, status| style::editor(&palette, status));
        if is_free {
            words = words.on_action(|action| Message::Own(Act::Paste(action)));
        }
        let found = found(self.word_in(input));
        let label = match &found {
            Some(Ok(module)) => tr!("Add {}", found_name(module)),
            _ => {
                let Kind::Form { buttons, .. } = &field.kind else {
                    return space().into();
                };
                let label = buttons.first().map(|one| one.label.clone());
                label.unwrap_or_default()
            }
        };
        let can = matches!(found, Some(Ok(_))) && self.can_send(field);
        let send = self.send(field, label, can, SEND.into());
        let shown: Element<'a, Message> = match found {
            None => small(tr!("What the module has is shown here."), &palette).into(),
            Some(Err(words)) => text(words).size(14).color(palette.danger).into(),
            Some(Ok(module)) => self.found(&module),
        };
        let shown = container(shown)
            .width(Fill)
            .height(FOUND)
            .padding([14, 16])
            .clip(true)
            .style(move |_| style::panel(&palette));
        column![stop(id, words), shown, send].spacing(12).into()
    }

    fn found(&self, module: &Module) -> Element<'a, Message> {
        let palette = self.palette;
        let title = tr!("Found {}", found_name(module));
        let title = text(title).size(14).font(fonts::heading());
        let rows = found_rows(module).into_iter().map(|(name, words)| {
            let name = small(name, &palette).width(KEY);
            let words = clipped(text(words).size(13).color(palette.text));
            row![name, words].spacing(14).into()
        });
        let skipped = (!module.skipped.is_empty()).then(|| {
            let words = tr!("Not used here: {}.", module.skipped.join(", "));
            clipped(text(words).size(NOTE).color(palette.warning))
        });
        let rows = Column::with_children(rows).spacing(6);
        column![title.color(palette.text), rows, skipped]
            .spacing(8)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_tell_where_they_end() {
        let all =
            |count: usize| -> Vec<String> { (0..count).map(|at| step_words(at, count)).collect() };
        assert_eq!(all(3), ["<34%", "<67%", "67%+"]);
        assert_eq!(all(2), ["<50%", "50%+"]);
        assert_eq!(all(5)[4], "80%+");
        for count in FEWEST..=MOST {
            for percent in 0..=100_usize {
                let step = Signs::step(count, percent as f32 / 100.0);
                let first = (0..count).find(|at| percent < ((at + 1) * 100).div_ceil(count));
                assert_eq!(step, first.unwrap_or(count - 1), "{percent} of {count}");
            }
        }
    }

    #[test]
    fn every_icon_of_the_grid_is_built_in() {
        for name in GRID {
            assert!(Icon::named(name).is_some(), "{name}");
        }
    }
}
