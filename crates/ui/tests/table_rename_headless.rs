//! The Table's rename in place (`crates/dome-ui/ui/components/table/table.slint`, § 6.5), on its test window
//! `KitTableHarness` over the Kit's fake files: F2 opens a field on the cursor's row with the name selected without its
//! extension; each change is reported; Enter commits and gives the keys back to the table; a name the owner refuses
//! keeps the field open with its error in a bubble, an error left from an earlier rename is not; Esc, Tab, a click
//! elsewhere, a scroll and rows inserted above cancel; while the field is open the table's keys (↓, the Menu key) go to
//! it; a rename the app starts out of view brings its row into view; a folder's whole name is selected; a pending row
//! is not renamed.

#![cfg(feature = "kit")]

mod support;

use std::rc::Rc;

use diskdome_ui::generated::{KitTableHarness, TableEntryKind, TableRow, TableRowState};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, only};
use dome_ui_headless::waits::PAST_TOOLTIP_WATCH;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{Model, ModelRc, VecModel};
use support::table::{INSET, over_fake_rows, row_y, show};

const ROWS: u32 = 1000;
/// A point on a row's name.
const NAME_X: f32 = INSET + 40.0;
/// The row renamed, and the fake name it holds (`src/kit_table.rs`: `file-` and the row in eight digits, `.dat`).
const RENAMED: i32 = 2;
const NAME: &str = "file-00000002.dat";
/// One notch of a mouse wheel (Slint's winit backend: 60 px).
const NOTCH: f32 = 60.0;
/// What a screen reader calls the field (`TableTexts.new-name`).
const FIELD_NAME: &str = "New name";
/// The error the test's owner gives a name it refuses.
const REFUSED: &str = "A name can't contain :";
/// Turns of the wheel that scroll the rows.
const BURST: u32 = 3;

/// The test window over the fake rows, shown, with the field open on `RENAMED` by a click and F2.
fn renaming() -> (Headless, KitTableHarness) {
    let (mut headless, harness, _rows) = over_fake_rows(ROWS);
    shown_in_english(&mut headless, &harness);
    open_field(&mut headless);
    (headless, harness)
}

/// The test window over a copy of the fake rows the test can change, `RENAMED` changed by `change`, shown, with F2
/// pressed on `RENAMED`.
fn renaming_over(
    change: impl FnOnce(&mut TableRow),
) -> (Headless, KitTableHarness, Rc<VecModel<TableRow>>) {
    let (mut headless, harness, fake) = over_fake_rows(ROWS);
    let rows = Rc::new(VecModel::from(
        (0..fake.row_count())
            .filter_map(|row| fake.row_data(row))
            .collect::<Vec<_>>(),
    ));
    let mut renamed = rows.row_data(RENAMED as usize).expect("the renamed row");
    change(&mut renamed);
    rows.set_row_data(RENAMED as usize, renamed);
    harness.set_rows(ModelRc::from(rows.clone()));
    shown_in_english(&mut headless, &harness);
    open_field(&mut headless);
    (headless, harness, rows)
}

/// Shows the test window. The field's name is translated, and the language follows the machine's: the test reads the
/// English one.
fn shown_in_english(headless: &mut Headless, harness: &KitTableHarness) {
    slint::select_bundled_translation("en").expect("English is the source");
    show(headless, harness);
}

/// A click on `RENAMED`, then F2.
fn open_field(headless: &mut Headless) {
    headless.click(NAME_X, row_y(RENAMED as usize));
    headless.settle();
    headless.key(Key::F2);
}

#[test]
fn f2_opens_a_field_on_the_cursor_row() {
    let (_headless, harness) = renaming();
    assert_eq!(harness.get_editing_row(), RENAMED);
    only(&harness, FIELD_NAME, AccessibleRole::TextInput);
}

/// The name without its extension is selected: what is typed replaces it, the extension stays.
#[test]
fn the_name_is_selected_without_its_extension() {
    let (mut headless, harness) = renaming();
    headless.type_keys("x");
    headless.key(Key::Return);
    assert_eq!(harness.get_committed_text(), "x.dat");
}

#[test]
fn each_change_is_reported() {
    let (mut headless, harness) = renaming();
    headless.type_keys("ab");
    assert_eq!(harness.get_edited_text(), "ab.dat");
}

#[test]
fn enter_commits_and_gives_the_keys_back_to_the_table() {
    let (mut headless, harness) = renaming();
    headless.key(Key::Return);
    assert_eq!(
        (
            harness.get_committed_row(),
            harness.get_committed_text().as_str()
        ),
        (RENAMED, NAME)
    );
    assert_eq!(harness.get_editing_row(), -1, "the field closes");
    assert!(harness.get_focused(), "the keys are the table's again");
}

#[test]
fn a_refused_name_keeps_the_field_open_with_its_error_in_a_bubble() {
    let (mut headless, harness) = renaming();
    harness.set_error_on_commit(REFUSED.into());
    headless.key(Key::Return);
    assert_eq!(harness.get_editing_row(), RENAMED, "the field stays open");
    assert_eq!(bubble(&harness).as_deref(), Some(REFUSED));
}

/// An owner that leaves its error set when a rename is given up (the test window's does) does not greet the next
/// rename with it: the error shows once that field is edited or committed.
#[test]
fn an_error_left_from_an_earlier_rename_is_not_shown() {
    let (mut headless, harness) = renaming();
    harness.set_error_on_commit(REFUSED.into());
    headless.key(Key::Return);
    headless.key(Key::Escape);
    // The closed field's bubble goes once its host's beat finds it gone (`TooltipHost`, two watches).
    headless.wait(PAST_TOOLTIP_WATCH);
    headless.wait(PAST_TOOLTIP_WATCH);
    headless.key(Key::DownArrow);
    headless.key(Key::F2);
    assert_eq!(
        harness.get_editing_row(),
        RENAMED + 1,
        "the next row is renamed"
    );
    assert_eq!(bubble(&harness), None);
}

#[test]
fn esc_cancels_and_gives_the_keys_back_to_the_table() {
    let (mut headless, harness) = renaming();
    headless.key(Key::Escape);
    assert_eq!(harness.get_cancelled_row(), RENAMED);
    assert_eq!(harness.get_committed_row(), -1, "nothing is renamed");
    assert_eq!(harness.get_editing_row(), -1);
    assert!(harness.get_focused(), "the keys are the table's again");
}

/// Nothing is renamed by surprise (`CLAUDE.md`, rule 3): a click on another row gives the rename up.
#[test]
fn a_click_elsewhere_cancels() {
    let (mut headless, harness) = renaming();
    headless.click(NAME_X, row_y(5));
    headless.settle();
    assert_eq!(harness.get_cancelled_row(), RENAMED);
    assert_eq!(harness.get_committed_row(), -1, "nothing is renamed");
    assert_eq!(harness.get_editing_row(), -1);
}

/// Tab leaves the field for the focus walk, and the field's focus gone cancels.
#[test]
fn tab_leaves_the_field_and_cancels() {
    let (mut headless, harness) = renaming();
    headless.key(Key::Tab);
    assert_eq!(harness.get_cancelled_row(), RENAMED);
    assert_eq!(harness.get_committed_row(), -1, "nothing is renamed");
    assert_eq!(harness.get_editing_row(), -1);
}

/// The row would scroll away with its field.
#[test]
fn a_scroll_cancels() {
    let (mut headless, harness) = renaming();
    headless.wheel_burst(NAME_X, row_y(5), -NOTCH, BURST);
    headless.settle();
    assert_eq!(harness.get_cancelled_row(), RENAMED);
    assert_eq!(harness.get_editing_row(), -1);
}

/// ↓ moves the table's cursor and the Menu key opens the row's menu only once the field is closed. The field takes ↓
/// itself; the Menu key it leaves, and the table keeps it.
#[test]
fn the_tables_keys_go_to_the_field() {
    let (mut headless, harness) = renaming();
    headless.key(Key::DownArrow);
    headless.key(Key::Menu);
    assert_eq!(harness.get_cursor_row(), RENAMED, "the cursor stays");
    assert_eq!(harness.get_menu_requests(), 0, "no row's menu");
    assert_eq!(harness.get_editing_row(), RENAMED, "the field stays open");
}

/// A row inserted above (a live update) moves the renamed file down: the field would stay over another file, and
/// Enter would rename it (`CLAUDE.md`, rule 3). The rename is given up instead.
#[test]
fn rows_inserted_above_cancel_the_rename() {
    let (mut headless, harness, rows) = renaming_over(|_| {});
    let first = rows.row_data(0).expect("a first row");
    rows.insert(0, first);
    headless.settle();
    assert_eq!(harness.get_cancelled_row(), RENAMED);
    assert_eq!(harness.get_editing_row(), -1);
    headless.key(Key::Return);
    assert_eq!(harness.get_committed_row(), -1, "nothing is renamed");
}

/// The app's «Rename» on a row scrolled out of view: the row comes into view and its field takes the keys.
#[test]
fn a_rename_the_app_starts_out_of_view_brings_its_row_in() {
    let (mut headless, harness, _rows) = over_fake_rows(ROWS);
    shown_in_english(&mut headless, &harness);
    headless.click(NAME_X, row_y(0));
    headless.settle();
    headless.key(Key::End);
    harness.invoke_rename(RENAMED);
    // The rename's handler brings the row in, then the row and its field are built.
    headless.settle();
    headless.settle();
    headless.type_keys("x");
    headless.key(Key::Return);
    assert_eq!(
        (
            harness.get_committed_row(),
            harness.get_committed_text().as_str()
        ),
        (RENAMED, "x.dat")
    );
}

/// A folder has no extension to keep: its whole name is selected, and what is typed replaces all of it.
#[test]
fn a_folders_whole_name_is_selected() {
    let (mut headless, harness, _rows) = renaming_over(|row| row.kind = TableEntryKind::Folder);
    headless.type_keys("x");
    headless.key(Key::Return);
    assert_eq!(harness.get_committed_text(), "x");
}

/// The file system is working on a pending row: F2 opens no field.
#[test]
fn f2_on_a_pending_row_does_nothing() {
    let (_headless, harness, _rows) = renaming_over(|row| row.state = TableRowState::Pending);
    assert_eq!(harness.get_cursor_row(), RENAMED, "F2 was pressed on it");
    assert_eq!(harness.get_editing_row(), -1);
}
