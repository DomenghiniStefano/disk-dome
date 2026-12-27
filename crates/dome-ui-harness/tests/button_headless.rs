//! The Button off screen (`crates/dome-ui/ui/components/button/button.slint`), on its test window `KitButtonHarness`:
//! the minimum width, a label too long for its box (cut, with its full text in the tooltip) and never below the
//! minimum, the full width with the content in its centre, the leading and the trailing icon, the square icon-only
//! button, Enter and Space, a button out of the Tab order that a click does not focus, one drawn as focused for the
//! control that keeps the focus, a link that hugs its word; a busy button that keeps its width, ignores every press,
//! steps no fill under the pointer, hides its count and trailing icon with its label and says it is working; a disabled
//! one that ignores a click, the keys and a screen reader's press and says why; a count badge counted in the width and
//! said as the value, an expandable button saying whether its panel is open; and each variant's fill at rest, hovered
//! and pressed; a theme switched at run time reaching the fill.

use crate::generated::{KitButtonHarness, Theme, ThemeMode};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description, named, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-button-harness");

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
/// How far inside a button the pointer goes and its fill is read: past the rounded corner, short of the label.
const INSIDE: f32 = 4.0;
/// `Size.ring`: a busy button's ring, centred on it.
const RING: f32 = 16.0;
/// `Spacing.label-gap` and `Size.badge-pad-x`: a badge adds at least the gap and its two paddings.
const LABEL_GAP: f32 = 6.0;
const BADGE_PAD: f32 = 4.0;
/// A point far from every button, where the pointer rests to leave no hover.
const AWAY: (f32, f32) = (900.0, 580.0);

/// The test window shown and drawn once.
fn open() -> (Headless, KitButtonHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitButtonHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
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
/// The middle of a button of the states row, `INSIDE` from its left edge.
fn in_states_row(harness: &KitButtonHarness, x: f32) -> (f32, f32) {
    (x + INSIDE, harness.get_states_y() + CONTROL / 2.0)
}

/// The button whose count badge says 3: the one of the «Columns» buttons that a screen reader hears with a value.
fn counted(harness: &KitButtonHarness) -> ElementHandle {
    named(harness, "Columns", AccessibleRole::Button)
        .into_iter()
        .find(|button| button.accessible_value().as_deref() == Some("3"))
        .expect("the counted button says its count as its value")
}

/// Busy, a button keeps its width (`docs/screens.md` § 5, the states table): with no icon its label hides, its room
/// kept, under the ring.
#[test]
fn a_busy_button_keeps_its_width() {
    let (mut headless, harness) = open();
    let at_rest = harness.get_busy_width();

    harness.set_working(true);
    headless.settle();
    assert_eq!(
        harness.get_busy_width(),
        at_rest,
        "busy, the button keeps its width"
    );
}

/// Busy, a click does nothing, nor do Enter and Space once the click gave it the focus.
#[test]
fn a_busy_button_ignores_a_click_and_the_keys() {
    let (mut headless, harness) = open();
    harness.set_working(true);
    headless.settle();

    let (x, y) = in_states_row(&harness, harness.get_busy_x());
    headless.click(x, y);
    headless.settle();
    headless.press_key(Key::Return);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_busy_clicks(), 0, "a busy button does nothing");
}

/// Busy, a screen reader hears that it is working.
#[test]
fn a_busy_button_tells_a_screen_reader_it_is_working() {
    let (mut headless, harness) = open();
    harness.set_working(true);
    headless.settle();

    assert_eq!(
        description(&harness, "Export the list", AccessibleRole::Button),
        "Working"
    );
}

/// Busy, the button is inert as MUI's LoadingButton: its fill stays `control` under the pointer and pressed, so a click
/// does not look taken.
#[test]
fn a_busy_button_steps_no_fill_under_the_pointer() {
    let (mut headless, harness) = open();
    let control = rgba(harness.global::<Theme>().get_control());
    harness.set_working(true);
    headless.settle();

    let (x, y) = in_states_row(&harness, harness.get_busy_x());
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(
        near(headless.pixel(x as usize, y as usize), control),
        "hovered, a busy button keeps its rest fill"
    );
    headless.press(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(
        near(headless.pixel(x as usize, y as usize), control),
        "pressed, too"
    );
    headless.release(x, y);
}

/// Busy with no leading icon, the count and the trailing icon hide with the label: right of the centred ring the
/// button shows its fill alone.
#[test]
fn a_busy_button_hides_its_count_and_trailing_icon() {
    let (mut headless, harness) = open();
    let control = rgba(harness.global::<Theme>().get_control());
    harness.set_working(true);
    headless.settle();

    let (x, width) = (harness.get_busy_end_x(), harness.get_busy_end_width());
    let top = harness.get_states_y();
    let columns = (x + (width + RING) / 2.0 + 1.0) as usize..(x + width - INSIDE) as usize;
    let rows = (top + INSIDE) as usize..(top + CONTROL - INSIDE) as usize;
    assert!(
        headless
            .pixels_in(columns, rows)
            .into_iter()
            .all(|pixel| near(pixel, control)),
        "nothing but the fill right of the ring"
    );
}

/// Disabled, a click does nothing and takes no focus, so Enter and Space after it reach nothing.
#[test]
fn a_disabled_button_ignores_a_click_and_the_keys() {
    let (mut headless, harness) = open();

    let (x, y) = in_states_row(&harness, harness.get_off_x());
    headless.click(x, y);
    headless.settle();
    headless.press_key(Key::Return);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_off_clicks(),
        0,
        "a disabled button does nothing"
    );
}

/// Disabled, a screen reader's press does nothing either.
#[test]
fn a_disabled_button_ignores_a_screen_readers_press() {
    let (mut headless, harness) = open();

    only(&harness, "Delete", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(
        harness.get_off_clicks(),
        0,
        "a disabled button ignores a screen reader's press"
    );
}

/// Disabled, it still says why on hover.
#[test]
fn a_disabled_button_says_its_reason_on_hover() {
    let (mut headless, harness) = open();

    let (x, y) = in_states_row(&harness, harness.get_off_x());
    rest_at(&mut headless, x, y);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("Nothing is selected"),
        "a disabled button says why"
    );
}

/// A count badge after the label widens the button by at least the gap and the badge's two paddings: the same label
/// without it (`plain`) is narrower.
#[test]
fn a_count_badge_widens_the_button() {
    let (_headless, harness) = open();

    let added = harness.get_count_width() - harness.get_plain_width();
    assert!(
        added > LABEL_GAP + 2.0 * BADGE_PAD,
        "the badge is counted in the width, it added {added}"
    );
}

/// A screen reader hears the count as the button's value.
#[test]
fn a_count_badge_is_the_buttons_value() {
    let (_headless, harness) = open();

    assert_eq!(counted(&harness).accessible_value().as_deref(), Some("3"));
}

/// A button that opens a panel tells a screen reader whether the panel is open.
#[test]
fn an_expandable_button_says_whether_its_panel_is_open() {
    let (mut headless, harness) = open();
    assert_eq!(counted(&harness).accessible_expandable(), Some(true));
    assert_eq!(counted(&harness).accessible_expanded(), Some(false));

    harness.set_panel_open(true);
    headless.settle();
    assert_eq!(
        counted(&harness).accessible_expanded(),
        Some(true),
        "open, the panel is said expanded"
    );
}

/// Each filled variant steps its fill under the pointer and pressed (`StateLook.accent`, `control`, `danger`); a ghost
/// button has none at rest and lays the veil over its ground (`docs/screens.md` § 5, the states table).
#[test]
fn each_variant_steps_its_fill_under_the_pointer_and_pressed() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let ground = headless.pixel(AWAY.0 as usize, AWAY.1 as usize);
    let veil = |colour: slint::Color| over(rgba(colour), ground);
    let steps = |rest: slint::Color, hover: slint::Color, pressed: slint::Color| {
        [rgba(rest), rgba(hover), rgba(pressed)]
    };
    let variants = [
        (
            "primary",
            harness.get_primary_x(),
            steps(
                theme.get_accent(),
                theme.get_accent_hover(),
                theme.get_accent_pressed(),
            ),
        ),
        (
            "secondary",
            harness.get_secondary_x(),
            steps(
                theme.get_control(),
                theme.get_control_hover(),
                theme.get_control_pressed(),
            ),
        ),
        (
            "danger",
            harness.get_danger_x(),
            steps(
                theme.get_danger(),
                theme.get_danger_hover(),
                theme.get_danger_pressed(),
            ),
        ),
        (
            "ghost",
            harness.get_ghost_x(),
            [
                ground,
                veil(theme.get_state_hover()),
                veil(theme.get_state_press()),
            ],
        ),
    ];
    let y = harness.get_fills_y() + CONTROL / 2.0;
    let (column, row) = (|x: f32| (x + INSIDE) as usize, y as usize);
    for (name, x, [at_rest, hovered, pressed]) in variants {
        headless.hover(AWAY.0, AWAY.1);
        headless.settle();
        headless.wait(PAST_FAST);
        assert!(
            near(headless.pixel(column(x), row), at_rest),
            "{name} at rest"
        );
        headless.hover(x + INSIDE, y);
        headless.settle();
        headless.wait(PAST_FAST);
        assert!(
            near(headless.pixel(column(x), row), hovered),
            "{name} hovered"
        );
        headless.press(x + INSIDE, y);
        headless.settle();
        headless.wait(PAST_FAST);
        assert!(
            near(headless.pixel(column(x), row), pressed),
            "{name} pressed"
        );
        headless.release(AWAY.0, AWAY.1);
        headless.settle();
    }
}

/// A link short of room gives way down to `button-link-min-w`, not to nothing: a letter or two and the «…» stay.
#[test]
fn a_link_short_of_room_gives_way_only_to_its_minimum() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_tiny_link_width(), harness.get_link_min());
}
