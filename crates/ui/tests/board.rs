use zestshell_ui::{
    Align, Board, Button, Canvas, Colour, Fonts, Length, Node, Size, Told, column, row, scroll,
    slider, space, text, thirds,
};

const INK: Colour = Colour::new(255, 255, 255, 255);
const PAPER: Colour = Colour::new(0, 0, 200, 255);

struct Desk {
    board: Board<u8>,
    fonts: Fonts,
    data: Vec<u8>,
    size: Size,
}

impl Desk {
    fn new(tree: Node<u8>, width: f32, height: f32) -> Self {
        let mut desk = Self {
            board: Board::default(),
            fonts: Fonts::new("sans-serif"),
            data: vec![0; width as usize * height as usize * 4],
            size: Size::new(width, height),
        };
        desk.board.show(tree);
        desk.draw();
        desk
    }

    fn draw(&mut self) {
        let (width, height) = (self.size.width as u32, self.size.height as u32);
        let mut canvas = Canvas::new(&mut self.data, width, height, 1.0).unwrap();
        self.board
            .draw(&mut canvas, self.size, &mut self.fonts, INK);
    }

    fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let at = (y * self.size.width as usize + x) * 4;
        &self.data[at..at + 4]
    }

    fn click(&mut self, x: f32, y: f32) -> Vec<Told<u8>> {
        self.board.point(x, y);
        let mut told = self.board.press(Button::Left);
        told.extend(self.board.release(Button::Left));
        told
    }
}

fn block(width: f32, height: f32) -> Node<u8> {
    space()
        .width(Length::Px(width))
        .height(Length::Px(height))
        .fill(PAPER)
}

#[test]
fn the_middle_stays_in_the_middle_and_the_right_at_the_edge() {
    let desk = Desk::new(
        thirds(block(10.0, 10.0), block(20.0, 10.0), block(30.0, 10.0)),
        200.0,
        10.0,
    );
    for (x, is_filled) in [
        (5, true),
        (15, false),
        (89, false),
        (90, true),
        (109, true),
        (110, false),
        (169, false),
        (170, true),
        (199, true),
    ] {
        assert_eq!(desk.pixel(x, 5)[2] == 200, is_filled, "{x}");
    }
}

#[test]
fn free_room_is_shared_and_gaps_are_kept() {
    let desk = Desk::new(
        row([
            block(10.0, 10.0),
            space().wide(),
            space()
                .width(Length::Fill(2.0))
                .height(Length::Px(10.0))
                .fill(PAPER),
        ])
        .gap(5.0)
        .wide(),
        110.0,
        10.0,
    );
    assert_eq!(desk.pixel(9, 5)[2], 200);
    assert_eq!(desk.pixel(12, 5)[2], 0);
    assert_eq!(desk.pixel(48, 5)[2], 0);
    assert_eq!(desk.pixel(52, 5)[2], 200);
    assert_eq!(desk.pixel(109, 5)[2], 200);
}

#[test]
fn a_click_needs_press_and_release_on_the_same_button() {
    let mut desk = Desk::new(
        row([block(10.0, 10.0).on(1), block(10.0, 10.0).on(2)]),
        20.0,
        10.0,
    );
    assert_eq!(desk.click(5.0, 5.0), [Told::Do(1)]);
    assert_eq!(desk.click(15.0, 5.0), [Told::Do(2)]);
    desk.board.point(5.0, 5.0);
    assert!(desk.board.press(Button::Left).is_empty());
    desk.board.point(15.0, 5.0);
    assert!(desk.board.release(Button::Left).is_empty());
    desk.board.leave();
    assert!(!desk.board.is_on_button());
}

#[test]
fn a_slider_follows_the_pointer_until_it_is_released() {
    let mut desk = Desk::new(slider(0.0, INK, PAPER).on_slide(7).wide(), 114.0, 18.0);
    desk.board.point(57.0, 9.0);
    assert_eq!(desk.board.press(Button::Left), [Told::Slide(7, 0.5)]);
    assert_eq!(desk.board.point(500.0, 90.0), [Told::Slide(7, 1.0)]);
    desk.board.release(Button::Left);
    assert!(desk.board.point(57.0, 9.0).is_empty());
}

#[test]
fn lists_scroll_and_show_the_wanted_row() {
    let list = |wanted: usize| {
        scroll(
            "list",
            column((0..20).map(|at| block(50.0, 10.0).on(at as u8).wanted(at == wanted))),
        )
        .height(Length::Px(50.0))
    };
    let mut desk = Desk::new(list(0), 50.0, 50.0);
    assert_eq!(desk.click(5.0, 45.0), [Told::Do(4)]);
    desk.board.wheel(1.0);
    assert!(desk.board.is_dirty());
    desk.draw();
    assert_eq!(desk.click(5.0, 45.0), [Told::Do(9)]);
    desk.board.show(list(19));
    desk.draw();
    assert_eq!(desk.click(5.0, 45.0), [Told::Do(19)]);
    desk.board.wheel(-100.0);
    desk.draw();
    assert_eq!(desk.click(5.0, 5.0), [Told::Do(0)]);
}

#[test]
fn an_equal_tree_is_not_drawn_again() {
    let mut desk = Desk::new(block(5.0, 5.0), 5.0, 5.0);
    assert!(!desk.board.is_dirty());
    desk.board.show(block(5.0, 5.0));
    assert!(!desk.board.is_dirty());
    desk.board.show(block(4.0, 5.0));
    assert!(desk.board.is_dirty());
}

#[test]
fn long_text_is_cut_to_its_lines() {
    let words = "many words that need a lot of room ".repeat(10);
    let long = |lines| text::<u8>(words.as_str(), 12.0, INK).lines(lines);
    let mut fonts = Fonts::new("sans-serif");
    let mut board = Board::default();
    let mut height = |lines| {
        board.show(long(lines));
        board.size(Size::new(120.0, 900.0), &mut fonts, 1.0)
    };
    let one = height(1);
    assert!(one.width <= 120.0);
    let three = height(3);
    assert_eq!(three.height, one.height * 3.0);
    assert!(height(30).height > three.height);
}

#[test]
fn letters_are_in_the_middle_at_every_scale() {
    let mut fonts = Fonts::new("sans-serif");
    let (wide, high) = (61.0, 30.0);
    for scale in [0.75_f32, 0.85, 1.0, 1.15, 1.25, 1.5, 2.0] {
        for (size, weight) in [(11.0, 400), (13.0, 600), (14.0, 700)] {
            let words = text("H", size, INK).weight(weight).align(Align::Middle);
            let mut board: Board<u8> = Board::default();
            board.show(row([words.wide()]).height(Length::Px(high)));
            let across = (wide * scale).round() as usize;
            let down = (high * scale).round() as usize;
            let mut data = vec![0; across * down * 4];
            let mut canvas = Canvas::new(&mut data, across as u32, down as u32, scale).unwrap();
            board.draw(&mut canvas, Size::new(wide, high), &mut fonts, INK);
            let (mut ink, mut x, mut y) = (0.0, 0.0, 0.0);
            for (at, pixel) in data.chunks(4).enumerate() {
                let own = f32::from(pixel[3]);
                ink += own;
                x += own * ((at % across) as f32 + 0.5);
                y += own * ((at / across) as f32 + 0.5);
            }
            let away = (x / ink - wide * scale / 2.0, y / ink - high * scale / 2.0);
            assert!(
                away.0.abs() < 1.1 && away.1.abs() < 0.8,
                "{scale} {size}: {away:?}"
            );
        }
    }
}
