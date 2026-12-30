mod pages;

use pages::PAGES;
use zestshell_common::lang;
use zestshell_settings::signs;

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
