use crate::desktop::Workspace;
use zestshell_common::tr;
use zestshell_ui::Icon;

pub const TILED: &str = "tiled";
pub const LAYOUTS: [&str; 7] = [
    "split", "main", "centre", "columns", "rows", "grid", "scroll",
];
pub const MODES: [&str; 3] = [TILED, "tabbed", "stacked"];

pub fn name(workspace: &Workspace) -> &str {
    match workspace.mode.as_str() {
        TILED => &workspace.layout,
        mode => mode,
    }
}

pub fn title(words: &str) -> &str {
    let title = words.split_once(':').map_or(words, |(title, _)| title);
    title.trim_end()
}

pub fn message(workspace: &Workspace) -> Option<(Icon, String)> {
    let (icon, words) = style(name(workspace))?;
    let title = title(words);
    Some(match style(&workspace.mode)? {
        (_, mode) if workspace.mode == TILED => (icon, format!("{}: {title}", self::title(mode))),
        _ => (icon, title.to_owned()),
    })
}

pub fn style(name: &str) -> Option<(Icon, &'static str)> {
    Some(match name {
        TILED => (Icon::TilesSplit, tr!("Tiled: windows side by side")),
        "split" => (
            Icon::TilesSplit,
            tr!("Split: a new window halves the one with focus"),
        ),
        "main" => (
            Icon::TilesMain,
            tr!("Main: one large window, the others beside it"),
        ),
        "centre" => (
            Icon::TilesCentre,
            tr!("Centre: the large window is in the middle"),
        ),
        "columns" => (Icon::Columns3, tr!("Columns: all windows side by side")),
        "rows" => (Icon::Rows3, tr!("Rows: all windows on top of each other")),
        "grid" => (Icon::Grid2x2, tr!("Grid: cells of the same size")),
        "scroll" => (
            Icon::GalleryHorizontal,
            tr!("Scroll: columns that go on past the screen"),
        ),
        "tabbed" => (
            Icon::TilesTabbed,
            tr!("Tabbed: one window below a row of tabs"),
        ),
        "stacked" => (
            Icon::TilesStacked,
            tr!("Stacked: windows with title bars that overlap"),
        ),
        _ => return None,
    })
}

pub fn beside(names: &[&'static str], name: &str, step: i64) -> Option<&'static str> {
    let at = names.iter().position(|known| *known == name)?;
    let next = (at as i64 + step).rem_euclid(names.len() as i64);
    names.get(next as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(mode: &str, layout: &str) -> Workspace {
        Workspace {
            mode: mode.into(),
            layout: layout.into(),
            ..Workspace::default()
        }
    }

    #[test]
    fn every_style_has_its_own_icon() {
        let layouts = LAYOUTS.map(|layout| style(name(&workspace(TILED, layout))).unwrap());
        let modes =
            ["tabbed", "stacked"].map(|mode| style(name(&workspace(mode, "grid"))).unwrap());
        let all: Vec<_> = layouts.into_iter().chain(modes).collect();
        for (at, (icon, words)) in all.iter().enumerate() {
            let others = &all[at + 1..];
            assert!(others.iter().all(|other| other.0 != *icon), "{words}");
        }
    }

    #[test]
    fn an_unknown_style_is_not_shown() {
        for (mode, layout) in [("", ""), (TILED, "spiral"), ("floating", "split")] {
            let workspace = workspace(mode, layout);
            assert_eq!(style(name(&workspace)), None, "{mode} {layout}");
            assert_eq!(message(&workspace), None, "{mode} {layout}");
        }
    }

    #[test]
    fn a_message_has_the_mode_and_the_layout() {
        let words = |mode, layout| message(&workspace(mode, layout)).map(|(_, words)| words);
        assert_eq!(words(TILED, "main").as_deref(), Some("Tiled: Main"));
        assert_eq!(words("tabbed", "main").as_deref(), Some("Tabbed"));
        assert_eq!(words("stacked", "main").as_deref(), Some("Stacked"));
        assert_eq!(title("Diviser\u{a0}: une fenêtre"), "Diviser");
    }

    #[test]
    fn the_styles_go_round() {
        assert_eq!(beside(&LAYOUTS, "split", 1), Some("main"));
        assert_eq!(beside(&LAYOUTS, "split", -1), Some("scroll"));
        assert_eq!(beside(&MODES, "stacked", 1), Some("tiled"));
        assert_eq!(beside(&MODES, "", 1), None);
    }
}
