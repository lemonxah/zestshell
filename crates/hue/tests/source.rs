use std::path::Path;
use zestshell_hue::{Palette, Scheme, hex, source};

#[test]
fn equal_pictures_give_equal_palettes() {
    let picture = image::RgbImage::from_fn(300, 200, |x, y| {
        image::Rgb([(x / 2) as u8, (y / 2) as u8, 200])
    });
    let first = source(&picture);
    assert_eq!(first, source(&picture));
    let palette = Palette::new(first, Scheme::Vibrant);
    assert_eq!(hex(palette.source()), hex(first));
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).is_dir());
}
