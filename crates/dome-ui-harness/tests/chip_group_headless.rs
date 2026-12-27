//! The ChipGroup off screen (`crates/dome-ui/ui/components/chip/chip-group.slint`), on its test window
//! `KitChipGroupHarness`: one Tab stop, landing on the first enabled chip; the arrows move the keys without flipping a
//! chip and skip a disabled one, Home and End reach the ends; the chip the keys are on says its tooltip; Space flips
//! the focused chip and several stay on; a click flips a chip and brings the keys there, a click on a disabled one does
//! nothing; Delete removes the focused filter chip and the keys go on to the next one, or to the one before when it was
//! the last; a screen reader hears a named group of N chips, each with its place, checkable. Also: the `x`'s tooltip
//! names Delete; a disabled group is no Tab stop and neither a click nor a screen reader flips its chips; chips too wide
//! for one line wrap a line and a gap lower and the group is as tall as its lines; a flip reaches the screen's list;
//! without wrap-around the arrows stop at the ends; Backspace removes, Enter opens and a click on an `x` removes a
//! filter, and the keys stay on their chip when one before it goes out.

use std::rc::Rc;

dome_ui_harness::test_window!("kit-chip-group-harness");

use crate::generated::{ChipGroupItem, KitChipGroupHarness};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, delegated_focus, named, only};
use dome_ui_headless::waits::PAST_TOOLTIP_DELAY;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// The harness's toggle chips: 0 Video, 1 Images (disabled), 2 Audio, 3 Documents.
const VIDEO: i32 = 0;
const AUDIO: i32 = 2;
const DOCUMENTS: i32 = 3;
/// Below a pixel: what layout rounding may move a position.
const PX: f32 = 0.5;

/// The harness shown off screen, its first frames drawn, on this test's thread.
fn open() -> (Headless, KitChipGroupHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitChipGroupHarness::new().expect("the harness compiles");
    // The words (the `x`s' «Remove», «Del») are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The filter chips `texts` in a list the test owns, which drops a chip when the group asks, as a screen does.
fn own_filters(harness: &KitChipGroupHarness, texts: &[&str]) -> Rc<VecModel<ChipGroupItem>> {
    let model = Rc::new(VecModel::from(
        texts
            .iter()
            .map(|text| ChipGroupItem {
                text: (*text).into(),
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    ));
    harness.set_filters(ModelRc::from(model.clone()));
    let list = model.clone();
    harness.on_filter_removed(move |index| {
        list.remove(usize::try_from(index).expect("a chip's place"));
    });
    model
}

/// The texts of the filter chips left.
fn texts(model: &VecModel<ChipGroupItem>) -> Vec<String> {
    model.iter().map(|item| item.text.to_string()).collect()
}

/// Whether a screen reader hears the chip named `text` as on.
fn checked(harness: &KitChipGroupHarness, text: &str) -> bool {
    only(harness, text, AccessibleRole::Button)
        .accessible_checked()
        .unwrap_or_default()
}

/// The middle of `element`, where the accessibility tree has it.
fn centre(element: &ElementHandle) -> (f32, f32) {
    let (at, size) = (element.absolute_position(), element.size());
    (at.x + size.width / 2.0, at.y + size.height / 2.0)
}

/// A click in the middle of the chip named `text`.
fn click_chip(headless: &mut Headless, harness: &KitChipGroupHarness, text: &str) {
    let (x, y) = centre(&only(harness, text, AccessibleRole::Button));
    headless.click(x, y);
    headless.settle();
}

/// The filter chips' `x`s, in the chips' order (the only removable chips of the harness).
fn remove_buttons(harness: &KitChipGroupHarness) -> Vec<ElementHandle> {
    named(harness, "Remove", AccessibleRole::Button)
}

/// Tab past the toggle group and the button, into the filter group.
fn tab_to_filters(headless: &mut Headless) {
    headless.key(Key::Tab);
    headless.key(Key::Tab);
    headless.key(Key::Tab);
}

#[test]
fn tab_lands_on_the_first_enabled_chip() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    assert_eq!(harness.get_toggles_focus(), VIDEO);
}

/// The whole group is one stop: the next Tab leaves it for the button after it.
#[test]
fn the_group_is_one_tab_stop() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    headless.key(Key::Tab);
    assert!(
        harness.get_after_focused(),
        "the second Tab reaches the button"
    );
}

/// → moves the keys past the disabled Images to Audio and flips nothing, as Radix's ToggleGroup.
#[test]
fn the_arrows_move_the_keys_without_flipping_a_chip() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    headless.key(Key::RightArrow);
    assert_eq!(
        harness.get_toggles_focus(),
        AUDIO,
        "the disabled chip is skipped"
    );
    assert_eq!(harness.get_toggled_count(), 0, "moving flips no chip");
}

#[test]
fn home_and_end_reach_the_ends() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    headless.key(Key::End);
    assert_eq!(harness.get_toggles_focus(), DOCUMENTS, "End");
    headless.key(Key::Home);
    assert_eq!(harness.get_toggles_focus(), VIDEO, "Home");
}

/// The group holds the focus, and tells the chip its keys are on: that chip's tooltip shows, as a focused chip's.
#[test]
fn the_chip_the_keys_are_on_says_its_tooltip() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    headless.key(Key::End);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(bubble(&harness).as_deref(), Some("Office files and PDFs"));
}

/// Space flips the chip the keys are on; another flipped after it leaves the first on: any number of chips are on.
#[test]
fn space_flips_the_focused_chip_and_several_stay_on() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    headless.key(Key::Space);
    headless.key(Key::RightArrow);
    headless.key(Key::Space);
    assert!(checked(&harness, "Video"), "the first stays on");
    assert!(checked(&harness, "Audio"), "the second is on too");
    assert!(!checked(&harness, "Documents"), "the others stay off");
}

/// A click flips the chip and the keys go on from there.
#[test]
fn a_click_flips_a_chip_and_brings_the_keys_there() {
    let (mut headless, harness) = open();
    click_chip(&mut headless, &harness, "Audio");
    assert!(checked(&harness, "Audio"), "the click flips it");
    headless.key(Key::RightArrow);
    assert_eq!(
        harness.get_toggles_focus(),
        DOCUMENTS,
        "→ goes on from the clicked chip"
    );
}

#[test]
fn a_click_on_a_disabled_chip_flips_nothing() {
    let (mut headless, harness) = open();
    click_chip(&mut headless, &harness, "Images");
    assert_eq!(harness.get_toggled_count(), 0);
    assert!(!checked(&harness, "Images"));
}

/// Delete on the second of three filters removes it, and the keys are then on the chip that took its place: a
/// second Delete removes that one, the first filter stays.
#[test]
fn delete_removes_the_focused_filter_and_the_keys_go_to_the_next() {
    let (mut headless, harness) = open();
    let model = own_filters(&harness, &["A", "B", "C"]);
    headless.settle();
    tab_to_filters(&mut headless);
    headless.key(Key::RightArrow);
    headless.key(Key::Delete);
    assert_eq!(texts(&model), ["A", "C"], "Delete removes the focused chip");
    assert_eq!(harness.get_filters_focus(), 1, "the keys stay at its place");
    headless.key(Key::Delete);
    assert_eq!(
        texts(&model),
        ["A"],
        "the next Delete removes the next chip"
    );
}

/// Delete on the last filter sends the keys to the one before it.
#[test]
fn deleting_the_last_filter_sends_the_keys_to_the_one_before() {
    let (mut headless, harness) = open();
    let model = own_filters(&harness, &["A", "B", "C"]);
    headless.settle();
    tab_to_filters(&mut headless);
    headless.key(Key::End);
    headless.key(Key::Delete);
    assert_eq!(texts(&model), ["A", "B"]);
    assert_eq!(harness.get_filters_focus(), 1, "the keys are on B");
}

/// A screen reader hears the group by the name the screen gives it, how many chips it holds, and each chip's place
/// and that it can be checked.
#[test]
fn a_screen_reader_hears_a_named_group_of_chips_with_their_places() {
    let (_headless, harness) = open();

    let group = only(&harness, "Types", AccessibleRole::Groupbox);
    assert_eq!(group.accessible_item_count(), Some(4));
    let audio = only(&harness, "Audio", AccessibleRole::Button);
    assert_eq!(audio.accessible_item_index(), Some(2));
    assert_eq!(audio.accessible_checkable(), Some(true));
}

/// The `x`'s tooltip names Delete in a group too: the chips are no Tab stops of their own, but the group's Delete removes
/// the chip its keys are on.
#[test]
fn the_xs_tooltip_in_a_group_says_delete() {
    let (mut headless, harness) = open();
    let (x, y) = centre(&remove_buttons(&harness)[0]);
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    let shown = ElementHandle::find_by_element_type_name(&harness, "TooltipBubble")
        .find(|bubble| bubble.accessible_label().as_deref() == Some("Remove"))
        .expect("the `x`'s tooltip shows");
    assert_eq!(shown.accessible_description().as_deref(), Some("Del"));
}

/// A disabled group takes no focus: Tab goes past it to the button after it.
#[test]
fn a_disabled_group_is_no_tab_stop() {
    let (mut headless, harness) = open();
    harness.set_toggles_enabled(false);
    headless.settle();
    headless.key(Key::Tab);
    assert!(
        harness.get_after_focused(),
        "the first Tab reaches the button"
    );
}

#[test]
fn a_click_on_a_disabled_groups_chip_flips_nothing() {
    let (mut headless, harness) = open();
    harness.set_toggles_enabled(false);
    headless.settle();
    click_chip(&mut headless, &harness, "Audio");
    assert_eq!(harness.get_toggled_count(), 0);
    assert!(!checked(&harness, "Audio"));
}

/// A screen reader's press on a chip of a disabled group flips nothing, as on the other roving groups.
#[test]
fn a_screen_readers_press_on_a_disabled_groups_chip_does_nothing() {
    let (mut headless, harness) = open();
    harness.set_toggles_enabled(false);
    headless.settle();
    only(&harness, "Audio", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_toggled_count(), 0);
    assert!(!checked(&harness, "Audio"));
}

/// Two chips too wide for one line of the narrow group: the second starts the next line, a line and a gap lower.
#[test]
fn the_chips_wrap_onto_the_next_line() {
    let (_headless, harness) = open();
    let first = only(&harness, "Compressed archives", AccessibleRole::Button).absolute_position();
    let second = only(&harness, "Executable programs", AccessibleRole::Button).absolute_position();
    assert!(
        (second.x - first.x).abs() < PX,
        "the second line starts at the left"
    );
    let step = harness.get_line_height() + harness.get_line_gap();
    assert!(
        (second.y - first.y - step).abs() < PX,
        "one line and one gap lower: {} → {}",
        first.y,
        second.y
    );
}

/// The narrow group is as tall as its two lines: the second is not clipped, and no band is left under it.
#[test]
fn the_group_is_as_tall_as_its_lines() {
    let (_headless, harness) = open();
    let lines = 2.0 * harness.get_line_height() + harness.get_line_gap();
    assert!(
        (harness.get_narrow_height() - lines).abs() < PX,
        "{} for two lines of {}",
        harness.get_narrow_height(),
        lines
    );
}

/// A click's flip is written into the screen's list, and Space on the same chip then turns it off there too.
#[test]
fn a_flip_by_click_or_key_reaches_the_screens_list() {
    let (mut headless, harness) = open();
    let audio = || {
        harness
            .get_toggle_items()
            .row_data(usize::try_from(AUDIO).expect("a chip's place"))
            .expect("Audio is in the list")
            .checked
    };
    click_chip(&mut headless, &harness, "Audio");
    assert!(audio(), "the click turns it on in the list");
    headless.key(Key::Space);
    assert!(!audio(), "Space on it turns it off in the list");
    assert!(!checked(&harness, "Audio"), "and the chip says off");
}

/// Without `wrap-around`, → on the last chip and ← on the first stay where they are.
#[test]
fn without_wrap_around_the_arrows_stop_at_the_ends() {
    let (mut headless, harness) = open();
    harness.set_toggles_wrap(false);
    headless.settle();
    headless.key(Key::Tab);
    headless.key(Key::End);
    headless.key(Key::RightArrow);
    assert_eq!(harness.get_toggles_focus(), DOCUMENTS, "→ on the last");
    headless.key(Key::Home);
    headless.key(Key::LeftArrow);
    assert_eq!(harness.get_toggles_focus(), VIDEO, "← on the first");
}

/// Backspace removes the focused filter, as Delete does.
#[test]
fn backspace_removes_the_focused_filter() {
    let (mut headless, harness) = open();
    let model = own_filters(&harness, &["A", "B", "C"]);
    headless.settle();
    tab_to_filters(&mut headless);
    headless.key(Key::RightArrow);
    headless.key(Key::Backspace);
    assert_eq!(texts(&model), ["A", "C"]);
}

/// Enter on a filter chip asks the screen to open that filter.
#[test]
fn enter_asks_to_open_the_focused_filter() {
    let (mut headless, harness) = open();
    tab_to_filters(&mut headless);
    headless.key(Key::RightArrow);
    headless.key(Key::Return);
    assert_eq!(harness.get_filter_opened(), 1);
}

/// A click on a filter chip's `x` asks to remove that chip.
#[test]
fn a_click_on_a_filters_x_removes_it() {
    let (mut headless, harness) = open();
    let model = own_filters(&harness, &["A", "B", "C"]);
    headless.settle();
    let (x, y) = centre(&remove_buttons(&harness)[1]);
    headless.click(x, y);
    headless.settle();
    assert_eq!(texts(&model), ["A", "C"]);
}

/// The keys on B, a click on A's `x`: A goes out and the keys stay on B, now the first chip, as Radix keeps the focus
/// on its element (not on C, which took B's place).
#[test]
fn removing_a_chip_before_the_keys_keeps_them_on_their_chip() {
    let (mut headless, harness) = open();
    let model = own_filters(&harness, &["A", "B", "C"]);
    headless.settle();
    tab_to_filters(&mut headless);
    headless.key(Key::RightArrow);
    let (x, y) = centre(&remove_buttons(&harness)[0]);
    headless.click(x, y);
    headless.settle();
    assert_eq!(texts(&model), ["B", "C"]);
    assert_eq!(harness.get_filters_focus(), 0, "the keys are still on B");
}

/// A screen reader follows the keys: Tab puts it on the first chip, not the group, and an arrow takes it to the next
/// enabled one (Narrator says each chip as the arrows reach it).
#[test]
fn a_screen_reader_follows_the_keys_from_chip_to_chip() {
    let (mut headless, harness) = open();
    headless.key(Key::Tab);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Video"),
        "on the chip the keys are on"
    );
    headless.key(Key::RightArrow);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Audio"),
        "→ takes it past the disabled chip"
    );
}

/// In a disabled group a disabled chip fades once, as its siblings: «Images» (disabled) and «Video», both off, show
/// the same faded fill (one `Opacity.disabled`, not two).
#[test]
fn a_disabled_chip_in_a_disabled_group_fades_once() {
    let (mut headless, harness) = open();
    harness.set_toggles_enabled(false);
    headless.settle();

    // Inside a chip's padding, at its middle: its fill alone.
    let fill = |text: &str| {
        let chip = only(&harness, text, AccessibleRole::Button);
        let (at, size) = (chip.absolute_position(), chip.size());
        headless.pixel((at.x + 2.0) as usize, (at.y + size.height / 2.0) as usize)
    };
    assert_eq!(fill("Images"), fill("Video"));
}

/// A filter bar: in a row only as wide as the group beside it asks, a button with a long label keeps the width it asks;
/// the group gives way first, its chips wrapping.
#[test]
fn a_group_gives_way_before_the_button_beside_it() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_clear_width(), harness.get_clear_preferred());
}

/// Delete on B, whose place C takes, C disabled: the keys go on to D, the nearest enabled chip after it, not back to
/// the first chip; the next Delete removes D.
#[test]
fn after_a_removal_the_keys_skip_a_disabled_chip_to_the_nearest() {
    let (mut headless, harness) = open();
    let model = own_filters(&harness, &["A", "B", "C", "D"]);
    let mut c = model.row_data(2).expect("C is in the list");
    c.disabled = true;
    model.set_row_data(2, c);
    headless.settle();
    tab_to_filters(&mut headless);
    headless.key(Key::RightArrow);
    headless.key(Key::Delete);
    assert_eq!(harness.get_filters_focus(), 2, "the keys are on D");
    headless.key(Key::Delete);
    assert_eq!(texts(&model), ["A", "C"], "the next Delete removes D");
}
