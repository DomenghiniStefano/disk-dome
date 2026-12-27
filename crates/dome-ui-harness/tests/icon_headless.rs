//! The Icon off screen (`docs/slint.md` › Icons), on its test window `KitIconHarness`: the token sizes in
//! both densities, a side of its own that density does not change, and `InkTone.data` drawing the category's colour;
//! a screen reader hears a labelled icon as an image named by its label and skips the decorative ones.

use crate::generated::{KitIconHarness, Size};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use slint::ComponentHandle;

dome_ui_harness::test_window!("kit-icon-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

/// `icon` (normal / compact), `icon-sm`, `icon-hero` (`docs/slint.md` › Icons, `docs/slint.md` › Sizes and density).
const NORMAL: f32 = 16.0;
const NORMAL_COMPACT: f32 = 14.0;
const SMALL: f32 = 12.0;
const HERO: f32 = 18.0;
/// The free side, `space-48`.
const FREE: f32 = 48.0;
/// Lucide's `square` is an 18 unit rectangle at 3, stroked 2 wide on a 24 grid: at 48 px its stroke runs from 4 to 8 px
/// from the edge, so 6 px in is the middle of the stroke, fully covered.
const STROKE_MIDDLE: f32 = 6.0;

fn open() -> (Headless, KitIconHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitIconHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

#[test]
fn an_icon_takes_its_token_size_or_a_side_of_its_own() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_normal_side(), NORMAL);
    assert_eq!(harness.get_small_side(), SMALL);
    assert_eq!(harness.get_hero_side(), HERO);
    assert_eq!(harness.get_free_side(), FREE);
}

#[test]
fn the_data_tone_draws_the_categorys_colour() {
    let (headless, harness) = open();

    // `InkTone.data` draws the category's own colour.
    let x = (harness.get_free_x() + STROKE_MIDDLE) as usize;
    let y = (harness.get_free_y() + FREE / 2.0) as usize;
    let [r, g, b, a] = headless.pixel(x, y);
    let video = harness.get_video();
    let near = |drawn: u8, wanted: u8| drawn.abs_diff(wanted) <= 1;
    assert!(
        a == 255 && near(r, video.red()) && near(g, video.green()) && near(b, video.blue()),
        "the stroke is the category's colour: drawn {:?}, wanted {video:?}",
        [r, g, b, a]
    );
}

#[test]
fn compact_density_narrows_the_token_size_only() {
    let (mut headless, harness) = open();

    harness.global::<Size>().set_compact(true);
    headless.settle();
    assert_eq!(harness.get_normal_side(), NORMAL_COMPACT);
    assert_eq!(harness.get_free_side(), FREE, "a side of its own stays");
}

/// A labelled icon is an image named by its label; the decorative ones (no label) are skipped by screen readers.
#[test]
fn a_screen_reader_hears_only_a_labelled_icon() {
    let (_headless, harness) = open();

    let names: Vec<String> = ElementQuery::from_root(&harness)
        .match_accessible_role(AccessibleRole::Image)
        .find_all()
        .into_iter()
        .map(|image| image.accessible_label().unwrap_or_default().to_string())
        .collect();
    assert_eq!(names, ["Protected"], "only the labelled icon is an image");
}
