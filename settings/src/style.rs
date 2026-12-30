use crate::palette::Palette;
use iced::border::{self, Border};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    button, checkbox, container, scrollable, slider, text_editor, text_input, toggler,
};
use iced::{Background, Color, Shadow, Theme, Vector};

pub const RADIUS: f32 = 8.0;
pub const CIRCLE: f32 = 24.0;
const SCROLL: f32 = 6.0;

pub fn fade(colour: Color, alpha: f32) -> Color {
    Color {
        a: colour.a * alpha,
        ..colour
    }
}

pub fn mix(from: Color, to: Color, part: f32) -> Color {
    let between = |from: f32, to: f32| from + (to - from) * part;
    Color {
        r: between(from.r, to.r),
        g: between(from.g, to.g),
        b: between(from.b, to.b),
        a: between(from.a, to.a),
    }
}

fn edge(colour: Color, width: f32) -> Border {
    Border {
        color: colour,
        width,
        radius: border::radius(RADIUS),
    }
}

pub fn ring(palette: &Palette) -> Border {
    Border {
        radius: border::radius(RADIUS + 3.0),
        ..edge(palette.text, 2.0)
    }
}

pub fn plain(colour: Color, text: Color) -> container::Style {
    container::Style {
        text_color: Some(text),
        background: Some(colour.into()),
        ..container::Style::default()
    }
}

pub fn card(palette: &Palette) -> container::Style {
    container::Style {
        border: edge(fade(palette.border, 0.6), 1.0),
        ..plain(palette.surface, palette.text)
    }
}

pub fn hairline(palette: &Palette) -> container::Style {
    plain(fade(palette.border, 0.45), palette.text)
}

pub fn desk(palette: &Palette) -> container::Style {
    container::Style {
        border: edge(fade(palette.border, 0.6), 1.0),
        ..plain(mix(palette.background, palette.surface, 0.5), palette.text)
    }
}

pub fn dot(palette: &Palette, is_shown: bool) -> container::Style {
    let colour = if is_shown {
        palette.accent
    } else {
        Color::TRANSPARENT
    };
    container::Style {
        border: border::rounded(RADIUS),
        ..plain(colour, palette.text)
    }
}

pub fn tile(palette: &Palette) -> container::Style {
    container::Style {
        border: border::rounded(RADIUS + 2.0),
        ..plain(fade(palette.accent, 0.16), palette.text)
    }
}

pub fn lit(palette: &Palette, is_lit: bool) -> container::Style {
    let part = if is_lit { 1.0 } else { 0.0 };
    container::Style {
        border: Border {
            radius: border::radius(RADIUS - 2.0),
            ..edge(fade(palette.accent, 0.7 * part), 1.0)
        },
        ..plain(fade(palette.accent, 0.16 * part), palette.text)
    }
}

pub fn toast(palette: &Palette, colour: Color) -> container::Style {
    container::Style {
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.35),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        ..banner(palette, colour)
    }
}

pub fn banner(palette: &Palette, colour: Color) -> container::Style {
    container::Style {
        border: edge(fade(colour, 0.6), 1.0),
        ..plain(mix(palette.surface, colour, 0.14), palette.text)
    }
}

pub fn sample(palette: &Palette, colour: Color) -> container::Style {
    container::Style {
        border: edge(palette.border, 1.0),
        ..plain(colour, palette.text)
    }
}

pub fn strong(palette: &Palette, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered => (mix(palette.accent, palette.text, 0.2), palette.accent_text),
        button::Status::Pressed => (
            mix(palette.accent, palette.background, 0.2),
            palette.accent_text,
        ),
        button::Status::Active => (palette.accent, palette.accent_text),
        button::Status::Disabled => (palette.raised, fade(palette.muted, 0.7)),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: border::rounded(RADIUS),
        ..button::Style::default()
    }
}

pub fn soft(palette: &Palette, status: button::Status) -> button::Style {
    let lit = match status {
        button::Status::Hovered => 0.1,
        button::Status::Pressed => 0.18,
        button::Status::Active | button::Status::Disabled => 0.0,
    };
    let is_off = status == button::Status::Disabled;
    button::Style {
        background: Some(mix(palette.raised, palette.text, lit).into()),
        text_color: fade(palette.text, if is_off { 0.35 } else { 1.0 }),
        border: edge(fade(palette.border, 0.8), 1.0),
        ..button::Style::default()
    }
}

pub fn reset(palette: &Palette, status: button::Status) -> button::Style {
    let lit = match status {
        button::Status::Hovered => 0.14,
        button::Status::Pressed => 0.22,
        button::Status::Active | button::Status::Disabled => 0.0,
    };
    let is_off = status == button::Status::Disabled;
    button::Style {
        background: Some(fade(palette.accent, lit).into()),
        text_color: fade(palette.accent, if is_off { 0.35 } else { 1.0 }),
        border: border::rounded(RADIUS),
        ..button::Style::default()
    }
}

pub fn quiet(palette: &Palette, status: button::Status, marked: bool) -> button::Style {
    let lit = match status {
        button::Status::Hovered => 0.08,
        button::Status::Pressed => 0.14,
        button::Status::Active | button::Status::Disabled => 0.0,
    };
    let (background, text_color) = if marked {
        (fade(palette.accent, 0.2 + lit), palette.text)
    } else {
        (fade(palette.text, lit), palette.muted)
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: border::rounded(RADIUS),
        ..button::Style::default()
    }
}

pub fn screen(
    palette: &Palette,
    is_marked: bool,
    is_off: bool,
    is_over: bool,
) -> (Color, Border, Color) {
    let (base, colour) = if is_marked {
        (mix(palette.raised, palette.accent, 0.28), palette.accent)
    } else {
        (palette.raised, mix(palette.border, palette.muted, 0.3))
    };
    let base = mix(base, palette.text, if is_over { 0.06 } else { 0.0 });
    let base = mix(base, palette.background, if is_off { 0.6 } else { 0.0 });
    let ink = fade(palette.text, if is_off { 0.45 } else { 1.0 });
    (base, edge(colour, if is_marked { 2.0 } else { 1.0 }), ink)
}

pub fn segment(palette: &Palette, status: button::Status, is_chosen: bool) -> button::Style {
    let lit = match status {
        button::Status::Hovered => 0.08,
        button::Status::Pressed => 0.14,
        button::Status::Active | button::Status::Disabled => 0.0,
    };
    let base = if is_chosen {
        mix(palette.raised, palette.accent, 0.3)
    } else {
        fade(palette.text, 0.0)
    };
    let background = if is_chosen {
        mix(base, palette.text, lit)
    } else {
        fade(palette.text, lit)
    };
    button::Style {
        background: Some(background.into()),
        text_color: palette.text,
        border: border::rounded(RADIUS - 3.0),
        ..button::Style::default()
    }
}

pub fn cell(palette: &Palette, status: button::Status, is_here: bool) -> button::Style {
    let style = segment(palette, status, is_here);
    button::Style {
        background: style.background,
        border: Border {
            radius: border::radius(RADIUS - 2.0),
            ..edge(
                if is_here {
                    palette.accent
                } else {
                    palette.border
                },
                1.0,
            )
        },
        ..style
    }
}

pub fn well(palette: &Palette) -> container::Style {
    container::Style {
        border: edge(palette.border, 1.0),
        ..plain(palette.background, palette.text)
    }
}

pub fn strip(palette: &Palette, corners: border::Radius) -> container::Style {
    container::Style {
        border: border::rounded(corners),
        ..plain(fade(palette.surface, 0.86), palette.text)
    }
}

pub fn surface(palette: &Palette, opacity: f32) -> container::Style {
    plain(fade(palette.background, opacity), palette.text)
}

pub fn island(palette: &Palette, opacity: f32, round: f32) -> container::Style {
    container::Style {
        border: border::rounded(round)
            .color(fade(palette.border, 0.8))
            .width(1.0),
        ..surface(palette, opacity)
    }
}

pub fn panel(palette: &Palette) -> container::Style {
    let back = mix(palette.background, palette.surface, 0.45);
    pill(back, palette.border, RADIUS + 4.0)
}

pub fn chip(palette: &Palette) -> container::Style {
    pill(palette.surface, palette.border, RADIUS)
}

pub fn danger(palette: &Palette, status: button::Status) -> button::Style {
    let lit = match status {
        button::Status::Hovered => 0.24,
        button::Status::Pressed => 0.32,
        button::Status::Active | button::Status::Disabled => 0.13,
    };
    let is_off = status == button::Status::Disabled;
    button::Style {
        background: Some(mix(palette.background, palette.danger, lit).into()),
        text_color: fade(palette.danger, if is_off { 0.35 } else { 1.0 }),
        border: edge(fade(palette.danger, 0.45), 1.0),
        ..button::Style::default()
    }
}

pub fn printed(palette: &Palette, is_bad: bool) -> container::Style {
    if is_bad {
        let back = mix(palette.background, palette.danger, 0.13);
        return pill(back, fade(palette.danger, 0.45), RADIUS);
    }
    pill(palette.background, palette.border, RADIUS)
}

pub fn placed(palette: &Palette, is_in_bar: bool) -> container::Style {
    let line = if is_in_bar {
        palette.accent
    } else {
        Color::TRANSPARENT
    };
    let part = if is_in_bar { 0.25 } else { 0.0 };
    pill(mix(palette.surface, palette.accent, part), line, RADIUS)
}

pub fn editor(palette: &Palette, status: text_editor::Status) -> text_editor::Style {
    let colour = match status {
        text_editor::Status::Focused { .. } => palette.accent,
        text_editor::Status::Hovered => palette.muted,
        text_editor::Status::Active | text_editor::Status::Disabled => palette.border,
    };
    text_editor::Style {
        background: palette.background.into(),
        border: edge(colour, 1.0),
        placeholder: fade(palette.muted, 0.7),
        value: palette.text,
        selection: fade(palette.accent, 0.4),
    }
}

pub fn carried(palette: &Palette, is_marked: bool) -> container::Style {
    let part = if is_marked { 0.25 } else { 0.0 };
    container::Style {
        border: border::rounded(RADIUS),
        ..plain(fade(palette.accent, part), palette.text)
    }
}

pub fn spot(palette: &Palette, is_lit: bool) -> container::Style {
    let part = if is_lit { 1.0 } else { 0.0 };
    container::Style {
        border: border::rounded(3.0),
        ..plain(fade(palette.accent, part), palette.text)
    }
}

pub fn outline(palette: &Palette) -> container::Style {
    container::Style {
        border: edge(palette.border, 1.0),
        ..container::Style::default()
    }
}

pub fn tick(palette: &Palette, is_on: bool) -> container::Style {
    let (back, line) = if is_on {
        (palette.accent, palette.accent)
    } else {
        (palette.background, palette.muted)
    };
    pill(back, line, 4.0)
}

pub fn pointed(palette: &Palette, is_pointed: bool) -> container::Style {
    let part = if is_pointed { 0.08 } else { 0.0 };
    plain(fade(palette.accent, part), palette.text)
}

pub fn plate(palette: &Palette) -> container::Style {
    container::Style {
        border: border::rounded(RADIUS - 2.0),
        ..plain(fade(palette.background, 0.78), palette.text)
    }
}

pub fn pill(back: Color, line: Color, radius: f32) -> container::Style {
    container::Style {
        border: Border {
            radius: border::radius(radius),
            ..edge(line, 1.0)
        },
        background: Some(back.into()),
        ..container::Style::default()
    }
}

pub fn chosen(palette: &Palette, is_chosen: bool) -> container::Style {
    let colour = if is_chosen {
        palette.accent
    } else {
        Color::TRANSPARENT
    };
    container::Style {
        border: Border {
            radius: border::radius(RADIUS + 5.0),
            ..edge(colour, 2.0)
        },
        ..container::Style::default()
    }
}

pub fn card_button(palette: &Palette, status: button::Status) -> button::Style {
    let part = match status {
        button::Status::Hovered => 0.08,
        button::Status::Pressed => 0.14,
        button::Status::Active | button::Status::Disabled => 0.0,
    };
    button::Style {
        background: Some(fade(palette.text, part).into()),
        text_color: palette.text,
        border: border::rounded(RADIUS + 5.0),
        ..button::Style::default()
    }
}

pub fn frame(palette: &Palette, status: button::Status, is_chosen: bool) -> button::Style {
    let colour = match status {
        _ if is_chosen => palette.accent,
        button::Status::Hovered | button::Status::Pressed => palette.text,
        button::Status::Active | button::Status::Disabled => palette.border,
    };
    button::Style {
        background: Some(palette.raised.into()),
        text_color: palette.text,
        border: Border {
            radius: border::radius(RADIUS - 4.0),
            ..edge(colour, 2.0)
        },
        ..button::Style::default()
    }
}

pub fn circle(palette: &Palette, colour: Color, is_full: bool) -> container::Style {
    let back = fade(colour, if is_full { 0.18 } else { 0.0 });
    container::Style {
        border: Border {
            radius: border::radius(CIRCLE / 2.0),
            ..edge(colour, 1.0)
        },
        ..plain(back, palette.text)
    }
}

pub fn outlined(palette: &Palette, status: button::Status, is_marked: bool) -> button::Style {
    button::Style {
        border: edge(palette.border, 1.0),
        ..quiet(palette, status, is_marked)
    }
}

pub fn bare(palette: &Palette, status: button::Status) -> button::Style {
    button::Style {
        text_color: palette.text,
        ..quiet(palette, status, false)
    }
}

pub fn input(palette: &Palette, status: text_input::Status, wrong: bool) -> text_input::Style {
    let colour = match status {
        _ if wrong => palette.danger,
        text_input::Status::Focused { .. } => palette.accent,
        text_input::Status::Hovered => palette.muted,
        text_input::Status::Active | text_input::Status::Disabled => palette.border,
    };
    text_input::Style {
        background: palette.background.into(),
        border: edge(colour, 1.0),
        icon: palette.muted,
        placeholder: fade(palette.muted, 0.7),
        value: palette.text,
        selection: fade(palette.accent, 0.4),
    }
}

pub fn list(palette: &Palette, status: button::Status, is_open: bool) -> button::Style {
    let colour = match status {
        _ if is_open => palette.accent,
        button::Status::Hovered | button::Status::Pressed => palette.muted,
        button::Status::Active | button::Status::Disabled => palette.border,
    };
    button::Style {
        background: Some(palette.background.into()),
        text_color: palette.text,
        border: edge(colour, 1.0),
        ..button::Style::default()
    }
}

pub fn unfolded(palette: &Palette) -> container::Style {
    container::Style {
        border: edge(mix(palette.border, palette.muted, 0.35), 1.0),
        ..plain(palette.raised, palette.text)
    }
}

pub fn quiet_line(palette: &Palette, status: button::Status, marked: bool) -> button::Style {
    button::Style {
        text_color: palette.text,
        border: border::rounded(RADIUS - 2.0),
        ..quiet(palette, status, marked)
    }
}

pub fn check(palette: &Palette, status: checkbox::Status) -> checkbox::Style {
    let (checkbox::Status::Active { is_checked }
    | checkbox::Status::Hovered { is_checked }
    | checkbox::Status::Disabled { is_checked }) = status;
    let background = if is_checked {
        palette.accent
    } else {
        palette.background
    };
    checkbox::Style {
        background: background.into(),
        icon_color: palette.accent_text,
        border: Border {
            radius: border::radius(4.0),
            ..edge(
                if is_checked {
                    palette.accent
                } else {
                    palette.muted
                },
                1.0,
            )
        },
        text_color: Some(palette.text),
    }
}

pub fn switch(palette: Palette) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |theme, status| {
        let (toggler::Status::Active { is_toggled }
        | toggler::Status::Hovered { is_toggled }
        | toggler::Status::Disabled { is_toggled }) = status;
        let (background, foreground) = if is_toggled {
            (palette.accent, palette.accent_text)
        } else {
            (palette.border, palette.text)
        };
        toggler::Style {
            background: background.into(),
            foreground: foreground.into(),
            ..toggler::default(theme, status)
        }
    }
}

pub fn rail(palette: Palette) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |theme, status| {
        let mut style = slider::default(theme, status);
        style.rail.backgrounds = (palette.accent.into(), palette.border.into());
        style.handle.background = palette.accent.into();
        style
    }
}

pub fn slim() -> Direction {
    let bar = Scrollbar::new().width(SCROLL).scroller_width(SCROLL);
    Direction::Vertical(bar.margin(3))
}

pub fn scroll(palette: Palette) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut style = scrollable::default(theme, status);
        let colour = match status {
            scrollable::Status::Active { .. } => palette.border,
            _ => palette.muted,
        };
        style.vertical_rail.background = None::<Background>;
        style.vertical_rail.scroller.background = colour.into();
        style.vertical_rail.scroller.border = border::rounded(SCROLL / 2.0);
        style
    }
}
