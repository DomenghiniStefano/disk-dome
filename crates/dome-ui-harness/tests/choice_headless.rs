//! The choice controls off screen (`crates/dome-ui/ui/components/choice/`), on their test window
//! `KitChoiceHarness`: a check box's row and its `line-strong` edge, the veil when it is hovered or pressed empty, a
//! click and Space flipping it (Enter does not; a held Space flips it once), the indeterminate box ticked by a click
//! and by Space and `toggled` never saying `indeterminate`, a long label cut and said whole in the tooltip (on hover,
//! on keyboard focus, put away by Esc) or wrapped onto more lines beside the box, a disabled box that does not flip
//! and says why; a radio group of one Tab stop, chosen by Space, click and every arrow, skipping its disabled item
//! (which says why) and going round the ends, Enter doing nothing; a switch flipped by click, Space and Enter with its
//! knob sliding, a radio item and the switch saying their tooltip on keyboard focus and putting it away on Esc, and a
//! switch whose label on the left puts it at the end of its row. The Kit's nesting: a wrapped box beside a one-line one
//! grows its row to all its lines, a long label under a short one keeps its width, a radio group stretched by a taller
//! neighbour keeps its items together; a click beside a label does nothing; a box without text fits a table row; an
//! off switch's track has a `line-strong` edge; a disabled switch does not flip (nor does a
//! screen reader's press on a disabled box or a disabled group's item) and says why; a screen reader hears each
//! control's role, name, state, tooltip, an indeterminate box as «Partly checked» and a radio item's place; inside a
//! popup the tooltips go to its host.

use std::time::Duration;

dome_ui_harness::test_window!("kit-choice-harness");

use crate::generated::{CheckboxState, KitChoiceHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, delegated_focus, named, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
/// `Size.window-h`: every row of the test window at its preferred height (at 600 the nesting row is squeezed).
const HEIGHT: u32 = 800;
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
/// About half of `Motion.fast`: a slide at an even pace is halfway.
const HALF_FAST: Duration = Duration::from_millis(45);
/// How many times the keyboard repeats a held key in the tests: about a sixth of a second at Windows' pace.
const KEY_REPEATS: u32 = 5;
/// A point far from every control, where the pointer rests to leave no hover.
const AWAY: (f32, f32) = (900.0, 580.0);
/// `Size.row`: a table row, which a box without text must fit.
const TABLE_ROW: f32 = 22.0;
/// Right of every label of the stacked rows, inside the row a layout stretched to the window's width.
const BESIDE: f32 = 600.0;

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
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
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
    let line_strong = rgba(harness.global::<Theme>().get_line_strong());

    assert_eq!(harness.get_check_height(), ROW, "a one-line choice row");
    let check_mid = (harness.get_check_y() + MID) as usize;
    assert_eq!(headless.pixel(0, check_mid), line_strong, "the box's edge");
    let ground = headless.pixel(AWAY.0 as usize, AWAY.1 as usize);
    assert_eq!(
        headless.pixel(1, check_mid),
        ground,
        "an unchecked box is empty"
    );
}

/// A click on the label (part of the target) checks it; the box fills with `accent`.
#[test]
fn a_click_on_the_label_checks_the_box() {
    let (mut headless, harness) = shown();
    let accent = rgba(harness.global::<Theme>().get_accent());
    let check_mid = (harness.get_check_y() + MID) as usize;

    headless.click(BOX + 20.0, harness.get_check_y() + MID);
    headless.settle();
    assert_eq!(harness.get_check_state(), CheckboxState::Checked);
    assert_eq!(harness.get_check_flips(), 1, "a click says `toggled`");
    assert_eq!(harness.get_last_state(), CheckboxState::Checked);
    rest(&mut headless);
    assert_eq!(
        headless.pixel(1, check_mid),
        accent,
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

/// Space held down flips the box once, as Windows and Radix: the key's auto-repeat does nothing.
#[test]
fn holding_space_flips_a_check_box_once() {
    let (mut headless, harness) = shown();
    // Checked by a click first: the box has the focus and one flip.
    headless.click(BOX + 20.0, harness.get_check_y() + MID);
    headless.settle();

    headless.hold_key(Key::Space, KEY_REPEATS);
    assert_eq!(
        harness.get_check_flips(),
        2,
        "a held Space flips the box once"
    );
    assert_eq!(harness.get_check_state(), CheckboxState::Unchecked);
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
    let line_strong = rgba(harness.global::<Theme>().get_line_strong());

    assert_eq!(
        headless.pixel(0, (harness.get_wrapped_y() + MID) as usize),
        line_strong,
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
    let accent = rgba(harness.global::<Theme>().get_accent());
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
        accent,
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
    let control = rgba(harness.global::<Theme>().get_control());

    assert_eq!(harness.get_left_width(), harness.get_wide_box());
    rest(&mut headless);
    let track_x = (harness.get_wide_box() - SWITCH_W / 2.0) as usize;
    assert_eq!(
        headless.pixel(track_x, (harness.get_left_y() + MID) as usize),
        control,
        "the switch sits at the row's end"
    );
}

/// The Kit's nesting: a wrapped box beside a one-line one in a row grows the row to its lines, it is not cut to the
/// one-line box's height (a layout merges its items' maxima across by the smallest). The row also holds a column of two
/// boxes, whose minimum (two rows) lifts any cap: the wrapped box asks for more than that, and gets all of it.
#[test]
fn a_wrapped_box_beside_a_one_line_one_grows_its_row() {
    let (_headless, harness) = shown();

    let lines = harness.get_nested_preferred();
    assert!(
        lines > 2.0 * ROW,
        "the wrapped box asks for {lines}, more than the column of two boxes beside it"
    );
    assert_eq!(
        harness.get_nested_height(),
        lines,
        "the wrapped box beside a one-line one has the whole height of its lines"
    );
}

/// A long radio label wraps beside its circle by default, as the check box's and the switch's (`docs/design-questions.md`,
/// Q5): in a narrow box it takes more than one row.
#[test]
fn a_long_radio_label_wraps_by_default() {
    let (_headless, harness) = shown();

    assert!(
        harness.get_wrapped_radio_height() > ROW,
        "the long item has {} for its lines",
        harness.get_wrapped_radio_height()
    );
}

/// Stretched by a taller neighbour in a row, a radio group keeps its items `choice-h` apart at its top, as a check box
/// keeps its content at the top: its grid does not share the extra height among the items.
#[test]
fn a_stretched_radio_group_keeps_its_items_together() {
    let (_headless, harness) = shown();
    let top = |label: &str| {
        only(&harness, label, AccessibleRole::RadioButton)
            .absolute_position()
            .y
    };

    assert!(
        harness.get_spread_height() > 3.0 * ROW,
        "the neighbour stretches the group"
    );
    assert_eq!(top("Spread second") - top("Spread first"), ROW);
    assert_eq!(top("Spread third") - top("Spread second"), ROW);
}

/// Stacked, a long label under a short one keeps its whole width: the column is not narrowed to the short label.
#[test]
fn a_long_label_under_a_short_one_keeps_its_width() {
    let (_headless, harness) = shown();

    assert_eq!(
        harness.get_column_long_width(),
        harness.get_column_long_preferred(),
        "the long label is not cut to the short one's width"
    );
}

/// A row a layout stretched past its label is not a target there: a click beside the label does nothing.
#[test]
fn a_click_beside_the_label_does_nothing() {
    let (mut headless, harness) = shown();

    headless.click(BESIDE, harness.get_check_y() + MID);
    headless.settle();
    assert_eq!(harness.get_check_flips(), 0, "a click beside the label");
    assert_eq!(harness.get_check_state(), CheckboxState::Unchecked);
}

/// A box without text is the box alone: a table row sets its height.
#[test]
fn a_box_without_text_fits_a_table_row() {
    let (_headless, harness) = shown();

    assert_eq!(harness.get_bare_height(), TABLE_ROW, "as tall as the row");
}

/// Off, the switch's track has a `line-strong` edge: its `control` fill alone is under 3:1 on the ground.
#[test]
fn an_off_switch_has_a_line_strong_edge() {
    let (mut headless, harness) = shown();
    let line_strong = rgba(harness.global::<Theme>().get_line_strong());
    rest(&mut headless);

    assert_eq!(
        headless.pixel(0, (harness.get_switch_y() + MID) as usize),
        line_strong,
        "the off track's edge"
    );
}

/// A disabled switch flips neither by a click nor by a screen reader's press, and says why on hover.
#[test]
fn a_disabled_switch_does_not_flip_and_says_why() {
    let (mut headless, harness) = shown();
    let y = harness.get_off_switch_y() + MID;

    headless.click(SWITCH_W / 2.0, y);
    headless.settle();
    only(&harness, "Follow changes", AccessibleRole::Switch).invoke_accessible_default_action();
    headless.settle();
    assert!(!harness.get_off_switch_on(), "a disabled switch stays off");
    assert_eq!(harness.get_off_switch_flips(), 0);
    headless.hover(SWITCH_W / 2.0, y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_off_switch_tooltip(),
        "a disabled switch says why"
    );
}

/// A screen reader's press on a disabled box does nothing either.
#[test]
fn a_screen_readers_press_on_a_disabled_box_does_nothing() {
    let (mut headless, harness) = shown();

    only(&harness, "Free space", AccessibleRole::Checkbox).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_off_state(), CheckboxState::Unchecked);
}

/// A screen reader's press on an item of a disabled radio group chooses nothing.
#[test]
fn a_screen_readers_press_on_a_disabled_groups_item_does_nothing() {
    let (mut headless, harness) = shown();

    only(&harness, "Off item", AccessibleRole::RadioButton).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_off_radio_index(), -1, "no item is chosen");
    assert_eq!(harness.get_off_radio_picks(), 0, "nothing is said");
}

/// A screen reader hears a check box by its label, whether it is checked, and its tooltip as its description.
#[test]
fn a_screen_reader_hears_a_check_box() {
    let (mut headless, harness) = shown();
    let check = || only(&harness, "Show hidden files", AccessibleRole::Checkbox);
    assert_eq!(check().accessible_checkable(), Some(true));
    assert_eq!(check().accessible_checked(), Some(false));

    headless.click(BOX / 2.0, harness.get_check_y() + MID);
    headless.settle();
    assert_eq!(
        check().accessible_checked(),
        Some(true),
        "checked, it says so"
    );
    assert_eq!(
        only(&harness, "Free space", AccessibleRole::Checkbox)
            .accessible_description()
            .as_deref(),
        Some("The free space shows on a whole drive only"),
        "the tooltip is the description"
    );
}

/// An indeterminate box is not checked, and says «Partly checked» as its value (Slint has no mixed state).
#[test]
fn a_screen_reader_hears_an_indeterminate_box_as_partly_checked() {
    let (_headless, harness) = shown();

    let mixed = only(&harness, "All copies", AccessibleRole::Checkbox);
    assert_eq!(mixed.accessible_checked(), Some(false));
    assert_eq!(mixed.accessible_value().as_deref(), Some("Partly checked"));
}

/// A screen reader hears a radio group and how many it holds, each item's place, whether it is chosen and why a
/// disabled one is off.
#[test]
fn a_screen_reader_hears_a_radio_group_and_its_items() {
    let (mut headless, harness) = shown();
    let group = ElementHandle::find_by_element_type_name(&harness, "RadioGroup")
        .next()
        .expect("the radio group");
    assert_eq!(group.accessible_role(), Some(AccessibleRole::RadioGroup));
    assert_eq!(
        group.accessible_item_count(),
        Some(3),
        "the group says how many"
    );

    let off = only(
        &harness,
        "The folder open in the map",
        AccessibleRole::RadioButton,
    );
    assert_eq!(
        off.accessible_item_index(),
        Some(1),
        "each item says its place"
    );
    assert_eq!(off.accessible_enabled(), Some(false));
    assert_eq!(
        off.accessible_description().as_deref(),
        Some("Zoom the map into a folder first")
    );
    headless.click(BOX / 2.0, item_y(&harness, 2.0));
    headless.settle();
    let last = only(&harness, "The selection", AccessibleRole::RadioButton);
    assert_eq!(
        last.accessible_checked(),
        Some(true),
        "the chosen one is checked"
    );
}

/// A screen reader hears a switch by its label, on or off, and its tooltip as its description.
#[test]
fn a_screen_reader_hears_a_switch() {
    let (mut headless, harness) = shown();
    let switch = || {
        named(&harness, "Live updates", AccessibleRole::Switch)
            .into_iter()
            .find(|switch| {
                switch
                    .accessible_description()
                    .is_some_and(|said| !said.is_empty())
            })
            .expect("the switch with a tooltip")
    };
    assert_eq!(switch().accessible_checked(), Some(false));
    assert_eq!(
        switch().accessible_description().as_deref(),
        Some("The list follows the disk as it changes")
    );

    headless.click(SWITCH_W / 2.0, harness.get_switch_y() + MID);
    headless.settle();
    assert_eq!(switch().accessible_checked(), Some(true), "on, it says so");
}

/// A control that takes a tooltip host: its name, where the pointer rests, and whether its bubble is in the host.
type Hosted = (&'static str, f32, fn(&KitChoiceHarness) -> bool);

/// Inside a popup their tooltips go to the popup's host: each shows, and the window draws no bubble under the popup.
#[test]
fn inside_a_popup_the_tooltips_go_to_its_host() {
    let (mut headless, harness) = shown();
    let y = harness.get_hosted_y() + MID;

    let hosted: [Hosted; 3] = [
        ("box", BOX / 2.0, KitChoiceHarness::get_hosted_check_tooltip),
        (
            "radio item",
            harness.get_hosted_radio_x() + BOX / 2.0,
            |harness| harness.get_hosted_radio_tooltip() == 0,
        ),
        (
            "switch",
            harness.get_hosted_switch_x() + SWITCH_W / 2.0,
            KitChoiceHarness::get_hosted_switch_tooltip,
        ),
    ];
    for (name, x, tooltip_shown) in hosted {
        rest(&mut headless);
        headless.hover(x, y);
        headless.settle();
        headless.wait(PAST_TOOLTIP_DELAY);
        headless.settle();
        let shown = tooltip_shown(&harness);
        assert!(shown, "the {name}'s tooltip shows");
        assert_eq!(
            bubble(&harness),
            None,
            "the window does not draw the {name}'s"
        );
    }
}

/// A screen reader follows the keys: Tab puts it on the item the keys are on, not the group, and an arrow takes it to
/// the next item chosen, past the disabled one (Narrator says each item as the arrows reach it).
#[test]
fn a_screen_reader_follows_the_keys_from_radio_item_to_item() {
    let (mut headless, harness) = shown();
    tab_to_the_radio_group(&mut headless, &harness);

    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("All of C:"),
        "on the first enabled item, none chosen"
    );
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("The selection"),
        "→ takes it to the item chosen"
    );
}

/// Without `wrap-around`, ← on the first item and → on the last stay where they are.
#[test]
fn without_wrap_around_the_radio_arrows_stop_at_the_ends() {
    let (mut headless, harness) = shown();
    harness.invoke_focus_stopping_radio();
    headless.settle();

    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_stopping_radio_index(), 0, "← on the first");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_stopping_radio_index(), 2, "→ on the last");
}

/// End chooses the last enabled item and Home the first, as Radix's roving focus.
#[test]
fn home_and_end_choose_the_first_and_last_radio_item() {
    let (mut headless, harness) = shown();
    tab_to_the_radio_group(&mut headless, &harness);

    headless.press_key(Key::End);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 2, "End");
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(harness.get_radio_index(), 0, "Home");
}

/// A disabled item chosen does not take the keys: Tab lands on the first enabled one, as Radix skips what cannot take
/// the focus.
#[test]
fn tab_skips_a_disabled_chosen_radio_item() {
    let (_headless, harness) = shown();

    assert_eq!(harness.get_stuck_radio_focus(), 0);
}

/// With Windows' «Animation effects» off the knob does not slide: on the next frame after the click it is on the right.
#[test]
fn with_reduced_motion_the_knob_jumps_to_its_end() {
    let (mut headless, harness) = shown();
    harness.set_reduced(true);
    headless.settle();

    headless.click(SWITCH_W / 2.0, harness.get_switch_y() + MID);
    // No time passes: a slide would still be at its start.
    headless.settle();
    assert_eq!(harness.get_knob_x(), KNOB_ON);
}

/// A disabled check box inside what fades it already (`fades-disabled: false`) does not fade again: checked, its box
/// is the whole `accent`.
#[test]
fn a_disabled_box_that_does_not_fade_keeps_its_fill() {
    let (mut headless, harness) = shown();
    rest(&mut headless);
    let accent = rgba(harness.global::<Theme>().get_accent());
    assert_eq!(
        headless.pixel(
            (harness.get_unfaded_x() + 1.0) as usize,
            (harness.get_unfaded_y() + MID) as usize
        ),
        accent
    );
}
