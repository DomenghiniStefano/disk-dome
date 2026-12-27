//! How long one letter of the Table's type-ahead takes over 14 million rows (`TableNav.typeahead`, § 6.2, cards
//! #222 and #238), through the window's own `TableNav` (`dome_ui::table_nav!`): over the Kit's fake rows as they are
//! (every name read through `row_data`), then over the same rows handed with their names' index
//! (`dome_ui::table_typeahead::IndexedRows`), each indexed search against the 16 ms target. A near match, a far one, a
//! letter no name starts with, letters that match nothing after a first letter every name starts with (the fake rows
//! are all «file-…»: the crowded letter), and a far match typed past the 8 bytes the index sorts on. Printed, with no
//! limit: a measure, not a check (the time depends on the PC). Seconds per letter without the index in a debug build,
//! so it runs only when asked:
//! `cargo test -p diskdome-ui --features kit --release --test table_typeahead_time_headless -- --ignored --nocapture`.

#![cfg(feature = "kit")]

mod support;

use std::time::{Duration, Instant};

use diskdome_ui::generated::{TableNav, TableRow};
use diskdome_ui::kit_table::{FakeRows, KIT_ROWS};
use diskdome_ui::table_columns::harness_columns;
use dome_ui::table_typeahead::IndexedRows;
use slint::{ComponentHandle, ModelRc};
use support::table::harness;

/// What is typed, from which row, and the row it finds: the fake names are `file-`, the row in eight digits, `.dat`.
const SEARCHES: [(&str, i32, &str, i32); 5] = [
    ("near match", 0, "f", 1),
    ("far match", 0, "file-13", 13_000_000),
    ("no name starts with it", 0, "x", -1),
    ("nothing after its first letter", 0, "fz", -1),
    (
        "far match past the sorted bytes",
        0,
        "file-1309999",
        13_099_990,
    ),
];

/// The longest an indexed search may take (card #238): a frame at 60 Hz.
const TARGET: Duration = Duration::from_millis(16);

/// One search through the window's `TableNav`, and its time.
fn timed(nav: &TableNav, rows: &ModelRc<TableRow>, from: i32, typed: &str) -> (i32, Duration) {
    let start = Instant::now();
    let found = nav.invoke_typeahead(rows.clone(), from, typed.into());
    (found, start.elapsed())
}

#[test]
#[ignore = "a measure over 14 million rows: run it in release, with --ignored --nocapture"]
fn a_letter_over_14_million_rows_is_timed() {
    let (_headless, harness) = harness();
    let nav = harness.global::<TableNav>();
    let fake = FakeRows::new(KIT_ROWS, &harness_columns());
    let plain = ModelRc::from(fake.clone());
    let built = Instant::now();
    let indexed = ModelRc::new(IndexedRows::new(plain.clone(), move |row| fake.name(row)));
    eprintln!("index of {KIT_ROWS} rows built in {:?}", built.elapsed());

    for (what, from, typed, expected) in SEARCHES {
        let (before, before_time) = timed(&nav, &plain, from, typed);
        let (after, after_time) = timed(&nav, &indexed, from, typed);
        assert_eq!(
            (before, after),
            (expected, expected),
            "{what}: «{typed}» finds the same row"
        );
        let verdict = if after_time <= TARGET {
            "within"
        } else {
            "OVER"
        };
        eprintln!(
            "{what} («{typed}»): row_data {before_time:?}, index {after_time:?}, {verdict} the {TARGET:?} target"
        );
    }
}
