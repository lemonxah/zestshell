use zestshell_common::lang;
use zestshell_settings::signs;

const PAGES: [&str; 40] = [
    "Idle",
    "Your look",
    "Monitors",
    "Keyboard and time",
    "Users",
    "Fonts",
    "Bar",
    "Clock and calendar",
    "Workspaces",
    "Notifications",
    "Wallpaper and colours",
    "Light and power",
    "Screenshots",
    "Launcher",
    "Programs",
    "Displays",
    "Sound",
    "Network",
    "Bluetooth",
    "Power",
    "Shortcuts",
    "Windows",
    "Effects",
    "Animations",
    "Keyboard",
    "Mouse",
    "Pens and touch",
    "Startup",
    "Apps",
    "Window rules",
    "Colour picker",
    "Appearance",
    "Default apps",
    "Date and time",
    "About",
    "Look",
    "Status line",
    "Behaviour",
    "Background",
    "General",
];

#[test]
fn a_page_has_the_same_icon_in_every_language() {
    lang::choose(Some("en"));
    let icons = PAGES.map(signs::of_page);
    for language in ["de", "es", "fr"] {
        lang::choose(Some(language));
        for (page, icon) in PAGES.into_iter().zip(icons) {
            let title = lang::known(page).unwrap_or(page);
            assert_eq!(signs::of_page(title), icon, "{language}: {page}, {title}");
        }
    }
}
