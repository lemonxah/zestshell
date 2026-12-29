use accesskit::{Action, ActionData, ActionRequest, Node as Known, NodeId, Toggled, TreeId};
use accesskit::{TreeInfo, TreeUpdate};
use accesskit_consumer::Tree;
use zestshell_ui::{
    Align, Board, Button, Canvas, Colour, Fonts, Frame, Icon, Length, Live, Node, Outline, Role,
    Size, Told, column, icon, row, scroll, slider, space, text, thirds,
};

const INK: Colour = Colour::new(200, 200, 200, 255);
const RIM: Colour = Colour::new(255, 0, 0, 255);
const SIZE: Size = Size::new(200.0, 100.0);

struct Desk {
    board: Board<u8>,
    fonts: Fonts,
}

fn frame(name: &str) -> Frame<'_> {
    Frame {
        name,
        title: "Panel",
        role: Role::Dialog,
        at: (300.0, 40.0),
        size: SIZE,
        scale: 1.0,
    }
}

impl Desk {
    fn new(tree: Node<u8>) -> Self {
        let mut board = Board::default();
        board.rim(RIM, Colour::NONE);
        board.show(tree);
        Self {
            board,
            fonts: Fonts::new("sans-serif"),
        }
    }

    fn outline(&mut self) -> Outline {
        self.board.outline(&frame("panel"), &mut self.fonts)
    }

    fn nodes(&mut self) -> Vec<Known> {
        let nodes = self.outline().nodes.into_iter().skip(1);
        nodes.map(|(_, node)| node).collect()
    }

    fn only(&mut self) -> Known {
        let mut nodes = self.nodes();
        assert_eq!(nodes.len(), 1, "{nodes:?}");
        nodes.remove(0)
    }

    fn named(&mut self, name: &str) -> NodeId {
        let nodes = self.outline().nodes;
        let found = nodes.iter().find(|(_, node)| node.label() == Some(name));
        found
            .unwrap_or_else(|| panic!("{name} is not in {nodes:?}"))
            .0
    }

    fn ask(&mut self, name: &str, action: Action, data: Option<ActionData>) -> Vec<Told<u8>> {
        let target_node = self.named(name);
        let request = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data,
        };
        assert_eq!(self.board.ask("other", &request), None);
        self.board.ask("panel", &request).unwrap()
    }

    fn draw(&mut self) -> Vec<u8> {
        let mut data = vec![0; 200 * 100 * 4];
        let mut canvas = Canvas::new(&mut data, 200, 100, 1.0).unwrap();
        self.board.draw(&mut canvas, SIZE, &mut self.fonts, INK);
        data
    }

    fn rim(&mut self) -> Option<(usize, usize)> {
        let data = self.draw();
        let red = |pixel: &[u8]| pixel[0] == 255 && pixel[1] == 0;
        let at = data.as_chunks::<4>().0.iter().position(|it| red(it))?;
        Some((at % 200, at / 200))
    }
}

fn block(height: f32) -> Node<u8> {
    space().width(Length::Px(50.0)).height(Length::Px(height))
}

fn sign() -> Node<u8> {
    icon(Icon::Sun, 16.0, INK)
}

#[test]
fn a_button_is_called_after_its_texts() {
    let tree = row([sign(), text("Wi-Fi", 13.0, INK), text("Home", 11.0, INK)])
        .on(1)
        .tip("Wi-Fi, strength 80 %");
    let node = Desk::new(tree).only();
    assert_eq!(node.role(), Role::Button);
    assert_eq!(node.label(), Some("Wi-Fi, Home"));
    assert_eq!(node.description(), Some("Wi-Fi, strength 80 %"));
    assert!(node.supports_action(Action::Click));
    assert!(node.supports_action(Action::Focus));
    assert!(!node.supports_action(Action::ShowContextMenu));
}

#[test]
fn a_tip_is_the_name_when_there_is_no_text() {
    let node = Desk::new(sign().on(1).tip("Settings")).only();
    assert_eq!(node.label(), Some("Settings"));
    assert_eq!(node.description(), None);
    let node = Desk::new(sign().on(1).tip("All is quiet").name("Notifications")).only();
    assert_eq!(node.label(), Some("Notifications"));
    assert_eq!(node.description(), Some("All is quiet"));
}

#[test]
fn texts_are_read_and_pictures_without_a_name_are_not() {
    let tree = column([
        text("Today", 13.0, INK),
        text(" ", 13.0, INK),
        sign(),
        sign().name("Rain"),
        sign().tip("Battery 80 %"),
    ]);
    let nodes = Desk::new(tree).nodes();
    let known: Vec<_> = nodes
        .iter()
        .map(|node| (node.role(), node.value().or(node.label()).unwrap()))
        .collect();
    assert_eq!(
        known,
        [
            (Role::Label, "Today"),
            (Role::Image, "Rain"),
            (Role::Label, "Battery 80 %"),
        ]
    );
}

#[test]
fn a_slider_has_a_value_and_can_be_set() {
    let mut desk = Desk::new(slider(0.42, INK, INK).on_slide(7).name("Volume"));
    let node = desk.only();
    assert_eq!(node.role(), Role::Slider);
    assert_eq!(node.numeric_value(), Some(42.0));
    assert_eq!(node.min_numeric_value(), Some(0.0));
    assert_eq!(node.max_numeric_value(), Some(100.0));
    let mut set = |action, value: Option<f64>| {
        let told = desk.ask("Volume", action, value.map(ActionData::NumericValue));
        let [Told::Slide(7, part)] = told[..] else {
            panic!("{told:?}");
        };
        (part * 100.0).round()
    };
    assert_eq!(set(Action::SetValue, Some(80.0)), 80.0);
    assert_eq!(set(Action::SetValue, Some(900.0)), 100.0);
    assert_eq!(set(Action::Increment, None), 47.0);
    assert_eq!(set(Action::Decrement, None), 37.0);
    let broken = desk.ask(
        "Volume",
        Action::SetValue,
        Some(ActionData::NumericValue(f64::NAN)),
    );
    assert_eq!(broken, []);
}

#[test]
fn states_are_told() {
    let tree = column([
        sign().on(1).name("Mute").toggled(true),
        sign().on(2).name("Apps").role(Role::Tab).chosen(true),
        sign().on(3).name("Networks").opened(false),
        sign().name("Next").role(Role::Button),
    ]);
    let mut desk = Desk::new(tree);
    let nodes = desk.nodes();
    assert_eq!(nodes[0].toggled(), Some(Toggled::True));
    assert_eq!(nodes[1].is_selected(), Some(true));
    assert_eq!(nodes[2].is_expanded(), Some(false));
    assert_eq!(nodes[2].toggled(), Some(Toggled::False));
    assert!(nodes[3].is_disabled() && !nodes[0].is_disabled());
    assert_eq!(desk.ask("Networks", Action::Expand, None), [Told::Do(3)]);
    assert_eq!(desk.ask("Networks", Action::Collapse, None), []);
}

#[test]
fn a_field_tells_its_text_and_the_place_of_the_cursor() {
    let field = row([text("né|", 13.0, INK)])
        .role(Role::SearchInput)
        .name("Search")
        .value("né")
        .focused(true);
    let outline = Desk::new(field).outline();
    let [_, (field, node), (run, text)] = &outline.nodes[..] else {
        panic!("{:?}", outline.nodes);
    };
    assert_eq!(node.label(), Some("Search"));
    assert_eq!(node.value(), Some("né"));
    assert_eq!(node.text_selection().unwrap().focus.node, *run);
    assert_eq!(node.text_selection().unwrap().focus.character_index, 2);
    assert_eq!(text.character_lengths(), [1, 2]);
    assert_eq!(outline.focus, Some(*field));
}

#[test]
fn a_reader_presses_what_the_mouse_presses() {
    let mut desk = Desk::new(row([
        text("One", 13.0, INK).on(1).on_right(2),
        text("Two", 13.0, INK).on(3),
    ]));
    assert_eq!(desk.ask("One", Action::Click, None), [Told::Do(1)]);
    let menu = desk.ask("One", Action::ShowContextMenu, None);
    assert_eq!(menu, [Told::Do(2)]);
    assert_eq!(desk.ask("Two", Action::Click, None), [Told::Do(3)]);
    assert_eq!(desk.ask("Two", Action::ShowContextMenu, None), []);
}

#[test]
fn a_reader_moves_the_focus() {
    let mut desk = Desk::new(row([
        sign().on(1).name("One"),
        sign().on(2).name("Two"),
        sign().on(3).name("Three").passed(),
    ]));
    assert_eq!(desk.ask("Two", Action::Focus, None), [Told::Focus(2)]);
    assert_eq!(desk.board.focused(), Some(&2));
    let two = desk.named("Two");
    assert_eq!(desk.outline().focus, Some(two));
    assert_eq!(desk.ask("Three", Action::Focus, None), [Told::Focus(3)]);
    assert_eq!(desk.board.focused(), Some(&2));
}

#[test]
fn bounds_are_those_on_the_screen() {
    let tree = row([block(20.0).on(1).name("One"), block(30.0).on(2).name("Two")]).gap(10.0);
    let mut desk = Desk::new(tree.place(Align::Start, Align::Start));
    let outline = desk.outline();
    let (id, window) = &outline.nodes[0];
    assert_eq!(*id, outline.id);
    assert_eq!(window.children().len(), 2);
    let at = window.transform().unwrap().as_coeffs();
    assert_eq!(at[4..], [300.0, 40.0]);
    let two = outline.nodes[2].1.bounds().unwrap();
    assert_eq!((two.x0, two.x1), (60.0, 110.0));
    assert_eq!(two.y1 - two.y0, 30.0);
}

#[test]
fn controls_in_a_control_stay_on_their_own() {
    let toast = row([
        text("Mail", 13.0, INK),
        text("Two new", 13.0, INK),
        text("Open", 13.0, INK).on(2),
    ])
    .on(1)
    .role(Role::Alert)
    .live(Live::Assertive);
    let outline = Desk::new(toast).outline();
    let [_, (_, toast), (open, button)] = &outline.nodes[..] else {
        panic!("{:?}", outline.nodes);
    };
    assert_eq!(toast.label(), Some("Mail, Two new"));
    assert_eq!(toast.live(), Some(Live::Assertive));
    assert_eq!(toast.children(), [*open]);
    assert_eq!(button.label(), Some("Open"));
    assert_eq!(button.live(), Some(Live::Off));
}

#[test]
fn rows_out_of_sight_are_known_too_and_can_be_reached() {
    let rows = (0..10).map(|at| block(30.0).on(at).name(format!("Row {at}")));
    let mut desk = Desk::new(scroll("rows", column(rows)));
    assert_eq!(desk.nodes().len(), 10);
    desk.draw();
    assert_eq!(desk.board.place_of(&8), None);
    desk.ask("Row 8", Action::ScrollIntoView, None);
    desk.draw();
    let place = desk.board.place_of(&8).unwrap();
    assert!(place.y >= 0.0 && place.y + place.height <= 100.0);
    assert!(!desk.board.has_focus());
}

#[test]
fn the_same_thing_keeps_its_id_while_others_come_and_go() {
    let list = |ids: &[u8]| {
        let rows = ids.iter().map(|id| {
            let name = format!("Note {id}");
            block(10.0).on(*id).name(name.clone()).key(name)
        });
        column(rows)
    };
    let mut desk = Desk::new(list(&[1, 2]));
    let before = desk.named("Note 1");
    desk.board.show(list(&[3, 1]));
    assert_eq!(desk.named("Note 1"), before);
    desk.board.show(list(&[1, 1]));
    let ids: Vec<NodeId> = desk.outline().nodes.iter().map(|(id, _)| *id).collect();
    assert!(ids[1] != ids[2]);
}

#[test]
fn a_reader_accepts_the_tree() {
    let tree = thirds(
        sign().on(1).name("Start"),
        scroll(
            "list",
            column([
                text("One", 13.0, INK).key("a"),
                text("Two", 13.0, INK).key("a"),
            ]),
        ),
        row([sign().on(2).name("End").focused(true)]).name("Right"),
    );
    let outline = Desk::new(tree).outline();
    let focus = outline.focus.unwrap();
    let update = TreeUpdate {
        nodes: outline.nodes,
        tree: Some(TreeInfo::new(outline.id)),
        tree_id: TreeId::ROOT,
        focus,
    };
    let tree = Tree::new(update, true);
    let focused = tree.state().focus().unwrap();
    assert_eq!(focused.label().as_deref(), Some("End"));
}

#[test]
fn the_keyboard_walks_over_all_controls() {
    let mut desk = Desk::new(thirds(
        sign().on(1),
        column([sign(), sign().on(2).on_right(9), sign().on(8).passed()]),
        slider(0.5, INK, INK).on_slide(3),
    ));
    let mut walk = |by: isize| {
        assert!(desk.board.step(by));
        desk.board.focused().copied()
    };
    assert_eq!(
        [walk(1), walk(1), walk(1), walk(1)].map(Option::unwrap),
        [1, 2, 3, 1]
    );
    assert_eq!([walk(-1), walk(-1)].map(Option::unwrap), [3, 2]);
    assert_eq!(desk.board.push(Button::Left), [Told::Do(2)]);
    assert_eq!(desk.board.push(Button::Right), [Told::Do(9)]);
    assert_eq!(desk.board.nudge(0.05), []);
    desk.board.step(1);
    assert!(desk.board.is_on_slider());
    assert_eq!(desk.board.nudge(0.05), [Told::Slide(3, 0.55)]);
    desk.board.unfocus();
    assert_eq!(desk.board.push(Button::Left), []);
    desk.board.step(-1);
    assert_eq!(desk.board.focused(), Some(&3));
    assert!(!Desk::new(sign()).board.step(1));
}

#[test]
fn the_wheel_of_a_row_works_for_the_control_in_it() {
    let mut desk = Desk::new(row([sign().on(1), sign().on(2)]).on_wheel(5, 6));
    assert_eq!(desk.board.roll(true), []);
    desk.board.step(1);
    assert_eq!(desk.board.roll(true), [Told::Do(5)]);
    assert_eq!(desk.board.roll(false), [Told::Do(6)]);
}

#[test]
fn the_focus_stays_with_its_control() {
    let list = |messages: &[u8]| column(messages.iter().map(|it| block(10.0).on(*it)));
    let mut desk = Desk::new(list(&[1, 2, 3]));
    assert!(desk.board.focus_on(&2));
    desk.board.show(list(&[7, 1, 2, 3]));
    assert_eq!(desk.board.focused(), Some(&2));
    desk.board.show(list(&[7, 1, 4, 3]));
    assert_eq!(desk.board.focused(), Some(&4));
    desk.board.show(list(&[7]));
    assert_eq!(desk.board.focused(), Some(&7));
    desk.board.show(list(&[]));
    assert!(!desk.board.has_focus());
}

#[test]
fn a_ring_is_drawn_on_top_and_nothing_moves() {
    let rows = |count: u8| column((0..count).map(|at| block(30.0).on(at)));
    let mut desk = Desk::new(rows(3));
    assert_eq!(desk.rim(), None);
    let places = |desk: &Desk| [0, 1, 2].map(|at| desk.board.place_of(&at).unwrap());
    let before = places(&desk);
    desk.board.focus_on(&1);
    let (_, top) = desk.rim().unwrap();
    assert_eq!(top, 30);
    assert_eq!(places(&desk), before);
    desk.board.press(Button::Left);
    assert_eq!(desk.rim(), None);
}

#[test]
fn a_focused_row_scrolls_into_view_with_its_ring() {
    let rows = (0..10).map(|at| block(30.0).on(at));
    let mut desk = Desk::new(scroll("rows", column([column(rows)])));
    desk.draw();
    desk.board.step(-1);
    let (_, top) = desk.rim().unwrap();
    assert_eq!(top, 70);
    desk.board.step(1);
    assert_eq!(desk.rim().unwrap().1, 0);
}
