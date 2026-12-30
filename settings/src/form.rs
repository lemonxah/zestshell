use crate::app::{Form, Message, press};
use crate::outline::{of_button, of_field, of_record, stop};
use crate::page::{Frame, Look, small, with_room};
use crate::signs::sign;
use crate::spread::{Cell, cells};
use crate::style;
use iced::widget::{Column, Row, button, column, container, row, space, text, text_input};
use iced::{Center, Element, Fill, Padding};
use zestshell_common::tr;
use zestshell_settings_protocol::{Button, Field, Input, Kind, Typed};
use zestshell_ui::Icon;

const LABEL: f32 = 124.0;
const SIGN: f32 = 18.0;
const GAP: f32 = 12.0;
const SIDE: f32 = 8.0;
const LINES: f32 = 34.0;

impl<'a> Look<'a> {
    pub fn fact(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let value = self.open.value(field).as_str().unwrap_or_default();
        let shown = if value.is_empty() { "–" } else { value };
        let shown = text(shown)
            .size(14)
            .color(palette.text)
            .wrapping(text::Wrapping::WordOrGlyph);
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let help = help.map(|help| small(help, &palette).size(12));
        let is_copied = self.app.is_copied(&field.id);
        let (label, other) = (tr!("Copy"), tr!("Copied"));
        let (label, other) = if is_copied {
            (other, label)
        } else {
            (label, other)
        };
        let copy = Message::Copy(field.id.clone(), value.to_owned());
        let copy = with_room(label, other, (!value.is_empty()).then_some(copy), palette);
        let copy = stop(of_field(&field.id, "copy"), copy);
        let name = small(field.label.as_str(), &palette);
        if self.frame == Frame::Column {
            let line = row![container(shown).width(Fill), copy];
            let line = line.spacing(GAP).align_y(Center);
            return column![name, line, help].spacing(2).into();
        }
        let line = row![
            name.size(14).width(LABEL),
            column![shown, help].width(Fill),
            copy
        ];
        line.spacing(GAP).align_y(Center).into()
    }

    pub fn form(&self, field: &'a Field) -> Element<'a, Message> {
        let palette = self.palette;
        let Kind::Form {
            sign: icon,
            note,
            on,
            ..
        } = &field.kind
        else {
            return space().into();
        };
        let form = self.section.form_of(&field.id);
        let colour = if *on { palette.success } else { palette.muted };
        let icon = icon.as_deref().and_then(Icon::named);
        let icon = icon.map(|icon| sign(icon, SIGN, colour));
        let help = field.help.as_deref().filter(|help| !help.is_empty());
        let help = help.map(|help| small(help, &palette));
        let label = text(field.label.as_str())
            .size(14)
            .wrapping(text::Wrapping::None);
        let words = column![container(label).width(Fill).clip(true), help].spacing(2);
        let note = note.as_deref().map(|note| small(note, &palette));
        let arrow = if form.is_some() {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        };
        let line = row![
            container(icon).width(SIGN).center_y(SIGN),
            words.width(Fill),
            note,
            sign(arrow, 16.0, palette.muted)
        ];
        let line = button(line.spacing(GAP).align_y(Center))
            .width(Fill)
            .padding([9.0, SIDE])
            .style(move |_, status| style::bare(&palette, status))
            .on_press(Message::Form(field.id.clone()));
        let line = stop(of_field(&field.id, "form"), line);
        let line = (!self.section.is_alone(&field.id)).then_some(line);
        let panel = form.map(|form| self.panel(field, form));
        column![line, panel].into()
    }

    fn panel(&self, field: &'a Field, form: &'a Form) -> Element<'a, Message> {
        let palette = self.palette;
        let Kind::Form {
            inputs,
            buttons,
            about,
            problem,
            ..
        } = &field.kind
        else {
            return space().into();
        };
        let is_typed = |input: &&Input| !matches!(input.kind, Typed::File { .. });
        let shown: Vec<&Input> = inputs.iter().filter(is_typed).collect();
        let is_short =
            matches!(shown.as_slice(), [one] if !matches!(one.kind, Typed::Choice { .. }));
        let room = self.room - 2.0 * SIDE - SIGN - GAP;
        let mut parts = Column::new().spacing(12);
        let mut acts = Some(self.acts(field, form, inputs, buttons));
        for input in shown {
            let is_free = self.is_free && !form.is_sent && form.is_usable(inputs, input);
            let look = if form.is_usable(inputs, input) {
                *self
            } else {
                Self {
                    palette: palette.dim(),
                    ..*self
                }
            };
            let line = look.input(field, form, input, is_free, room);
            let line = row![line, acts.take_if(|_| is_short)]
                .spacing(8)
                .align_y(Center);
            let label = text(input.label.as_str()).size(13).color(look.palette.text);
            let help = input
                .help
                .as_deref()
                .map(|help| small(help, &look.palette).size(12));
            parts = parts.push(column![label, line, help].spacing(5));
        }
        let (words, colour) = match form.problem.as_ref().or(problem.as_ref()) {
            Some(problem) => (Some(problem), palette.danger),
            None => (about.as_ref(), palette.muted),
        };
        let words = words.map(|words| {
            text(words.as_str())
                .size(12.5)
                .line_height(1.3)
                .color(colour)
        });
        let words = words.map(|words| container(words).height(LINES).clip(true));
        let parts = parts.push(acts).push(words);
        container(parts)
            .width(Fill)
            .padding(Padding {
                top: 4.0,
                right: SIDE,
                bottom: 8.0,
                left: SIDE + SIGN + GAP,
            })
            .into()
    }

    fn acts(
        &self,
        field: &'a Field,
        form: &'a Form,
        inputs: &'a [Input],
        buttons: &'a [Button],
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let buttons = buttons.iter().map(|one| {
            let can = !one.sends || form.can_send(inputs);
            let message = press(one, Some(&field.id)).filter(|_| can);
            let other = one.other.as_deref().unwrap_or_default();
            let shown: Element<'a, Message> = if one.sends {
                button(text(one.label.as_str()).size(14))
                    .padding([8, 16])
                    .style(move |_, status| style::strong(&palette, status))
                    .on_press_maybe(message)
                    .into()
            } else {
                with_room(&one.label, other, message, palette)
            };
            stop(of_button(&field.id, one), shown)
        });
        Row::with_children(buttons)
            .spacing(8)
            .align_y(Center)
            .into()
    }

    pub fn record(&self, field: &str, input: Option<&str>, can: bool) -> Element<'a, Message> {
        let (label, other) = if self.app.is_recording(field, input) {
            (tr!("Cancel"), tr!("Record"))
        } else {
            (tr!("Record"), tr!("Cancel"))
        };
        let press = Message::Record(field.to_owned(), input.map(str::to_owned));
        let button = with_room(label, other, can.then_some(press), self.palette);
        stop(of_record(field, input), button)
    }

    fn input(
        &self,
        field: &'a Field,
        form: &'a Form,
        input: &'a Input,
        is_free: bool,
        room: f32,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let id = of_field(&field.id, &format!("input {}", input.id));
        let word = form.word(input);
        if let Typed::Choice { options } = &input.kind {
            let shown = options.iter().map(|option| Cell {
                id: format!("{id} {}", option.value),
                label: &option.label,
                sign: None,
                is_chosen: option.value == word,
                press: is_free.then(|| Message::Type(input.id.clone(), option.value.clone())),
            });
            return cells(shown.collect(), options.len(), room, palette);
        }
        let is_recording = self.app.is_recording(&field.id, Some(&input.id));
        let is_free = is_free && !is_recording;
        let is_secret = input.kind == Typed::Secret;
        let write = move |words| Message::Type(input.id.clone(), words);
        let hint = input.hint.as_deref().unwrap_or_default();
        let (hint, word) = if is_recording {
            (tr!("Press the keys"), "")
        } else {
            (hint, word)
        };
        let line = text_input(hint, word)
            .id(id.clone())
            .on_input_maybe(is_free.then_some(write))
            .on_submit(Message::Send(field.id.clone()))
            .secure(is_secret && !form.is_bare)
            .size(14)
            .padding([9, 12])
            .style(move |_, status| style::input(&palette, status, false));
        let show = is_secret.then(|| {
            let (label, other) = if form.is_bare {
                (tr!("Hide"), tr!("Show"))
            } else {
                (tr!("Show"), tr!("Hide"))
            };
            let show = with_room(label, other, is_free.then_some(Message::Bare), palette);
            stop(of_field(&field.id, "bare"), show)
        });
        let record = input.keys.then(|| {
            let can = is_recording || (self.is_free && !form.is_sent);
            self.record(&field.id, Some(&input.id), can)
        });
        row![container(stop(id, line)).width(Fill), show, record]
            .spacing(8)
            .align_y(Center)
            .into()
    }
}
