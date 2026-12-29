use crate::dialog::Dialog;
use crate::services::join::{Inner, Join, Method, Security, Trust};
use crate::services::network::Outcome;
use crate::services::pairing::{Answer, Ask, DIGITS, LONGEST_PIN, Pairing};
use crate::services::{Order, bluetooth, network, secrets};
use crate::state::{Held, edit, edit_secret};
use smithay_client_toolkit::seat::keyboard::Keysym;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Name,
    Security,
    Method,
    Inner,
    User,
    Password,
    Anonymous,
    Domain,
    Trust,
    Authority,
    Certificate,
    Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    To(Spot),
    Field(usize),
    Security(Security),
    Method(Method),
    Inner(Inner),
    Trust(Trust),
}

#[derive(Debug, Clone)]
pub struct Form {
    pub join: Join,
    pub at: Spot,
    pub is_waiting: bool,
    pub problem: Option<String>,
}

fn beside<T: Copy + PartialEq>(all: &[T], now: T, step: isize) -> T {
    let at = all.iter().position(|one| *one == now).unwrap_or(0);
    let count = all.len().cast_signed();
    let next = (at.cast_signed() + step).rem_euclid(count);
    all[next.cast_unsigned()]
}

impl Form {
    pub fn new(name: Option<String>) -> Self {
        let is_hidden = name.is_none();
        Self {
            join: Join {
                name: name.unwrap_or_default(),
                is_hidden,
                security: if is_hidden {
                    Security::Personal
                } else {
                    Security::Enterprise
                },
                ..Join::default()
            },
            at: if is_hidden { Spot::Name } else { Spot::User },
            is_waiting: false,
            problem: None,
        }
    }

    pub fn with(mut self, security: Security) -> Self {
        self.join.security = security;
        self.at = self.spots().first().copied().unwrap_or(Spot::Name);
        self
    }

    pub fn spots(&self) -> Vec<Spot> {
        let join = &self.join;
        let mut spots = Vec::new();
        if join.is_hidden {
            spots.extend([Spot::Name, Spot::Security]);
        }
        match join.security {
            Security::Open => {}
            Security::Personal => spots.push(Spot::Password),
            Security::Enterprise => {
                let is_tls = join.method == Method::Tls;
                spots.push(Spot::Method);
                match join.method {
                    Method::Peap => {}
                    Method::Ttls => spots.push(Spot::Inner),
                    Method::Tls => spots.push(Spot::Domain),
                }
                spots.extend([Spot::User, Spot::Password]);
                spots.extend(if is_tls {
                    [Spot::Certificate, Spot::Key]
                } else {
                    [Spot::Anonymous, Spot::Domain]
                });
                spots.push(Spot::Trust);
                if join.trust == Trust::File {
                    spots.push(Spot::Authority);
                }
            }
        }
        if join.trust == Trust::Anyone {
            spots.retain(|spot| *spot != Spot::Domain);
        }
        spots
    }

    pub fn text(&self, spot: Spot) -> &str {
        let join = &self.join;
        match spot {
            Spot::Name => &join.name,
            Spot::User => &join.user,
            Spot::Anonymous => &join.anonymous,
            Spot::Domain => &join.domain,
            Spot::Authority => &join.authority,
            Spot::Certificate => &join.certificate,
            Spot::Key => &join.key,
            _ => "",
        }
    }

    fn line(&mut self) -> Option<&mut String> {
        let join = &mut self.join;
        Some(match self.at {
            Spot::Name => &mut join.name,
            Spot::User => &mut join.user,
            Spot::Anonymous => &mut join.anonymous,
            Spot::Domain => &mut join.domain,
            Spot::Authority => &mut join.authority,
            Spot::Certificate => &mut join.certificate,
            Spot::Key => &mut join.key,
            _ => return None,
        })
    }

    fn take(&mut self, step: Step) {
        if self.is_waiting {
            return;
        }
        self.problem = None;
        let join = &mut self.join;
        self.at = match step {
            Step::To(spot) => spot,
            Step::Field(_) => return,
            Step::Security(security) => {
                join.security = security;
                Spot::Security
            }
            Step::Method(method) => {
                join.method = method;
                if method != Method::Ttls {
                    join.inner = Inner::Mschapv2;
                }
                Spot::Method
            }
            Step::Inner(inner) => {
                join.inner = inner;
                Spot::Inner
            }
            Step::Trust(trust) => {
                join.trust = trust;
                Spot::Trust
            }
        };
    }

    fn turn(&mut self, by: isize) {
        let join = &self.join;
        let step = match self.at {
            Spot::Security => {
                let all = [Security::Open, Security::Personal, Security::Enterprise];
                Step::Security(beside(&all, join.security, by))
            }
            Spot::Method => {
                let all = [Method::Peap, Method::Ttls, Method::Tls];
                Step::Method(beside(&all, join.method, by))
            }
            Spot::Inner => {
                let all = [Inner::Mschapv2, Inner::Pap];
                Step::Inner(beside(&all, join.inner, by))
            }
            Spot::Trust => {
                let all = [Trust::System, Trust::File, Trust::Anyone];
                Step::Trust(beside(&all, join.trust, by))
            }
            _ => return,
        };
        self.take(step);
    }

    fn accept(&mut self) -> Option<Order> {
        if self.is_waiting {
            return None;
        }
        self.problem = self.join.missing().map(str::to_owned);
        if self.problem.is_some() {
            return None;
        }
        self.is_waiting = true;
        let join = Box::new(self.join.clone());
        Some(Order::Network(network::Order::Join(join)))
    }

    fn key(&mut self, key: Keysym, text: Option<&str>, held: Held) {
        if self.is_waiting {
            return;
        }
        match key {
            Keysym::Tab | Keysym::ISO_Left_Tab | Keysym::Up | Keysym::Down => {
                let goes_back = matches!(key, Keysym::ISO_Left_Tab | Keysym::Up);
                let is_back = goes_back || key == Keysym::Tab && held.shift;
                self.at = beside(&self.spots(), self.at, if is_back { -1 } else { 1 });
            }
            Keysym::Left => self.turn(-1),
            Keysym::Right => self.turn(1),
            _ if self.at == Spot::Password => {
                edit_secret(&mut self.join.password, key, text, held);
                self.problem = None;
            }
            _ => {
                if self.line().is_some_and(|line| edit(line, key, text, held)) {
                    self.problem = None;
                }
            }
        }
    }
}

fn empty(asked: &secrets::Asked) -> Option<usize> {
    asked.fields.iter().position(|field| field.value.is_empty())
}

#[derive(Default)]
pub struct Links {
    pub form: Option<Form>,
    pub asked: Option<secrets::Asked>,
    pub field: usize,
    pub pairing: Option<Pairing>,
    pub code: String,
    pub is_yes: bool,
    refused: Option<String>,
}

impl Links {
    pub fn is_typed(&self) -> bool {
        let pairing = self.pairing.as_ref();
        pairing.is_some_and(|pairing| pairing.ask.is_typed())
    }

    pub fn dialog(&self) -> Option<Dialog> {
        let pairing = self.pairing.as_ref().map(|_| Dialog::Pairing);
        pairing
            .or(self.asked.as_ref().map(|_| Dialog::Secrets))
            .or(self.form.as_ref().map(|_| Dialog::Join))
    }

    pub fn hear_pairing(&mut self, pairing: Option<Pairing>) {
        let id = |pairing: &Option<Pairing>| pairing.as_ref().map(|pairing| pairing.id);
        if id(&pairing) != id(&self.pairing) {
            self.code.clear();
            self.is_yes = pairing.as_ref().is_some_and(|pairing| pairing.is_own);
        }
        self.pairing = pairing;
    }

    pub fn hear_secrets(&mut self, asked: Option<secrets::Asked>) -> Option<Order> {
        let is_for_form = |asked: &secrets::Asked| {
            let form = self.form.as_ref();
            !asked.is_vpn
                && form.is_some_and(|form| form.is_waiting && form.join.name == asked.name)
        };
        if let Some(asked) = asked.as_ref().filter(|asked| is_for_form(asked)) {
            return Some(Order::Secrets(secrets::Order::Cancel(asked.id)));
        }
        self.field = asked.as_ref().and_then(empty).unwrap_or(0);
        self.asked = asked;
        None
    }

    pub fn hear_outcome(&mut self, outcome: Outcome) -> Option<String> {
        let is_refused = self.refused.take_if(|name| *name == outcome.name).is_some();
        let is_form = |form: &Form| form.is_waiting && form.join.name == outcome.name;
        if let Some(form) = self.form.as_mut().filter(|form| is_form(form)) {
            form.is_waiting = false;
            form.problem = outcome.problem;
            if form.problem.is_none() {
                self.form = None;
            }
            return None;
        }
        let problem = outcome.problem.filter(|_| !is_refused)?;
        Some(format!("{}: {problem}", outcome.name))
    }

    pub fn take(&mut self, step: Step) {
        match (step, &mut self.form) {
            (Step::Field(at), _) => self.field = at,
            (step, Some(form)) => form.take(step),
            _ => {}
        }
    }

    fn answer(&mut self, answer: Answer) -> Option<Order> {
        let pairing = self.pairing.take()?;
        let order = bluetooth::Order::Answer(pairing.id, answer);
        Some(Order::Bluetooth(order))
    }

    pub fn decide(&mut self, is_yes: bool) -> Option<Order> {
        if let Some(pairing) = &self.pairing {
            let answer = match &pairing.ask {
                _ if !is_yes => Answer::No,
                ask if ask.is_shown() => return None,
                ask if ask.is_typed() && self.code.is_empty() => return None,
                ask if ask.is_typed() => Answer::Code(std::mem::take(&mut self.code)),
                _ => Answer::Yes,
            };
            return self.answer(answer);
        }
        if let Some(at) = self.asked.as_ref().filter(|_| is_yes).and_then(empty) {
            self.field = at;
            return None;
        }
        if let Some(asked) = self.asked.take() {
            let order = if is_yes {
                secrets::Order::Answer(asked.id, asked.fields)
            } else {
                self.refused = Some(asked.name);
                secrets::Order::Cancel(asked.id)
            };
            return Some(Order::Secrets(order));
        }
        if is_yes {
            return self.form.as_mut()?.accept();
        }
        let form = self.form.take()?;
        form.is_waiting
            .then_some(Order::Network(network::Order::GiveUp))
    }

    pub fn key(&mut self, key: Keysym, text: Option<&str>, held: Held) -> Option<Order> {
        match key {
            Keysym::Escape => return self.decide(false),
            Keysym::Return | Keysym::KP_Enter => {
                let asks = |pairing: &Pairing| !pairing.ask.is_shown() && !pairing.ask.is_typed();
                let is_yes = !self.pairing.as_ref().is_some_and(asks) || self.is_yes;
                return self.decide(is_yes);
            }
            _ => {}
        }
        if let Some(pairing) = &self.pairing {
            match (&pairing.ask, key) {
                (Ask::Pin, _) => {
                    edit(&mut self.code, key, text, held);
                    let letters = self.code.chars().filter(|letter| !letter.is_whitespace());
                    self.code = letters.take(LONGEST_PIN).collect();
                }
                (Ask::Passkey, _) => {
                    edit(&mut self.code, key, text, held);
                    let digits = self.code.chars().filter(char::is_ascii_digit);
                    self.code = digits.take(DIGITS).collect();
                }
                (_, Keysym::Left) => self.is_yes = false,
                (_, Keysym::Right) => self.is_yes = true,
                (_, Keysym::Tab | Keysym::ISO_Left_Tab) => self.is_yes = !self.is_yes,
                _ => {}
            }
            return None;
        }
        if let Some(asked) = &mut self.asked {
            let count = asked.fields.len();
            match key {
                Keysym::ISO_Left_Tab | Keysym::Up => self.field = (self.field + count - 1) % count,
                Keysym::Tab if held.shift => self.field = (self.field + count - 1) % count,
                Keysym::Tab | Keysym::Down => self.field = (self.field + 1) % count,
                _ => {
                    if let Some(field) = asked.fields.get_mut(self.field) {
                        edit_secret(&mut field.value, key, text, held);
                    }
                }
            }
            return None;
        }
        self.form.as_mut()?.key(key, text, held);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Held = Held {
        ctrl: false,
        shift: false,
        alt: false,
    };

    impl Links {
        fn write(&mut self, text: &str) {
            for letter in text.chars() {
                let key = Keysym::from_char(letter);
                assert_eq!(self.key(key, Some(&letter.to_string()), NONE), None);
            }
        }

        fn press(&mut self, key: Keysym) -> Option<Order> {
            self.key(key, None, NONE)
        }

        fn at(&self) -> Spot {
            self.form.as_ref().unwrap().at
        }
    }

    fn hidden() -> Links {
        Links {
            form: Some(Form::new(None)),
            ..Links::default()
        }
    }

    fn pairing(id: u32, ask: Ask, is_own: bool) -> Option<Pairing> {
        Some(Pairing {
            id,
            device: "/a".into(),
            name: "Keyboard".into(),
            ask,
            is_own,
        })
    }

    fn answered(order: Option<Order>) -> Option<(u32, Answer)> {
        match order? {
            Order::Bluetooth(bluetooth::Order::Answer(id, answer)) => Some((id, answer)),
            other => panic!("{other:?}"),
        }
    }

    fn wifi(id: u32) -> secrets::Asked {
        let field = secrets::Field {
            key: "psk".into(),
            ..secrets::Field::default()
        };
        secrets::Asked {
            id,
            name: "Cellar".into(),
            fields: vec![field],
            ..secrets::Asked::default()
        }
    }

    fn outcome(problem: Option<&str>) -> Outcome {
        Outcome {
            name: "Cellar".into(),
            problem: problem.map(str::to_owned),
        }
    }

    #[test]
    fn a_hidden_network_is_joined_with_the_keyboard() {
        let mut links = hidden();
        links.write("Cellar");
        assert_eq!(links.press(Keysym::Return), None);
        assert!(links.form.as_ref().unwrap().problem.is_some());
        links.press(Keysym::Tab);
        assert_eq!(links.at(), Spot::Security);
        links.press(Keysym::Tab);
        links.write("orange 1");
        assert!(links.form.as_ref().unwrap().problem.is_none());
        let Some(Order::Network(network::Order::Join(join))) = links.press(Keysym::Return) else {
            panic!("nothing was ordered");
        };
        assert_eq!(
            (join.name.as_str(), join.password.text()),
            ("Cellar", "orange 1")
        );
        assert!(join.is_hidden);
        links.write("x");
        assert_eq!(links.press(Keysym::Return), None);
        let order = links.hear_secrets(Some(wifi(4)));
        assert_eq!(order, Some(Order::Secrets(secrets::Order::Cancel(4))));
        assert_eq!(links.dialog(), Some(Dialog::Join));
        assert_eq!(links.hear_outcome(outcome(Some("The password"))), None);
        let form = links.form.as_ref().unwrap();
        assert_eq!(form.problem.as_deref(), Some("The password"));
        assert_eq!(form.join.password.text(), "orange 1");
        assert!(links.press(Keysym::Return).is_some());
        assert_eq!(links.hear_outcome(outcome(None)), None);
        assert_eq!(links.dialog(), None);
    }

    #[test]
    fn a_form_that_waits_gives_up_when_it_is_closed() {
        let mut links = hidden();
        assert_eq!(links.press(Keysym::Escape), None);
        assert_eq!(links.dialog(), None);
        let mut links = hidden();
        links.write("Cellar");
        links.take(Step::Security(Security::Open));
        assert!(links.press(Keysym::Return).is_some());
        let order = links.press(Keysym::Escape);
        assert_eq!(order, Some(Order::Network(network::Order::GiveUp)));
    }

    #[test]
    fn tab_visits_the_fields_that_are_shown() {
        let mut links = Links {
            form: Some(Form::new(Some("Office".into()))),
            ..Links::default()
        };
        assert_eq!(links.at(), Spot::User);
        let shift = Held {
            shift: true,
            ..NONE
        };
        links.key(Keysym::ISO_Left_Tab, None, shift);
        assert_eq!(links.at(), Spot::Method);
        links.key(Keysym::Tab, None, shift);
        assert_eq!(links.at(), Spot::Trust);
        links.press(Keysym::Right);
        links.press(Keysym::Tab);
        assert_eq!(links.at(), Spot::Authority);
        links.press(Keysym::Tab);
        assert_eq!(links.at(), Spot::Method);
        links.press(Keysym::Right);
        links.press(Keysym::Tab);
        assert_eq!(links.at(), Spot::Inner);
        links.press(Keysym::Right);
        assert_eq!(links.form.as_ref().unwrap().join.inner, Inner::Pap);
        links.take(Step::Method(Method::Peap));
        assert_eq!(links.form.as_ref().unwrap().join.inner, Inner::Mschapv2);
        links.take(Step::Method(Method::Tls));
        links.take(Step::Trust(Trust::Anyone));
        let spots = links.form.as_ref().unwrap().spots();
        assert!(spots.contains(&Spot::Certificate) && !spots.contains(&Spot::Domain));
    }

    #[test]
    fn a_password_dialog_that_is_dismissed_says_nothing_more() {
        let mut links = Links::default();
        assert_eq!(links.hear_secrets(Some(wifi(1))), None);
        assert_eq!(links.dialog(), Some(Dialog::Secrets));
        assert_eq!(links.press(Keysym::Return), None);
        links.write("orange 1");
        let Some(Order::Secrets(secrets::Order::Answer(1, fields))) = links.press(Keysym::Return)
        else {
            panic!("nothing was answered");
        };
        assert_eq!(fields[0].value.text(), "orange 1");
        assert_eq!(links.dialog(), None);
        links.hear_secrets(Some(wifi(2)));
        let order = links.press(Keysym::Escape);
        assert_eq!(order, Some(Order::Secrets(secrets::Order::Cancel(2))));
        assert_eq!(links.hear_outcome(outcome(Some("No password"))), None);
        let told = links.hear_outcome(outcome(Some("No password")));
        assert_eq!(told.as_deref(), Some("Cellar: No password"));
    }

    #[test]
    fn codes_are_typed_within_their_limits() {
        let mut links = Links::default();
        links.hear_pairing(pairing(1, Ask::Passkey, true));
        assert_eq!(links.press(Keysym::Return), None);
        links.write("01a2 3456789");
        let code = Answer::Code("012345".into());
        assert_eq!(answered(links.press(Keysym::Return)), Some((1, code)));
        links.hear_pairing(pairing(2, Ask::Pin, true));
        assert!(links.code.is_empty());
        links.write("ab 12");
        links.press(Keysym::BackSpace);
        let code = Answer::Code("ab1".into());
        assert_eq!(answered(links.press(Keysym::Return)), Some((2, code)));
    }

    #[test]
    fn a_pairing_of_the_other_side_is_refused_by_default() {
        let mut links = Links::default();
        links.hear_pairing(pairing(1, Ask::Same(7), true));
        assert_eq!(
            answered(links.press(Keysym::Return)),
            Some((1, Answer::Yes))
        );
        links.hear_pairing(pairing(2, Ask::Same(7), false));
        assert_eq!(answered(links.press(Keysym::Return)), Some((2, Answer::No)));
        links.hear_pairing(pairing(3, Ask::Pair, false));
        links.press(Keysym::Tab);
        assert_eq!(
            answered(links.press(Keysym::Return)),
            Some((3, Answer::Yes))
        );
    }

    #[test]
    fn a_shown_code_stays_until_it_is_cancelled_or_over() {
        let mut links = Links::default();
        for typed in 0..=6 {
            links.hear_pairing(pairing(1, Ask::ShownPasskey(42, typed), true));
            assert_eq!(links.press(Keysym::Return), None);
            assert_eq!(links.dialog(), Some(Dialog::Pairing));
        }
        assert_eq!(answered(links.press(Keysym::Escape)), Some((1, Answer::No)));
        links.hear_pairing(pairing(2, Ask::ShownPin("1234".into()), true));
        links.hear_pairing(None);
        assert_eq!(links.dialog(), None);
    }
}
