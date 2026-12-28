//! Timeline (`crates/ui/ui/screens/timeline.slint`, `src/timeline.rs`, `docs/screens.md` § 4.5 «Timeline», § 4.7, § 6.6
//! «Where filters come from») in the main window over fake drives (`support/scan.rs`) whose walks find `drive`, its files
//! dated from now: the week counts today's bytes; a bar of the week, a month, the «earlier» bar and a cell of the
//! Calendar open Explore with their day or month as a chip, added to the filters in force; a filter counts again; «From
//! the next scan» shows after a first scan; a drive with no date says so instead of empty charts.

#![cfg(feature = "kit")]

mod support;

use diskdome_core::Tree;
use diskdome_core::views::{CALENDAR_DAYS, LAST_DAYS, MONTHS};
use diskdome_platform::clock::offset_at;
use diskdome_ui::filters;
use diskdome_ui::generated::{FiltersApi, MainWindow, NavApi, Section, TimelineApi};
use diskdome_ui::scan_time::{LocalTime, local_time, now};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{description, named};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::{ComponentHandle, Model};
use support::scan::{GIB, WIDTH, open_main_with, scan_to_the_end, wait_until};
use support::tree::{add, empty};

const TODAY_BYTES: u64 = 3 * GIB;
const VIDEO: u64 = 2 * GIB;
const DAY: i64 = 86_400;
/// The video's age: in an earlier month than today's, inside the 24 months.
const VIDEO_DAYS: i64 = 40;
/// A window tall enough for every card: the accessibility tree skips what its scroll area clips away.
const WHOLE_TIMELINE: u32 = 1500;

/// Seconds since 1970 as a file's date.
fn date(seconds: i64) -> u32 {
    u32::try_from(seconds).expect("a date in u32")
}

/// What a walk of `root` finds: a file modified now, a video 40 days ago, an archive three years ago (before the 24
/// months) and a file with no date.
fn drive(root: &str) -> Tree {
    let now = now();
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    let dated = [
        ("today.bin", TODAY_BYTES, now),
        ("film.mkv", VIDEO, now - VIDEO_DAYS * DAY),
        ("old.zip", GIB, now - 3 * 365 * DAY),
    ];
    for (name, size, modified) in dated {
        let file = add(&mut tree, name, top, size, false);
        tree.mtime[file as usize] = date(modified);
    }
    add(&mut tree, "nodate.dat", top, GIB, false);
    tree.finish(top);
    tree
}

/// What a walk finds on a drive whose files have no date.
fn undated(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    add(&mut tree, "nodate.dat", top, GIB, false);
    tree.finish(top);
    tree
}

/// The main window with C: scanned from `found`, its Timeline shown and counted.
fn timeline_of_c(found: fn(&str) -> Tree) -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main_with(found);
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Timeline);
    let api = window.global::<TimelineApi>();
    wait_until(&mut headless, || {
        api.get_counted() && api.get_drive() == "C:"
    });
    headless.wait(PAST_BASE);
    (headless, window)
}

/// Today as the local calendar reads it.
fn today() -> LocalTime {
    let now = now();
    local_time(now, offset_at(now))
}

/// C:'s search written, once Explore is shown.
fn written_in_explore(window: &MainWindow) -> String {
    assert_eq!(window.global::<NavApi>().get_section(), Section::Explore);
    filters::written("C:").text
}

/// Searches «film», and lets the Timeline count what passes: nothing today.
fn search_film(headless: &mut Headless, window: &MainWindow) {
    let filters = window.global::<FiltersApi>();
    filters.set_text("film".into());
    filters.invoke_search_requested("film".into());
    let api = window.global::<TimelineApi>();
    wait_until(headless, || {
        api.get_days()
            .row_data(LAST_DAYS - 1)
            .is_some_and(|today| today.value == 0.0)
    });
}

/// § 4.5: the last of the week's seven bars is today's bytes.
#[test]
fn the_week_counts_todays_bytes() {
    let (_headless, window) = timeline_of_c(drive);
    let days = window.global::<TimelineApi>().get_days();
    assert_eq!(days.row_count(), LAST_DAYS);
    assert_eq!(
        days.row_data(LAST_DAYS - 1).expect("today").value,
        TODAY_BYTES as f32
    );
}

/// § 6.6: a month opens Explore with «modified:2026-11» as a chip.
#[test]
fn a_month_opens_explore_with_its_chip() {
    let (mut headless, window) = timeline_of_c(drive);
    window
        .global::<TimelineApi>()
        .invoke_month_activated(i32::try_from(MONTHS - 1).expect("an index"));
    headless.settle();
    let today = today();
    assert_eq!(
        written_in_explore(&window),
        format!("modified:{:04}-{:02}", today.year, today.month)
    );
    assert_eq!(
        window.global::<FiltersApi>().get_chips().row_count(),
        1,
        "a chip"
    );
}

/// § 4.5: the bar before the 24 months filters to what is older than the first of them.
#[test]
fn the_earlier_bar_opens_explore_before_the_24_months() {
    let (mut headless, window) = timeline_of_c(drive);
    window.global::<TimelineApi>().invoke_month_activated(0);
    headless.settle();
    let today = today();
    let first = today.year * 12 + today.month - 1 - i64::try_from(MONTHS - 2).expect("months");
    assert_eq!(
        written_in_explore(&window),
        format!(
            "modified:<{:04}-{:02}-01",
            first.div_euclid(12),
            first.rem_euclid(12) + 1
        )
    );
}

/// § 6.6: a bar of the week opens Explore with its day.
#[test]
fn a_day_opens_explore_with_its_chip() {
    let (mut headless, window) = timeline_of_c(drive);
    window
        .global::<TimelineApi>()
        .invoke_day_activated(i32::try_from(LAST_DAYS - 1).expect("an index"));
    headless.settle();
    assert_eq!(
        written_in_explore(&window),
        format!("modified:{}", today().date_text())
    );
}

/// § 4.7: a cell of the Calendar opens Explore with its day.
#[test]
fn a_calendar_cell_opens_explore_with_its_day() {
    let (mut headless, window) = timeline_of_c(drive);
    window
        .global::<TimelineApi>()
        .invoke_calendar_activated(i32::try_from(CALENDAR_DAYS - 1).expect("an index"));
    headless.settle();
    assert_eq!(
        written_in_explore(&window),
        format!("modified:{}", today().date_text())
    );
}

/// § 6.6: the chip joins the filters in force, the search kept.
#[test]
fn a_chip_joins_the_filters_in_force() {
    let (mut headless, window) = timeline_of_c(drive);
    search_film(&mut headless, &window);
    window
        .global::<TimelineApi>()
        .invoke_month_activated(i32::try_from(MONTHS - 1).expect("an index"));
    headless.settle();
    let written = written_in_explore(&window);
    let today = today();
    let words: Vec<&str> = written.split(' ').collect();
    assert!(words.contains(&"film"), "{written}");
    assert!(
        words.contains(&format!("modified:{:04}-{:02}", today.year, today.month).as_str()),
        "{written}"
    );
}

/// § 6.6: a search counts the Timeline again, on what passes: «film» leaves nothing today.
#[test]
fn a_filter_counts_again() {
    let (mut headless, window) = timeline_of_c(drive);
    search_film(&mut headless, &window);
    let months = window.global::<TimelineApi>().get_months();
    let counted: f32 = (0..months.row_count())
        .filter_map(|at| months.row_data(at))
        .map(|bar| bar.value)
        .sum();
    assert_eq!(counted, VIDEO as f32, "the video alone");
}

/// § 4.5: before a second scan, «From the next scan» says what it will show.
#[test]
fn from_the_next_scan_shows_after_a_first_scan() {
    let (mut headless, window) = timeline_of_c(drive);
    headless.resize(WIDTH, WHOLE_TIMELINE);
    headless.settle();
    assert_eq!(
        named(&window, "From the next scan", AccessibleRole::Groupbox).len(),
        1
    );
}

/// § 4.7: a chart without its data is never drawn empty: with no dated file, the screen says so. The EmptyState is a
/// group named by its title and described by its description (its texts are not read on their own).
#[test]
fn a_drive_with_no_date_says_so() {
    let (_headless, window) = timeline_of_c(undated);
    assert!(!window.global::<TimelineApi>().get_dated());
    assert_eq!(
        description(&window, "No file dates", AccessibleRole::Groupbox),
        "No file on C: has a modification date."
    );
}
