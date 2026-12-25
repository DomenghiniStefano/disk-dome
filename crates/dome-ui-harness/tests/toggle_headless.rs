//! The ToggleButton off screen (`crates/dome-ui/ui/components/toggle-button/toggle-button.slint`), on its test window
//! `KitToggleHarness`: the three sizes are square with an icon only, a text toggle hugs its label and an icon widens
//! it, the outline variant draws its edge, a long label gives way to its box down to a square and says its full text in
//! the tooltip, a click, Space and Enter flip it and say so through `toggled`, and an icon-only toggle reached by Tab
//! says its label in the tooltip, which Esc puts away.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitToggleHarness;
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_TOOLTIP_DELAY;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.control-sm`, `Size.control`, `Size.control-lg` at normal density (`docs/slint.md` › Spacing).
const SMALL: f32 = 24.0;
const NORMAL: f32 = 28.0;
const LARGE: f32 = 32.0;
/// A leading icon adds the icon (16 at normal density) and `label-gap` (6), and takes the 2 px the padding loses on
/// the side with an icon (`button-pad-x` 10 → `button-pad-x-icon` 8).
const ICON_LEAD: f32 = 16.0 + 6.0 - 2.0;

fn open() -> (Headless, KitToggleHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToggleHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

#[test]
fn an_icon_only_toggle_is_square_in_the_three_sizes() {
    let (_headless, harness) = open();

    for (name, width, height, side) in [
        (
            "small",
            harness.get_small_width(),
            harness.get_small_height(),
            SMALL,
        ),
        (
            "normal",
            harness.get_normal_width(),
            harness.get_normal_height(),
            NORMAL,
        ),
        (
            "large",
            harness.get_large_width(),
            harness.get_large_height(),
            LARGE,
        ),
    ] {
        assert_eq!(
            (width, height),
            (side, side),
            "{name}: an icon-only toggle is square"
        );
    }
}

#[test]
fn a_text_toggle_hugs_its_label_and_an_icon_widens_it() {
    let (_headless, harness) = open();

    // Wider than square; an icon widens it by the icon and its gap.
    assert!(
        harness.get_text_width() > NORMAL,
        "a text toggle hugs its label"
    );
    assert_eq!(
        harness.get_icon_text_width() - harness.get_text_width(),
        ICON_LEAD,
        "a leading icon"
    );
}

#[test]
fn the_outline_variant_draws_its_edge_and_a_ghost_toggle_has_none() {
    let (headless, harness) = open();

    // The outline's edge differs from the ground inside it, which has no fill at rest.
    let y = (harness.get_outline_y() + NORMAL / 2.0) as usize;
    let edge = harness.get_outline_x() as usize;
    assert_ne!(
        headless.pixel(edge, y),
        headless.pixel(edge + 4, y),
        "the outline toggle draws its edge"
    );
    let ghost = harness.get_text_x() as usize;
    let ghost_y = (harness.get_text_y() + NORMAL / 2.0) as usize;
    assert_eq!(
        headless.pixel(ghost, ghost_y),
        headless.pixel(ghost + 4, ghost_y),
        "a ghost toggle has no edge"
    );
}

#[test]
fn a_long_label_gives_way_to_its_box_and_says_its_text_in_the_tooltip() {
    let (mut headless, harness) = open();

    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "a long label gives way to its box"
    );
    headless.hover(10.0, harness.get_long_y() + NORMAL / 2.0);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_long_tooltip(),
        "a cut label says its full text in the tooltip"
    );
}

#[test]
fn short_of_room_a_toggle_gives_way_down_to_a_square() {
    let (_headless, harness) = open();

    assert_eq!(
        harness.get_tiny_width(),
        NORMAL,
        "short of room it gives way down to a square, not below"
    );
}

#[test]
fn a_click_space_and_enter_flip_it_and_say_toggled() {
    let (mut headless, harness) = open();

    // A click turns it on, Space off, Enter on again; `toggled` says each new state.
    let flip_y = harness.get_flip_y() + NORMAL / 2.0;
    headless.click(10.0, flip_y);
    headless.settle();
    assert!(harness.get_flip_checked(), "a click turns it on");
    assert_eq!(harness.get_flips(), 1, "a click says `toggled`");
    assert!(
        harness.get_last_toggled(),
        "`toggled` carries the new state"
    );

    headless.press_key(Key::Space);
    headless.settle();
    assert!(!harness.get_flip_checked(), "Space turns it off");
    assert!(
        !harness.get_last_toggled(),
        "`toggled` carries the new state"
    );

    headless.press_key(Key::Return);
    headless.settle();
    assert!(harness.get_flip_checked(), "Enter turns it on");
    assert_eq!(harness.get_flips(), 3, "every flip says `toggled` once");
}

#[test]
fn an_icon_only_toggle_reached_by_tab_says_its_label_until_esc() {
    let (mut headless, harness) = open();

    // A click puts the focus on the last toggle, so Tab goes round to the first, icon only.
    headless.click(10.0, harness.get_flip_y() + NORMAL / 2.0);
    headless.settle();

    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        harness.get_small_tooltip(),
        "an icon-only toggle says its label in the tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_small_tooltip(), "Esc puts the tooltip away");
}
