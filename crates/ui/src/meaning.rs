use crate::node::{Actions, Node, What};
use accesskit::{Live, Role};

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Meaning {
    pub name: Option<String>,
    pub about: Option<String>,
    pub value: Option<String>,
    pub key: Option<String>,
    pub role: Option<Role>,
    pub live: Option<Live>,
    pub is_on: Option<bool>,
    pub is_chosen: Option<bool>,
    pub is_open: Option<bool>,
    pub has_focus: bool,
    pub is_passed: bool,
    pub most: Option<f32>,
}

impl<M> Node<M> {
    fn means(mut self, change: impl FnOnce(&mut Meaning)) -> Self {
        change(self.meaning.get_or_insert_default());
        self
    }

    pub fn name(self, name: impl Into<String>) -> Self {
        self.means(|meaning| meaning.name = Some(name.into()))
    }

    pub fn about(self, words: impl Into<String>) -> Self {
        self.means(|meaning| meaning.about = Some(words.into()))
    }

    pub fn value(self, value: impl Into<String>) -> Self {
        self.means(|meaning| meaning.value = Some(value.into()))
    }

    pub fn key(self, key: impl Into<String>) -> Self {
        self.means(|meaning| meaning.key = Some(key.into()))
    }

    pub fn role(self, role: Role) -> Self {
        self.means(|meaning| meaning.role = Some(role))
    }

    pub fn live(self, live: Live) -> Self {
        self.means(|meaning| meaning.live = Some(live))
    }

    pub fn toggled(self, is_on: bool) -> Self {
        self.means(|meaning| meaning.is_on = Some(is_on))
    }

    pub fn chosen(self, is_chosen: bool) -> Self {
        self.means(|meaning| meaning.is_chosen = Some(is_chosen))
    }

    pub fn opened(self, is_open: bool) -> Self {
        self.means(|meaning| meaning.is_open = Some(is_open))
    }

    pub fn focused(self, has_focus: bool) -> Self {
        self.means(|meaning| meaning.has_focus = has_focus)
    }

    pub fn up_to(self, most: f32) -> Self {
        self.means(|meaning| meaning.most = Some(most))
    }

    pub fn passed(self) -> Self {
        self.means(|meaning| meaning.is_passed = true)
    }

    pub(crate) fn meant<'a, T>(&'a self, pick: impl FnOnce(&'a Meaning) -> Option<T>) -> Option<T> {
        self.meaning.as_deref().and_then(pick)
    }

    pub(crate) fn does(&self) -> bool {
        let Actions {
            left, right, slide, ..
        } = &self.actions;
        left.is_some() || right.is_some() || slide.is_some()
    }

    pub(crate) fn part(&self) -> Option<f32> {
        match &self.what {
            What::Slider { part, .. } | What::Ring { part, .. } => Some(*part),
            _ => None,
        }
    }

    pub(crate) fn most_part(&self) -> f32 {
        self.meant(|meaning| meaning.most).unwrap_or(1.0)
    }

    pub(crate) fn is_stop(&self) -> bool {
        let is_passed = self.meaning.as_ref().is_some_and(|it| it.is_passed);
        self.does() && !is_passed
    }

    pub(crate) fn sense(&self) -> Option<Role> {
        if let Some(role) = self.meant(|meaning| meaning.role) {
            return Some(role);
        }
        let has_name = self.meant(|meaning| meaning.name.as_ref()).is_some();
        match &self.what {
            _ if self.actions.slide.is_some() => Some(Role::Slider),
            _ if self.does() => Some(Role::Button),
            What::Scroll(..) => has_name.then_some(Role::ScrollView),
            What::Text(text) => (!text.text.trim().is_empty()).then_some(Role::Label),
            _ if self.actions.tip.is_some() => Some(Role::Label),
            What::Icon(..) | What::Picture(..) if has_name => Some(Role::Image),
            What::Slider { .. } | What::Ring { .. } if has_name => Some(Role::Meter),
            _ if has_name => Some(Role::Group),
            _ => None,
        }
    }

    fn collect(&self, words: &mut Vec<String>) {
        if let Some(name) = self.meant(|meaning| meaning.name.clone()) {
            words.push(name);
        } else if let What::Text(text) = &self.what {
            let text = text.text.trim();
            words.extend((!text.is_empty()).then(|| text.to_owned()));
        } else {
            self.words_inside(words);
        }
    }

    fn words_inside(&self, words: &mut Vec<String>) {
        let others = self.children().iter();
        others
            .filter(|child| !child.does() && child.meant(|meaning| meaning.role).is_none())
            .for_each(|child| child.collect(words));
    }

    pub(crate) fn called(&self) -> Option<String> {
        if let Some(name) = self.meant(|meaning| meaning.name.clone()) {
            return Some(name);
        }
        let mut words = Vec::new();
        if !self.sense().is_some_and(holds_others) {
            self.collect(&mut words);
        }
        if words.is_empty() {
            self.actions.tip.clone()
        } else {
            Some(words.join(", "))
        }
    }

    pub(crate) fn described(&self) -> Option<String> {
        let name = self.called();
        let about = self.meant(|meaning| meaning.about.clone());
        let tip = self.actions.tip.clone();
        let lines: Vec<String> = [about, tip]
            .into_iter()
            .flatten()
            .filter(|line| !line.is_empty() && name.as_ref() != Some(line))
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

pub(crate) fn holds_others(role: Role) -> bool {
    matches!(
        role,
        Role::AlertDialog
            | Role::Dialog
            | Role::Grid
            | Role::Group
            | Role::List
            | Role::ListBox
            | Role::Menu
            | Role::Pane
            | Role::RadioGroup
            | Role::ScrollView
            | Role::TabList
            | Role::Toolbar
    )
}
