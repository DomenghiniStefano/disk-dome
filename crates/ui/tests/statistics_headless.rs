//! Statistics (`crates/ui/ui/screens/statistics.slint`, `src/statistics.rs`, `docs/screens.md` § 4.6, § 6.6 «Where
//! filters come from») in the main window over fake drives (`support/scan.rs`) whose walks find `drive`: the rows count
//! the fixture; a row opens Explore with its chip (added to the filters in force) or its entry selected; a filter counts
//! again; «Copy the numbers» gives the rows as text; a walk says «Not available folder by folder» where the drive's index
//! is needed, a drive with its index shows its owners (named again when Windows names them) and its NTFS facts; three
//! columns at 960 px.

#![cfg(feature = "kit")]

mod support;

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use diskdome_core::{Keyed, LinkKind, Tree, VolumeFacts, attr};
use diskdome_platform::accounts::AccountName;
use diskdome_platform::shell::{ShellCause, ShellError};
use diskdome_ui::generated::{
    ExploreApi, FiltersApi, MainWindow, NavApi, NoticeWhat, Section, ShellProblem, ShellVerb,
    StatCard, StatisticsApi, TableKind, TableRow,
};
use diskdome_ui::table_cells::size_text;
use diskdome_ui::{filters, notices, owners};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::{ComponentHandle, Model, ModelRc};
use support::scan::{GIB, open_main_with, scan_to_the_end, wait_until};
use support::shell::{failing_shell, fake_shell};
use support::tree::{add, empty};

/// The hidden note's bytes: under 4 KB.
const NOTE: u64 = 100;
/// SYSTEM, S-1-5-18, as a scan of the drive's index keeps it.
const SYSTEM_SID: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
/// The security descriptor number the fixture's files share.
const SECURITY: u16 = 260;
/// The name the fake lookup gives every owner, once the test lets it answer.
const NAMED: &str = "tester";
/// The fake lookup answers once this is set, and is woken when it is.
static MAY_NAME: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
/// Longer than any test waits for the names.
const NAMING_LIMIT: Duration = Duration::from_secs(10);

/// A lookup of the owners' names that answers only once the test sets `MAY_NAME`, as a slow domain controller would.
fn late_name_of(_sid: &[u8]) -> Option<AccountName> {
    let (may, woken) = &MAY_NAME;
    let may = may.lock().expect("the naming switch");
    drop(
        woken
            .wait_timeout_while(may, NAMING_LIMIT, |may| !*may)
            .expect("the naming switch"),
    );
    Some(AccountName {
        short: NAMED.to_owned(),
        full: format!("PC\\{NAMED}"),
    })
}

/// The rows of the cards the tests open, in `src/statistics.rs`'s order.
const HIDDEN_ROW: i32 = 0;
const SMALL_BAND_ROW: i32 = 0;
const MOST_FILES_ROW: i32 = 6;
const FILES_ROW: i32 = 0;
const SYMBOLIC_LINKS_ROW: i32 = 0;
const CLUSTER_ROW: i32 = 0;
/// A cell's place in a row: the label, the detail, the value.
const DETAIL: usize = 1;
const VALUE: usize = 2;

/// What a walk of `root` finds: «Users» holding a 2 GB photo, a hidden 100-byte note and an empty file, and the hidden
/// system 1 GB «pagefile.sys» beside it.
fn drive(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    let users = add(&mut tree, "Users", top, 0, true);
    add(&mut tree, "photo.jpg", users, 2 * GIB, false);
    let note = add(&mut tree, "notes.txt", users, NOTE, false);
    add(&mut tree, "empty.dat", users, 0, false);
    let pagefile = add(&mut tree, "pagefile.sys", top, GIB, false);
    tree.attrs[note as usize] = attr::HIDDEN;
    tree.attrs[pagefile as usize] = attr::HIDDEN | attr::SYSTEM;
    tree.finish(top);
    tree
}

/// [`drive`] as a scan of the drive's index leaves it: SYSTEM owns every file, «Users» is a junction, the volume's facts
/// are read.
fn indexed(root: &str) -> Tree {
    let mut tree = drive(root);
    tree.security.fill(SECURITY);
    tree.side.owner_sids.push(&SYSTEM_SID);
    tree.side.owners = Keyed::from_unsorted(vec![(u32::from(SECURITY), 0)]);
    let users = 1;
    tree.side.links = Keyed::from_unsorted(vec![(users, LinkKind::Junction)]);
    tree.side.link_targets.push(b"D:\\Users");
    tree.volume = Some(VolumeFacts {
        cluster: 4096,
        mft_bytes: GIB,
        mft_records_in_use: 1000,
        usn_bytes: 0,
        usn_first_time: 0,
    });
    tree
}

/// The main window with C: scanned from `found`, its Statistics shown and counted.
fn statistics_of_c(found: fn(&str) -> Tree) -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main_with(found);
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Statistics);
    let api = window.global::<StatisticsApi>();
    wait_until(&mut headless, || {
        api.get_counted() && api.get_drive() == "C:"
    });
    headless.wait(PAST_BASE);
    (headless, window)
}

/// The text of cell `at` of row `row`.
fn cell(rows: &ModelRc<TableRow>, row: i32, at: usize) -> String {
    let row = rows
        .row_data(usize::try_from(row).expect("a row"))
        .expect("the row");
    row.cells.row_data(at).expect("the cell").text.to_string()
}

/// C:'s search written, once Explore is shown.
fn written_in_explore(window: &MainWindow) -> String {
    assert_eq!(window.global::<NavApi>().get_section(), Section::Explore);
    filters::written("C:").text
}

/// Searches `text`, and lets Statistics count what passes until its Files row reads `files`.
fn search(headless: &mut Headless, window: &MainWindow, text: &str, files: &str) {
    let filters = window.global::<FiltersApi>();
    filters.set_text(text.into());
    filters.invoke_search_requested(text.into());
    let api = window.global::<StatisticsApi>();
    wait_until(headless, || {
        api.get_content_rows().row_count() > 0
            && cell(&api.get_content_rows(), FILES_ROW, VALUE) == files
    });
}

/// § 4.6: the rows count the fixture: four files, two hidden ones holding the pagefile and the note.
#[test]
fn the_rows_count_the_drive() {
    let (_headless, window) = statistics_of_c(drive);
    let api = window.global::<StatisticsApi>();
    assert_eq!(cell(&api.get_content_rows(), FILES_ROW, VALUE), "4");
    let attributes = api.get_attribute_rows();
    assert_eq!(cell(&attributes, HIDDEN_ROW, DETAIL), "2 files");
    assert_eq!(
        cell(&attributes, HIDDEN_ROW, VALUE),
        size_text((GIB + NOTE) as f64)
    );
    assert_eq!(
        cell(&api.get_sizes_rows(), SMALL_BAND_ROW, DETAIL),
        "2 files",
        "the note and the empty file are under 4 KB"
    );
}

/// § 6.6: «Hidden» opens Explore › File list with «attr:hidden» as a chip.
#[test]
fn a_row_opens_the_file_list_with_its_chip() {
    let (mut headless, window) = statistics_of_c(drive);
    window
        .global::<StatisticsApi>()
        .invoke_row_activated(StatCard::Attributes, HIDDEN_ROW);
    headless.settle();
    assert_eq!(written_in_explore(&window), "attr:hidden");
    assert_eq!(window.global::<FiltersApi>().get_chips().row_count(), 1);
    assert_eq!(
        window.global::<ExploreApi>().get_table_kind(),
        TableKind::List
    );
}

/// § 6.6: a size band filters by size.
#[test]
fn a_size_band_opens_explore_with_its_sizes() {
    let (mut headless, window) = statistics_of_c(drive);
    window
        .global::<StatisticsApi>()
        .invoke_row_activated(StatCard::Sizes, SMALL_BAND_ROW);
    headless.settle();
    assert_eq!(written_in_explore(&window), "size:<4KB");
}

/// § 6.6: the chip joins the filters in force, the search kept.
#[test]
fn a_chip_joins_the_filters_in_force() {
    let (mut headless, window) = statistics_of_c(drive);
    search(&mut headless, &window, "Users", "3");
    window
        .global::<StatisticsApi>()
        .invoke_row_activated(StatCard::Attributes, HIDDEN_ROW);
    headless.settle();
    let written = written_in_explore(&window);
    let words: Vec<&str> = written.split(' ').collect();
    assert!(words.contains(&"Users"), "{written}");
    assert!(words.contains(&"attr:hidden"), "{written}");
}

/// § 6.6: a search counts Statistics again, on what passes: «photo» leaves one file.
#[test]
fn a_filter_counts_again() {
    let (mut headless, window) = statistics_of_c(drive);
    search(&mut headless, &window, "photo", "1");
    let attributes = window.global::<StatisticsApi>().get_attribute_rows();
    assert_eq!(cell(&attributes, HIDDEN_ROW, DETAIL), "0 files");
}

/// § 4.6: the folder with most files opens Explore's tree with it selected.
#[test]
fn the_folder_with_most_files_is_selected_in_explore() {
    let (mut headless, window) = statistics_of_c(drive);
    let api = window.global::<StatisticsApi>();
    assert_eq!(
        cell(&api.get_content_rows(), MOST_FILES_ROW, DETAIL),
        "Users"
    );
    api.invoke_row_activated(StatCard::Content, MOST_FILES_ROW);
    headless.settle();
    assert_eq!(window.global::<NavApi>().get_section(), Section::Explore);
    assert_eq!(
        window.global::<ExploreApi>().get_table_kind(),
        TableKind::Tree
    );
    let users = 1;
    assert_eq!(diskdome_ui::explore::selection("C:"), vec![users]);
}

/// § 4.6: «Copy the numbers» puts the rows on the clipboard as text, a tab between the cells.
#[test]
fn copy_the_numbers_gives_every_row_as_text() {
    let (mut headless, window) = statistics_of_c(drive);
    let heard = fake_shell();
    window.global::<StatisticsApi>().invoke_copy_requested();
    headless.settle();
    let heard = heard.borrow();
    let copied = &heard.texts;
    assert_eq!(copied.len(), 1, "one text");
    let text = &copied[0];
    assert!(text.starts_with("Statistics of C:\r\n"), "{text}");
    assert!(text.contains("\r\nContent\r\nFiles\t\t4\r\n"), "{text}");
    assert!(
        text.contains(&format!(
            "\r\nHidden\t2 files\t{}\r\n",
            size_text((GIB + NOTE) as f64)
        )),
        "{text}"
    );
}

/// § 6.14: a clipboard «Copy the numbers» cannot take is said in the notice, as a copy of the selected items is.
#[test]
fn copy_the_numbers_failing_says_why() {
    let (mut headless, window) = statistics_of_c(drive);
    failing_shell(ShellError {
        cause: ShellCause::ClipboardBusy,
        os_code: 0,
    });
    window.global::<StatisticsApi>().invoke_copy_requested();
    headless.settle();
    let notice = notices::shown(&window);
    assert_eq!(notice.what, NoticeWhat::ShellFailed);
    assert_eq!(notice.verb, ShellVerb::Copy);
    assert_eq!(notice.problem, ShellProblem::ClipboardBusy);
}

/// § 4.7: a walk keeps no link kinds, owners or volume facts: they say so instead of numbers.
#[test]
fn a_walk_says_what_needs_the_drives_index() {
    let (_headless, window) = statistics_of_c(drive);
    let api = window.global::<StatisticsApi>();
    assert!(!api.get_indexed());
    assert_eq!(
        cell(&api.get_link_rows(), SYMBOLIC_LINKS_ROW, DETAIL),
        "Not available folder by folder"
    );
}

/// § 4.6: a scan of the drive's index shows its owners, whose bar opens Explore with the owner, and its NTFS facts.
#[test]
fn the_drives_index_shows_owners_and_ntfs() {
    let (mut headless, window) = statistics_of_c(indexed);
    let api = window.global::<StatisticsApi>();
    assert!(api.get_indexed());
    assert_eq!(api.get_owners().row_count(), 1, "SYSTEM alone");
    assert_eq!(
        cell(&api.get_ntfs_rows(), CLUSTER_ROW, VALUE),
        size_text(4096.0)
    );
    api.invoke_owner_activated(0);
    headless.settle();
    assert!(
        written_in_explore(&window).starts_with("owner:"),
        "{}",
        filters::written("C:").text
    );
}

/// § 4.6: three columns of cards at the window's smallest width (960 px): Content, Sizes and Owners side by side.
#[test]
fn three_columns_at_the_smallest_width() {
    let (_headless, window) = statistics_of_c(drive);
    let x = |title: &str| {
        only(&window, title, AccessibleRole::Groupbox)
            .absolute_position()
            .x
    };
    let y = |title: &str| {
        only(&window, title, AccessibleRole::Groupbox)
            .absolute_position()
            .y
    };
    assert!(x("Content") < x("Sizes") && x("Sizes") < x("Owners"));
    assert_eq!(y("Content"), y("Sizes"));
    assert_eq!(y("Sizes"), y("Owners"));
}

/// § 4.6: the owners show by SID until Windows names them, then by name, without a filter or a scan changing.
#[test]
fn the_owners_are_named_when_windows_names_them() {
    let (mut headless, window, _walks) = open_main_with(indexed);
    owners::use_name_of(late_name_of);
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Statistics);
    let api = window.global::<StatisticsApi>();
    wait_until(&mut headless, || {
        api.get_counted() && api.get_drive() == "C:"
    });
    let label = || {
        api.get_owners()
            .row_data(0)
            .map(|bar| bar.label.to_string())
    };
    assert_eq!(
        label().as_deref(),
        Some("S-1-5-18"),
        "by SID before the names"
    );
    *MAY_NAME.0.lock().expect("the naming switch") = true;
    MAY_NAME.1.notify_all();
    wait_until(&mut headless, || label().as_deref() == Some(NAMED));
}
