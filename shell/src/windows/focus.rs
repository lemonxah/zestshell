use super::{Shell, Window};
use crate::keys::{self, Answer};
use crate::message::Message;
use crate::view::{self, Place};
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::seat::keyboard::KeyEvent;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::KeyboardInteractivity;
use zestshell_ui::Told;

#[derive(Default)]
pub(super) struct Keys {
    on: Option<WlSurface>,
    bar: Option<String>,
    given: Option<String>,
    popup: Option<u32>,
    returns: bool,
    starts: bool,
}

impl Shell {
    pub(super) fn enter_keys(&mut self, surface: &WlSurface) {
        self.keys.on = Some(surface.clone());
        self.is_stale = true;
    }

    pub(super) fn leave_keys(&mut self, surface: &WlSurface) {
        self.keys.on.take_if(|on| on == surface);
        self.is_stale = true;
    }

    pub(super) fn bar_has_keys(&self) -> bool {
        self.keys.bar.is_some() && self.state.dialog().is_none()
    }

    pub(super) fn with_keys(&self) -> Option<usize> {
        self.at_surface(self.keys.on.as_ref()?)
    }

    pub(super) fn key(&mut self, event: &KeyEvent, is_repeat: bool) {
        if self.key_capture(event) {
            return;
        }
        let Some(at) = self.with_keys() else {
            return self.own_key(event, event.keysym);
        };
        let Window { board, place, .. } = &mut self.windows[at];
        let is_bar = matches!(place, Place::Bar(_));
        if is_bar && self.keys.bar.is_none() {
            return;
        }
        match keys::press(&self.state, board, place, event.keysym, self.held) {
            Answer::Do(told) => {
                let is_press = |told: &Told<Message>| matches!(told, Told::Do(_));
                if !is_repeat || !told.iter().any(is_press) {
                    self.press(at, told);
                }
            }
            Answer::Moved => self.is_stale = true,
            Answer::Own(key) => self.own_key(event, key),
            Answer::Leave => self.leave_bar(),
        }
    }

    fn own_key(&mut self, event: &KeyEvent, key: super::Keysym) {
        let had_popup = self.state.popup.is_some();
        self.state.key(key, event.utf8.as_deref(), self.held);
        self.keys.returns = had_popup && key == super::Keysym::Escape;
        self.after_message();
    }

    fn press(&mut self, at: usize, told: Vec<Told<Message>>) {
        let message = told.iter().find_map(|told| match told {
            Told::Do(message) => Some(message.clone()),
            _ => None,
        });
        self.perform(at, told);
        match message {
            Some(Message::SubMenu(path)) => {
                let window = &mut self.windows[at];
                window.board.show(view::build(&self.state, &window.place));
                window.board.unfocus();
                window.board.step(if path.is_empty() { 1 } else { 2 });
            }
            Some(Message::AskPassword(_)) => self.windows[at].board.unfocus(),
            Some(message) if keys::goes_away(&message) && self.state.popup.is_none() => {
                self.leave_bar();
            }
            _ => {}
        }
    }

    pub(super) fn focus_bar(&mut self) -> Result<String, String> {
        if self.keys.bar.is_some() && self.state.popup.is_none() {
            self.leave_bar();
            return Ok(String::new());
        }
        if self.state.dialog().is_some() {
            return Err("a question is open".into());
        }
        let focused = self.state.desktop.focused().map(|it| it.name.clone());
        let bars = || {
            let bar = |window: &Window| match &window.place {
                Place::Bar(name) => Some(name.clone()),
                _ => None,
            };
            self.windows.iter().filter_map(bar)
        };
        let name = bars()
            .find(|name| Some(name) == focused.as_ref())
            .or_else(|| bars().next())
            .ok_or("there is no bar")?;
        self.state.close();
        self.hide_tip();
        self.use_bar(name);
        Ok(String::new())
    }

    fn use_bar(&mut self, name: String) {
        if let Some(window) = self.bar_of(&name)
            && !window.board.has_focus()
        {
            window.board.step(1);
        }
        self.keys.popup = None;
        self.keys.bar = Some(name);
        self.is_stale = true;
    }

    fn bar_of(&mut self, monitor: &str) -> Option<&mut Window> {
        let is_it =
            |window: &&mut Window| matches!(&window.place, Place::Bar(name) if name == monitor);
        self.windows.iter_mut().find(is_it)
    }

    pub(super) fn leave_bar(&mut self) {
        if let Some(name) = self.keys.bar.take() {
            if let Some(window) = self.bar_of(&name) {
                window.board.unfocus();
            }
            self.is_stale = true;
        }
    }

    pub(super) fn share_keys(&mut self) {
        let popup = self.state.popup.as_ref().map(|popup| popup.id);
        let returns = std::mem::take(&mut self.keys.returns);
        let before = std::mem::replace(&mut self.keys.popup, popup);
        if before.is_some() && popup.is_none() && !returns {
            self.leave_bar();
        }
        self.keys.starts =
            popup.is_some() && self.keys.bar.is_some() && (self.keys.starts || before != popup);
        if self.keys.starts {
            self.start_popup();
        }
        if self.keys.bar.is_none() && self.keys.given.is_none() {
            return;
        }
        let is_free = popup.is_none() && self.state.dialog().is_none();
        let wanted = self.keys.bar.clone().filter(|_| is_free);
        if self.keys.given != wanted {
            let old = std::mem::replace(&mut self.keys.given, wanted.clone());
            self.give(old, KeyboardInteractivity::None);
            self.give(wanted, KeyboardInteractivity::Exclusive);
        }
    }

    fn give(&mut self, bar: Option<String>, keys: KeyboardInteractivity) {
        let Some(name) = bar else {
            return;
        };
        match self.bar_of(&name) {
            Some(window) => {
                window.layer.set_keyboard_interactivity(keys);
                window.layer.commit();
            }
            None => self.leave_bar(),
        }
    }

    fn start_popup(&mut self) {
        let popups = self.windows.iter_mut();
        let popup = popups.filter(|window| matches!(window.place, Place::Popup(..)));
        for window in popup {
            let is_ready = keys::has_own_focus(&window.place) || window.board.has_focus();
            self.keys.starts = !is_ready && !window.board.step(1);
        }
    }

    pub(super) fn choose(&mut self, at: usize, message: &Message) {
        let window = &mut self.windows[at];
        if keys::has_own_focus(&window.place) {
            window.board.unfocus();
            keys::choose(&mut self.state, message);
        } else if let Place::Bar(name) = &window.place
            && self.state.popup.is_none()
            && self.state.dialog().is_none()
        {
            let name = name.clone();
            self.use_bar(name);
        }
    }

    pub(super) fn forget_bars(&mut self) {
        self.keys.given = None;
        self.keys.bar = None;
    }
}
