use super::{Look, Part, Range, joined_name, words};
use crate::app::{Form, Message, press};
use crate::outline::{Role, of_button, of_field};
use crate::own::{
    Act, BATTERY, COPY, EVERY, FEWEST, ICON, LONGEST, MOST, MOUSE, NAME, Own, PLACE, REMOVE, RUN,
    Slot, TEST, TEXT, TIP, WAYS, WHEN, Way, pasted,
};
use crate::parts::{
    ADD_STATE, AGAIN, GRID, LESS, LIVE, MORE, PART, TRY, facts, found, found_name, found_rows,
    icon_words, of_drop, of_hold, of_sign, of_slot, of_state, of_way, percent, printed_title,
    printed_words, room_words, run_words, step_words, test_words, way_words,
};
use zestshell_common::tr;
use zestshell_settings_protocol::{Field, Input, Item, Kind};

impl<'a> Look<'a> {
    fn does(&self, act: Act) -> Option<Message> {
        self.is_free.then_some(Message::Own(act))
    }

    pub fn own(&self, item: &'a Item) -> Vec<Part> {
        let entries = self.page.items.iter().map(|item| self.entry(item));
        let title = self.page.title.as_str();
        let entries = Part::new("items", Role::ListBox, title).holding(entries.collect());
        let mut parts = vec![entries];
        if item.adds {
            parts.extend(self.adding(item));
            return parts;
        }
        let own = Own {
            open: self.open,
            item,
            bench: &self.section.bench,
        };
        parts.push(Part::new("details", Role::Heading, own.name()));
        parts.extend(self.trying(own));
        parts.extend(self.runs(own));
        parts.extend(self.this(own));
        parts.extend(self.icons(own));
        for role in [TEXT, TIP] {
            parts.extend(self.back(own, role));
            parts.extend(self.typed(own, role, true));
        }
        parts.extend(self.room(own));
        parts.extend(self.mouse(own));
        parts
    }

    fn trying(&self, own: Own<'a>) -> Vec<Part> {
        let mut parts = Vec::new();
        if let Some(field) = own.field(PLACE) {
            let Kind::Choice { options, .. } = &field.kind else {
                return parts;
            };
            let label = field.label.as_str();
            let about = self.about(field);
            parts.push(self.options(field, label, options.iter(), about));
        }
        let help = tr!("It tells what a click runs, and runs nothing.");
        let shown = Message::Own(Act::Press(MOUSE[0]));
        parts.push(Part::control(PART, Role::Button, own.name(), Some(shown)).about(help));
        let (printed, end) = printed_words(own);
        let title = printed_title(own);
        let printed = words("own printed", format!("{title}: {printed}"));
        parts.push(printed.about(end));
        let again = own.again().map(|command| Act::Try(command.to_owned()));
        let again = again.and_then(|act| self.does(act));
        parts.push(Part::control(AGAIN, Role::Button, tr!("Run again"), again));
        let facts = facts(own).into_iter().enumerate();
        parts.extend(facts.map(|(at, (name, value, _))| {
            let value = if value.is_empty() { "–" } else { &value };
            words(format!("own fact {at}"), format!("{name}: {value}"))
        }));
        let range = Range {
            field: TEST.to_owned(),
            now: percent(own).into(),
            min: 0.0,
            max: 100.0,
            step: 1.0,
        };
        parts.push(Part {
            is_stop: true,
            is_off: !(self.is_free && own.has_command()),
            range: Some(range),
            ..Part::new(of_field(TEST, "control"), Role::Slider, test_words(own))
        });
        let live = own.bench.test.and_then(|_| self.does(Act::Live));
        parts.push(Part::control(LIVE, Role::Button, tr!("Back to live"), live));
        parts
    }

    fn back(&self, own: Own<'a>, role: &'static str) -> Option<Part> {
        let field = own.field(role).filter(|_| own.can_go_back(role))?;
        let id = of_field(&field.id, "reset");
        let name = tr!("Reset {}", field.label);
        Some(Part::control(
            id,
            Role::Button,
            name,
            self.does(Act::Back(role)),
        ))
    }

    fn typed(&self, own: Own<'a>, role: &str, can: bool) -> Option<Part> {
        let field = own.field(role)?;
        let id = of_field(&field.id, "control");
        let is_free = self.is_free && can;
        Some(Part {
            is_wrong: self.open.is_wrong(field),
            ..Part::input(id, field.label.as_str(), own.word(role), is_free)
                .about(self.about(field))
        })
    }

    fn runs(&self, own: Own<'a>) -> Vec<Part> {
        let mut parts: Vec<Part> = self.back(own, RUN).into_iter().collect();
        parts.extend(self.typed(own, RUN, true));
        let command = own.word(RUN).trim().to_owned();
        let attempt = self.does(Act::Try(command)).filter(|_| own.can_try());
        let attempt = Part::control(TRY, Role::Button, tr!("Try"), attempt);
        parts.push(attempt.about(run_words(own)));
        let can = own.has_command();
        let look = Self {
            is_free: self.is_free && can,
            ..*self
        };
        if let Some(field) = own.field(WHEN)
            && let Kind::Choice { options, .. } = &field.kind
        {
            parts.extend(self.back(own, WHEN));
            let about = self.about(field);
            parts.push(look.options(field, &field.label, options.iter(), about));
        }
        if let Some(field) = own.field(EVERY) {
            parts.extend(self.back(own, EVERY));
            parts.extend(look.of(field).choice(field, self.about(field)));
        }
        parts
    }

    fn this(&self, own: Own<'a>) -> Vec<Part> {
        let mut parts: Vec<Part> = self.back(own, NAME).into_iter().collect();
        parts.extend(self.typed(own, NAME, true));
        if let Some(field) = own.field(BATTERY) {
            let is_on = own.holds(BATTERY);
            parts.extend(self.back(own, BATTERY));
            let switch = self.does(Act::Hold(BATTERY, !is_on));
            let id = of_field(&field.id, "switch");
            parts.push(Part {
                is_on: Some(is_on),
                ..Part::control(id, Role::Switch, field.label.as_str(), switch)
                    .about(self.about(field))
            });
            let name = tr!("Name in the list of batteries");
            let typed = self.typed(own, BATTERY, is_on);
            parts.extend(typed.map(|part| Part {
                name: name.to_owned(),
                ..part
            }));
        }
        for role in [COPY, REMOVE] {
            let field = own.field(role);
            let label = field.map(|field| field.label.as_str()).unwrap_or_default();
            parts.extend(field.map(|field| {
                let run = Message::Run(field.id.clone());
                let id = of_field(&field.id, "control");
                Part::control(id, Role::Button, label, self.is_free.then_some(run))
            }));
        }
        parts
    }

    fn icons(&self, own: Own<'a>) -> Vec<Part> {
        let Some(field) = own.field(ICON) else {
            return Vec::new();
        };
        let mut parts: Vec<Part> = self.back(own, ICON).into_iter().collect();
        let way = own.way();
        let ways = WAYS.map(|one| Part {
            is_on: Some(way == one),
            ..Part::control(
                of_way(one),
                Role::RadioButton,
                way_words(one),
                self.does(Act::Way(one)),
            )
        });
        let label = field.label.as_str();
        let whole = Part::new("own ways", Role::RadioGroup, label);
        parts.push(whole.about(icon_words(own)).holding(ways.into()));
        let slot = |slot: Slot, name: String| Part {
            is_open: Some(own.bench.slot == Some(slot)),
            ..Part::control(
                of_slot(slot),
                Role::Button,
                name,
                self.does(Act::Slot(slot)),
            )
        };
        let pairs = own.pairs();
        let count = pairs.len();
        match way {
            Way::One => {
                parts.push(slot(Slot::One, tr!("Choose an icon").to_owned()));
                parts.extend(self.typed(own, ICON, true));
            }
            Way::Steps => {
                parts.extend(pairs.iter().enumerate().map(|(at, (_, icon))| {
                    slot(Slot::At(at), joined_name(&step_words(at, count), icon))
                }));
                let act = |id: &'static str, name: &'static str, can: bool, act: Act| {
                    let press = self.does(act).filter(|_| can);
                    Part::control(id, Role::Button, name, press)
                };
                parts.push(act(MORE, tr!("Add a step"), count < MOST, Act::More));
                parts.push(act(
                    LESS,
                    tr!("Remove the last step"),
                    count > FEWEST,
                    Act::Less,
                ));
            }
            Way::States => {
                for (at, (state, icon)) in pairs.iter().enumerate() {
                    parts.push(slot(Slot::At(at), joined_name(state, icon)));
                    let is_twin = pairs.iter().filter(|(one, _)| one == state).count() > 1;
                    parts.push(Part {
                        is_wrong: state.is_empty() || is_twin,
                        ..Part::input(of_state(at), tr!("State"), state, self.is_free)
                    });
                    let gone = self.does(Act::DropState(at)).filter(|_| count > 1);
                    let name = tr!("Remove {}", state);
                    parts.push(Part::control(of_drop(at), Role::Button, name, gone));
                }
                let add = self.does(Act::AddState);
                let add = Part::control(ADD_STATE, Role::Button, tr!("Add a state"), add);
                parts.push(add);
            }
        }
        if let Some(slot) = own.bench.slot {
            let now = match slot {
                Slot::One => own.word(ICON),
                Slot::At(at) => pairs.get(at).map_or("", |(_, icon)| icon.as_str()),
            };
            let icons = GRID.map(|name| Part {
                is_on: Some(now == name),
                ..Part::control(
                    of_sign(name),
                    Role::RadioButton,
                    name,
                    self.does(Act::Sign(name)),
                )
            });
            let grid = Part::new("own grid", Role::RadioGroup, tr!("Icons"));
            parts.push(grid.holding(icons.into()));
        }
        parts
    }

    fn room(&self, own: Own<'a>) -> Vec<Part> {
        let Some(field) = own.field(LONGEST) else {
            return Vec::new();
        };
        let mut parts: Vec<Part> = self.back(own, LONGEST).into_iter().collect();
        let look = Self {
            is_free: self.is_free && own.has_command(),
            ..*self
        };
        let keeps = own.holds(LONGEST);
        let ways = [(true, tr!("Keep its place")), (false, tr!("Hide it"))];
        let ways = ways.map(|(is_on, label)| Part {
            is_on: Some(keeps == is_on),
            ..Part::control(
                of_hold(LONGEST, is_on),
                Role::RadioButton,
                label,
                look.does(Act::Hold(LONGEST, is_on)),
            )
        });
        let whole = of_field(&field.id, "whole");
        let whole = Part::new(whole, Role::RadioGroup, field.label.as_str());
        parts.push(whole.about(room_words(own)).holding(ways.into()));
        let typed = look.typed(own, LONGEST, keeps);
        parts.extend(typed.map(|part| Part {
            name: tr!("Room for").to_owned(),
            ..part
        }));
        parts
    }

    fn mouse(&self, own: Own<'a>) -> Vec<Part> {
        let mut parts = Vec::new();
        for role in MOUSE.into_iter().filter(|role| own.holds(role)) {
            let Some(field) = own.field(role) else {
                continue;
            };
            parts.extend(self.back(own, role));
            parts.extend(self.typed(own, role, true));
            let gone = self.does(Act::Hold(role, false));
            let name = tr!("Remove {}", field.label);
            parts.push(Part::control(
                of_hold(role, false),
                Role::Button,
                name,
                gone,
            ));
        }
        for role in MOUSE.into_iter().filter(|role| !own.holds(role)) {
            let label = own.field(role).map(|field| field.label.as_str());
            parts.extend(label.map(|label| {
                let name = tr!("Add {}", label);
                let add = self.does(Act::Hold(role, true));
                Part::control(of_hold(role, true), Role::Button, name, add)
            }));
        }
        parts
    }

    fn adding(&self, item: &'a Item) -> Vec<Part> {
        let empty = Form::default();
        let form = self.section.form.as_ref().unwrap_or(&empty);
        let paste = pasted(item).map(|(field, _)| field.id.as_str());
        let fields = item.groups().flat_map(|group| &group.fields);
        let forms = fields.filter(|field| matches!(field.kind, Kind::Form { .. }));
        let forms = forms.map(|field| {
            let is_paste = paste == Some(field.id.as_str());
            let whole = of_field(&field.id, "whole");
            let whole = Part::new(whole, Role::Group, field.label.as_str());
            whole.holding(self.adding_form(field, form, is_paste))
        });
        forms.collect()
    }

    fn adding_form(&self, field: &Field, form: &Form, is_paste: bool) -> Vec<Part> {
        let Kind::Form {
            inputs, buttons, ..
        } = &field.kind
        else {
            return Vec::new();
        };
        let mut parts: Vec<Part> = Vec::new();
        for input in inputs {
            let own = self.input(field, form, inputs, input);
            parts.extend(own.into_iter().map(|part| {
                let is_tall = input.tall && part.is_text();
                Part {
                    role: if is_tall {
                        Role::MultilineTextInput
                    } else {
                        part.role
                    },
                    ..part
                }
            }));
        }
        let tall = |input: &&Input| input.tall;
        let module = inputs.iter().find(tall).filter(|_| is_paste);
        let module = module.and_then(|input| found(form.word(input)));
        let mut name = None;
        match &module {
            Some(Ok(module)) => {
                name = Some(tr!("Add {}", found_name(module)));
                let rows = found_rows(module).into_iter();
                let rows = rows.map(|(name, words)| format!("{name}: {words}"));
                let skipped = (!module.skipped.is_empty())
                    .then(|| tr!("Not used here: {}.", module.skipped.join(", ")));
                let title = tr!("Found {}", found_name(module));
                let rows: Vec<String> = rows.chain(skipped).collect();
                parts.push(words("own found", title).about(rows.join(". ")));
            }
            Some(Err(problem)) => {
                parts.push(Part::new("own found", Role::Alert, *problem));
            }
            None => {}
        }
        let is_whole = !is_paste || name.is_some();
        parts.extend(buttons.iter().map(|button| {
            let can = is_whole && self.is_free && form.can_send(inputs);
            let press = press(button, Some(&field.id)).filter(|_| can);
            let name = name.clone().unwrap_or_else(|| button.label.clone());
            Part::control(of_button(&field.id, button), Role::Button, name, press)
        }));
        parts
    }
}
