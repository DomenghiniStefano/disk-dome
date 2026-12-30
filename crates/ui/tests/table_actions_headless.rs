//! The Table's `actions` column off screen (`crates/dome-ui/ui/components/table/table.slint`), on the test window
//! `KitTableHarness`: the actions show on the row under the pointer, the cursor's and the selected ones, as small icon
//! buttons at the cell's end with a «…» that lists them all; up to two are buttons, more keep the column's
//! `inline-actions` first ones and a destructive one is only in the menu; a click runs `cell-action` and never selects;
//! a disabled action never runs; the keys reach a row's actions from the row (→ on a file, Tab), move between them, run
//! them and come back (Esc, ← and Shift+Tab before the first), and ↑ ↓ keep the place on the rows above and below; a
//! fitted actions column takes all its stops.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_ui::explore_selection::plain_gesture;
use diskdome_ui::generated::{
    InkTone, KitColumns, KitTableHarness, MenuEntry, MenuItemVariant, TableCell, TableColumn,
    TableColumnKind, TableRow, Theme,
};
use diskdome_ui::kit_table::flat_row;
use diskdome_ui::table_cells::cell;
use dome_ui::table::TableSelection;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, named, only};
use dome_ui_headless::pixels::{near_within, rgba};
use dome_ui_headless::waits::{INTO_EXIT_FADE, PAST_BASE, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use support::table::{HEADER, INSET, ROW, WIDTH, harness, row_y, window_chords_go_on};

/// The Name, and the actions column: three 22 px stops 4 px apart (`tool-gap`) inside the 6 px cell padding need 86.
const NAME: f32 = 300.0;
const ACTIONS: f32 = 90.0;
/// Narrower actions columns: two stops fit in 64 (2 × 22 + 4 + 2 × 6 = 60), one in 50.
const TWO_STOPS: f32 = 64.0;
const ONE_STOP: f32 = 50.0;
/// A table this much wider than the Name shows only the start of the actions column.
const HIDDEN_ROOM: f32 = 40.0;
const CELL_PAD: f32 = 6.0;
const GAP: f32 = 4.0;
/// `crates/dome-ui/ui/components/table/table.slint`: a grip is a 6 px handle on the right edge; a press 3 px inside the
/// edge is on it.
const GRIP_INSET: f32 = 3.0;
/// A pixel of the keyboard ring (`focus`), this far under the button's bottom edge (its 1 px gap, then 2 px).
const RING_IN: f32 = 2.0;
/// The ring is a rounded frame: its edge pixels are blended a little with the ground.
const RING_EDGE: u8 = 16;
/// The menu under a «…»: its top below the «…» (`popup-gap` 4, the 1 px edge, `menu-pad` 4), the middle of its fourth
/// item (`menu-item` 24), a point inside it left of the «…»'s edge, and how much darker the ground beside it is (the
/// menu is read once its fade-in is over, `PAST_BASE`).
const MENU_TOP: f32 = 9.0;
const MENU_ITEM: f32 = 24.0;
const MENU_LAST_ITEM: f32 = 3.5 * MENU_ITEM;
const MENU_PROBE: f32 = 20.0;
const DARKER: u32 = 24;
/// A point on a row's name.
const NAME_X: f32 = INSET + 40.0;
/// The actions cell's end, where its last stop ends (`crates/dome-ui/ui/components/table/table.slint`: the actions sit
/// at the cell's end).
const CELL_END: f32 = INSET + NAME + ACTIONS - CELL_PAD;
const ROWS: usize = 10;
/// The rows with their own actions: one whose Open is disabled, one with two actions only, one with none, one with
/// Open and a destructive Delete.
const DISABLED_ROW: usize = 3;
const TWO_ROW: usize = 5;
const NONE_ROW: usize = 6;
const DANGER_ROW: usize = 7;

/// The middle of stop `stop` of `stops` in a row's actions cell, counted from the cell's end.
fn stop_x(stop: usize, stops: usize) -> f32 {
    let from_end = (stops - 1 - stop) as f32;
    CELL_END - from_end * (ROW + GAP) - ROW / 2.0
}

fn action(id: &str, label: &str, danger: bool, disabled: bool) -> MenuEntry {
    MenuEntry {
        id: SharedString::from(id),
        label: SharedString::from(label),
        variant: if danger {
            MenuItemVariant::Danger
        } else {
            MenuItemVariant::Normal
        },
        disabled,
        reason: SharedString::from(if disabled { "Online only" } else { "" }),
        ..Default::default()
    }
}

fn actions(list: Vec<MenuEntry>) -> ModelRc<MenuEntry> {
    ModelRc::new(VecModel::from(list))
}

/// The rows: most share one model of four actions (Open, Show in folder, Delete, Properties); the special rows have
/// their own.
fn rows() -> Rc<VecModel<TableRow>> {
    let four = |open_disabled| {
        actions(vec![
            action("open", "Open", false, open_disabled),
            action("show", "Show in folder", false, false),
            action("delete", "Delete", true, false),
            action("properties", "Properties", false, false),
        ])
    };
    let shared = four(false);
    let rows = (0..ROWS).map(|row| {
        let list = match row {
            DISABLED_ROW => four(true),
            TWO_ROW => actions(vec![
                action("open", "Open", false, false),
                action("show", "Show in folder", false, false),
            ]),
            NONE_ROW => ModelRc::default(),
            DANGER_ROW => actions(vec![
                action("open", "Open", false, false),
                action("delete", "Delete", true, false),
            ]),
            _ => shared.clone(),
        };
        flat_row(
            ModelRc::new(VecModel::from(vec![
                cell(format!("row-{row}"), InkTone::Normal),
                TableCell {
                    actions: list,
                    ..Default::default()
                },
            ])),
            false,
        )
    });
    Rc::new(VecModel::from(rows.collect::<Vec<_>>()))
}

/// How many buttons a screen reader finds named `label`.
fn buttons(harness: &KitTableHarness, label: &str) -> usize {
    named(harness, label, AccessibleRole::Button).len()
}

/// The button named `label`, which must be the only one.
fn button(harness: &KitTableHarness, label: &str) -> ElementHandle {
    only(harness, label, AccessibleRole::Button)
}

/// The right edge of the menu open under row `slot`'s «…»: along its last item (Properties, never highlighted here), the
/// first pixel right of a point inside it that is darker than its surface: the window's ground or the menu's shadow.
fn menu_right(headless: &mut Headless, slot: usize) -> f32 {
    headless.wait(PAST_BASE);
    let y = (row_y(slot) + ROW / 2.0 + MENU_TOP + MENU_LAST_ITEM) as usize;
    let from = (CELL_END - MENU_PROBE) as usize;
    let shade = |pixel: [u8; 4]| {
        pixel[..3]
            .iter()
            .map(|&channel| u32::from(channel))
            .sum::<u32>()
    };
    let surface = shade(headless.pixel(from, y));
    let width = headless.size().0;
    (from..width)
        .find(|&x| shade(headless.pixel(x, y)) + DARKER < surface)
        .unwrap_or(width) as f32
}

fn selected(rows: &VecModel<TableRow>) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| row.selected)
        .map(|(at, _)| at)
        .collect()
}

/// The last action run: its row, its column and its id.
fn acted(harness: &KitTableHarness) -> (i32, i32, String) {
    (
        harness.get_acted_row(),
        harness.get_acted_column(),
        harness.get_acted_id().to_string(),
    )
}

/// The test window over the rows: the Name and an actions column of two inline ones, the Columns… button off, the
/// table's own words in English; shown off screen and settled.
fn open() -> (Headless, KitTableHarness, Rc<VecModel<TableRow>>) {
    let (mut headless, harness) = harness();
    harness.set_column_picker(false);
    actions_column(&harness, ACTIONS, 2);
    harness
        .global::<KitColumns>()
        .set_columns_width(NAME + ACTIONS);
    let rows = rows();
    harness.set_rows(ModelRc::from(rows.clone()));
    let selection = Rc::new(RefCell::new(TableSelection::default()));
    let selecting = rows.clone();
    harness.on_select(move |row, gesture| {
        let row = u32::try_from(row).unwrap_or(u32::MAX);
        selection
            .borrow_mut()
            .apply(plain_gesture(gesture), row, ROWS as u32);
        for at in 0..ROWS {
            if let Some(mut item) = selecting.row_data(at) {
                item.selected = selection.borrow().contains(at as u32);
                selecting.set_row_data(at, item);
            }
        }
    });
    // The table's own words in English, whatever this PC's language.
    slint::select_bundled_translation("en").expect("English is the source");
    harness.show().expect("the harness shows off screen");
    headless.settle();
    assert_eq!(
        harness.get_inset(),
        INSET,
        "the harness's inset is `space-32`"
    );
    assert_eq!(harness.get_row_height(), ROW, "rows are `row` tall");
    (headless, harness, rows)
}

/// The Name, and an actions column `width` wide with `inline_actions` of them as buttons.
fn actions_column(harness: &KitTableHarness, width: f32, inline_actions: i32) {
    harness
        .global::<KitColumns>()
        .set_columns(ModelRc::new(VecModel::from(vec![
            TableColumn {
                title: SharedString::from("Name"),
                width: NAME,
                kind: TableColumnKind::Text,
                ..Default::default()
            },
            TableColumn {
                title: SharedString::from("Actions"),
                width,
                kind: TableColumnKind::Actions,
                inline_actions,
                ..Default::default()
            },
        ])));
}

/// The pointer on row `slot`'s name, so the row shows its actions.
fn hover_row(headless: &mut Headless, slot: usize) {
    headless.hover(NAME_X, row_y(slot));
    headless.settle();
}

/// The menu of row 2's «…», opened by a click on it.
fn open_row_menu(headless: &mut Headless) {
    hover_row(headless, 2);
    headless.click(stop_x(2, 3), row_y(2));
    headless.settle();
}

/// Row 0 clicked, so the table has the focus, the cursor and the selection there; the pointer then on row 9.
fn select_first_row(headless: &mut Headless) {
    headless.click(NAME_X, row_y(0));
    headless.hover(NAME_X, row_y(9));
    headless.settle();
}

/// The keys on row 0's first action.
fn keys_in_first_actions(headless: &mut Headless) {
    select_first_row(headless);
    headless.press_key(Key::RightArrow);
    headless.settle();
}

/// The keys on row 0's «…», its last stop.
fn keys_on_more(headless: &mut Headless) {
    keys_in_first_actions(headless);
    for _ in 0..3 {
        headless.press_key(Key::RightArrow);
    }
    headless.settle();
}

/// The keys down the actions from row 0 to the disabled stop on `DISABLED_ROW`.
fn keys_on_disabled_stop(headless: &mut Headless) {
    keys_in_first_actions(headless);
    for _ in 0..DISABLED_ROW {
        headless.press_key(Key::DownArrow);
    }
    headless.settle();
}

/// The keys on the second and last button of `TWO_ROW`.
fn keys_on_two_row_end(headless: &mut Headless) {
    keys_on_disabled_stop(headless);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::End);
}

#[test]
fn no_row_shows_its_actions_at_rest() {
    let (_headless, harness, _rows) = open();
    // At rest no row shows its actions: they are not even built.
    assert_eq!(buttons(&harness, "Open, row-2"), 0, "no actions at rest");
}

/// Two buttons and the «…» at the cell's end, named with the row for a screen reader; Delete, destructive, is no
/// button.
#[test]
fn the_row_under_the_pointer_shows_its_actions_at_the_cells_end() {
    let (mut headless, harness, _rows) = open();
    hover_row(&mut headless, 2);
    let open = button(&harness, "Open, row-2");
    assert_eq!(buttons(&harness, "Open, row-1"), 0, "only the hovered row");
    assert_eq!(
        buttons(&harness, "Delete, row-2"),
        0,
        "the third action is past the column's two inline ones"
    );
    assert_eq!(
        open.absolute_position().x,
        stop_x(0, 3) - ROW / 2.0,
        "the first of three stops at the cell's end"
    );
    assert_eq!(
        open.size().width,
        ROW,
        "a button is square at the row's height"
    );
    assert_eq!(
        button(&harness, "More actions, row-2")
            .absolute_position()
            .x,
        stop_x(2, 3) - ROW / 2.0,
        "the «…» last"
    );
    assert_eq!(
        button(&harness, "Open, row-2")
            .accessible_description()
            .unwrap_or_default(),
        "Open",
        "the tooltip says the action"
    );
}

#[test]
fn the_more_button_is_named_in_the_interfaces_language() {
    let (mut headless, harness, _rows) = open();
    hover_row(&mut headless, 2);
    slint::select_bundled_translation("it").expect("Italian is bundled");
    headless.settle();
    assert_eq!(
        buttons(&harness, "Altre azioni, row-2"),
        1,
        "the «…» is named in the interface's language"
    );
}

/// The row keeps its hover while the pointer is on a button, the action runs, the row is not selected, the cursor does
/// not move, and the table takes the focus.
#[test]
fn a_click_on_an_action_button_runs_it_and_selects_nothing() {
    let (mut headless, harness, rows) = open();
    hover_row(&mut headless, 2);
    headless.hover(stop_x(0, 3), row_y(2));
    headless.settle();
    assert_eq!(
        buttons(&harness, "Open, row-2"),
        1,
        "the buttons stay under the pointer"
    );
    headless.click(stop_x(0, 3), row_y(2));
    headless.settle();
    assert_eq!(
        acted(&harness),
        (2, 1, "open".to_owned()),
        "a click runs the action"
    );
    assert!(
        selected(&rows).is_empty(),
        "running an action selects nothing"
    );
    assert_eq!(harness.get_cursor_row(), -1, "nor moves the cursor");
    assert!(harness.get_focused(), "the table takes the focus");
}

#[test]
fn a_double_click_on_a_button_runs_twice_and_opens_no_row() {
    let (mut headless, harness, _rows) = open();
    hover_row(&mut headless, 2);
    let runs = harness.get_actions_run();
    headless.double_click(stop_x(1, 3), row_y(2));
    headless.settle();
    assert_eq!(acted(&harness).2, "show", "the second button");
    assert_eq!(
        harness.get_actions_run(),
        runs + 2,
        "a double click on a button is two runs"
    );
    assert_eq!(
        harness.get_opened_row(),
        -1,
        "a double click on a button does not open the row"
    );
}

#[test]
fn the_more_button_opens_a_menu_aligned_on_it() {
    let (mut headless, harness, _rows) = open();
    open_row_menu(&mut headless);
    assert!(harness.get_actions_menu_open(), "the «…» opens the menu");
    assert_eq!(
        menu_right(&mut headless, 2),
        CELL_END,
        "the menu's right edge is the «…»'s, so it stays over the table"
    );
    let more = button(&harness, "More actions, row-2");
    assert_eq!(
        (more.accessible_expandable(), more.accessible_expanded()),
        (Some(true), Some(true)),
        "the «…» says it opens a menu, and that it is open"
    );
}

#[test]
fn the_actions_stay_while_their_menu_is_open() {
    let (mut headless, harness, _rows) = open();
    open_row_menu(&mut headless);
    headless.wait(PAST_BASE);
    hover_row(&mut headless, 8);
    assert_eq!(
        buttons(&harness, "More actions, row-2"),
        1,
        "the actions stay while their menu is open"
    );
}

/// File Explorer keeps the selection in its active colour while a menu over the table holds the focus: the row's «…»
/// menu leaves the selected row's fill as it was.
#[test]
fn the_selection_keeps_its_active_colour_while_the_menu_is_open() {
    let (mut headless, _harness, _rows) = open();
    headless.click(NAME_X, row_y(2));
    headless.wait(PAST_FAST);
    // Right of the short name, where only the row's fill is drawn.
    let fill = |headless: &Headless| {
        headless.pixel((INSET + NAME - MENU_PROBE) as usize, row_y(2) as usize)
    };
    let focused = fill(&headless);
    open_row_menu(&mut headless);
    headless.wait(PAST_BASE);
    assert_eq!(
        fill(&headless),
        focused,
        "the selection keeps its active colour"
    );
}

/// § 6.2: the window's own chords go on from a row's actions to the window, which takes each: the keys stay on the
/// stop and nothing runs.
#[test]
fn the_windows_chords_go_on_from_the_actions() {
    let (mut headless, harness, _rows) = open();
    keys_in_first_actions(&mut headless);
    window_chords_go_on(&mut headless, &harness);
    assert_eq!(
        (
            harness.get_action_column(),
            harness.get_action_stop(),
            harness.get_actions_run()
        ),
        (1, 0, 0),
        "the keys stay on the first stop, and nothing runs"
    );
}

/// ↓ from nothing highlights the first item, two more reach Delete.
#[test]
fn the_menu_runs_a_destructive_action_and_closes() {
    let (mut headless, harness, rows) = open();
    open_row_menu(&mut headless);
    headless.wait(PAST_BASE);
    hover_row(&mut headless, 8);
    for _ in 0..3 {
        headless.press_key(Key::DownArrow);
    }
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    headless.settle();
    assert_eq!(
        acted(&harness),
        (2, 1, "delete".to_owned()),
        "the menu runs a destructive action"
    );
    assert!(!harness.get_actions_menu_open(), "and closes");
    assert!(selected(&rows).is_empty(), "nothing selected");
}

#[test]
fn a_disabled_action_says_why() {
    let (mut headless, harness, _rows) = open();
    hover_row(&mut headless, DISABLED_ROW);
    let disabled = button(&harness, &format!("Open, row-{DISABLED_ROW}"));
    assert_eq!(
        disabled.accessible_enabled(),
        Some(false),
        "a disabled action is disabled"
    );
    assert_eq!(
        disabled.accessible_description().unwrap_or_default(),
        "Online only",
        "its tooltip gives the reason"
    );
}

#[test]
fn a_disabled_action_never_runs() {
    let (mut headless, harness, _rows) = open();
    // An action run on row 2 first, so the last one run is known.
    hover_row(&mut headless, 2);
    headless.click(stop_x(0, 3), row_y(2));
    headless.settle();
    hover_row(&mut headless, DISABLED_ROW);
    headless.hover(stop_x(0, 3), row_y(DISABLED_ROW));
    headless.click(stop_x(0, 3), row_y(DISABLED_ROW));
    headless.settle();
    assert_eq!(acted(&harness).0, 2, "a disabled action does not run");
}

#[test]
fn two_actions_are_two_buttons_and_no_more_button() {
    let (mut headless, harness, _rows) = open();
    hover_row(&mut headless, TWO_ROW);
    assert_eq!(
        buttons(&harness, &format!("Show in folder, row-{TWO_ROW}")),
        1
    );
    assert_eq!(
        buttons(&harness, &format!("More actions, row-{TWO_ROW}")),
        0,
        "two actions: no «…»"
    );
}

#[test]
fn a_destructive_action_waits_in_the_more_menu() {
    let (mut headless, harness, _rows) = open();
    hover_row(&mut headless, DANGER_ROW);
    assert_eq!(buttons(&harness, &format!("Open, row-{DANGER_ROW}")), 1);
    assert_eq!(
        buttons(&harness, &format!("Delete, row-{DANGER_ROW}")),
        0,
        "a destructive action is never a button"
    );
    assert_eq!(
        buttons(&harness, &format!("More actions, row-{DANGER_ROW}")),
        1,
        "Delete waits in the «…»"
    );
}

/// The selected rows and the cursor's row show their actions too.
#[test]
fn the_selected_rows_and_the_cursors_row_show_their_actions() {
    let (mut headless, harness, rows) = open();
    select_first_row(&mut headless);
    assert_eq!(selected(&rows), [0]);
    assert_eq!(
        buttons(&harness, "Open, row-0"),
        1,
        "the selected, cursor row shows its actions"
    );
    // Ctrl+↓ moves the cursor alone: the cursor's row shows its actions unselected, the selected row without the cursor.
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.settle();
    assert_eq!(
        buttons(&harness, "Open, row-1"),
        1,
        "the cursor's row shows its actions"
    );
    assert_eq!(
        buttons(&harness, "Open, row-0"),
        1,
        "a selected row shows its actions"
    );
}

/// The keys (WAI-ARIA grid): → on a file enters its actions.
#[test]
fn right_arrow_on_a_file_enters_its_actions() {
    let (mut headless, harness, _rows) = open();
    keys_in_first_actions(&mut headless);
    assert_eq!(
        (harness.get_action_column(), harness.get_action_stop()),
        (1, 0),
        "→ enters the actions"
    );
}

/// The keyboard's ring (`border-focus` of `focus`, `focus-gap` outside the button) is on the stop the keys are on.
#[test]
fn the_stop_the_keys_are_on_has_the_keyboard_ring() {
    let (mut headless, harness, _rows) = open();
    keys_in_first_actions(&mut headless);
    let focus = rgba(harness.global::<Theme>().get_focus());
    let ring = |stop: usize| {
        headless.pixel(
            stop_x(stop, 3) as usize,
            (row_y(0) + ROW / 2.0 + RING_IN) as usize,
        )
    };
    assert!(
        near_within(ring(0), focus, RING_EDGE),
        "the first stop has the ring"
    );
    assert!(
        !near_within(ring(1), focus, RING_EDGE),
        "the second has none"
    );
}

#[test]
fn the_stop_the_keys_are_on_says_its_tooltip() {
    let (mut headless, harness, _rows) = open();
    keys_in_first_actions(&mut headless);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("Open"),
        "the stop the keys are on says its tooltip"
    );
}

#[test]
fn enter_runs_the_stops_action_and_keeps_the_selection() {
    let (mut headless, harness, rows) = open();
    keys_in_first_actions(&mut headless);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        acted(&harness),
        (0, 1, "open".to_owned()),
        "Enter runs the stop's action"
    );
    assert_eq!(selected(&rows), [0], "the selection stays");
}

#[test]
fn right_arrow_stops_on_the_more_button() {
    let (mut headless, harness, _rows) = open();
    keys_on_more(&mut headless);
    assert_eq!(harness.get_action_stop(), 2, "→ stops on the «…», the last");
}

#[test]
fn space_on_the_more_button_opens_a_menu_aligned_on_it() {
    let (mut headless, harness, _rows) = open();
    keys_on_more(&mut headless);
    headless.press_key(Key::Space);
    headless.settle();
    assert!(
        harness.get_actions_menu_open(),
        "Space on the «…» opens the menu"
    );
    assert_eq!(
        menu_right(&mut headless, 0),
        CELL_END,
        "opened by the keys, it is aligned on the «…» too"
    );
}

#[test]
fn a_menu_opened_by_the_keys_starts_on_its_first_item_and_gives_them_back() {
    let (mut headless, harness, _rows) = open();
    keys_on_more(&mut headless);
    headless.press_key(Key::Space);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    headless.settle();
    assert_eq!(
        acted(&harness).2,
        "show",
        "opened on its first item, ↓ reaches the second"
    );
    assert!(harness.get_focused(), "the focus is back on the table");
    assert_eq!(harness.get_action_stop(), 2, "and on the «…»");
}

/// A choice waits for its menu's fade (`menu.slint`); another row's menu opened during that fade closes it first, and
/// the choice still runs on the row whose menu it was made in.
#[test]
fn a_choice_runs_on_its_own_row_when_another_menu_opens_during_its_fade() {
    let (mut headless, harness, _rows) = open();
    keys_on_more(&mut headless);
    headless.key(Key::Space);
    headless.wait(PAST_BASE);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.advance(INTO_EXIT_FADE);
    headless.frame();
    // The keys are back on the table during the fade: row 1's «…», and Space opens its menu.
    headless.key(Key::DownArrow);
    headless.key(Key::Space);
    assert_eq!(
        acted(&harness),
        (0, 1, "show".to_owned()),
        "the choice runs on row 0, where its menu was"
    );
    headless.wait(PAST_BASE);
    assert!(harness.get_actions_menu_open(), "row 1's menu is open");
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    headless.settle();
    assert_eq!(
        acted(&harness),
        (1, 1, "show".to_owned()),
        "and its own choice runs on row 1"
    );
}

#[test]
fn home_goes_to_the_first_stop() {
    let (mut headless, harness, _rows) = open();
    keys_on_more(&mut headless);
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(harness.get_action_stop(), 0, "Home: the first stop");
}

#[test]
fn escape_goes_back_to_the_row_and_keeps_the_selection() {
    let (mut headless, harness, rows) = open();
    keys_in_first_actions(&mut headless);
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_action_column(), -1, "Esc goes back to the row");
    assert_eq!(selected(&rows), [0], "and keeps the selection");
}

#[test]
fn left_arrow_before_the_first_stop_goes_back_to_the_row() {
    let (mut headless, harness, _rows) = open();
    select_first_row(&mut headless);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(
        harness.get_action_column(),
        -1,
        "← before the first stop goes back to the row"
    );
}

/// Tab enters the actions too: it works on a folder, whose → opens it.
#[test]
fn tab_enters_the_actions() {
    let (mut headless, harness, _rows) = open();
    select_first_row(&mut headless);
    headless.press_key(Key::Tab);
    headless.settle();
    assert_eq!(harness.get_action_column(), 1, "Tab enters the actions");
}

#[test]
fn shift_tab_before_the_first_stop_goes_back_to_the_row() {
    let (mut headless, harness, _rows) = open();
    select_first_row(&mut headless);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    assert_eq!(
        harness.get_action_column(),
        -1,
        "Shift+Tab before the first: the row"
    );
}

#[test]
fn tab_past_the_last_stop_reaches_the_header() {
    let (mut headless, harness, _rows) = open();
    select_first_row(&mut headless);
    for _ in 0..4 {
        headless.press_key(Key::Tab);
    }
    headless.settle();
    assert_eq!(
        harness.get_header_cursor(),
        0,
        "Tab after the last stop: the header"
    );
    assert_eq!(harness.get_action_column(), -1);
}

/// A grid keeps its column on the rows below.
#[test]
fn down_arrow_keeps_the_stop_on_the_rows_below() {
    let (mut headless, harness, _rows) = open();
    keys_on_disabled_stop(&mut headless);
    assert_eq!(harness.get_cursor_row(), DISABLED_ROW as i32);
    assert_eq!(
        (harness.get_action_column(), harness.get_action_stop()),
        (1, 0),
        "↓ keeps the stop"
    );
}

#[test]
fn enter_on_a_disabled_stop_runs_nothing() {
    let (mut headless, harness, _rows) = open();
    keys_on_disabled_stop(&mut headless);
    let before = acted(&harness);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(acted(&harness), before, "a disabled stop runs nothing");
}

#[test]
fn end_on_a_row_with_two_buttons_is_the_second() {
    let (mut headless, harness, _rows) = open();
    keys_on_two_row_end(&mut headless);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        acted(&harness),
        (TWO_ROW as i32, 1, "show".to_owned()),
        "End on two buttons: the second"
    );
}

#[test]
fn enter_on_a_row_without_actions_opens_it() {
    let (mut headless, harness, _rows) = open();
    keys_on_two_row_end(&mut headless);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_opened_row(),
        NONE_ROW as i32,
        "a row without actions: Enter opens the row"
    );
}

#[test]
fn the_stop_is_kept_across_a_row_without_actions() {
    let (mut headless, harness, _rows) = open();
    keys_on_two_row_end(&mut headless);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        harness.get_action_stop(),
        1,
        "the place kept from the row above"
    );
    headless.press_key(Key::Home);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        acted(&harness),
        (DANGER_ROW as i32, 1, "open".to_owned()),
        "back in the actions on the next row that has some"
    );
}

#[test]
fn shift_f10_in_the_actions_opens_the_rows_menu() {
    let (mut headless, harness, _rows) = open();
    keys_on_two_row_end(&mut headless);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Home);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    assert_eq!(
        harness.get_menu_row(),
        DANGER_ROW as i32,
        "Shift+F10: the row's context menu"
    );
}

/// Row 2 selected, the pointer on `TWO_ROW`: both show their actions.
fn show_two_rows_actions(headless: &mut Headless) {
    headless.click(NAME_X, row_y(2));
    hover_row(headless, TWO_ROW);
}

/// Short of room the buttons give way from the end and the «…» takes them: two stops fit in 64 px.
#[test]
fn two_stops_of_room_keep_one_button_and_the_more_button() {
    let (mut headless, harness, _rows) = open();
    actions_column(&harness, TWO_STOPS, 2);
    show_two_rows_actions(&mut headless);
    assert_eq!(
        buttons(&harness, "Open, row-2"),
        1,
        "two stops: the first button…"
    );
    assert_eq!(
        buttons(&harness, "Show in folder, row-2"),
        0,
        "…gives the second's place…"
    );
    assert_eq!(buttons(&harness, "More actions, row-2"), 1, "…to the «…»");
    assert_eq!(
        buttons(&harness, &format!("Show in folder, row-{TWO_ROW}")),
        1,
        "two actions in two stops: both buttons"
    );
}

#[test]
fn one_stop_of_room_keeps_only_the_more_button() {
    let (mut headless, harness, _rows) = open();
    show_two_rows_actions(&mut headless);
    actions_column(&harness, ONE_STOP, 2);
    headless.settle();
    assert_eq!(
        buttons(&harness, &format!("Open, row-{TWO_ROW}")),
        0,
        "one stop: no button…"
    );
    assert_eq!(
        buttons(&harness, &format!("More actions, row-{TWO_ROW}")),
        1,
        "…only the «…», which lists them all"
    );
}

/// With `inline-actions` 0, the default, more than two actions are all in the «…»: row 2 has four.
#[test]
fn with_no_inline_actions_all_of_them_are_in_the_more_menu() {
    let (mut headless, harness, _rows) = open();
    show_two_rows_actions(&mut headless);
    actions_column(&harness, ACTIONS, 0);
    headless.settle();
    assert_eq!(
        (
            buttons(&harness, "Open, row-2"),
            buttons(&harness, "More actions, row-2")
        ),
        (0, 1),
        "no inline actions: no button, only the «…»"
    );
}

/// In a table narrower than its columns.
#[test]
fn the_keys_entering_an_actions_cell_scroll_it_into_view() {
    let (mut headless, harness, _rows) = open();
    harness.set_table_width(NAME + HIDDEN_ROOM);
    headless.click(NAME_X, row_y(0));
    headless.settle();
    assert_eq!(
        harness.get_scroll_x(),
        0.0,
        "the actions column starts out of view"
    );
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_action_column(), 1);
    assert_eq!(
        harness.get_scroll_x(),
        ACTIONS - HIDDEN_ROOM,
        "scrolled just enough to show it whole"
    );
}

/// Its widest cell in view takes three stops: two buttons and the «…».
#[test]
fn a_grip_double_click_fits_the_actions_column_to_its_stops() {
    let (mut headless, harness, _rows) = open();
    harness.set_table_width(WIDTH as f32 - 2.0 * INSET);
    headless.settle();
    let fitted = Rc::new(RefCell::new(Vec::new()));
    let recorder = fitted.clone();
    harness
        .global::<KitColumns>()
        .on_column_resized(move |column, width| recorder.borrow_mut().push((column, width)));
    headless.double_click(INSET + NAME + ACTIONS - GRIP_INSET, INSET + HEADER / 2.0);
    headless.settle();
    assert_eq!(
        fitted.borrow()[..],
        [(1, 2.0 * CELL_PAD + 3.0 * ROW + 2.0 * GAP)],
        "the actions column fits its three stops"
    );
}
