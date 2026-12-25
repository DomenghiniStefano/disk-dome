//! The choice controls off screen (`crates/dome-ui/ui/components/choice/`), on their test window
//! `KitChoiceHarness`: a check box's row and its `line-strong` edge, the veil when it is hovered or pressed empty, a
//! click and Space flipping it (Enter does not), the indeterminate box ticked by a click and by Space and `toggled`
//! never saying `indeterminate`, a long label cut and said whole in the tooltip (on hover, on keyboard focus, put away
//! by Esc) or wrapped onto more lines beside the box, a disabled box that does not flip and says why; a radio group of
//! one Tab stop, chosen by Space, click and every arrow, skipping its disabled item (which says why) and going round
//! the ends, Enter doing nothing; a switch flipped by click, Space and Enter with its knob sliding, a radio item and
//! the switch saying their tooltip on keyboard focus and putting it away on Esc, and a switch whose label on the left
//! puts it at the end of its row.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{CheckboxState, KitChoiceHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::pixels::{over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.choice-h` (`control-sm`, 24 at normal density) and the row's centre.
const ROW: f32 = 24.0;
const MID: f32 = ROW / 2.0;
/// The box and the circle (`Size.checkbox`, 14 px).
const BOX: f32 = 14.0;
/// The switch's track and knob (`Size.switch-w` × `switch-h`, 28 × 16, `switch-knob` 12): off, the knob sits
/// (16 − 12) / 2 = 2 from the left; on, 28 − 12 − 2 = 14.
const SWITCH_W: f32 = 28.0;
const KNOB_OFF: f32 = 2.0;
const KNOB_ON: f32 = 14.0;
/// The dark theme's colours (`docs/slint.md` › Colour): the box's edge, the `accent` fill, the switch's `control`
/// track. The edge is `line-strong` as the spec's token table gives it, `#6b6e73` since it was raised to 3:1 on every
/// ground.
const LINE_STRONG: [u8; 4] = [0x6b, 0x6e, 0x73, 0xff];
const ACCENT: [u8; 4] = [0x37, 0xc2, 0xbb, 0xff];
const CONTROL: [u8; 4] = [0x23, 0x25, 0x28, 0xff];
/// About half of `Motion.fast`: a slide at an even pace is halfway.
const HALF_FAST: Duration = Duration::from_millis(45);
/// How far a translucent fill's pixel may be from its computed blend, per channel (the renderer rounds).
const BLEND_TOLERANCE: u8 = 2;
/// A point far from every control, where the pointer rests to leave no hover.
const AWAY: (f32, f32) = (900.0, 580.0);

/// Whether a pixel is a blend, give or take the renderer's rounding (`BLEND_TOLERANCE` per channel).
fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter()
        .zip(want)
        .all(|(&a, b)| a.abs_diff(b) <= BLEND_TOLERANCE)
}

/// Moves the pointer away and lets the colours arrive, so a pixel shows the rest look.
fn rest(headless: &mut Headless) {
    headless.hover(AWAY.0, AWAY.1);
    headless.settle();
    headless.wait(PAST_FAST);
}

/// The harness shown off screen.
fn shown() -> (Headless, KitChoiceHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitChoiceHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The centre of the radio group's item at `index`.
fn item_y(harness: &KitChoiceHarness, index: f32) -> f32 {
    harness.get_radio_y() + index * ROW + MID
}

/// From the indeterminate box, clicked for the focus, to the radio group by Tab: past the cut box, its tooltip put
/// away, the wrapped one and the disabled one.
fn tab_to_the_radio_group(headless: &mut Headless, harness: &KitChoiceHarness) {
    headless.click(BOX / 2.0, harness.get_mixed_y() + MID);
    rest(headless);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.press_key(Key::Tab);
    headless.settle();
}

/// Two picks: the first item by Space, then the last by a click, the pointer then away.
fn choose_the_last_item(headless: &mut Headless, harness: &KitChoiceHarness) {
    tab_to_the_radio_group(headless, harness);
    headless.press_key(Key::Space);
    headless.settle();
    headless.click(BOX / 2.0, item_y(harness, 2.0));
    headless.settle();
    rest(headless);
}

/// Two flips of the switch: from the radio group, Tab to it and Space twice.
fn flip_the_switch_twice(headless: &mut Headless, harness: &KitChoiceHarness) {
    tab_to_the_radio_group(headless, harness);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Space);
    headless.settle();
    headless.press_key(Key::Space);
    headless.settle();
    headless.wait(PAST_FAST);
}

/// The row and the box: `choice-h` tall, the box's edge in `line-strong`, nothing inside it at rest.
#[test]
fn an_unchecked_box_is_a_row_with_a_line_strong_edge() {
    let (headless, harness) = shown();

    assert_eq!(harness.get_check_height(), ROW, "a one-line choice row");
    let check_mid = (harness.get_check_y() + MID) as usize;
    assert_eq!(headless.pixel(0, check_mid), LINE_STRONG, "the box's edge");
    let ground = headless.pixel(AWAY.0 as usize, AWAY.1 as usize);
    assert_eq!(
        headless.pixel(1, check_mid),
        ground,
        "an unchecked box is empty"
    );
}

/// A click on the label (the whole row is clickable) checks it; the box fills with `accent`.
#[test]
fn a_click_on_the_label_checks_the_box() {
    let (mut headless, harness) = shown();
    let check_mid = (harness.get_check_y() + MID) as usize;

    headless.click(BOX + 20.0, harness.get_check_y() + MID);
    headless.settle();
    assert_eq!(harness.get_check_state(), CheckboxState::Checked);
    assert_eq!(harness.get_check_flips(), 1, "a click says `toggled`");
    assert_eq!(harness.get_last_state(), CheckboxState::Checked);
    rest(&mut headless);
    assert_eq!(
        headless.pixel(1, check_mid),
        ACCENT,
        "a checked box is filled"
    );
}

/// Space flips it back; Enter does not (it belongs to the dialog's default button, as WAI-ARIA and Radix).
#[test]
fn space_flips_a_check_box_and_enter_does_not() {
    let (mut headless, harness) = shown();
    // Checked by a click first: the box has the focus and one flip.
    headless.click(BOX + 20.0, harness.get_check_y() + MID);
    headless.settle();

    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_check_state(), CheckboxState::Unchecked);
    assert_eq!(harness.get_last_state(), CheckboxState::Unchecked);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_check_state(),
        CheckboxState::Unchecked,
        "Enter does not flip a check box"
    );
    assert_eq!(harness.get_check_flips(), 2);
}

/// Hovered and pressed, an empty box takes the veil over its ground, as every control with no fill at rest; let go away
/// from it, it does not flip.
#[test]
fn a_hovered_or_pressed_empty_box_takes_the_veil() {
    let (mut headless, harness) = shown();
    let check_mid = (harness.get_check_y() + MID) as usize;
    let ground = headless.pixel(AWAY.0 as usize, AWAY.1 as usize);

    let theme = harness.global::<Theme>();
    headless.hover(BOX / 2.0, harness.get_check_y() + MID);
    headless.settle();
    headless.wait(PAST_FAST);
    let hovered = over(rgba(theme.get_state_hover()), ground);
    assert!(
        near(headless.pixel(1, check_mid), hovered),
        "a hovered empty box shows the veil"
    );
    headless.press(BOX / 2.0, harness.get_check_y() + MID);
    headless.settle();
    headless.wait(PAST_FAST);
    let pressed = over(rgba(theme.get_state_press()), ground);
    assert!(
        near(headless.pixel(1, check_mid), pressed),
        "a pressed empty box shows the stronger veil"
    );
    headless.release(AWAY.0, AWAY.1);
    rest(&mut headless);
    assert_eq!(harness.get_check_state(), CheckboxState::Unchecked);
}

/// A click on an indeterminate box ticks it, and `toggled` says `checked`, never `indeterminate`.
#[test]
fn a_click_ticks_an_indeterminate_box() {
    let (mut headless, harness) = shown();

    headless.click(BOX / 2.0, harness.get_mixed_y() + MID);
    headless.settle();
    assert_eq!(harness.get_mixed_state(), CheckboxState::Checked);
    assert_eq!(
        harness.get_mixed_said(),
        CheckboxState::Checked,
        "`toggled` carries `checked`, never `indeterminate`"
    );
}

/// Space ticks it too.
#[test]
fn space_ticks_an_indeterminate_box() {
    let (mut headless, harness) = shown();
    // A click gives the box the focus; then it is set back.
    headless.click(BOX / 2.0, harness.get_mixed_y() + MID);
    headless.settle();

    harness.set_mixed_state(CheckboxState::Indeterminate);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_mixed_state(),
        CheckboxState::Checked,
        "Space ticks an indeterminate box"
    );
}

/// A long label wraps onto more lines, beside the box.
#[test]
fn a_wrapped_label_grows_its_row_beside_the_box() {
    let (headless, harness) = shown();

    assert_eq!(
        headless.pixel(0, (harness.get_wrapped_y() + MID) as usize),
        LINE_STRONG,
        "the box stays beside the label's first line"
    );
    assert!(
        harness.get_wrapped_height() > ROW,
        "a wrapped label grows its row"
    );
}

/// A long label gives way to its box and says its full text in the tooltip.
#[test]
fn a_cut_label_says_its_text_in_the_tooltip() {
    let (mut headless, harness) = shown();

    assert_eq!(harness.get_long_width(), harness.get_narrow_box());
    headless.hover(BOX / 2.0, harness.get_long_y() + MID);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_long_tooltip(),
        "a cut label says its text in the tooltip"
    );
}

/// A disabled box does not flip, and says why on hover.
#[test]
fn a_disabled_box_does_not_flip_and_says_why() {
    let (mut headless, harness) = shown();

    headless.click(BOX / 2.0, harness.get_off_y() + MID);
    headless.settle();
    assert_eq!(harness.get_off_state(), CheckboxState::Unchecked);
    headless.hover(BOX / 2.0, harness.get_off_y() + MID);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(harness.get_off_tooltip(), "a disabled box says why");
}

/// The radio group: nothing chosen, the keyboard stop is the first enabled item.
#[test]
fn a_radio_group_starts_unchosen_with_its_stop_on_the_first_item() {
    let (_headless, harness) = shown();

    assert_eq!(harness.get_radio_index(), -1);
    assert_eq!(harness.get_radio_focus(), 0);
}

/// The keyboard from the indeterminate box: Tab reaches the cut box, which says its label at once and puts it away on
/// Esc.
#[test]
fn keyboard_focus_says_a_cut_labels_tooltip_and_esc_puts_it_away() {
    let (mut headless, harness) = shown();
    // A click gives the indeterminate box the focus, just before the cut one.
    headless.click(BOX / 2.0, harness.get_mixed_y() + MID);
    rest(&mut headless);

    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        harness.get_long_tooltip(),
        "keyboard focus says the tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_long_tooltip(), "Esc puts the tooltip away");
}

/// Two more Tabs (the disabled box skipped) reach the group.
#[test]
fn keyboard_focus_says_a_radio_items_tooltip_and_esc_puts_it_away() {
    let (mut headless, harness) = shown();
    tab_to_the_radio_group(&mut headless, &harness);

    assert_eq!(
        harness.get_radio_tooltip(),
        0,
        "keyboard focus on a radio item says its tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        harness.get_radio_tooltip(),
        -1,
        "Esc puts a radio item's tooltip away"
    );
}

/// In the group Enter does nothing and Space chooses the item the keyboard is on.
#[test]
fn space_chooses_a_radio_item_and_enter_does_not() {
    let (mut headless, harness) = shown();
    tab_to_the_radio_group(&mut headless, &harness);

    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_radio_index(),
        -1,
        "Enter does nothing in a radio group"
    );
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_radio_index(),
        0,
        "Space chooses the item the keyboard is on"
    );
    assert_eq!(harness.get_radio_picks(), 1);
}

#[test]
fn a_click_chooses_a_radio_item_and_moves_the_tab_stop_to_it() {
    let (mut headless, harness) = shown();
    let item = |index: f32| item_y(&harness, index);
    // The first item chosen by Space first: the click is the second pick.
    tab_to_the_radio_group(&mut headless, &harness);
    headless.press_key(Key::Space);
    headless.settle();

    headless.click(BOX / 2.0, item(2.0));
    headless.settle();
    assert_eq!(harness.get_radio_index(), 2, "a click chooses an item");
    assert_eq!(harness.get_radio_picks(), 2);
    assert_eq!(
        harness.get_radio_focus(),
        2,
        "the Tab stop is the chosen item"
    );
    rest(&mut headless);
    assert_eq!(
        headless.pixel(2, item(2.0) as usize),
        ACCENT,
        "the chosen circle is filled"
    );
}

/// ↓ goes round the end; ↓ again skips the disabled item; ↑ goes back and round.
#[test]
fn the_arrows_choose_radio_items_round_the_ends_past_the_disabled_one() {
    let (mut headless, harness) = shown();
    choose_the_last_item(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 0, "the arrows go round the ends");
    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        harness.get_radio_index(),
        2,
        "the arrows skip a disabled item"
    );
    headless.press_key(Key::UpArrow);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 0);
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 2);
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 0, "→ chooses the next item");
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 2);
    assert_eq!(
        harness.get_radio_picks(),
        8,
        "every new choice says `selected`"
    );
}

/// A click on the disabled item chooses nothing; on hover it says why.
#[test]
fn a_disabled_radio_item_is_not_chosen_and_says_why() {
    let (mut headless, harness) = shown();
    let item = |index: f32| item_y(&harness, index);
    // The last item chosen first, so a click that did choose would show.
    choose_the_last_item(&mut headless, &harness);

    headless.click(BOX / 2.0, item(1.0));
    headless.settle();
    assert_eq!(
        harness.get_radio_index(),
        2,
        "a disabled item is not chosen"
    );
    headless.hover(BOX / 2.0, item(1.0));
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_radio_tooltip(), 1, "a disabled item says why");
}

#[test]
fn keyboard_focus_says_a_switchs_tooltip_and_esc_puts_it_away() {
    let (mut headless, harness) = shown();
    tab_to_the_radio_group(&mut headless, &harness);

    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        harness.get_switch_tooltip(),
        "keyboard focus on the switch says its tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(
        !harness.get_switch_tooltip(),
        "Esc puts the switch's tooltip away"
    );
}

/// The group is one Tab stop: Tab leaves it for the switch, which Space turns on.
#[test]
fn a_radio_group_is_one_tab_stop() {
    let (mut headless, harness) = shown();
    tab_to_the_radio_group(&mut headless, &harness);

    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Space);
    headless.settle();
    assert!(
        harness.get_switch_on(),
        "one Tab leaves the group: the switch takes Space"
    );
}

/// The switch: a click turns it on and moves the knob right.
#[test]
fn a_click_turns_the_switch_on_and_slides_its_knob() {
    let (mut headless, harness) = shown();

    assert_eq!(harness.get_knob_x(), KNOB_OFF);
    headless.click(SWITCH_W / 2.0, harness.get_switch_y() + MID);
    headless.settle();
    assert!(harness.get_switch_on(), "a click turns the switch on");
    // Partway through `Motion.fast` the knob is between its two ends: it slides, it does not jump.
    headless.wait(HALF_FAST);
    let sliding = harness.get_knob_x();
    assert!(
        sliding > KNOB_OFF && sliding < KNOB_ON,
        "the knob slides: {sliding} is not between {KNOB_OFF} and {KNOB_ON}"
    );
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_knob_x(),
        KNOB_ON,
        "on, the knob is on the right"
    );
}

/// Space off, Enter on (a switch is a button).
#[test]
fn space_and_enter_flip_the_switch() {
    let (mut headless, harness) = shown();
    // Three flips first: Space twice, then a click that turns it on and leaves it the focus.
    flip_the_switch_twice(&mut headless, &harness);
    headless.click(SWITCH_W / 2.0, harness.get_switch_y() + MID);
    headless.settle();

    headless.press_key(Key::Space);
    headless.settle();
    assert!(!harness.get_switch_on(), "Space turns it off");
    headless.press_key(Key::Return);
    headless.settle();
    assert!(harness.get_switch_on(), "Enter turns it on");
    assert_eq!(harness.get_switch_flips(), 5);
}

/// With the label on the left, the switch fills its row and sits at its end: its `control` track is there.
#[test]
fn a_switch_with_its_label_on_the_left_sits_at_the_rows_end() {
    let (mut headless, harness) = shown();

    assert_eq!(harness.get_left_width(), harness.get_wide_box());
    rest(&mut headless);
    let track_x = (harness.get_wide_box() - SWITCH_W / 2.0) as usize;
    assert_eq!(
        headless.pixel(track_x, (harness.get_left_y() + MID) as usize),
        CONTROL,
        "the switch sits at the row's end"
    );
}
