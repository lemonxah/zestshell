# UI design

Rules for the settings app, for the pages of programs that use the [settings protocol](settings-protocol.md), and for other windows of the zest programs. The board "Zest settings redesign" is the source. Where this file and the board differ, this file has what the code does.

## Rules

1. Nothing moves when a value changes. Counts, notices, undo icons, errors and status lines have their place before they are needed. A control that cannot be used is shown without a function. Only things that the user opens may move what is below them.
2. A page that changes how something looks has a preview at the top. The preview follows the controls before Apply, and keeps its height in every state.
3. Every function has a visible control. Dragging, shortcuts and the wheel are additions to it.
4. Every control can be reached with the keyboard and has a name for screen readers.
5. Colours come from the palette of the user. No colour is written in the code.
6. Texts say what a control does. No slogans, praise or exclamation marks.

## Page

| Part | Size |
| --- | --- |
| Sidebar | 236 wide, with search, sections and one line for each page |
| Space around the content | 24, or 4 at the sides of a scrolled list |
| Width of the content | 1100. 1400 for tables and previews |
| Columns | Up to three, at least 212 wide, 28 apart |
| Between two fields | 18 |
| Bottom bar | Count of the changes at the left, Discard and Apply at the right. Always there |

From top to bottom:

1. Title, and below it one line with the status or the purpose of the page. Buttons of the page are at the right of the title. Undo is one of them and is disabled when there is nothing to undo.
2. Tabs, when a program has several pages in one line of the sidebar. There is then no line below the title, and the tabs and the preview are at the same height on every tab. The note of a page is below its preview, or at the end of a page without one.
3. The preview, in a card.
4. The groups, in columns. A group has a title of one or two words and a line below it.

Fields that belong together stay in one group. A group is not split over two columns, except a long list of fields of the same kind. In a narrow window there is one column, and the sidebar opens with a button.

## Colours

The names are those of `Palette` in `settings/src/palette.rs`. They come from the wallpaper, from the theme, or from the usual colours of the app.

| Role | Used for |
| --- | --- |
| `background` | The page, inputs |
| `surface` | Sidebar, bottom bar, cards |
| `raised` | Buttons, tiles, keys |
| `border` | Lines and borders of 1 px |
| `text` | Labels and values |
| `muted` | Help, units, status lines, labels of a preview |
| `accent` | The chosen thing, a switch that is on, sliders, the focus ring, Apply |
| `accent_text` | Text and icons on `accent` |
| `success`, `warning`, `danger` | State. Always together with a text or an icon |

- A chosen segment or line has `accent` mixed into the ground, with the usual text colour. Only Apply and the main button of a question are filled with `accent`
- The hover ground is between the ground of the thing and `raised`
- An error has a ground and a border in `danger`, mixed with the background
- `accent` marks one thing in a group

In a preview, the colours are those of the thing that is shown.

## Text

| Text | Size |
| --- | --- |
| Title of a page | 24, bold |
| Title of a chosen thing | 18 |
| Title of a section | 16 |
| Labels, values, buttons | 14 |
| Title of a group, help, segments | 13 |
| Help and notes | 12 |

No text is smaller than 12, except inside a preview. A preview draws a bar in place of a text that would be smaller than 8.

Numbers that change have the width of their longest usual value. A label that is too long wraps. The text of a button does not.

## Sizes

| Thing | Size |
| --- | --- |
| Button | 30 high, padding 14 at the sides, radius 8. 36 for the main button of a form |
| Input and list | 36 high, radius 8 |
| Segments | 34 high, radius 6 inside of 9 |
| Switch | 44 × 22 |
| Slider | Rail of 4, the value at the right |
| Card, preview | Radius 8, padding 14 |
| Row of a table | 52, or 38 for one of many |
| Row that can be dragged | 42 |
| Chip | 52 |
| Icon | 16 in lists and buttons, 18 alone |
| Gaps | 6, 8, 12, 16, 18, 24, 28 |

## Which control

| Setting | Control |
| --- | --- |
| On or off | Switch, at the right of the label |
| One of a few, short names | Segments: `spread`, and names of up to 7 letters, or two names of up to 16 |
| One of more, or long names | List. From 13 options on it has a search |
| How something is arranged | Cards with a picture of each option, in up to three columns. The chosen one has a ring in `accent`, and a check after its name |
| Several of a few | Tiles with an icon |
| Things on several screens | A table with one column for each screen, in their order on the desk |
| Number | Slider with its value |
| Colour | Square with the colour, and the hex value |
| Order | Rows with a grip, that can be dragged, and buttons in the menu of the row |
| A command | Input in the font with fixed width, and a button that tries it |
| A picture | The picture itself, with a button to choose another |
| The picture of a screen | Directly below the preview of the screens, so that both are seen at once. A click on a screen chooses whose picture is shown |

Labels are above the control. For a switch and a colour they are beside it. Help is below the control and one or two lines long. It says something that the label does not: a limit, a unit, an example, or what an empty value means.

## Changes

- A change is kept in the app until Apply. The field gets a small dot, the line in the sidebar too, and the bottom bar counts the changes
- An undo icon beside the label puts one field back to its usual value. Its place is always reserved
- Something that is added, copied, moved in a list or removed is changed at once, and the page has one Undo for it. This includes entries that are typed: the form has its own Add or Save, closes when it is saved, and stays open with the error if not
- A list is never one text with commas. Each entry has its own line
- A shortcut can be recorded. The button Record is beside its text and becomes Cancel while the app waits for the keys
- Settings that can make the screen unusable are undone after 20 seconds, unless they are kept
- A saved text or an answer appears in the status line below the title, not in a window

## Previews

- The preview is drawn from the values in the app, not from those that are saved
- A mark in a preview that is not in use, such as an outline or a value for a test, is dashed, and a line says so
- What a user can point at in the preview is the same thing as its row below. Pointing at one marks the other
- An effect that is animated stops when the page is not seen, and is drawn 30 times a second at most. A page at rest without such an effect draws nothing
- Pictures are scaled once and kept. Texts in a widget of its own are drawn with a limited width, because the renderer draws the whole layer again for a text without one

## Dragging

- The thing itself follows the pointer in `accent`. Its old place stays open, so that the others do not move until the drop
- Only a place that can take it is marked
- Escape puts it back
- With the keyboard, arrow keys move it, Delete removes it, and the status line says where it is now

## Empty and failed

- An empty list has a dashed frame with one line that says how to fill it
- An error is shown at the place where it happened, with the message of the program and what is used in the meantime
- While something loads, its place is already there

## Texts

- Pages are sorted by their title, in every language. A program can put the page that is used most before the others
- British English, in short sentences. Names of pages and labels have one capital letter
- The label is the name of the thing, not a sentence: "Edge", not "Choose the edge"
- A button is a verb: "Apply", "Add part", "Try"
- Every text of the shell and the settings app has a translation in `crates/common/lang`. A test checks this. German is often a third longer than English, so take a picture in German before a layout is final

## In the code

| Need | Place |
| --- | --- |
| Colours of a control in each state | `settings/src/style.rs` |
| Shadow below something that floats. The `shadow` of a style in iced leaves trails | `settings/src/shadow.rs` |
| Columns and groups | `settings/src/columns.rs` |
| Title, buttons and controls of a page | `settings/src/page.rs` |
| Preview of the screens | `settings/src/scene.rs`, `stage.rs` |
| Cards for layouts | `settings/src/layouts.rs`, `sketch.rs` |
| Pictures drawn by a program | `settings/src/drawn.rs`, cards in `layouts.rs` |
| Bar and its parts | `settings/src/strip.rs` |
| Table of the screens | `settings/src/bars.rs` |
| Names and roles for the keyboard and screen readers | `settings/src/outline.rs` |

A program that only describes its settings gets the columns from the settings app, and these with `live`, `spread`, `drawing`, `drawn` and `picker` in the [settings protocol](settings-protocol.md).

## Check a page

1. The ids in `outline.rs` are the same and in the same order as those on the screen. The tests of the settings app compare them.
2. The places of all controls are the same before and after a change. `settings/tests` has this test for each kind of page.
3. Pictures at 1500, 900 and 480 pixels of width, in English and German.
4. All of the page with the keyboard only.
5. The load of the processor with the page open and nothing moved.
