//! The Tabs off screen (`crates/dome-ui/ui/components/tabs/tabs.slint`), on its test window `KitTabsHarness`: the bar
//! is `tabbar` tall and the current tab carries the 2 px `accent` underline at the bar's bottom; ← → skip a disabled
//! tab and go round the ends, Home and End reach them, ↑ ↓ are not the tabs'; each bar is one Tab stop, on its current
//! tab; with `manual` activation the arrows move the focus, Space and Enter choose, and leaving puts the keyboard back
//! on the current tab; a click on a disabled tab chooses nothing and resting on it says why; long labels in a narrow
//! box give way and say their full text in the tooltip, at once from the keyboard, and Esc puts it away; tabs that do
//! not fit slide to keep the focused one whole in view (the default) and clear of the fade at their hidden edge, and
//! list every tab in the «⋯» menu; the focus ring is drawn inside the tab, above the current tab's mark; Ctrl+Tab,
//! Ctrl+Shift+Tab, Ctrl+PgDn and Ctrl+PgUp step the tabs from the content and from the tabs themselves, unless
//! `page-keys` is off, which leaves them to the window. A disabled bar chooses nothing on a click or Ctrl+Tab, and its «⋯»
//! fades once, with the bar. Over its panel in a column wider than the tabs, the panel is as wide as the column.

use crate::generated::KitTabsHarness;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{delegated_focus, named, only};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, SharedString};
use std::ops::Range;

dome_ui_harness::test_window!("kit-tabs-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.tabbar` at normal density (`docs/slint.md` › Sizes and density).
const TABBAR: f32 = 28.0;
/// The underline's height, `Size.tab-indicator`.
const INDICATOR: f32 = 2.0;
/// `Size.tab-pad-x`: the underline starts after it.
const PAD_X: f32 = 10.0;
/// Inside the first tab's underline, which runs from `PAD_X` to the tab's width less `PAD_X`.
const FIRST_TAB: f32 = PAD_X + 2.0;
/// The «⋯» button: a small icon-only button is square, `Size.control-sm` (24 at normal density), and stands
/// `Size.tool-gap` (4) after the tabs.
const MORE: f32 = 24.0;
const MORE_GAP: f32 = 4.0;
/// The ring's top edge inside the tab: `Border.focus-gap` (1) + `Border.border-focus` (2) in from the edge, drawn
/// `border-focus` wide outward from there, so its 2 px are the tab's rows 0 and 1.
const RING_ROW: f32 = 1.0;
/// How far a pixel may stray from the ground where the fade starts: the gradient's first pixel is 1/40 of the way to
/// transparent (`Size.tab-min-w` is 40), about 1 % of what lies under it.
const FADE_TOLERANCE: u8 = 4;
/// `Size.tab-min-w`: the fade's width at the slid edge, which a focused tab other than the first stays clear of.
const TAB_MIN_W: f32 = 40.0;
/// Half a pixel, for a position summed from fractional text widths.
const HALF_PIXEL: f32 = 0.5;
/// The overflowing tabs' labels, in order.
/// `Opacity.disabled`: a disabled bar fades whole, once.
const DISABLED: f32 = 0.40;
/// How far the «⋯»'s fade may stray from it: faded twice it would be 0.16.
const FADE_SLACK: f32 = 0.1;
const MENU_TABS: [&str; 6] = [
    "Overview",
    "Explore",
    "Clean-up",
    "Timeline",
    "Statistics",
    "Activity",
];

/// The test window shown and settled.
fn open() -> (Headless, KitTabsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTabsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The pixel under the first text tab in the bar's last row, where its underline is.
fn underline(headless: &Headless, harness: &KitTabsHarness) -> [u8; 4] {
    let bottom = harness.get_text_y() + TABBAR - 1.0;
    headless.pixel(FIRST_TAB as usize, bottom as usize)
}

/// A click on the first text tab, which gives the text tabs the focus.
fn focus_text_tabs(headless: &mut Headless, harness: &KitTabsHarness) {
    headless.click(FIRST_TAB, harness.get_text_y() + TABBAR / 2.0);
}

/// A click on the first manual tab, which is disabled.
fn click_disabled_tab(headless: &mut Headless, harness: &KitTabsHarness) {
    headless.click(FIRST_TAB, harness.get_manual_y() + TABBAR / 2.0);
    headless.settle();
}

/// From the text tabs, past a click on the disabled manual tab, Tab lands on the manual tabs.
fn tab_to_manual_tabs(headless: &mut Headless, harness: &KitTabsHarness) {
    focus_text_tabs(headless, harness);
    click_disabled_tab(headless, harness);
    headless.press_key(Key::Tab);
    headless.settle();
}

/// How far the overflowing tabs slide to show the last one whole: the strip is the box less the «⋯» and its gap.
fn whole_in_view(harness: &KitTabsHarness) -> f32 {
    let strip = harness.get_menu_box() - MORE - MORE_GAP;
    harness.get_menu_preferred() - strip
}

/// From the content: Ctrl+Tab, the key Windows' property sheets step with.
fn ctrl_tab(headless: &mut Headless) {
    headless.press_key_with(Key::Control, Key::Tab);
}

#[test]
fn the_bar_is_tabbar_tall() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_text_height(),
        TABBAR,
        "the bar is `tabbar` tall"
    );
}

/// `accent`, the bar's last 2 px, under the current tab only.
#[test]
fn the_underline_marks_the_current_tab_and_moves_with_it() {
    let (mut headless, harness) = open();
    let accent = rgba(harness.get_accent());
    assert_eq!(
        underline(&headless, &harness),
        accent,
        "the current tab is underlined"
    );
    let above = harness.get_text_y() + TABBAR - INDICATOR - 1.0;
    assert_ne!(
        headless.pixel(FIRST_TAB as usize, above as usize),
        accent,
        "the underline is 2 px tall"
    );
    focus_text_tabs(&mut headless, &harness);
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_ne!(
        underline(&headless, &harness),
        accent,
        "the underline moves with it"
    );
}

/// Overview, Explore, Clean-up (disabled), Timeline.
#[test]
fn the_arrows_choose_the_neighbour_skipping_a_disabled_tab_and_going_round() {
    let (mut headless, harness) = open();
    focus_text_tabs(&mut headless, &harness);
    assert_eq!(harness.get_text_current_index(), 0);
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        1,
        "→ chooses the next tab"
    );
    headless.settle();
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "→ skips the disabled tab"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        0,
        "→ on the last goes round"
    );
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "← on the first goes round"
    );
    headless.press_key(Key::LeftArrow);
    assert_eq!(harness.get_text_current_index(), 1, "← skips it too");
}

#[test]
fn home_and_end_reach_the_first_and_last_tab() {
    let (mut headless, harness) = open();
    // From the second tab, so Home has somewhere to go.
    focus_text_tabs(&mut headless, &harness);
    headless.press_key(Key::RightArrow);
    headless.settle();
    headless.press_key(Key::Home);
    assert_eq!(harness.get_text_current_index(), 0);
    headless.press_key(Key::End);
    assert_eq!(harness.get_text_current_index(), 3);
}

#[test]
fn up_and_down_are_not_the_tabs() {
    let (mut headless, harness) = open();
    focus_text_tabs(&mut headless, &harness);
    headless.press_key(Key::End);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::UpArrow);
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "↑ ↓ are not the tabs' (a horizontal tab list, as Radix)"
    );
}

/// A click on the tab already current says nothing: only the seven changes of the walk do.
#[test]
fn selected_is_said_once_for_each_change_of_tab() {
    let (mut headless, harness) = open();
    focus_text_tabs(&mut headless, &harness);
    headless.press_key(Key::RightArrow);
    headless.settle();
    for key in [
        Key::RightArrow,
        Key::RightArrow,
        Key::LeftArrow,
        Key::LeftArrow,
        Key::Home,
        Key::End,
        Key::DownArrow,
        Key::UpArrow,
    ] {
        headless.press_key(key);
    }
    assert_eq!(harness.get_text_selections(), 7);
}

/// Off (disabled), General (current), Appearance.
#[test]
fn a_click_on_a_disabled_tab_chooses_nothing() {
    let (mut headless, harness) = open();
    click_disabled_tab(&mut headless, &harness);
    assert_eq!(
        harness.get_manual_current_index(),
        1,
        "a disabled tab is not chosen"
    );
}

#[test]
fn resting_on_a_disabled_tab_says_why() {
    let (mut headless, harness) = open();
    click_disabled_tab(&mut headless, &harness);
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_manual_tooltip(), 0, "a disabled tab says why");
}

#[test]
fn tab_enters_a_bar_on_its_current_tab() {
    let (mut headless, harness) = open();
    tab_to_manual_tabs(&mut headless, &harness);
    assert_eq!(harness.get_manual_focus_index(), 1);
}

#[test]
fn with_manual_activation_the_arrows_move_the_focus_and_choose_nothing() {
    let (mut headless, harness) = open();
    tab_to_manual_tabs(&mut headless, &harness);
    headless.press_key(Key::RightArrow);
    assert_eq!(harness.get_manual_focus_index(), 2, "→ moves the focus");
    assert_eq!(
        harness.get_manual_current_index(),
        1,
        "and does not choose (manual)"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_manual_focus_index(),
        1,
        "round the end, skipping the disabled first tab"
    );
}

#[test]
fn with_manual_activation_space_and_enter_choose() {
    let (mut headless, harness) = open();
    tab_to_manual_tabs(&mut headless, &harness);
    headless.press_key(Key::End);
    headless.press_key(Key::Space);
    assert_eq!(harness.get_manual_current_index(), 2, "Space chooses");
    headless.press_key(Key::Home);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_manual_current_index(), 1, "Enter chooses");
}

#[test]
fn leaving_the_tabs_puts_the_keyboard_back_on_the_current_tab() {
    let (mut headless, harness) = open();
    tab_to_manual_tabs(&mut headless, &harness);
    headless.press_key(Key::RightArrow);
    assert_eq!(harness.get_manual_focus_index(), 2);
    headless.press_key(Key::Tab);
    headless.settle();
    assert_eq!(
        harness.get_manual_focus_index(),
        1,
        "leaving the tabs puts the keyboard back on the current tab"
    );
}

#[test]
fn keyboard_focus_shows_a_cut_labels_tooltip_at_once_and_esc_puts_it_away() {
    let (mut headless, harness) = open();
    // One more Tab from the manual tabs reaches the long labels.
    tab_to_manual_tabs(&mut headless, &harness);
    headless.press_key(Key::Tab);
    headless.settle();
    assert_eq!(
        harness.get_long_tooltip(),
        0,
        "keyboard focus shows the tooltip at once"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_long_tooltip(), -1, "Esc puts it away");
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
fn resting_on_a_cut_label_says_its_full_text() {
    let (mut headless, harness) = open();
    headless.hover(FIRST_TAB, harness.get_long_y() + TABBAR / 2.0);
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
fn tabs_that_do_not_fit_show_the_more_button() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_menu_width(), harness.get_menu_box());
    assert!(harness.get_menu_preferred() > harness.get_menu_box());
    assert!(harness.get_menu_overflowing(), "the menu shows");
    assert_eq!(harness.get_menu_shift(), 0.0);
}

#[test]
fn the_focused_tab_slides_whole_into_view() {
    let (mut headless, harness) = open();
    headless.click(FIRST_TAB, harness.get_menu_y() + TABBAR / 2.0);
    headless.press_key(Key::End);
    headless.settle();
    assert_eq!(harness.get_menu_current_index(), 5);
    assert_eq!(
        harness.get_menu_shift(),
        whole_in_view(&harness),
        "the last tab slides whole into view"
    );
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(harness.get_menu_shift(), 0.0, "and back for the first");
}

#[test]
fn the_more_menu_lists_every_tab() {
    let (mut headless, harness) = open();
    let menu_y = harness.get_menu_y() + TABBAR / 2.0;
    // The bar has had the focus on its last tab and is back on its first before the menu opens.
    headless.click(FIRST_TAB, menu_y);
    headless.press_key(Key::End);
    headless.settle();
    headless.press_key(Key::Home);
    headless.settle();
    headless.click(harness.get_menu_box() - MORE / 2.0, menu_y);
    headless.settle();
    headless.press_key(Key::End);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_menu_current_index(),
        5,
        "the menu's last item is the last tab"
    );
    assert_eq!(harness.get_menu_shift(), whole_in_view(&harness));
}

/// The bar is as tall as its tabs, so a ring outside would run under the content below it: it sits inside.
#[test]
fn the_focus_ring_is_drawn_inside_the_tab() {
    let (mut headless, harness) = open();
    focus_text_tabs(&mut headless, &harness);
    // Home on the first tab moves nothing but says the keyboard is in use, so the ring shows.
    headless.press_key(Key::Home);
    headless.settle();
    let row = harness.get_text_y() + RING_ROW;
    assert_eq!(
        headless.pixel(FIRST_TAB as usize, row as usize),
        rgba(harness.get_ring()),
        "the ring's top edge is the tab's own top rows"
    );
}

/// With automatic activation the focused tab is the current one: the ring ends above its mark, which stays in view.
#[test]
fn the_focus_ring_ends_above_the_current_tabs_mark() {
    let (mut headless, harness) = open();
    focus_text_tabs(&mut headless, &harness);
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(
        underline(&headless, &harness),
        rgba(harness.get_accent()),
        "the mark shows under the ring"
    );
    let above = harness.get_text_y() + TABBAR - INDICATOR - 1.0;
    assert_eq!(
        headless.pixel(FIRST_TAB as usize, above as usize),
        rgba(harness.get_ring()),
        "the ring's bottom edge sits right above the mark"
    );
}

/// Overview, Explore, Clean-up (disabled), Timeline.
#[test]
fn ctrl_tab_from_the_content_chooses_the_next_tab_skipping_a_disabled_one_and_going_round() {
    let (mut headless, harness) = open();
    harness.invoke_focus_content();
    ctrl_tab(&mut headless);
    assert_eq!(harness.get_text_current_index(), 1, "the next tab");
    ctrl_tab(&mut headless);
    assert_eq!(harness.get_text_current_index(), 3, "past the disabled one");
    ctrl_tab(&mut headless);
    assert_eq!(harness.get_text_current_index(), 0, "round the end");
}

#[test]
fn ctrl_shift_tab_and_ctrl_page_keys_step_the_tabs_from_the_content() {
    let (mut headless, harness) = open();
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Shift], &SharedString::from(Key::Tab));
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "Ctrl+Shift+Tab: the previous tab, round the start"
    );
    headless.press_key_with(Key::Control, Key::PageUp);
    assert_eq!(
        harness.get_text_current_index(),
        1,
        "Ctrl+PgUp: the previous one, past the disabled one"
    );
    headless.press_key_with(Key::Control, Key::PageDown);
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "Ctrl+PgDn: the next one"
    );
}

#[test]
fn ctrl_tab_steps_the_tabs_while_they_have_the_focus() {
    let (mut headless, harness) = open();
    focus_text_tabs(&mut headless, &harness);
    ctrl_tab(&mut headless);
    assert_eq!(harness.get_text_current_index(), 1);
}

/// The manual tabs set `page-keys` false: focused, they leave Ctrl+Tab to the window (the main window's section bar,
/// whose Ctrl+Tab is the drive tabs').
#[test]
fn with_page_keys_off_ctrl_tab_passes_to_the_window() {
    let (mut headless, harness) = open();
    tab_to_manual_tabs(&mut headless, &harness);
    ctrl_tab(&mut headless);
    assert_eq!(
        harness.get_manual_current_index(),
        1,
        "the tabs leave Ctrl+Tab alone"
    );
    assert_eq!(harness.get_window_tab_keys(), 1, "it reaches the window");
}

/// Slid to their last tab, the tabs hidden before the first one shown leave a fade: under the pointer, the cut tab's
/// veil does not reach the strip's left edge.
#[test]
fn slid_tabs_fade_into_the_ground_at_their_hidden_edge() {
    let (mut headless, harness) = open();
    let middle = harness.get_menu_y() + TABBAR / 2.0;
    headless.click(FIRST_TAB, middle);
    headless.press_key(Key::End);
    headless.settle();
    assert!(harness.get_menu_shift() > 0.0, "the tabs slid");
    headless.hover(1.0, middle);
    headless.wait(PAST_FAST);
    let edge = headless.pixel(0, middle as usize);
    let ground = rgba(harness.get_ground());
    for channel in 0..3 {
        assert!(
            edge[channel].abs_diff(ground[channel]) <= FADE_TOLERANCE,
            "the edge is the ground: {edge:?} against {ground:?}"
        );
    }
}

/// Slid to the end, ← walks back through the tabs hidden at the left: each one it reaches slides in clear of the fade,
/// unless the tabs are back at their start and no fade shows.
#[test]
fn a_tab_reached_with_the_left_arrow_stays_clear_of_the_fade() {
    let (mut headless, harness) = open();
    let menu_y = harness.get_menu_y();
    headless.click(FIRST_TAB, menu_y + TABBAR / 2.0);
    headless.press_key(Key::End);
    headless.settle();
    for _ in 1..MENU_TABS.len() {
        headless.press_key(Key::LeftArrow);
        headless.settle();
        let label = MENU_TABS[harness.get_menu_current_index() as usize];
        let tab = named(&harness, label, AccessibleRole::Tab)
            .into_iter()
            .find(|tab| (tab.absolute_position().y - menu_y).abs() < HALF_PIXEL)
            .unwrap_or_else(|| panic!("the overflowing tabs' «{label}»"));
        let x = tab.absolute_position().x;
        assert!(
            harness.get_menu_shift() == 0.0 || x + HALF_PIXEL >= TAB_MIN_W,
            "«{label}» starts at {x}, under the fade"
        );
    }
}

/// A click on a disabled bar's other tab chooses nothing.
#[test]
fn a_click_on_a_disabled_bar_chooses_nothing() {
    let (mut headless, harness) = open();
    only(&harness, "Second", AccessibleRole::Tab).mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert_eq!(
        (
            harness.get_off_current_index(),
            harness.get_off_selections()
        ),
        (0, 0),
        "a disabled bar keeps its tab"
    );
}

/// Ctrl+Tab from the content passes a disabled bar by: it takes none, and the text tabs step.
#[test]
fn ctrl_tab_leaves_a_disabled_bar_alone() {
    let (mut headless, harness) = open();
    harness.invoke_focus_content();
    ctrl_tab(&mut headless);
    assert_eq!(
        (
            harness.get_off_current_index(),
            harness.get_off_selections(),
            harness.get_text_current_index()
        ),
        (0, 0, 1),
        "a disabled bar rejects Ctrl+Tab, which goes on to the text tabs"
    );
}

/// How far the strongest pixel of a region stands from the ground: its largest channel difference.
fn strongest_ink(
    headless: &Headless,
    ground: [u8; 4],
    columns: Range<usize>,
    rows: Range<usize>,
) -> u8 {
    headless
        .pixels_in(columns, rows)
        .iter()
        .flat_map(|pixel| (0..3).map(move |channel| pixel[channel].abs_diff(ground[channel])))
        .max()
        .unwrap_or(0)
}

/// Over its panel in a column wider than the tabs, the bar caps nothing: the panel is as wide as the column.
#[test]
fn a_panel_under_the_tabs_is_as_wide_as_its_column() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_panel_width(),
        harness.get_panel_box(),
        "the panel takes the column's width, not the tabs'"
    );
}

/// The «⋯» of a disabled, overflowing bar fades with the bar and no more: its ink stands `Opacity.disabled` as far from
/// the ground as the enabled bar's «⋯», not that twice over.
#[test]
fn a_disabled_bars_more_button_fades_once() {
    let (headless, harness) = open();
    let ground = rgba(harness.get_ground());
    let box_end = harness.get_menu_box() as usize;
    let more = |y: f32| {
        strongest_ink(
            &headless,
            ground,
            box_end - MORE as usize..box_end,
            y as usize..(y + TABBAR) as usize,
        )
    };
    let enabled = more(harness.get_menu_y());
    let disabled = more(harness.get_off_menu_y());
    assert!(enabled > 0, "the enabled bar shows its «⋯»");
    let fade = f32::from(disabled) / f32::from(enabled);
    assert!(
        (fade - DISABLED).abs() < FADE_SLACK,
        "the disabled «⋯» fades once: {disabled} of {enabled}"
    );
}

/// A screen reader follows the keys, not the choice: on the manual tabs it is on the current tab, and an arrow, which
/// only moves the keys, takes it to the next tab (Narrator says each tab as the arrows reach it).
#[test]
fn a_screen_reader_follows_the_keys_from_tab_to_tab() {
    let (mut headless, harness) = open();
    tab_to_manual_tabs(&mut headless, &harness);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("General"),
        "on the current tab, not the list"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Appearance"),
        "→ takes it where the keys are"
    );
}
