//! The Button off screen (`crates/dome-ui/ui/components/button/button.slint`), on its test window `KitButtonHarness`:
//! the minimum width, a label too long for its box (cut, with its full text in the tooltip) and never below the
//! minimum, the full width with the content in its centre, the leading and the trailing icon, the square icon-only
//! button, Enter and Space, a button out of the Tab order that a click does not focus, one drawn as focused for the
//! control that keeps the focus, a link that hugs its word, and a theme switched at run time reaching the fill.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitButtonHarness, Theme, ThemeMode};
use dome_ui_headless::Headless;
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.button-min-w`.
const MIN_WIDTH: f32 = 64.0;
/// The trailing icon adds the icon (16 at normal density), `label-gap` (6), and takes the 2 px the padding loses on
/// the side with an icon (`button-pad-x` 10 → `button-pad-x-icon` 8).
const ICON_END: f32 = 16.0 + 6.0 - 2.0;
/// A link's two sides are `button-pad-x-link` (4) where a button's are `button-pad-x` (10).
const LINK_PAD_LOSS: f32 = 2.0 * (10.0 - 4.0);
/// `Size.control` at normal density: an icon-only button is that square.
const CONTROL: f32 = 28.0;
/// `Size.control-hero` and `Size.button-hero-min-w`: the hero button's height and its minimum width.
const HERO_HEIGHT: f32 = 40.0;
const HERO_MIN_WIDTH: f32 = 160.0;
/// How far the centred content's middle may sit from the button's: a glyph's side bearings.
const CENTRE_TOLERANCE: f32 = 2.0;
/// Inside a button, in its left padding and clear of its rounded corners: where only its fill is drawn.
const FILL_INSET: f32 = 3.0;

/// The test window shown and drawn once.
fn open() -> (Headless, KitButtonHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitButtonHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness)
}

/// The pointer rests at a point past the tooltip delay, and the tooltip is drawn.
fn rest_at(headless: &mut Headless, x: f32, y: f32) {
    headless.hover(x, y);
    headless.frame();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.frame();
    headless.frame();
}

#[test]
fn a_short_label_keeps_the_minimum_width() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_short_width(),
        MIN_WIDTH,
        "a short label keeps the minimum width"
    );
}

#[test]
fn a_long_label_gives_way_to_its_box() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "a long label gives way to its box"
    );
}

#[test]
fn a_full_width_button_takes_its_layouts_width() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_fill_width(),
        harness.get_fill_box(),
        "a full-width button takes its layout's width"
    );
}

#[test]
fn an_icon_on_either_side_adds_its_width() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_end_width() - harness.get_plain_width(),
        ICON_END,
        "the trailing icon"
    );
    assert_eq!(
        harness.get_lead_width() - harness.get_plain_width(),
        ICON_END,
        "the leading icon"
    );
}

#[test]
fn an_icon_only_button_is_square() {
    let (_headless, harness) = open();
    assert_eq!(
        (harness.get_square_width(), harness.get_square_height()),
        (CONTROL, CONTROL),
        "an icon-only button is square"
    );
}

#[test]
fn a_button_with_text_short_of_room_gives_way_only_to_the_minimum() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_tiny_width(),
        MIN_WIDTH,
        "short of room, a button with text gives way down to the minimum, not below"
    );
}

/// Wider than its content, the content stays together in the centre: its ink's middle is the button's.
#[test]
fn the_content_of_a_wide_button_stays_in_its_centre() {
    let (headless, harness) = open();
    let (fill_x, fill_y) = (harness.get_fill_x(), harness.get_fill_y());
    let rows = (fill_y + 4.0) as usize..(fill_y + CONTROL - 4.0) as usize;
    let ground = headless.pixel(fill_x as usize + 2, (fill_y + CONTROL / 2.0) as usize);
    let (first, last) = headless
        .ink_columns(
            fill_x as usize..(fill_x + harness.get_fill_box()) as usize,
            rows,
            ground,
        )
        .expect("the label is drawn");
    let middle = (first + last) as f32 / 2.0;
    assert!(
        (middle - (fill_x + harness.get_fill_box() / 2.0)).abs() <= CENTRE_TOLERANCE,
        "the content sits in the centre, its middle at {middle}"
    );
}

#[test]
fn a_cut_label_says_its_full_text_in_the_tooltip() {
    let (mut headless, harness) = open();
    let y = harness.get_long_y() + 4.0;
    rest_at(&mut headless, 10.0, y);
    assert!(
        harness.get_long_tooltip(),
        "a cut label says its full text in the tooltip"
    );
}

/// Taller than a `large` one, and a short label still gets its minimum width.
#[test]
fn the_hero_button_is_taller_and_keeps_its_own_minimum_width() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_hero_height(),
        HERO_HEIGHT,
        "the hero button is 40 px tall"
    );
    assert!(
        harness.get_hero_width() >= HERO_MIN_WIDTH,
        "a short hero label keeps the hero minimum width, got {}",
        harness.get_hero_width()
    );
}

/// With no tooltip of its own, after the delay.
#[test]
fn an_icon_only_button_says_its_accessible_label_as_tooltip() {
    let (mut headless, harness) = open();
    rest_at(
        &mut headless,
        harness.get_square_x() + CONTROL / 2.0,
        harness.get_square_y() + CONTROL / 2.0,
    );
    assert!(
        harness.get_square_tooltip(),
        "an icon-only button says its accessible label as tooltip"
    );
}

#[test]
fn tab_skips_a_button_that_is_not_focusable() {
    let (mut headless, harness) = open();
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        !harness.get_skip_focused(),
        "Tab skips a button that is not focusable"
    );
    assert!(harness.get_short_focused(), "Tab reaches the next button");
}

#[test]
fn enter_and_space_activate_the_focused_button() {
    let (mut headless, harness) = open();
    // Tab gives the short button the focus.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_short_clicks(), 1, "Enter activates it");
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_short_clicks(), 2, "Space activates it");
}

#[test]
fn a_click_runs_a_button_out_of_the_tab_order_without_focusing_it() {
    let (mut headless, harness) = open();
    headless.click(10.0, CONTROL / 2.0);
    headless.settle();
    assert_eq!(harness.get_skip_clicks(), 1, "a click runs it");
    assert!(!harness.get_skip_focused(), "a click takes no focus");
}

/// Its control keeps the focus and has its keys on it: drawn as the keyboard's, its tooltip shows at once.
#[test]
fn a_button_focused_by_its_control_says_its_tooltip_at_once() {
    let (mut headless, harness) = open();
    harness.set_hold(true);
    headless.settle();
    assert!(
        harness.get_held_tooltip(),
        "focused by its control, it says its tooltip at once"
    );
}

/// A link hugs its word: `button-pad-x-link` (4) each side instead of `button-pad-x` (10), and no minimum width.
#[test]
fn a_link_hugs_its_word() {
    let (_headless, harness) = open();

    assert_eq!(
        harness.get_plain_width() - harness.get_link_width(),
        LINK_PAD_LOSS,
        "a link's padding is tighter than a button's, the same label"
    );
    assert!(
        harness.get_short_link_width() < MIN_WIDTH,
        "a short link is narrower than a button's minimum, got {}",
        harness.get_short_link_width()
    );
}

/// A theme switched at run time reaches the fill of a secondary button (`Theme.control`): the fill glides to the new
/// colour in `Motion.fast`, as a hover does, and has arrived past it.
#[test]
fn a_theme_switched_at_run_time_reaches_the_fill() {
    let (mut headless, harness) = open();
    let (x, y) = (
        (harness.get_fill_x() + FILL_INSET) as usize,
        (harness.get_fill_y() + CONTROL / 2.0) as usize,
    );
    let theme = harness.global::<Theme>();
    assert_eq!(
        headless.pixel(x, y),
        rgba(theme.get_control()),
        "the dark fill"
    );
    theme.set_mode(ThemeMode::Light);
    headless.wait(PAST_FAST);
    assert_eq!(
        headless.pixel(x, y),
        rgba(theme.get_control()),
        "the light fill"
    );
}
