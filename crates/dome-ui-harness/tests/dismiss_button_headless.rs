//! The DismissButton off screen (`crates/dome-ui/ui/components/dismiss-button/dismiss-button.slint`), on its test
//! window `KitDismissButtonHarness`: both sizes are squares of their token, a click, Enter and Space say `clicked`, a
//! disabled one says nothing and still shows its tooltip, the pointer lays the hover veil and a stronger ink on it, its
//! tooltip says its label after the delay and at once on keyboard focus (Esc puts it away), one out of the Tab order
//! is skipped by Tab and keeps the focus where it was when clicked, and a screen reader hears a button named by its
//! label (a disabled one ignores its press); its tooltip shortcut is said beside the label.

dome_ui_harness::test_window!("kit-dismiss-button-harness");

use crate::generated::{KitDismissButtonHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY, SHORT_OF_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// The harness's geometry, from the tokens it is built with (normal density).
/// `space-48`: where the row starts, from the window's corner.
const MARGIN: f32 = 48.0;
/// `control-sm`: the row's height and the `normal` size's side.
const NORMAL: f32 = 24.0;
/// `dismiss-sm`: the `small` size's side.
const SMALL: f32 = 16.0;
/// `icon`: the `normal` size's icon, centred, leaving (24 − 16) / 2 of fill around it.
const ICON: f32 = 16.0;

fn open(headless: &mut Headless) -> KitDismissButtonHarness {
    let harness = KitDismissButtonHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_margin(), MARGIN);
    assert_eq!(harness.get_row_height(), NORMAL);
    harness
}

/// The middle of the row, where every button of the harness is centred.
fn middle() -> f32 {
    MARGIN + NORMAL / 2.0
}

/// The strongest ink inside the `normal` button's icon box: the brightest channel sum (the dark theme's `ink` is
/// brighter than its `ink-muted`).
fn icon_peak(headless: &Headless, x: f32) -> u32 {
    let left = (x + (NORMAL - ICON) / 2.0) as usize;
    let top = (MARGIN + (NORMAL - ICON) / 2.0) as usize;
    (top..top + ICON as usize)
        .flat_map(|y| (left..left + ICON as usize).map(move |x| (x, y)))
        .map(|(x, y)| {
            headless.pixel(x, y)[..3]
                .iter()
                .map(|&c| u32::from(c))
                .sum()
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn both_sizes_are_squares_of_their_token() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    assert_eq!(
        (harness.get_normal_width(), harness.get_normal_height()),
        (NORMAL, NORMAL),
        "`normal` is `control-sm` square"
    );
    assert_eq!(
        (harness.get_small_width(), harness.get_small_height()),
        (SMALL, SMALL),
        "`small` is `dismiss-sm` square"
    );
}

#[test]
fn a_click_enter_and_space_say_clicked() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    headless.click(harness.get_normal_x() + NORMAL / 2.0, middle());
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_normal_clicks(), 1, "a click says `clicked`");
    assert!(harness.get_normal_focus(), "a click takes the focus");

    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_normal_clicks(), 2, "Enter says `clicked`");
    headless.press_key(Key::Space);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_normal_clicks(), 3, "Space says `clicked`");

    headless.click(harness.get_small_x() + SMALL / 2.0, middle());
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_small_clicks(), 1, "the small one too");
}

#[test]
fn a_disabled_one_says_nothing_and_still_shows_its_tooltip() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    let x = harness.get_disabled_x() + NORMAL / 2.0;
    headless.click(x, middle());
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_disabled_clicks(),
        0,
        "a disabled one says nothing"
    );

    headless.hover(x, middle());
    headless.wait(PAST_TOOLTIP_DELAY);
    assert!(
        harness.get_disabled_tooltip(),
        "a disabled one still shows its tooltip"
    );
    assert_eq!(bubble(&harness).as_deref(), Some("Disabled"));
}

#[test]
fn the_pointer_lays_the_veil_and_a_stronger_ink() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    let x = harness.get_normal_x();
    // Inside the fill, above the icon.
    let fill = ((x + NORMAL / 2.0) as usize, (MARGIN + 1.0) as usize);
    let bg = rgba(harness.global::<Theme>().get_bg());
    assert_eq!(
        headless.pixel(fill.0, fill.1),
        bg,
        "no fill at rest: the ground shows"
    );
    let calm = icon_peak(&headless, x);

    headless.hover(x + NORMAL / 2.0, middle());
    headless.wait(PAST_FAST);
    assert_ne!(
        headless.pixel(fill.0, fill.1),
        bg,
        "the hover veil under the pointer"
    );
    assert!(
        icon_peak(&headless, x) > calm,
        "the icon's ink grows stronger under the pointer"
    );
}

#[test]
fn the_tooltip_says_the_label_after_the_delay() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    headless.hover(harness.get_normal_x() + NORMAL / 2.0, middle());
    headless.wait(SHORT_OF_TOOLTIP_DELAY);
    assert!(!harness.get_normal_tooltip(), "not before the delay");
    headless.wait(PAST_TOOLTIP_DELAY);
    assert!(harness.get_normal_tooltip(), "after the delay");
    assert_eq!(bubble(&harness).as_deref(), Some("Close notice"));
}

#[test]
fn the_tooltip_shows_at_once_on_keyboard_focus_and_esc_puts_it_away() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    headless.press_key(Key::Tab);
    headless.wait(PAST_FAST);
    assert!(harness.get_first_focus(), "Tab starts at the first button");
    headless.press_key(Key::Tab);
    headless.wait(PAST_FAST);
    assert!(harness.get_normal_focus(), "Tab reaches it");
    assert!(harness.get_normal_tooltip(), "its tooltip shows at once");

    headless.press_key(Key::Escape);
    headless.wait(PAST_FAST);
    assert!(!harness.get_normal_tooltip(), "Esc puts it away");
    assert!(harness.get_normal_focus(), "and leaves the focus on it");
}

#[test]
fn one_out_of_the_tab_order_is_skipped_and_keeps_the_focus_where_it_was() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    headless.click(harness.get_normal_x() + NORMAL / 2.0, middle());
    headless.wait(PAST_FAST);
    headless.click(harness.get_loose_x() + NORMAL / 2.0, middle());
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_loose_clicks(),
        1,
        "a click still says `clicked`"
    );
    assert!(
        !harness.get_loose_focus(),
        "a click does not take the focus"
    );
    assert!(harness.get_normal_focus(), "the focus stays where it was");

    // From the normal one: the small one, then round to the first button, past the loose and the disabled ones.
    headless.press_key(Key::Tab);
    headless.wait(PAST_FAST);
    headless.press_key(Key::Tab);
    headless.wait(PAST_FAST);
    assert!(
        harness.get_first_focus(),
        "Tab skips the one out of the Tab order and the disabled one"
    );
}

#[test]
fn a_screen_reader_hears_a_button_named_by_its_label() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    let normal = ElementHandle::find_by_accessible_label(&harness, "Close notice")
        .next()
        .expect("a button named by its label");
    assert_eq!(normal.accessible_role(), Some(AccessibleRole::Button));
    normal.invoke_accessible_default_action();
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_normal_clicks(),
        1,
        "a screen reader can invoke it"
    );

    let disabled = ElementHandle::find_by_accessible_label(&harness, "Disabled")
        .next()
        .expect("the disabled one");
    assert_eq!(disabled.accessible_enabled(), Some(false));
}

/// Its `tooltip-shortcut` is said in the bubble beside the label, as «Close tab (Ctrl+W)» in every Windows tab bar.
#[test]
fn the_tooltip_says_the_shortcut_beside_the_label() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    headless.hover(harness.get_loose_x() + NORMAL / 2.0, middle());
    headless.wait(PAST_TOOLTIP_DELAY);
    let shown = ElementHandle::find_by_element_type_name(&harness, "TooltipBubble")
        .next()
        .expect("the tooltip shows");
    assert_eq!(shown.accessible_label().as_deref(), Some("Close tab"));
    assert_eq!(
        shown.accessible_description().as_deref(),
        Some("Ctrl+W"),
        "the bubble says the shortcut"
    );
}

/// A screen reader's press on a disabled one says nothing, as a click does not.
#[test]
fn a_disabled_dismiss_button_ignores_a_screen_readers_press() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    ElementHandle::find_by_accessible_label(&harness, "Disabled")
        .next()
        .expect("the disabled one")
        .invoke_accessible_default_action();
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_disabled_clicks(),
        0,
        "a disabled one says nothing to a screen reader's press"
    );
}

/// A screen reader hears the shortcut the tooltip shows after the button's name: «Close tab», described Ctrl+W.
#[test]
fn a_dismiss_button_describes_its_shortcut() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    assert_eq!(
        description(&harness, "Close tab", AccessibleRole::Button),
        "Ctrl+W"
    );
}
