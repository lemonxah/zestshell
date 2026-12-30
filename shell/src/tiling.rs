use crate::desktop::Workspace;
use zestshell_common::tr;
use zestshell_ui::Icon;

pub const LAYOUTS: [&str; 7] = [
    "split", "main", "centre", "columns", "rows", "grid", "scroll",
];
pub const MODES: [&str; 3] = ["tiled", "tabbed", "stacked"];

pub fn shown(workspace: &Workspace) -> Option<(Icon, &'static str)> {
    let name = match workspace.mode.as_str() {
        "tiled" => workspace.layout.as_str(),
        mode => mode,
    };
    Some(match name {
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
        let layouts = LAYOUTS.map(|layout| shown(&workspace("tiled", layout)).unwrap());
        let modes = ["tabbed", "stacked"].map(|mode| shown(&workspace(mode, "grid")).unwrap());
        let all: Vec<_> = layouts.into_iter().chain(modes).collect();
        for (at, (icon, words)) in all.iter().enumerate() {
            let others = &all[at + 1..];
            assert!(others.iter().all(|other| other.0 != *icon), "{words}");
        }
    }

    #[test]
    fn an_unknown_style_is_not_shown() {
        for (mode, layout) in [("", ""), ("tiled", "spiral"), ("floating", "split")] {
            assert_eq!(shown(&workspace(mode, layout)), None, "{mode} {layout}");
        }
    }

    #[test]
    fn the_styles_go_round() {
        assert_eq!(beside(&LAYOUTS, "split", 1), Some("main"));
        assert_eq!(beside(&LAYOUTS, "split", -1), Some("scroll"));
        assert_eq!(beside(&MODES, "stacked", 1), Some("tiled"));
        assert_eq!(beside(&MODES, "", 1), None);
    }
}
