//! The ToolBar's vertical bars off screen (`crates/dome-ui/ui/components/tool-bar/`), on its test window
//! `KitToolBarHarness`: a vertical bar `toolbar` wide whose icon-only items stack from `panel-pad`, centred on its
//! width, `tool-gap` apart, with a separator lying across it; shorter, its last items fold into «⋯» (a separator never
//! ending the column), whose menu opens beside the bar and chooses a folded item. A bar is one Tab stop: the arrows
//! along it (↑ ↓ when vertical), Home and End walk its controls and the «⋯», and it remembers the last one. Toggles of a
//! `group` are a single choice, others independent, and a link item reports `link-opened`, in the bar and folded.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitToolBarHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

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
/// Longer than `Motion.base` (140 ms), the menu's fade.
const FADE: Duration = Duration::from_millis(250);
/// Past a closed menu's exit fade (`Motion.fast`, 90 ms), with a margin.
const MENU_FADE: Duration = Duration::from_millis(150);
/// The dark theme's `line`.
const LINE_COLOUR: [u8; 4] = [0x28, 0x2a, 0x2d, 0xff];

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

#[test]
fn a_vertical_bar_stacks_and_folds() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToolBarHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // `toolbar` wide; at the window's height every item shows.
    assert_eq!(
        harness.get_column_width(),
        TOOLBAR,
        "a vertical bar is `toolbar` wide"
    );
    assert_eq!(harness.get_column_shown(), 5, "every item shows");
    assert!(!harness.get_column_overflowing(), "no «⋯»");

    // The items stack from `panel-pad`, centred on the bar's width: a click on each middle reaches it.
    headless.click(MIDDLE_X, UP_Y);
    settle(&mut headless);
    assert_eq!(harness.get_last_id().as_str(), "up", "Up is first");
    headless.click(MIDDLE_X, PANEL_Y);
    settle(&mut headless);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_last_checked()),
        ("panel", true),
        "the toggle is `tool-gap` under it"
    );
    headless.click(MIDDLE_X, FILTERS_Y);
    settle(&mut headless);
    assert_eq!(
        harness.get_last_id().as_str(),
        "filters",
        "Filters right after the separator"
    );

    // The separator lies across the bar: a 16 × 1 `line` centred on its width, `group-gap` / 2 after Panel.
    headless.hover(WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    settle(&mut headless);
    let row = SEPARATOR_Y as usize;
    let lines: Vec<usize> = (0..TOOLBAR as usize)
        .filter(|&x| headless.pixel(x, row) == LINE_COLOUR)
        .collect();
    let left = ((TOOLBAR - SEPARATOR_LENGTH) / 2.0) as usize;
    assert_eq!(
        lines,
        (left..left + SEPARATOR_LENGTH as usize).collect::<Vec<_>>(),
        "the separator's line across the bar"
    );
    assert!(
        (0..TOOLBAR as usize).all(|x| headless.pixel(x, row - 1) != LINE_COLOUR
            && headless.pixel(x, row + 1) != LINE_COLOUR),
        "1 px tall"
    );

    // Shorter, the last items fold; the separator does not end the column.
    harness.set_column_height(SHORT);
    settle(&mut headless);
    assert_eq!(
        harness.get_column_shown(),
        2,
        "Up and Panel show, the rest fold"
    );
    assert!(harness.get_column_overflowing(), "the «⋯» shows");

    // The «⋯» opens its menu beside the bar, not under it; ↓ and Enter choose the first folded item.
    let before = (
        headless.pixel(BESIDE.0 as usize, BESIDE.1 as usize),
        headless.pixel(UNDER.0 as usize, UNDER.1 as usize),
    );
    headless.click(MIDDLE_X, MORE_Y);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    let open = (
        headless.pixel(BESIDE.0 as usize, BESIDE.1 as usize),
        headless.pixel(UNDER.0 as usize, UNDER.1 as usize),
    );
    assert!(
        open.0 != before.0 && open.1 == before.1,
        "a vertical bar's menu opens beside it"
    );
    let activations = harness.get_activations();
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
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

/// A key, then the change handlers it starts.
fn key(headless: &mut Headless, key: Key) {
    headless.press_key(key);
    settle(headless);
}

/// Which control has the focus, told by what Enter (a button) or Space (a toggle) chooses: the id it reports.
fn chosen(headless: &mut Headless, harness: &KitToolBarHarness, with: Key) -> String {
    harness.set_last_id(slint::SharedString::default());
    key(headless, with);
    harness.get_last_id().to_string()
}

#[test]
fn a_bar_is_one_tab_stop_walked_by_the_arrows() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToolBarHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // From `Before`, Tab enters the bar on its first control, and the next Tab leaves it for `After`.
    headless.click(BEFORE.0, BEFORE.1);
    settle(&mut headless);
    assert_eq!(harness.get_last_id().as_str(), "before");
    key(&mut headless, Key::Tab);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "back",
        "Tab enters on the first control"
    );
    key(&mut headless, Key::Tab);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "after",
        "one Tab stop: the next Tab leaves the bar"
    );

    // → walks the controls: Panel, then past the disabled Delete and the separator to Filters, Export, round to Back.
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    key(&mut headless, Key::RightArrow);
    assert_eq!(
        (
            chosen(&mut headless, &harness, Key::Space),
            harness.get_last_checked()
        ),
        ("panel".to_string(), true),
        "→ moves to the toggle"
    );
    key(&mut headless, Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "filters",
        "→ skips a disabled item and a separator"
    );
    key(&mut headless, Key::RightArrow);
    key(&mut headless, Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "back",
        "→ on the last goes round to the first"
    );
    key(&mut headless, Key::LeftArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "← on the first goes round to the last"
    );
    key(&mut headless, Key::Home);
    assert_eq!(chosen(&mut headless, &harness, Key::Return), "back", "Home");
    key(&mut headless, Key::End);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "End"
    );
    key(&mut headless, Key::DownArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "↓ is not a horizontal bar's"
    );

    // The bar remembers its control: Tab out and back lands on Export again.
    key(&mut headless, Key::Tab);
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "export",
        "Tab comes back to the last control"
    );

    // A click makes its control the stop.
    headless.click(ROW_PANEL_X, ROW_MIDDLE_Y);
    settle(&mut headless);
    key(&mut headless, Key::Tab);
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Space),
        "panel",
        "a clicked control is the stop"
    );

    // Narrower, Filters and Export fold: End reaches the «⋯», Enter opens its menu, Enter chooses Filters.
    harness.set_row_width(NARROW);
    settle(&mut headless);
    assert_eq!(harness.get_row_shown(), 3, "Back, Panel and Delete show");
    key(&mut headless, Key::End);
    key(&mut headless, Key::Return);
    headless.wait(FADE);
    settle(&mut headless);
    let activations = harness.get_activations();
    key(&mut headless, Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("filters", activations + 1),
        "End reaches the «⋯»"
    );
    // The «⋯» as the stop is one Tab stop too: Tab from `Before` lands on its button, which Enter opens.
    headless.click(BEFORE.0, BEFORE.1);
    settle(&mut headless);
    key(&mut headless, Key::Tab);
    key(&mut headless, Key::Return);
    headless.wait(FADE);
    settle(&mut headless);
    key(&mut headless, Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        harness.get_last_id().as_str(),
        "filters",
        "Tab enters on the «⋯» it was last on"
    );
    key(&mut headless, Key::Home);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Return),
        "back",
        "the menu gives the focus back to the «⋯», in the walk"
    );
}

#[test]
fn a_vertical_bar_walks_down() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToolBarHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    headless.click(MIDDLE_X, UP_Y);
    settle(&mut headless);
    assert_eq!(harness.get_last_id().as_str(), "up");
    key(&mut headless, Key::DownArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Space),
        "panel",
        "↓ moves down a vertical bar"
    );
    key(&mut headless, Key::RightArrow);
    assert_eq!(
        chosen(&mut headless, &harness, Key::Space),
        "panel",
        "→ is not a vertical bar's"
    );
    key(&mut headless, Key::UpArrow);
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

#[test]
fn toggle_groups_and_links_are_items() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToolBarHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // A single-choice group: Tree on, then Map turns it off; Map again turns itself off.
    headless.click(TREE_X, GROUP_Y);
    settle(&mut headless);
    headless.click(MAP_X, GROUP_Y);
    settle(&mut headless);
    let on = |index| {
        slint::Model::row_data(&harness.get_group_items(), index).is_some_and(|item| item.checked)
    };
    assert!(!on(0) && on(1), "Map on turns Tree off in the model");
    headless.click(MAP_X, GROUP_Y);
    settle(&mut headless);
    assert_eq!(
        harness.get_group_log().as_str(),
        "tree+ map+ tree- map- ",
        "one of a group on at a time, and none possible"
    );

    // Toggles without a group are independent.
    headless.click(HIDDEN_X, GROUP_Y);
    settle(&mut headless);
    headless.click(SYSTEM_X, GROUP_Y);
    settle(&mut headless);
    assert_eq!(
        harness.get_group_log().as_str(),
        "tree+ map+ tree- map- hidden+ system+ ",
        "independent toggles stay on together"
    );

    // A link reports `link-opened`, not `activated`.
    let activations = harness.get_activations();
    headless.click(HELP_X, GROUP_Y);
    settle(&mut headless);
    assert_eq!(
        (harness.get_last_link().as_str(), harness.get_activations()),
        ("help", activations),
        "a link opens"
    );

    // Both are in the walk: from Help, Home reaches Tree, → Map, Space turns it on; End and Enter open the link.
    harness.set_last_link(slint::SharedString::default());
    key(&mut headless, Key::Home);
    key(&mut headless, Key::Space);
    key(&mut headless, Key::RightArrow);
    key(&mut headless, Key::Space);
    assert!(
        harness.get_group_log().ends_with("tree+ map+ tree- "),
        "the arrows walk a group, which Space flips: {}",
        harness.get_group_log()
    );
    key(&mut headless, Key::End);
    key(&mut headless, Key::Return);
    assert_eq!(
        harness.get_last_link().as_str(),
        "help",
        "End, Enter on the link"
    );

    // Folded, the group's Map is a radio item: with Tree turned on (Map off), choosing Map turns Tree off as in the
    // bar; the link opens from the menu.
    harness.set_group_width(ONE_SHOWN);
    settle(&mut headless);
    assert_eq!(harness.get_group_shown(), 1, "only Tree shows");
    // The focused link folded away with the focus: a click on Tree gives it back.
    headless.click(TREE_X, GROUP_Y);
    settle(&mut headless);
    key(&mut headless, Key::End);
    key(&mut headless, Key::Return);
    headless.wait(FADE);
    settle(&mut headless);
    key(&mut headless, Key::Return);
    headless.wait(MENU_FADE);
    settle(&mut headless);
    assert!(
        harness.get_group_log().ends_with("tree+ map- map+ tree- "),
        "a folded group toggle turns the others off: {}",
        harness.get_group_log()
    );
    harness.set_last_link(slint::SharedString::default());
    key(&mut headless, Key::Return);
    headless.wait(FADE);
    settle(&mut headless);
    key(&mut headless, Key::UpArrow);
    key(&mut headless, Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        harness.get_last_link().as_str(),
        "help",
        "a folded link opens from the menu"
    );
}
