//! Fixtures shared by the treemap's unit tests: the dark theme, the palettes and the small sample tree.

use crate::CATEGORIES;
use crate::render::{Palette, Theme};
use crate::source::SimpleTree;

/// Dark theme, `docs/slint.md` › Colour.
pub(crate) const THEME: Theme = Theme {
    bg: 0x0f1113,
    ink: 0xe8eaec,
    surface: 0x161719,
    line: 0x282a2d,
};
/// Category 3's base, lighter and darker shades.
pub(crate) const SHADED: [u32; 3] = [0x5a86ce, 0x6f9ce5, 0x4671b7];
/// Every category's colour in [`grey_palette`], and the others' in [`shaded_palette`].
pub(crate) const GREY: u32 = 0x808080;

/// Every category and shade in [`GREY`].
pub(crate) fn grey_palette() -> Palette {
    Palette::flat([GREY; CATEGORIES])
}

/// Category 3 in its [`SHADED`] shades, every other category in [`GREY`].
pub(crate) fn shaded_palette() -> Palette {
    let mut palette = grey_palette();
    palette.0[3] = SHADED;
    palette
}

/// The root holds folder D (3/4: file d1 2/3 of it, file d2 the rest) and file F (1/4), all of category 3.
pub(crate) fn sample() -> (SimpleTree, [u32; 4]) {
    let mut t = SimpleTree::new();
    let d = t.add_dir(SimpleTree::ROOT, 6);
    let d1 = t.add_file(d, 400, 3, 6);
    let d2 = t.add_file(d, 200, 3, 6);
    let f = t.add_file(SimpleTree::ROOT, 200, 3, 6);
    t.finish();
    (t, [d, d1, d2, f])
}
