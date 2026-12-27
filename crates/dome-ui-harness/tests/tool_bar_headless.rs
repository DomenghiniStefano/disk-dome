//! The ToolBar's vertical bars off screen (`crates/dome-ui/ui/components/tool-bar/`), on its test window
//! `KitToolBarHarness`: a vertical bar `toolbar` wide whose icon-only items stack from `panel-pad`, centred on its
//! width, `tool-gap` apart, with a separator lying across it; shorter, its last items fold into «⋯» (a separator never
//! ending the column), whose menu opens beside the bar and chooses a folded item. A bar is one Tab stop: the arrows
//! along it (↑ ↓ when vertical), Home and End walk its controls and the «⋯», and it remembers the last one. Toggles of a
//! `group` are a single choice, others independent, and a link item reports `link-opened`, in the bar and folded. A bar
//! of two groups keeps its `end-items` at its end with the «⋯» last and its children between, folds its start group
//! first, walks both groups then the «⋯», and chooses a folded end item from the menu. A screen reader hears a bar as a
//! group named by the screen along its orientation, an icon-only item as a button named by its text, the «⋯» by
//! `more-label`.

use crate::generated::{KitToolBarHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST};
use i_slint_backend_testing::{AccessibleRole, Orientation};
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-tool-bar-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

/// `toolbar`: a vertical bar's width (`docs/slint.md` › Sizes and density).
const TOOLBAR: f32 = 36.0;
/// `panel-pad`, `tool-gap`, `group-gap`.
const PAD: f32 = 8.0;
const GAP: f32 = 4.0;
const GROUP: f32 = 8.0;
/// An icon-only button or toggle is a square `control` (28).
const CONTROL: f32 = 28.0;
/// The line of a separator (`border-hairline`) and its length across the bar (`toolbar-separator-h`).
const LINE: f32 = 1.0;
const SEPARATOR_LENGTH: f32 = 16.0;
/// The items' middles down the bar: Up, Panel (`tool-gap` after it), the separator (`group-gap` and the line), Filters
/// (no gap after a separator), Export.
const UP_Y: f32 = PAD + CONTROL / 2.0;
const PANEL_Y: f32 = PAD + CONTROL + GAP + CONTROL / 2.0;
const SEPARATOR_Y: f32 = PAD + 2.0 * CONTROL + GAP + GROUP / 2.0;
const FILTERS_Y: f32 = PAD + 2.0 * CONTROL + GAP + GROUP + LINE + CONTROL / 2.0;
const MIDDLE_X: f32 = TOOLBAR / 2.0;
/// 120 tall: 104 for the items; two (60) with the «⋯» (4 + 28) fit, and three would end on the separator.
const SHORT: f32 = 120.0;
/// The «⋯» after Up and Panel: `tool-gap` after them.
const MORE_Y: f32 = PAD + 2.0 * CONTROL + GAP + GAP + CONTROL / 2.0;
/// Probes for the «⋯» menu: beside the bar it covers this point; under the bar it covers nothing.
const BESIDE: (f32, f32) = (TOOLBAR + 40.0, MORE_Y + 20.0);
const UNDER: (f32, f32) = (MIDDLE_X, SHORT + 40.0);

/// The test window shown and settled.
fn open() -> (Headless, KitToolBarHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToolBarHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// Makes the vertical bar `SHORT`, so its last items fold.
fn shorten_column(headless: &mut Headless, harness: &KitToolBarHarness) {
    harness.set_column_height(SHORT);
    headless.settle();
}

/// A click on the short vertical bar's «⋯», and its menu settles.
fn click_column_more(headless: &mut Headless) {
    headless.click(MIDDLE_X, MORE_Y);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
}

/// `toolbar` wide; at the window's height every item shows.
#[test]
fn a_vertical_bar_is_toolbar_wide_and_shows_every_item() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_column_width(),
        TOOLBAR,
        "a vertical bar is `toolbar` wide"
    );
    assert_eq!(harness.get_column_shown(), 5, "every item shows");
    assert!(!harness.get_column_overflowing(), "no «⋯»");
}

/// From `panel-pad`, centred on the bar's width: a click on each middle reaches it.
#[test]
fn a_vertical_bars_items_stack_from_the_top_centred_on_its_width() {
    let (mut headless, harness) = open();
    headless.click(MIDDLE_X, UP_Y);
    headless.settle();
    assert_eq!(harness.get_last_id().as_str(), "up", "Up is first");
    headless.click(MIDDLE_X, PANEL_Y);
    headless.settle();
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_last_checked()),
        ("panel", true),
        "the toggle is `tool-gap` under it"
    );
    headless.click(MIDDLE_X, FILTERS_Y);
    headless.settle();
    assert_eq!(
        harness.get_last_id().as_str(),
        "filters",
        "Filters right after the separator"
    );
}

/// A 16 × 1 `line` centred on the bar's width, `group-gap` / 2 after Panel.
#[test]
fn a_separator_lies_across_a_vertical_bar() {
    let (headless, harness) = open();
    let line_colour = rgba(harness.global::<Theme>().get_line());
    let row = SEPARATOR_Y as usize;
    let lines: Vec<usize> = (0..TOOLBAR as usize)
        .filter(|&x| headless.pixel(x, row) == line_colour)
        .collect();
    let left = ((TOOLBAR - SEPARATOR_LENGTH) / 2.0) as usize;
    assert_eq!(
        lines,
        (left..left + SEPARATOR_LENGTH as usize).collect::<Vec<_>>(),
        "the separator's line across the bar"
    );
    assert!(
        (0..TOOLBAR as usize).all(|x| headless.pixel(x, row - 1) != line_colour
            && headless.pixel(x, row + 1) != line_colour),
        "1 px tall"
    );
}

/// The separator does not end the column.
#[test]
fn a_shorter_vertical_bar_folds_its_last_items() {
    let (mut headless, harness) = open();
    shorten_column(&mut headless, &harness);
    assert_eq!(
        harness.get_column_shown(),
        2,
        "Up and Panel show, the rest fold"
    );
    assert!(harness.get_column_overflowing(), "the «⋯» shows");
}

/// Beside the bar, not under it.
#[test]
fn a_vertical_bars_more_menu_opens_beside_it() {
    let (mut headless, harness) = open();
    shorten_column(&mut headless, &harness);
    let before = (
        headless.pixel(BESIDE.0 as usize, BESIDE.1 as usize),
        headless.pixel(UNDER.0 as usize, UNDER.1 as usize),
    );
    click_column_more(&mut headless);
    let open = (
        headless.pixel(BESIDE.0 as usize, BESIDE.1 as usize),
        headless.pixel(UNDER.0 as usize, UNDER.1 as usize),
    );
    assert!(
        open.0 != before.0 && open.1 == before.1,
        "a vertical bar's menu opens beside it"
    );
}

/// ↓ and Enter choose the first folded item.
#[test]
fn a_folded_item_is_chosen_from_a_vertical_bars_more_menu() {
    let (mut headless, harness) = open();
    shorten_column(&mut headless, &harness);
    click_column_more(&mut headless);
    let activations = harness.get_activations();
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("filters", activations + 1),
        "a folded item is chosen from the «⋯» menu"
    );
}

/// The horizontal bar's place: `dialog-sm` from the left, under the `Before` button (`toolbar` tall).
const ROW_X: f32 = 400.0;
const ROW_Y: f32 = TOOLBAR;
/// Its Panel's middle: `tool-gap` after Back.
const ROW_PANEL_X: f32 = ROW_X + PAD + CONTROL + GAP + CONTROL / 2.0;
const ROW_MIDDLE_Y: f32 = ROW_Y + TOOLBAR / 2.0;
/// The `Before` button's middle (a little inside it).
const BEFORE: (f32, f32) = (ROW_X + 10.0, TOOLBAR / 2.0);
/// 150 wide: 134 for the items (161 whole); three (92) with the «⋯» (4 + 28) fit, four would end on the separator.
const NARROW: f32 = 150.0;

/// Which control has the focus, told by what Enter (a button) or Space (a toggle) chooses: the id it reports.
fn chosen(headless: &mut Headless, harness: &KitToolBarHarness, with: Key) -> String {
    harness.set_last_id(slint::SharedString::default());
    headless.key(with);
    harness.get_last_id().to_string()
}

/// A click on `Before`, then Tab: the focus is in the horizontal bar.
fn tab_into_row(headless: &mut Headless) {
    headless.click(BEFORE.0, BEFORE.1);
    headless.settle();
    headless.key(Key::Tab);
}

/// Enter on the focused «⋯», and its menu settles.
fn open_more_with_enter(headless: &mut Headless) {
    headless.key(Key::Return);
    headless.wait(PAST_BASE);
    headless.settle();
}

/// The narrow bar's first folded item chosen by keyboard, then Tab into the bar again from `Before`: the stop is the
/// «⋯».
fn tab_back_onto_more(headless: &mut Headless, harness: &KitToolBarHarness) {
    tab_into_row(headless);
    harness.set_row_width(NARROW);
    headless.settle();
    headless.key(Key::End);
    open_more_with_enter(headless);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    tab_into_row(headless);
}

#[test]
fn a_bar_is_one_tab_stop_entered_on_its_first_control() {
    let (mut headless, harness) = open();
    headless.click(BEFORE.0, BEFORE.1);
    headless.settle();
    assert_eq!(harness.get_last_id().as_str(), "before");
    headless.key(Key::Tab);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "back",
        "Tab enters on the first control"
    );
    headless.key(Key::Tab);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "after",
        "one Tab stop: the next Tab leaves the bar"
    );
}

/// Panel, then past the disabled Delete and the separator to Filters.
#[test]
fn the_arrows_walk_a_bar_past_a_disabled_item_and_a_separator() {
    let (mut headless, harness) = open();
    tab_into_row(&mut headless);
    headless.key(Key::RightArrow);
    assert_eq!(
        (
            chosen(&mut headless, &harness, Key::Space),
            harness.get_last_checked()
        ),
        ("panel".to_string(), true),
        "→ moves to the toggle"
    );
    headless.key(Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "filters",
        "→ skips a disabled item and a separator"
    );
}

#[test]
fn the_arrows_go_round_the_ends_of_a_bar() {
    let (mut headless, harness) = open();
    // Two steps from Back reach Filters; Export and Back follow.
    tab_into_row(&mut headless);
    headless.key(Key::RightArrow);
    headless.key(Key::RightArrow);
    headless.key(Key::RightArrow);
    headless.key(Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "back",
        "→ on the last goes round to the first"
    );
    headless.key(Key::LeftArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "← on the first goes round to the last"
    );
}

#[test]
fn home_and_end_reach_the_ends_of_a_bar() {
    let (mut headless, harness) = open();
    // From the last control, so Home has somewhere to go.
    tab_into_row(&mut headless);
    headless.key(Key::LeftArrow);
    headless.key(Key::Home);
    assert_eq!(chosen(&mut headless, &harness, Key::Return), "back", "Home");
    headless.key(Key::End);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "End"
    );
}

#[test]
fn down_is_not_a_horizontal_bars() {
    let (mut headless, harness) = open();
    tab_into_row(&mut headless);
    headless.key(Key::End);
    headless.key(Key::DownArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "↓ is not a horizontal bar's"
    );
}

#[test]
fn tab_comes_back_to_the_control_the_bar_was_left_on() {
    let (mut headless, harness) = open();
    tab_into_row(&mut headless);
    headless.key(Key::End);
    headless.key(Key::Tab);
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "Tab comes back to the last control"
    );
}

#[test]
fn a_click_makes_its_control_the_stop() {
    let (mut headless, harness) = open();
    headless.click(ROW_PANEL_X, ROW_MIDDLE_Y);
    headless.settle();
    headless.key(Key::Tab);
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    assert_eq!(
        chosen(&mut headless, &harness, Key::Space),
        "panel",
        "a clicked control is the stop"
    );
}

/// Narrower, Filters and Export fold: End reaches the «⋯», Enter opens its menu, Enter chooses Filters.
#[test]
fn end_reaches_the_more_button_whose_menu_chooses_a_folded_item() {
    let (mut headless, harness) = open();
    tab_into_row(&mut headless);
    harness.set_row_width(NARROW);
    headless.settle();
    assert_eq!(harness.get_row_shown(), 3, "Back, Panel and Delete show");
    headless.key(Key::End);
    open_more_with_enter(&mut headless);
    let activations = harness.get_activations();
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("filters", activations + 1),
        "End reaches the «⋯»"
    );
}

/// The «⋯» as the stop is one Tab stop too: Tab from `Before` lands on its button, which Enter opens.
#[test]
fn tab_enters_on_the_more_button_the_bar_was_left_on() {
    let (mut headless, harness) = open();
    tab_back_onto_more(&mut headless, &harness);
    open_more_with_enter(&mut headless);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_last_id().as_str(),
        "filters",
        "Tab enters on the «⋯» it was last on"
    );
}

#[test]
fn the_more_menu_gives_the_focus_back_to_its_button() {
    let (mut headless, harness) = open();
    tab_back_onto_more(&mut headless, &harness);
    open_more_with_enter(&mut headless);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    headless.key(Key::Home);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "back",
        "the menu gives the focus back to the «⋯», in the walk"
    );
}

#[test]
fn a_vertical_bar_walks_down() {
    let (mut headless, harness) = open();
    headless.click(MIDDLE_X, UP_Y);
    headless.settle();
    assert_eq!(harness.get_last_id().as_str(), "up");
    headless.key(Key::DownArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Space),
        "panel",
        "↓ moves down a vertical bar"
    );
    headless.key(Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Space),
        "panel",
        "→ is not a vertical bar's"
    );
    headless.key(Key::UpArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "up",
        "↑ moves up"
    );
}

/// The toggle group's bar: under `After`, three `toolbar`s down. Its items' middles: Tree, Map, then after the
/// separator (`group-gap` and the line, no `tool-gap`) Hidden, System and the Help link.
const GROUP_Y: f32 = 3.0 * TOOLBAR + TOOLBAR / 2.0;
const TREE_X: f32 = ROW_X + PAD + CONTROL / 2.0;
const MAP_X: f32 = TREE_X + CONTROL + GAP;
const HIDDEN_X: f32 = MAP_X + CONTROL / 2.0 + GROUP + LINE + CONTROL / 2.0;
const SYSTEM_X: f32 = HIDDEN_X + CONTROL + GAP;
const HELP_X: f32 = SYSTEM_X + CONTROL + GAP;
/// 84 wide: 60 for the items (less `panel-pad` at both ends and the `group-gap` before the children); Tree (28) with
/// the «⋯» (4 + 28) fits, Tree and Map (60) with it do not.
const ONE_SHOWN: f32 = 84.0;

/// Tree on, then Map turns it off; Map again turns itself off.
#[test]
fn a_toggle_group_is_a_single_choice_that_may_be_empty() {
    let (mut headless, harness) = open();
    headless.click(TREE_X, GROUP_Y);
    headless.settle();
    headless.click(MAP_X, GROUP_Y);
    headless.settle();
    let on = |index| {
        slint::Model::row_data(&harness.get_group_items(), index).is_some_and(|item| item.checked)
    };
    assert!(!on(0) && on(1), "Map on turns Tree off in the model");
    headless.click(MAP_X, GROUP_Y);
    headless.settle();
    assert_eq!(
        harness.get_group_log().as_str(),
        "tree+ map+ tree- map- ",
        "one of a group on at a time, and none possible"
    );
}

#[test]
fn toggles_without_a_group_are_independent() {
    let (mut headless, harness) = open();
    // The group's flips first: the log holds every flip in turn.
    for x in [TREE_X, MAP_X, MAP_X] {
        headless.click(x, GROUP_Y);
        headless.settle();
    }
    headless.click(HIDDEN_X, GROUP_Y);
    headless.settle();
    headless.click(SYSTEM_X, GROUP_Y);
    headless.settle();
    assert_eq!(
        harness.get_group_log().as_str(),
        "tree+ map+ tree- map- hidden+ system+ ",
        "independent toggles stay on together"
    );
}

#[test]
fn a_link_item_reports_link_opened_not_activated() {
    let (mut headless, harness) = open();
    let activations = harness.get_activations();
    headless.click(HELP_X, GROUP_Y);
    headless.settle();
    assert_eq!(
        (harness.get_last_link().as_str(), harness.get_activations()),
        ("help", activations),
        "a link opens"
    );
}

/// From Help, Home reaches Tree, → Map, Space turns it on; End and Enter open the link.
#[test]
fn groups_and_links_are_in_the_arrows_walk() {
    let (mut headless, harness) = open();
    headless.click(HELP_X, GROUP_Y);
    headless.settle();
    harness.set_last_link(slint::SharedString::default());
    headless.key(Key::Home);
    headless.key(Key::Space);
    headless.key(Key::RightArrow);
    headless.key(Key::Space);
    assert!(
        harness.get_group_log().ends_with("tree+ map+ tree- "),
        "the arrows walk a group, which Space flips: {}",
        harness.get_group_log()
    );
    headless.key(Key::End);
    headless.key(Key::Return);
    assert_eq!(
        harness.get_last_link().as_str(),
        "help",
        "End, Enter on the link"
    );
}

/// Folded, the group's Map is a radio item: with Tree turned on (Map off), choosing Map turns Tree off as in the bar.
#[test]
fn a_folded_group_toggle_turns_the_others_off() {
    let (mut headless, harness) = open();
    // Map on and the focus on the link, which folds away with it.
    headless.click(MAP_X, GROUP_Y);
    headless.settle();
    headless.click(HELP_X, GROUP_Y);
    headless.settle();
    harness.set_group_width(ONE_SHOWN);
    headless.settle();
    assert_eq!(harness.get_group_shown(), 1, "only Tree shows");
    // The focused link folded away with the focus: a click on Tree gives it back.
    headless.click(TREE_X, GROUP_Y);
    headless.settle();
    headless.key(Key::End);
    open_more_with_enter(&mut headless);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    headless.settle();
    assert!(
        harness.get_group_log().ends_with("tree+ map- map+ tree- "),
        "a folded group toggle turns the others off: {}",
        harness.get_group_log()
    );
}

#[test]
fn a_folded_link_opens_from_the_menu() {
    let (mut headless, harness) = open();
    harness.set_group_width(ONE_SHOWN);
    headless.settle();
    // A click on Tree gives the bar the focus, End the «⋯».
    headless.click(TREE_X, GROUP_Y);
    headless.settle();
    headless.key(Key::End);
    open_more_with_enter(&mut headless);
    headless.key(Key::UpArrow);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_last_link().as_str(),
        "help",
        "a folded link opens from the menu"
    );
}

/// The bar of two groups: four `toolbar`s down, `dialog-sm` (400) wide from `ROW_X`. Its controls' middles: Back and
/// Scan from the start, the «⋯» at the end less `panel-pad`, Settings `tool-gap` before it.
const SPLIT_Y: f32 = 4.0 * TOOLBAR + TOOLBAR / 2.0;
const SPLIT_W: f32 = 400.0;
const SPLIT_BACK_X: f32 = ROW_X + PAD + CONTROL / 2.0;
const SPLIT_MORE_X: f32 = ROW_X + SPLIT_W - PAD - CONTROL / 2.0;
const SPLIT_SETTINGS_X: f32 = SPLIT_MORE_X - CONTROL - GAP;
/// The child between the groups: `group-gap` after Scan, `group-gap` before Settings.
const SPLIT_CHILD_X: f32 = ROW_X + PAD + CONTROL + GAP + CONTROL + GROUP;
const SPLIT_CHILD_END: f32 = SPLIT_SETTINGS_X - CONTROL / 2.0 - GROUP;
/// Widths that fold: the items get the bar less `panel-pad` twice, a `group-gap` on each side of the child and its
/// minimum (`bar-w`, 56), so 186 leaves them 98: Settings (28) whole and 70 for the start group, Back with the «⋯»
/// (28 + 4 + 28 = 60) but not Scan too. 158 leaves 70: 42 for the start group, none of it; Settings with the «⋯» (60)
/// still fits. 138 leaves 50: Settings folds too.
const SPLIT_ONE_START: f32 = 186.0;
const SPLIT_NO_START: f32 = 158.0;
const SPLIT_NOTHING: f32 = 138.0;

/// A click on the split bar's «⋯», wherever the bar's width puts it, and its menu settles.
fn click_split_more(headless: &mut Headless, harness: &KitToolBarHarness) {
    let more_x = ROW_X + harness.get_split_width() - PAD - CONTROL / 2.0;
    headless.click(more_x, SPLIT_Y);
    headless.wait(PAST_BASE);
    headless.settle();
}

#[test]
fn end_items_sit_at_the_bars_end_with_the_more_button_last() {
    let (mut headless, harness) = open();
    headless.click(SPLIT_SETTINGS_X, SPLIT_Y);
    headless.settle();
    assert_eq!(
        harness.get_last_id().as_str(),
        "split-settings",
        "Settings sits `tool-gap` before the «⋯»"
    );
    click_split_more(&mut headless, &harness);
    headless.key(Key::DownArrow);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_last_id().as_str(),
        "more about",
        "the «⋯» is last, at the bar's end"
    );
}

#[test]
fn the_children_sit_between_the_two_groups() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_split_child_x(), SPLIT_CHILD_X);
    assert_eq!(
        harness.get_split_child_x() + harness.get_split_child_width(),
        SPLIT_CHILD_END
    );
}

#[test]
fn the_start_items_fold_before_the_end_items() {
    let (mut headless, harness) = open();
    harness.set_split_width(SPLIT_ONE_START);
    headless.settle();
    assert_eq!(
        (harness.get_split_shown(), harness.get_split_end_shown()),
        (1, 1),
        "the start group's last item folds first"
    );
    harness.set_split_width(SPLIT_NO_START);
    headless.settle();
    assert_eq!(
        (harness.get_split_shown(), harness.get_split_end_shown()),
        (0, 1),
        "the end group stays while the start group folds whole"
    );
    harness.set_split_width(SPLIT_NOTHING);
    headless.settle();
    assert_eq!(
        (harness.get_split_shown(), harness.get_split_end_shown()),
        (0, 0),
        "then the end group folds"
    );
}

/// Back, Scan, Settings, the «⋯», round to Back.
#[test]
fn the_arrows_walk_the_start_items_then_the_end_items_then_the_more_button() {
    let (mut headless, harness) = open();
    headless.click(SPLIT_BACK_X, SPLIT_Y);
    headless.settle();
    headless.key(Key::RightArrow);
    headless.key(Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "split-settings",
        "past the children to the end group"
    );
    headless.key(Key::RightArrow);
    headless.key(Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "split-back",
        "the «⋯» is the walk's last stop"
    );
}

/// Every item folded: Back, Scan, then past the separator Settings.
#[test]
fn a_folded_end_item_is_chosen_from_the_more_menu() {
    let (mut headless, harness) = open();
    harness.set_split_width(SPLIT_NOTHING);
    headless.settle();
    click_split_more(&mut headless, &harness);
    for _ in 0..3 {
        headless.key(Key::DownArrow);
    }
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_last_id().as_str(), "split-settings");
}

/// What a screen reader hears of a bar: a `groupbox` named by the screen's `accessible-label`, along the bar's
/// orientation; an icon-only item, a button named by its text; the «⋯», a button named by `more-label`.
#[test]
fn a_bar_is_said_as_a_named_group_of_named_buttons() {
    let (_headless, harness) = open();
    let orientation =
        |label: &str| only(&harness, label, AccessibleRole::Groupbox).accessible_orientation();
    assert_eq!(
        (orientation("Split"), orientation("Tools")),
        (Some(Orientation::Horizontal), Some(Orientation::Vertical)),
        "a bar is a group named by the screen, along its orientation"
    );
    assert_eq!(
        only(&harness, "Scan", AccessibleRole::Button).accessible_label(),
        Some("Scan".into()),
        "an icon-only item is a button named by its text"
    );
    assert_eq!(
        only(&harness, "Split more", AccessibleRole::Button).accessible_expandable(),
        Some(true),
        "the «⋯» is a button named by `more-label`, that opens a menu"
    );
}
