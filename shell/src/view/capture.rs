use super::{BODY, SMALL};
use crate::capture::Goal;
use crate::capture::marks::{COLOURS, Tool};
use crate::look::Look;
use zestshell_common::{lang, tr};
use zestshell_ui::{Colour, Icon, Length, Node, centred, icon, row, space, text};

const SIDE: f32 = 32.0;
const DOT: f32 = 16.0;
const TOOLS: [(Tool, Icon, &str); 5] = [
    (Tool::Pen, Icon::Pencil, "Pen"),
    (Tool::Arrow, Icon::MoveUpRight, "Arrow"),
    (Tool::Frame, Icon::Square, "Rectangle"),
    (Tool::Text, Icon::Type, "Text. Click, then type"),
    (Tool::Blur, Icon::Droplet, "Make a part unreadable"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Tool(Tool),
    Colour(usize),
    Undo,
    Copy,
    Save,
    Sound,
    Record,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tools {
    pub goal: Goal,
    pub tool: Option<Tool>,
    pub colour: usize,
    pub has_marks: bool,
}

type View = Node<Press>;

fn button(sign: Icon, ink: Colour, look: &Look) -> View {
    centred(icon(sign, 17.0, ink))
        .width(Length::Px(SIDE))
        .height(Length::Px(SIDE))
        .radius(10.0)
        .hover(look.raised)
}

fn line(look: &Look) -> View {
    centred(
        space()
            .width(Length::Px(1.0))
            .height(Length::Px(20.0))
            .fill(look.line()),
    )
    .width(Length::Px(9.0))
    .height(Length::Px(SIDE))
}

fn dot(at: usize, is_chosen: bool, look: &Look) -> View {
    let ring = if is_chosen { look.text } else { Colour::NONE };
    let inside = space()
        .width(Length::Px(DOT))
        .height(Length::Px(DOT))
        .radius(DOT / 2.0)
        .fill(COLOURS[at])
        .border(look.line(), 1.0);
    centred(
        centred(inside)
            .width(Length::Px(DOT + 8.0))
            .height(Length::Px(DOT + 8.0))
            .radius(DOT / 2.0 + 4.0)
            .border(ring, 2.0),
    )
    .width(Length::Px(DOT + 10.0))
    .height(Length::Px(SIDE))
    .on(Press::Colour(at))
}

fn drawing(tools: &Tools, look: &Look) -> Vec<View> {
    let mut parts = Vec::new();
    for (tool, sign, tip) in TOOLS {
        let is_on = tools.tool == Some(tool);
        let ink = if is_on { look.on_accent } else { look.text };
        let part = button(sign, ink, look)
            .on(Press::Tool(tool))
            .tip(lang::tr(tip));
        parts.push(if is_on {
            part.fill(look.glow()).hover(look.glow())
        } else {
            part
        });
    }
    parts.push(line(look));
    parts.extend((0..COLOURS.len()).map(|at| dot(at, at == tools.colour, look)));
    parts.push(line(look));
    let undo = button(Icon::Undo2, look.text, look);
    parts.push(if tools.has_marks {
        undo.on(Press::Undo).tip(tr!("Undo, Ctrl+Z"))
    } else {
        centred(icon(Icon::Undo2, 17.0, look.muted.fade(0.4)))
            .width(Length::Px(SIDE))
            .height(Length::Px(SIDE))
    });
    parts.push(line(look));
    parts.push(
        button(Icon::Copy, look.text, look)
            .on(Press::Copy)
            .tip(tr!("Copy, Enter or Ctrl+C")),
    );
    parts.push(
        button(Icon::Save, look.text, look)
            .on(Press::Save)
            .tip(tr!("Save to a file, Ctrl+S")),
    );
    parts
}

fn recording(sound: bool, look: &Look) -> Vec<View> {
    let (sign, tip) = if sound {
        (Icon::Volume2, tr!("The sound of the computer is recorded"))
    } else {
        (Icon::VolumeX, tr!("No sound is recorded"))
    };
    let ink = if sound { look.on_accent } else { look.text };
    let speaker = button(sign, ink, look).on(Press::Sound).tip(tip);
    let record = row([
        space()
            .width(Length::Px(12.0))
            .height(Length::Px(12.0))
            .radius(6.0)
            .fill(COLOURS[0]),
        text(tr!("Record"), BODY, look.text).weight(650),
    ])
    .gap(9.0)
    .pad(0.0, 14.0)
    .height(Length::Px(SIDE))
    .radius(10.0)
    .fill(look.well())
    .hover(look.raised)
    .on(Press::Record)
    .tip(tr!("Start the recording, Enter"));
    vec![
        if sound {
            speaker.fill(look.glow()).hover(look.glow())
        } else {
            speaker
        },
        line(look),
        record,
    ]
}

fn sheet(child: View, look: &Look) -> View {
    child
        .fill(look.background.fade(0.95))
        .border(look.line(), 1.0)
}

pub fn tools(tools: &Tools, look: &Look) -> View {
    let mut parts = match tools.goal {
        Goal::Picture => drawing(tools, look),
        Goal::Film { sound } => recording(sound, look),
    };
    parts.push(line(look));
    parts.push(
        button(Icon::X, look.text, look)
            .on(Press::Cancel)
            .tip(tr!("Cancel, Escape")),
    );
    sheet(row(parts).gap(2.0).pad(6.0, 6.0), look).radius(16.0)
}

pub fn words(words: &str, look: &Look) -> View {
    let words = text(words, SMALL, look.text).weight(600);
    sheet(row([words]).pad(6.0, 11.0), look).radius(10.0)
}

pub fn size(width: i32, height: i32, look: &Look) -> View {
    let words = text(format!("{width} × {height}"), SMALL, look.text)
        .weight(600)
        .room_for(["0000 × 0000"])
        .align(zestshell_ui::Align::Middle);
    sheet(row([words]).pad(6.0, 11.0), look).radius(10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zestshell_ui::{Board, Canvas, Fonts, Rect, Size};

    const ROOM: Size = Size::new(2000.0, 200.0);

    fn board(view: View, fonts: &mut Fonts) -> (Board<Press>, Size) {
        let mut board = Board::default();
        board.show(view);
        let size = board.size(ROOM, fonts, 1.0);
        let (width, height) = (size.width as u32, size.height as u32);
        let mut data = vec![0; (width * height * 4) as usize];
        let mut canvas = Canvas::new(&mut data, width, height, 1.0).unwrap();
        board.draw(&mut canvas, size, fonts, Colour::NONE);
        (board, size)
    }

    fn all(goal: Goal) -> Vec<Press> {
        let mut all = match goal {
            Goal::Picture => {
                let mut all: Vec<Press> = TOOLS.map(|(tool, ..)| Press::Tool(tool)).into();
                all.extend((0..COLOURS.len()).map(Press::Colour));
                all.extend([Press::Copy, Press::Save]);
                all
            }
            Goal::Film { .. } => vec![Press::Sound, Press::Record],
        };
        all.push(Press::Cancel);
        all
    }

    fn places(tools_now: Tools, fonts: &mut Fonts) -> (Size, Vec<Rect>) {
        let (board, size) = board(tools(&tools_now, &Look::default()), fonts);
        let place = |press: &Press| board.place_of(press).unwrap_or_else(|| panic!("{press:?}"));
        (size, all(tools_now.goal).iter().map(place).collect())
    }

    const PICTURE: Tools = Tools {
        goal: Goal::Picture,
        tool: None,
        colour: 0,
        has_marks: false,
    };

    #[test]
    fn no_tool_moves_when_something_is_chosen() {
        let fonts = &mut Fonts::new("sans-serif");
        let before = places(PICTURE, fonts);
        let changes = TOOLS
            .iter()
            .map(|(tool, ..)| Tools {
                tool: Some(*tool),
                ..PICTURE
            })
            .chain((0..COLOURS.len()).map(|colour| Tools { colour, ..PICTURE }))
            .chain([Tools {
                has_marks: true,
                ..PICTURE
            }]);
        for tools in changes {
            assert_eq!(places(tools, fonts), before, "{tools:?}");
        }
        let film = |sound| Tools {
            goal: Goal::Film { sound },
            ..PICTURE
        };
        assert_eq!(places(film(true), fonts), places(film(false), fonts));
    }

    #[test]
    fn the_tools_are_in_one_row_and_apart() {
        let fonts = &mut Fonts::new("sans-serif");
        for goal in [Goal::Picture, Goal::Film { sound: false }] {
            let (size, places) = places(Tools { goal, ..PICTURE }, fonts);
            assert!(size.height < 60.0 && size.width < 620.0, "{size:?}");
            for pair in places.windows(2) {
                assert!(pair[0].x + pair[0].width <= pair[1].x, "{pair:?}");
                assert_eq!(pair[0].y, pair[1].y);
            }
            let last = places.last().unwrap();
            assert!(last.x + last.width <= size.width);
        }
    }

    #[test]
    fn undo_can_be_pressed_only_after_a_drawing() {
        let fonts = &mut Fonts::new("sans-serif");
        let undo = |has_marks, fonts: &mut Fonts| {
            let tools = tools(
                &Tools {
                    has_marks,
                    ..PICTURE
                },
                &Look::default(),
            );
            board(tools, fonts).0.place_of(&Press::Undo)
        };
        assert!(undo(false, fonts).is_none() && undo(true, fonts).is_some());
    }

    #[test]
    fn the_label_of_the_size_keeps_its_width() {
        let fonts = &mut Fonts::new("sans-serif");
        let look = Look::default();
        let mut width = |wide, high| board(size(wide, high, &look), fonts).1;
        let usual = width(1920, 1080);
        for (wide, high) in [(1, 1), (17, 400), (3840, 2160), (8888, 9999)] {
            assert_eq!(width(wide, high), usual, "{wide} {high}");
        }
    }
}
