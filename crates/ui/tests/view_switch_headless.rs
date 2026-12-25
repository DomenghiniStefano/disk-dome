//! The ViewSwitch off screen (`crates/ui/ui/components/view-switch.slint`), on the test window `KitViewSwitchHarness`:
//! 22 px tall in Explore's 28 px bar (20 in compact); «Both» chosen first; a click chooses, the chosen segment in
//! `accent-soft` and a hovered one in `state-hover`, which differ; the arrows, Home and End
//! choose going round; Ctrl+Alt+1 / 2 / 3 choose from the window's content and the other chords pass on; a layout the
//! screen sets shows; a segment's tooltip shows on rest and at once from the keyboard; a screen reader hears a radio
//! group «Layout» of three radio buttons, the chosen one checked.

#![cfg(feature = "kit")]

use diskdome_ui::design_system;
use diskdome_ui::generated::{ExploreView, KitViewSwitchHarness, Size, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::pixels::{over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// 22 px in Explore's bar (`bar-control`), 20 in compact.
const SWITCH_H: f32 = 22.0;
const SWITCH_H_COMPACT: f32 = 20.0;
/// `Size.segment-inset`: the frame around the segments.
const INSET: f32 = 2.0;
/// Inside a segment, past its rounded corner and off its centred content: a pixel of its own fill.
const FILL_PROBE: f32 = 4.0;
/// How far a translucent fill's pixel may be from its computed blend, per channel (the renderer rounds).
const BLEND_TOLERANCE: u8 = 2;

/// Whether two pixels are the same colour, give or take the renderer's rounding of a blend.
fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter()
        .zip(want.iter())
        .all(|(got, want)| got.abs_diff(*want) <= BLEND_TOLERANCE)
}

/// The test window, shown in English.
fn open() -> (Headless, KitViewSwitchHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitViewSwitchHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// Where the pointer goes: the switch's middle row, and a column in the first and in the last segment's own fill.
fn segment_points(harness: &KitViewSwitchHarness) -> (f32, f32, f32) {
    let at = harness.get_switch_at();
    let width = harness.get_switch_width();
    let middle_y = at.y + SWITCH_H / 2.0;
    let first_x = at.x + INSET + FILL_PROBE;
    let last_x = at.x + width - INSET - FILL_PROBE;
    (middle_y, first_x, last_x)
}

/// Reads a segment's own fill at a column, under the frame's top inset.
fn segment_fill(harness: &KitViewSwitchHarness) -> impl Fn(&Headless, f32) -> [u8; 4] {
    let y = (harness.get_switch_at().y + INSET + 2.0) as usize;
    move |headless: &Headless, x: f32| headless.pixel(x as usize, y)
}

/// The chosen segment's pixel: `accent-soft` over the frame's `control`.
fn chosen_fill(harness: &KitViewSwitchHarness) -> [u8; 4] {
    let theme = harness.global::<Theme>();
    over(rgba(theme.get_accent_soft()), rgba(theme.get_control()))
}

/// A click on «Map», the last segment: it is chosen and holds the keyboard focus.
fn click_map(headless: &mut Headless, harness: &KitViewSwitchHarness) {
    let (middle_y, _, last_x) = segment_points(harness);
    headless.click(last_x, middle_y);
    headless.wait(PAST_FAST);
}

#[test]
fn the_switch_is_22_px_tall_in_explores_bar_and_20_in_compact() {
    let (mut headless, harness) = open();
    assert_eq!(
        harness.get_switch_height(),
        SWITCH_H,
        "22 px in Explore's bar"
    );
    harness.global::<Size>().set_compact(true);
    headless.settle();
    assert_eq!(harness.get_switch_height(), SWITCH_H_COMPACT, "compact");
}

#[test]
fn both_is_the_layout_chosen_first() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_current(),
        ExploreView::Both,
        "«Both» is the default"
    );
}

#[test]
fn a_click_chooses_a_segment_which_takes_accent_soft() {
    let (mut headless, harness) = open();
    let (_, first_x, last_x) = segment_points(&harness);
    let fill = segment_fill(&harness);
    let frame = rgba(harness.global::<Theme>().get_control());
    let chosen = chosen_fill(&harness);
    // Under the pointer too.
    click_map(&mut headless, &harness);
    assert_eq!(harness.get_current(), ExploreView::Map);
    assert_eq!(harness.get_said(), "selected map");
    let got = fill(&headless, last_x);
    assert!(
        near(got, chosen),
        "the chosen segment is `accent-soft` ({got:?} against {chosen:?})"
    );
    assert_eq!(
        fill(&headless, first_x),
        frame,
        "the others have no fill of their own"
    );
}

#[test]
fn a_hovered_segment_takes_state_hover_which_differs_from_the_chosen() {
    let (mut headless, harness) = open();
    let (middle_y, first_x, last_x) = segment_points(&harness);
    let fill = segment_fill(&harness);
    let theme = harness.global::<Theme>();
    let hovered = over(rgba(theme.get_state_hover()), rgba(theme.get_control()));
    click_map(&mut headless, &harness);
    headless.hover(first_x, middle_y);
    headless.wait(PAST_FAST);
    let got = fill(&headless, first_x);
    assert!(
        near(got, hovered),
        "a hovered segment is `state-hover` ({got:?} against {hovered:?})"
    );
    assert!(
        !near(got, fill(&headless, last_x)),
        "hovered and chosen differ"
    );
}

#[test]
fn the_arrows_home_and_end_choose_going_round() {
    let (mut headless, harness) = open();
    click_map(&mut headless, &harness);
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_current(),
        ExploreView::Table,
        "→ on the last goes round"
    );
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_current(),
        ExploreView::Map,
        "← on the first goes round"
    );
    headless.press_key(Key::Home);
    assert_eq!(harness.get_current(), ExploreView::Table);
    headless.press_key(Key::End);
    assert_eq!(harness.get_current(), ExploreView::Map);
    headless.press_key(Key::LeftArrow);
    assert_eq!(harness.get_current(), ExploreView::Both);
    assert_eq!(harness.get_said(), "selected both");
}

#[test]
fn from_the_keyboard_the_chosen_segment_says_its_tooltip_at_once() {
    let (mut headless, harness) = open();
    // The focus by a click on «Map», then ← to «Both».
    click_map(&mut headless, &harness);
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(
        harness.get_tooltip_index(),
        1,
        "the tooltip shows on keyboard focus"
    );
}

#[test]
fn ctrl_alt_digits_choose_from_the_content_and_other_chords_pass_on() {
    let (mut headless, harness) = open();
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Alt], "1");
    assert_eq!(
        harness.get_current(),
        ExploreView::Table,
        "Ctrl+Alt+1: the table"
    );
    headless.chord(&[Key::Control, Key::Alt], "3");
    assert_eq!(
        harness.get_current(),
        ExploreView::Map,
        "Ctrl+Alt+3: the map"
    );
    headless.chord(&[Key::Control, Key::Alt], "2");
    assert_eq!(harness.get_current(), ExploreView::Both, "Ctrl+Alt+2: both");
    headless.press_text_with(Key::Control, "1");
    headless.chord(&[Key::Control, Key::Alt, Key::Shift], "1");
    headless.press_text_with(Key::Alt, "1");
    assert_eq!(
        harness.get_current(),
        ExploreView::Both,
        "other chords pass on"
    );
}

/// After the user's own choice too: the click does not cut the screen off from the layout.
#[test]
fn a_layout_the_screen_sets_shows_as_the_chosen_segment() {
    let (mut headless, harness) = open();
    let (_, first_x, _) = segment_points(&harness);
    let fill = segment_fill(&harness);
    let chosen = chosen_fill(&harness);
    click_map(&mut headless, &harness);
    harness.invoke_focus_content();
    harness.set_current(ExploreView::Table);
    headless.wait(PAST_FAST);
    assert!(
        near(fill(&headless, first_x), chosen),
        "the layout the screen sets is the chosen segment"
    );
}

#[test]
fn disabled_the_shortcuts_pass_on() {
    let (mut headless, harness) = open();
    harness.set_current(ExploreView::Table);
    harness.set_enabled(false);
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Alt], "3");
    assert_eq!(
        harness.get_current(),
        ExploreView::Table,
        "disabled: no shortcut"
    );
}

#[test]
fn resting_on_a_segment_shows_its_tooltip() {
    let (mut headless, harness) = open();
    let (middle_y, _, last_x) = segment_points(&harness);
    headless.hover(last_x, middle_y);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_tooltip_index(), 2, "the map's tooltip on rest");
}

#[test]
fn a_screen_reader_hears_a_radio_group_with_the_chosen_button_checked() {
    let (mut headless, harness) = open();
    harness.set_current(ExploreView::Table);
    headless.settle();
    let group: Vec<ElementHandle> = named(&harness, "Layout", AccessibleRole::RadioGroup);
    assert_eq!(group.len(), 1, "one radio group named «Layout»");
    for (label, checked) in [("Table", true), ("Both", false), ("Map", false)] {
        let radio: Vec<ElementHandle> = named(&harness, label, AccessibleRole::RadioButton);
        assert_eq!(radio.len(), 1, "one radio button «{label}»");
        assert_eq!(
            radio[0].accessible_checked(),
            Some(checked),
            "«{label}» checked"
        );
    }
}

/// The words are the spec's (§ 2.1).
#[test]
fn in_italian_the_layouts_are_tabella_entrambi_and_mappa() {
    let (mut headless, harness) = open();
    slint::select_bundled_translation("it").expect("Italian is bundled");
    headless.settle();
    for label in ["Tabella", "Entrambi", "Mappa"] {
        assert_eq!(
            named(&harness, label, AccessibleRole::RadioButton).len(),
            1,
            "«{label}»"
        );
    }
    slint::select_bundled_translation("en").expect("English is the source");
}
