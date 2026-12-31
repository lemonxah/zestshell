use crate::dialog::Dialog;
use crate::message::{Message, Panel, Press};
use crate::services::{Order, tray};
use crate::state::{Held, State};
use crate::view::{Place, SESSIONS};
use smithay_client_toolkit::seat::keyboard::Keysym;
use zestshell_ui::{Board, Button, Told};

const STEP: f32 = 0.05;

#[derive(Debug, PartialEq)]
pub enum Answer {
    Do(Vec<Told<Message>>),
    Moved,
    Own(Keysym),
    Leave,
}

fn walk(key: Keysym, held: Held) -> Option<isize> {
    match key {
        Keysym::Tab if held.shift => Some(-1),
        Keysym::Tab => Some(1),
        Keysym::ISO_Left_Tab => Some(-1),
        _ => None,
    }
}

fn is_enter(key: Keysym) -> bool {
    matches!(key, Keysym::Return | Keysym::KP_Enter)
}

fn is_press(key: Keysym) -> bool {
    is_enter(key) || matches!(key, Keysym::space | Keysym::KP_Space)
}

fn is_menu(key: Keysym, held: Held) -> bool {
    key == Keysym::Menu || key == Keysym::F10 && held.shift
}

fn moved(board: &mut Board<Message>, by: isize) -> Answer {
    board.step(by);
    Answer::Moved
}

fn end(board: &mut Board<Message>, by: isize) -> Answer {
    board.unfocus();
    moved(board, by)
}

fn bar(board: &mut Board<Message>, key: Keysym, held: Held, is_upright: bool) -> Answer {
    let (back, on, up, down) = if is_upright {
        (Keysym::Up, Keysym::Down, Keysym::Right, Keysym::Left)
    } else {
        (Keysym::Left, Keysym::Right, Keysym::Up, Keysym::Down)
    };
    match key {
        Keysym::Escape => Answer::Leave,
        Keysym::Home => end(board, 1),
        Keysym::End => end(board, -1),
        _ if key == back => moved(board, -1),
        _ if key == on => moved(board, 1),
        _ if key == up || key == down => Answer::Do(board.roll(key == up)),
        _ if is_press(key) => Answer::Do(board.push(Button::Left)),
        _ if is_menu(key, held) => Answer::Do(board.push(Button::Right)),
        _ => walk(key, held).map_or(Answer::Moved, |by| moved(board, by)),
    }
}

fn controls(
    state: &State,
    board: &mut Board<Message>,
    panel: Panel,
    key: Keysym,
    held: Held,
) -> Answer {
    if let Some(by) = walk(key, held) {
        return moved(board, by);
    }
    let types = state.password.is_some();
    let has_months = panel == Panel::Calendar;
    let parent = (panel == Panel::Menu)
        .then(|| state.menu_path.split_last())
        .flatten();
    match key {
        Keysym::Down if !types => moved(board, 1),
        Keysym::Up if !types => moved(board, -1),
        Keysym::Left | Keysym::Right if board.is_on_slider() => {
            let by = if key == Keysym::Left { -STEP } else { STEP };
            Answer::Do(board.nudge(by))
        }
        Keysym::Left if parent.is_some() => {
            let path = parent.map(|(_, before)| before.to_vec());
            let message = Message::SubMenu(path.unwrap_or_default());
            Answer::Do(vec![Told::Do(message)])
        }
        Keysym::Right if panel == Panel::Menu => match board.focused() {
            Some(Message::SubMenu(path)) if path.len() > state.menu_path.len() => {
                Answer::Do(board.push(Button::Left))
            }
            _ => Answer::Moved,
        },
        Keysym::Left if !types && !has_months => moved(board, -1),
        Keysym::Right if !types && !has_months => moved(board, 1),
        _ if is_press(key) && board.has_focus() => Answer::Do(board.push(Button::Left)),
        _ if is_menu(key, held) => Answer::Do(board.push(Button::Right)),
        _ => {
            if types {
                board.unfocus();
            }
            Answer::Own(key)
        }
    }
}

fn papers(state: &State, board: &mut Board<Message>, key: Keysym, held: Held) -> Answer {
    if let Some(by) = walk(key, held) {
        if !board.has_focus() {
            let group = state.papers.as_ref().map_or(0, |papers| papers.group);
            board.focus_on(&Message::PaperGroup(group));
        }
        board.step(by);
        return match board.focused() {
            Some(Message::PaperGroup(_)) => Answer::Do(board.push(Button::Left)),
            _ => Answer::Moved,
        };
    }
    let is_on_group = matches!(board.focused(), None | Some(Message::PaperGroup(_)));
    if is_press(key) && !is_on_group {
        return Answer::Do(board.push(Button::Left));
    }
    let is_modifier = key.is_modifier_key();
    if !is_modifier {
        board.unfocus();
    }
    Answer::Own(key)
}

pub fn press(
    state: &State,
    board: &mut Board<Message>,
    place: &Place,
    key: Keysym,
    held: Held,
) -> Answer {
    let space_is_enter = |key: Keysym| {
        if is_press(key) { Keysym::Return } else { key }
    };
    match place {
        Place::Bar(_) => bar(board, key, held, state.config.bar.place.is_upright()),
        Place::Dialog(Dialog::Confirm, _) => Answer::Own(space_is_enter(key)),
        Place::Dialog(Dialog::Pairing, _) if !state.links.is_typed() => {
            Answer::Own(space_is_enter(key))
        }
        Place::Popup(Panel::Power, ..) => Answer::Own(space_is_enter(key)),
        Place::Popup(Panel::Papers, ..) if key != Keysym::Escape => papers(state, board, key, held),
        Place::Popup(
            panel @ (Panel::Control
            | Panel::Calendar
            | Panel::Notes
            | Panel::System
            | Panel::Media
            | Panel::Menu
            | Panel::Tiling
            | Panel::Mixer),
            ..,
        ) if key != Keysym::Escape => controls(state, board, *panel, key, held),
        _ => Answer::Own(key),
    }
}

pub fn goes_away(message: &Message) -> bool {
    matches!(
        message,
        Message::Start(_)
            | Message::StartApp(_)
            | Message::Press(_, Press::Click | Press::Right | Press::Middle)
            | Message::Capture(_)
            | Message::Workspace(_)
            | Message::Window(_)
            | Message::Session(_)
            | Message::Order(Order::Tray(
                tray::Order::Click(..) | tray::Order::MiddleClick(..)
            ))
    )
}

pub fn choose(state: &mut State, message: &Message) {
    match message {
        Message::Row(at) => {
            if let Some(launcher) = &mut state.launcher {
                launcher.choose(*at);
            }
        }
        Message::Paper(at) => {
            if let Some(papers) = &mut state.papers {
                papers.choose(*at);
                papers.load_pictures();
            }
        }
        Message::Session(session) => {
            let at = SESSIONS.iter().position(|(known, ..)| known == session);
            state.power = at.unwrap_or(state.power);
        }
        Message::Decide(is_yes) => {
            if let Some(confirm) = &mut state.confirm {
                confirm.is_yes = *is_yes;
            }
        }
        _ => {}
    }
}

pub fn has_own_focus(place: &Place) -> bool {
    match place {
        Place::Popup(panel, ..) => panel.is_modal(),
        Place::Bar(_) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Section;
    use crate::services::{notes, sound};
    use crate::view::build;
    use crate::view::names::full;

    struct Desk {
        state: State,
        board: Board<Message>,
        place: Place,
    }

    impl Desk {
        fn new(place: Place, state: State) -> Self {
            let mut board = Board::default();
            board.show(build(&state, &place));
            Self {
                state,
                board,
                place,
            }
        }

        fn popup(panel: Panel) -> Self {
            Self::new(Place::Popup(panel, "A".into(), None, 1), full(""))
        }

        fn held(&mut self, key: Keysym, held: Held) -> Answer {
            press(&self.state, &mut self.board, &self.place, key, held)
        }

        fn press(&mut self, key: Keysym) -> Answer {
            self.held(key, Held::default())
        }

        fn show(&mut self) {
            self.board.show(build(&self.state, &self.place));
        }
    }

    fn told(message: Message) -> Answer {
        Answer::Do(vec![Told::Do(message)])
    }

    #[test]
    fn every_control_of_a_popup_is_reached_with_tab() {
        for panel in [
            Panel::Control,
            Panel::Calendar,
            Panel::Notes,
            Panel::Media,
            Panel::Menu,
            Panel::Tiling,
            Panel::Mixer,
        ] {
            let mut desk = Desk::popup(panel);
            let mut seen = Vec::new();
            for _ in 0..200 {
                assert_eq!(desk.press(Keysym::Tab), Answer::Moved);
                seen.push(desk.board.focused().cloned().unwrap());
            }
            let first = seen[0].clone();
            let round = seen[1..].iter().position(|it| *it == first).unwrap() + 1;
            assert!(round >= 3, "{panel:?}: {round}");
            assert_eq!(seen[..round], seen[round..round * 2]);
            desk.board.unfocus();
            let back = Held {
                shift: true,
                ..Held::default()
            };
            desk.held(Keysym::Tab, back);
            assert_eq!(desk.board.focused(), Some(&seen[round - 1]));
        }
    }

    #[test]
    fn enter_and_space_press_and_the_menu_key_presses_right() {
        let mut desk = Desk::popup(Panel::Notes);
        let open = Message::OpenNote(1);
        assert!(desk.board.focus_on(&open));
        assert_eq!(desk.press(Keysym::Return), told(open.clone()));
        assert_eq!(desk.press(Keysym::space), told(open));
        let close = told(Message::CloseNote(1, notes::Reason::Dismissed));
        assert_eq!(desk.press(Keysym::Menu), close);
        let shift = Held {
            shift: true,
            ..Held::default()
        };
        assert_eq!(desk.held(Keysym::F10, shift), close);
        assert_eq!(desk.press(Keysym::Escape), Answer::Own(Keysym::Escape));
    }

    #[test]
    fn arrows_change_a_slider_and_move_everywhere_else() {
        let mut desk = Desk::popup(Panel::Control);
        assert!(desk.board.focus_on(&Message::OutputVolume));
        let Answer::Do(up) = desk.press(Keysym::Right) else {
            panic!("the slider does not move");
        };
        assert_eq!(up, [Told::Slide(Message::OutputVolume, 0.45)]);
        assert_eq!(desk.board.focused(), Some(&Message::OutputVolume));
        assert_eq!(desk.press(Keysym::Up), Answer::Moved);
        assert_eq!(desk.board.focused(), Some(&Message::OutputMute));
        assert_eq!(desk.press(Keysym::Right), Answer::Moved);
        assert_eq!(desk.board.focused(), Some(&Message::OutputVolume));
    }

    #[test]
    fn a_volume_of_the_mixer_goes_up_to_150_in_steps_of_5() {
        let mut desk = Desk::popup(Panel::Mixer);
        let app = sound::Thing::new(sound::Kind::Player, 0);
        let slider = Message::Volume(app);
        assert!(desk.board.focus_on(&slider));
        for (volume, key, wanted) in [
            (0.5, Keysym::Right, 0.55),
            (0.97, Keysym::Right, 1.02),
            (1.48, Keysym::Right, 1.5),
            (0.03, Keysym::Left, 0.0),
        ] {
            desk.state.sound.apps[0].volume = volume;
            desk.show();
            let Answer::Do(told) = desk.press(key) else {
                panic!("the slider does not move");
            };
            let [Told::Slide(message, part)] = told.as_slice() else {
                panic!("{told:?}");
            };
            assert_eq!(*message, slider);
            desk.state.slide(message, *part);
            assert_eq!(desk.state.sound.apps[0].volume, wanted);
        }
    }

    #[test]
    fn a_list_of_the_mixer_is_opened_and_chosen_with_the_keyboard() {
        let mut desk = Desk::popup(Panel::Mixer);
        let app = sound::Thing::new(sound::Kind::Player, 0);
        let fold = Message::MixerFold(crate::mixer::Fold::Choice(app));
        assert!(desk.board.focus_on(&fold));
        assert_eq!(desk.press(Keysym::Return), told(fold.clone()));
        desk.state.handle(fold.clone(), None, None);
        desk.show();
        assert_eq!(desk.board.focused(), Some(&fold));
        let target = |index| {
            let output = sound::Thing::new(sound::Kind::Output, index);
            Message::Order(Order::Sound(sound::Order::Move(app, output)))
        };
        for index in [0, 1] {
            assert_eq!(desk.press(Keysym::Down), Answer::Moved);
            assert_eq!(desk.board.focused(), Some(&target(index)));
        }
        assert_eq!(desk.press(Keysym::space), told(target(1)));
        desk.state.handle(target(1), None, None);
        desk.show();
        assert_eq!(desk.board.focused(), Some(&target(1)));
        let device = desk.state.sound.apps[0].device;
        assert_eq!(device, Some(sound::Thing::new(sound::Kind::Output, 1)));
    }

    #[test]
    fn the_focus_stays_on_what_was_pressed() {
        let mut desk = Desk::popup(Panel::Control);
        let more = Message::Expand(Section::Wifi);
        assert!(desk.board.focus_on(&more));
        assert_eq!(desk.press(Keysym::Return), told(more.clone()));
        desk.state.section = Some(Section::Wifi);
        desk.show();
        assert_eq!(desk.board.focused(), Some(&more));
        desk.state.notes.is_quiet = true;
        let mute = |is_on| {
            let app = sound::Thing::new(sound::Kind::Player, 0);
            let order = sound::Order::Mute(app, is_on);
            Message::Order(Order::Sound(order))
        };
        desk.state.section = Some(Section::Apps);
        desk.show();
        assert!(desk.board.focus_on(&mute(true)));
        desk.state.sound.apps[0].is_muted = true;
        desk.show();
        assert_eq!(desk.board.focused(), Some(&mute(false)));
    }

    #[test]
    fn a_password_is_typed_and_not_pressed() {
        let mut desk = Desk::popup(Panel::Control);
        desk.state.password = Some(("Cafe".into(), String::new()));
        desk.show();
        for key in [Keysym::a, Keysym::space, Keysym::Return, Keysym::BackSpace] {
            assert_eq!(desk.press(key), Answer::Own(key));
        }
        assert_eq!(desk.press(Keysym::Tab), Answer::Moved);
        assert!(matches!(desk.press(Keysym::Return), Answer::Do(_)));
        assert_eq!(desk.press(Keysym::a), Answer::Own(Keysym::a));
        assert_eq!(desk.press(Keysym::Return), Answer::Own(Keysym::Return));
    }

    #[test]
    fn a_calendar_turns_its_months_and_reaches_its_timers() {
        let mut desk = Desk::popup(Panel::Calendar);
        assert_eq!(desk.press(Keysym::Left), Answer::Own(Keysym::Left));
        assert!(desk.board.focus_on(&Message::AddTimer(300)));
        assert_eq!(desk.press(Keysym::Return), told(Message::AddTimer(300)));
        assert_eq!(desk.press(Keysym::Home), Answer::Own(Keysym::Home));
    }

    #[test]
    fn a_menu_opens_and_leaves_its_menus_with_arrows() {
        let mut desk = Desk::popup(Panel::Menu);
        assert_eq!(desk.press(Keysym::Right), Answer::Moved);
        assert_eq!(desk.press(Keysym::Up), Answer::Moved);
        assert_eq!(desk.press(Keysym::Right), told(Message::SubMenu(vec![4])));
        desk.state.menu_path = vec![4];
        desk.show();
        assert_eq!(desk.press(Keysym::Left), told(Message::SubMenu(vec![])));
        assert!(desk.board.focus_on(&Message::SubMenu(vec![])));
        assert_eq!(desk.press(Keysym::Right), Answer::Moved);
    }

    #[test]
    fn tab_walks_over_the_groups_of_wallpapers_and_then_the_rest() {
        let mut desk = Desk::popup(Panel::Papers);
        let mut walk = |key| (desk.press(key), desk.board.focused().cloned().unwrap());
        let group = Message::PaperGroup(2);
        assert_eq!(walk(Keysym::Tab), (told(group.clone()), group.clone()));
        let all = Message::PaperMonitor(None);
        assert_eq!(walk(Keysym::Tab), (Answer::Moved, all.clone()));
        assert_eq!(walk(Keysym::Return), (told(all.clone()), all.clone()));
        assert_eq!(walk(Keysym::ISO_Left_Tab), (told(group.clone()), group));
        for key in [Keysym::Return, Keysym::space, Keysym::Down] {
            assert_eq!(desk.press(key), Answer::Own(key));
        }
        assert!(!desk.board.has_focus());
    }

    #[test]
    fn panels_with_their_own_keys_keep_them() {
        for panel in [Panel::Launcher, Panel::Power] {
            let mut desk = Desk::popup(panel);
            for key in [Keysym::Tab, Keysym::Down, Keysym::Return, Keysym::a] {
                assert_eq!(desk.press(key), Answer::Own(key));
            }
        }
        let mut power = Desk::popup(Panel::Power);
        assert_eq!(power.press(Keysym::space), Answer::Own(Keysym::Return));
        let mut launcher = Desk::popup(Panel::Launcher);
        assert_eq!(launcher.press(Keysym::space), Answer::Own(Keysym::space));
    }

    #[test]
    fn the_bar_is_walked_with_arrows() {
        for (place, on, back, up) in [
            ("top", Keysym::Right, Keysym::Left, Keysym::Up),
            ("left", Keysym::Down, Keysym::Up, Keysym::Right),
        ] {
            let state = full(&format!("[bar]\nplace = \"{place}\"\n"));
            let mut desk = Desk::new(Place::Bar("A".into()), state);
            desk.press(Keysym::Home);
            let launcher = Message::Toggle(Panel::Launcher);
            assert_eq!(desk.board.focused(), Some(&launcher));
            assert_eq!(desk.press(on), Answer::Moved);
            assert_eq!(desk.board.focused(), Some(&Message::Workspace(1)));
            let before = told(Message::NextWorkspace("A".into(), -1));
            assert_eq!(desk.press(up), before);
            assert_eq!(desk.press(back), Answer::Moved);
            assert_eq!(desk.press(Keysym::Return), told(launcher));
            desk.press(Keysym::End);
            let last = Message::Toggle(Panel::Notes);
            assert_eq!(desk.board.focused(), Some(&last));
            assert_eq!(desk.press(Keysym::Escape), Answer::Leave);
        }
    }

    #[test]
    fn a_reader_chooses_where_a_panel_has_its_own_keys() {
        let mut state = full("");
        choose(&mut state, &Message::Row(1));
        assert_eq!(state.launcher.as_ref().unwrap().chosen, 1);
        choose(&mut state, &Message::Paper(1));
        assert_eq!(state.papers.as_ref().unwrap().chosen, 1);
        choose(
            &mut state,
            &Message::Session(crate::message::Session::Restart),
        );
        assert_eq!(SESSIONS[state.power].2, "Restart");
    }
}
