//! The SegmentedControl off screen (`crates/dome-ui/ui/components/segmented-control/segmented-control.slint`), on its
//! test window `KitSegmentedHarness`: the arrow keys (↑ ↓ as ← →), Home and End skip a disabled segment and go round
//! the ends; each control is one Tab stop; a click on a disabled segment chooses nothing and resting on it says why; a
//! segment's shortcut shows in its tooltip; icon-only segments are square and say their text in the tooltip, at once on
//! keyboard focus, and Esc puts it away. Long labels in a narrow box give way and say their full text in the tooltip;
//! the control hugs its segments, or fills its layout's width split equally; `small`, `normal` and `large` take the
//! controls' heights. The Kit forces a hover or a press on the segment after the chosen one. A screen reader hears a
//! radio group of N radio buttons, each named by its text (icon-only too), its place, whether it is chosen, and a
//! disabled one's reason, and its press on a segment of a disabled control chooses nothing; inside a popup the
//! tooltips go to the popup's host.

use crate::generated::KitSegmentedHarness;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, delegated_focus, description, only};
use dome_ui_headless::waits::PAST_TOOLTIP_DELAY;
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-segmented-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.segment-inset`: the frame around the segments.
const INSET: f32 = 2.0;
/// An icon-only segment is square: `Size.control` (28 at normal density) less the inset above and below.
const ICON_SEGMENT: f32 = 28.0 - 2.0 * INSET;

/// Inside a segment, off its centred label: a pixel of the segment's own fill.
const FILL_PROBE: f32 = 8.0;

/// The centre of an icon-only segment, from the control's top.
fn icon_segment(index: u8) -> f32 {
    INSET + ICON_SEGMENT * f32::from(index) + ICON_SEGMENT / 2.0
}

/// `ControlLook.height` at normal density: `small` `control-sm`, the default `normal` `control`, `large` `control-lg`.
const SMALL_HEIGHT: f32 = 24.0;
const NORMAL_HEIGHT: f32 = 28.0;
const LARGE_HEIGHT: f32 = 32.0;

/// The harness shown off screen, its first frames drawn, on this test's thread.
fn open() -> (Headless, KitSegmentedHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSegmentedHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The icon-only control focused by a click, «System» chosen from the keyboard and its tooltip put away with Esc.
fn choose_system_by_keyboard(headless: &mut Headless, harness: &KitSegmentedHarness) {
    let icons_y = harness.get_icons_y() + INSET + 4.0;
    headless.hover(icon_segment(0), harness.get_icons_y() + 200.0);
    headless.click(icon_segment(0), icons_y);
    headless.hover(icon_segment(0), harness.get_icons_y() + 200.0);
    headless.settle();
    headless.press_key(Key::RightArrow);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
}

#[test]
fn the_three_sizes_take_the_controls_heights() {
    let (_headless, harness) = open();

    assert_eq!(
        harness.get_text_height(),
        NORMAL_HEIGHT,
        "`normal` is `control` tall"
    );
    assert_eq!(
        harness.get_small_height(),
        SMALL_HEIGHT,
        "`small` is `control-sm` tall"
    );
    assert_eq!(
        harness.get_large_height(),
        LARGE_HEIGHT,
        "`large` is `control-lg` tall"
    );
}

#[test]
fn long_labels_give_way_to_their_box() {
    let (_headless, harness) = open();

    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "long labels give way to their box"
    );
}

#[test]
fn a_control_hugs_its_segments_or_fills_its_layouts_width_split_equally() {
    let (headless, harness) = open();

    // Widths: hugging stays narrower than the panel; filling takes it all.
    assert!(
        harness.get_hug_width() < harness.get_panel(),
        "a hugging control keeps its own width"
    );
    assert_eq!(
        harness.get_fill_width(),
        harness.get_panel(),
        "a filling control takes its layout's width"
    );
    // Filling, the two segments are equal: the chosen first one's fill ends at the middle.
    let half = (harness.get_panel() - 2.0 * INSET) / 2.0;
    let y = harness.get_fill_y() + INSET + 2.0;
    let pixel = |x: f32| headless.pixel(x as usize, y as usize);
    let chosen = pixel(INSET + FILL_PROBE);
    assert_eq!(
        pixel(INSET + half - 2.0),
        chosen,
        "the first segment reaches the middle"
    );
    assert_ne!(pixel(INSET + half + 2.0), chosen, "and stops there");
}

#[test]
fn a_cut_label_says_its_full_text_in_its_tooltip() {
    let (mut headless, harness) = open();

    // A cut label says its full text in the tooltip.
    headless.hover(INSET + FILL_PROBE, harness.get_long_y() + INSET + 4.0);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(
        harness.get_long_tooltip(),
        0,
        "a cut label says its full text"
    );
}

#[test]
fn a_segments_shortcut_shows_in_its_tooltip() {
    let (mut headless, harness) = open();

    // A whole label with a shortcut says the shortcut (Tree, the last text segment): with neither it would say
    // nothing.
    headless.hover(
        harness.get_text_width() - INSET - FILL_PROBE,
        harness.get_text_y() + INSET + 4.0,
    );
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(
        harness.get_text_tooltip(),
        3,
        "a segment's shortcut shows in its tooltip"
    );
}

#[test]
fn the_arrows_home_and_end_skip_a_disabled_segment_and_go_round() {
    let (mut headless, harness) = open();

    // The keyboard on the text segments: Table, Both (disabled), Map, Tree.
    headless.click(INSET + 4.0, harness.get_text_y() + INSET + 4.0);
    assert_eq!(harness.get_text_current_index(), 0);
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        2,
        "→ skips the disabled segment"
    );
    headless.press_key(Key::LeftArrow);
    assert_eq!(harness.get_text_current_index(), 0, "← skips it too");
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "← on the first goes round"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        0,
        "→ on the last goes round"
    );
    headless.press_key(Key::End);
    assert_eq!(harness.get_text_current_index(), 3);
    headless.press_key(Key::Home);
    assert_eq!(harness.get_text_current_index(), 0);
}

#[test]
fn icon_only_segments_are_square() {
    let (_headless, harness) = open();

    // Icon-only segments are square: three of them in the frame.
    assert_eq!(
        harness.get_icons_width(),
        3.0 * ICON_SEGMENT + 2.0 * INSET,
        "icon-only segments are square"
    );
}

#[test]
fn a_click_on_a_disabled_segment_chooses_nothing() {
    let (mut headless, harness) = open();

    // A click on the disabled icon segment chooses nothing.
    let icons_y = harness.get_icons_y() + INSET + 4.0;
    headless.click(icon_segment(1), icons_y);
    headless.settle();
    assert_eq!(harness.get_icons_current_index(), 0);
    assert_eq!(harness.get_icons_selections(), 0);
}

#[test]
fn resting_on_a_disabled_segment_says_why() {
    let (mut headless, harness) = open();

    // Resting on a disabled segment says why: «Both» is not icon-only and its label is whole, so only its `tooltip`
    // can make one show.
    headless.hover(
        harness.get_text_both_x() + FILL_PROBE,
        harness.get_text_y() + INSET + 4.0,
    );
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_text_tooltip(), 1, "a disabled segment says why");
}

#[test]
fn resting_on_an_icon_only_segment_shows_its_text() {
    let (mut headless, harness) = open();
    let icons_y = harness.get_icons_y() + INSET + 4.0;

    // Resting on an icon-only segment shows its text.
    headless.hover(icon_segment(2), icons_y);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(
        harness.get_icons_tooltip(),
        2,
        "an icon-only segment says its text"
    );
}

#[test]
fn keyboard_focus_shows_the_chosen_segments_tooltip_and_esc_puts_it_away() {
    let (mut headless, harness) = open();
    let icons_y = harness.get_icons_y() + INSET + 4.0;
    // A tooltip already shown by resting on «System», as in the test above.
    headless.hover(icon_segment(2), icons_y);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();

    // From the keyboard, the chosen segment's tooltip shows at once; Esc puts it away.
    headless.hover(icon_segment(0), harness.get_icons_y() + 200.0);
    headless.click(icon_segment(0), icons_y);
    headless.hover(icon_segment(0), harness.get_icons_y() + 200.0);
    headless.settle();
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        harness.get_icons_current_index(),
        2,
        "→ skips the disabled segment"
    );
    assert_eq!(harness.get_icons_selections(), 1);
    assert_eq!(
        harness.get_icons_tooltip(),
        2,
        "keyboard focus shows the tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_icons_tooltip(), -1, "Esc puts it away");
}

#[test]
fn each_control_is_one_tab_stop() {
    let (mut headless, harness) = open();
    // The focus on the icon-only control, as in the test above.
    choose_system_by_keyboard(&mut headless, &harness);

    // One Tab stop per control: Shift+Tab goes back to the text segments, whose arrows then answer.
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        2,
        "Shift+Tab reaches the control before: one Tab stop each"
    );
}

#[test]
fn up_and_down_choose_as_left_and_right() {
    let (mut headless, harness) = open();
    // Back on the text segments, «Map» chosen, as in the test above.
    choose_system_by_keyboard(&mut headless, &harness);
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.press_key(Key::RightArrow);

    // ↑ and ↓ choose as ← and →.
    headless.press_key(Key::UpArrow);
    assert_eq!(
        harness.get_text_current_index(),
        0,
        "↑ chooses the previous segment"
    );
    headless.press_key(Key::DownArrow);
    assert_eq!(
        harness.get_text_current_index(),
        2,
        "↓ chooses the next segment"
    );
}

#[test]
fn the_kit_forces_the_segment_after_the_chosen_one() {
    let (headless, harness) = open();

    // Three equal segments filling the panel, the first chosen, the Kit's hover forced: it shows on the second only.
    let third = (harness.get_panel() - 2.0 * INSET) / 3.0;
    let y = harness.get_forced_y() + INSET + 2.0;
    let pixel = |index: f32| {
        let x = harness.get_forced_x() + INSET + third * index + FILL_PROBE;
        headless.pixel(x as usize, y as usize)
    };
    assert_ne!(
        pixel(1.0),
        pixel(2.0),
        "the forced hover is on the segment after the chosen one"
    );
}

/// A screen reader hears a radio group and how many it holds, then each segment: a radio button named by its text,
/// its place in the group, chosen or not, and a disabled one's reason as its description.
#[test]
fn a_screen_reader_hears_the_group_and_each_segment() {
    let (_headless, harness) = open();

    let view = only(&harness, "View", AccessibleRole::RadioGroup);
    assert_eq!(
        view.accessible_item_count(),
        Some(4),
        "the group says how many"
    );

    let both = only(&harness, "Both", AccessibleRole::RadioButton);
    assert_eq!(both.accessible_item_index(), Some(1), "each says its place");
    assert_eq!(both.accessible_enabled(), Some(false));
    assert_eq!(
        both.accessible_description().as_deref(),
        Some("Not now"),
        "a disabled segment says why"
    );
    let tree = only(&harness, "Tree", AccessibleRole::RadioButton);
    assert_eq!(tree.accessible_item_index(), Some(3));
    assert_eq!(tree.accessible_checked(), Some(false));

    // Icon only, the text is still its name; the chosen one is said checked.
    let dark = only(&harness, "Dark", AccessibleRole::RadioButton);
    assert_eq!(dark.accessible_checkable(), Some(true));
    assert_eq!(
        dark.accessible_checked(),
        Some(true),
        "the chosen one is checked"
    );
}

/// Inside a popup the tooltips go to the popup's host: this window has none for it, so resting on the segment shows
/// its tooltip and the window draws no bubble under the popup.
#[test]
fn inside_a_popup_the_tooltip_goes_to_its_host() {
    let (mut headless, harness) = open();

    headless.hover(FILL_PROBE, harness.get_hosted_y() + INSET + 4.0);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_hosted_tooltip(), 0, "the tooltip shows");
    assert_eq!(bubble(&harness), None, "the window does not draw it");
}

/// A screen reader's press on a segment of a disabled control chooses nothing: the group's `enabled` is read on every
/// way in, not only by the pointer and the keys.
#[test]
fn a_screen_readers_press_on_a_disabled_controls_segment_does_nothing() {
    let (mut headless, harness) = open();

    only(&harness, "Off second", AccessibleRole::RadioButton).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(
        harness.get_off_current_index(),
        0,
        "the first segment stays chosen"
    );
    assert_eq!(harness.get_off_selections(), 0, "nothing is said");
}

/// A screen reader follows the keys: on the control it is on the chosen segment, and an arrow takes it to the next one
/// chosen, past the disabled «Both» (Narrator says each segment as the arrows reach it).
#[test]
fn a_screen_reader_follows_the_keys_from_segment_to_segment() {
    let (mut headless, harness) = open();

    headless.click(INSET + 4.0, harness.get_text_y() + INSET + 4.0);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Table"),
        "on the chosen segment, not the group"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Map"),
        "→ takes it to the next segment"
    );
}

/// Without `wrap-around`, ← on the first segment and → on the last stay where they are.
#[test]
fn without_wrap_around_the_arrows_stop_at_the_ends() {
    let (mut headless, harness) = open();

    headless.click(INSET + 4.0, harness.get_stopping_y() + INSET + 4.0);
    headless.press_key(Key::LeftArrow);
    assert_eq!(harness.get_stopping_current_index(), 0, "← on the first");
    headless.press_key(Key::End);
    headless.press_key(Key::RightArrow);
    assert_eq!(harness.get_stopping_current_index(), 2, "→ on the last");
}

/// With nothing chosen, Space chooses the first enabled segment, as the radio group does.
#[test]
fn with_nothing_chosen_space_chooses_the_first_enabled_segment() {
    let (mut headless, harness) = open();
    harness.invoke_focus_unchosen();
    headless.settle();

    assert_eq!(harness.get_unchosen_current_index(), -1, "nothing chosen");
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_unchosen_current_index(),
        1,
        "Space chooses the first enabled segment"
    );
}

#[test]
fn with_nothing_chosen_enter_chooses_the_first_enabled_segment() {
    let (mut headless, harness) = open();
    harness.invoke_focus_unchosen();
    headless.settle();

    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_unchosen_current_index(), 1);
}

/// A screen reader hears a segment's shortcut, as its tooltip shows it: «Tree» says Ctrl+4.
#[test]
fn a_segment_describes_its_shortcut() {
    let (_headless, harness) = open();
    assert_eq!(
        description(&harness, "Tree", AccessibleRole::RadioButton),
        "Ctrl+4"
    );
}
