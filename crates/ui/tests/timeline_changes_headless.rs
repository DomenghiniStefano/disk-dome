//! What changed, History and forecast, the Overview's «Since the last scan» and Settings › Saved summaries
//! (`src/timeline_changes.rs`, `src/saved_summaries.rs`, `docs/screens.md` § 4.5, § 4.7, § 4.8, § 6.10) in the main window
//! over fake drives (`support/scan.rs`), C:'s summaries in a temporary folder each test makes and removes, never
//! `%LOCALAPPDATA%`: two weeks ago, a week ago and the scan of now. The default is the scan before; a walk says it matches
//! by path; a History point compares; a deleted summary is hidden at once, comes back with «Undo», moves the comparison
//! to the scan before it, and goes for good only when its notice closes (through the window's Toast), or the app exits;
//! deleted one after the other they wait and come back together; a drive's «Delete…» deletes all of it for good;
//! History reads the store's capacity, never the real C:'s; the Overview names where the space went.

#![cfg(feature = "kit")]

mod support;

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use diskdome_core::{DAY as DAY_SECONDS, Summary, Tree, stats};
use diskdome_platform::summaries::{list_in, scans_folder_in};
use diskdome_ui::generated::{
    ChangesApi, ChangesWords, MainWindow, MenuEntryKind, NavApi, NoticeApi, Section,
    SettingsSection, SummariesApi,
};
use diskdome_ui::saved_summaries::{Store, flush, use_store};
use diskdome_ui::scan_time::now;
use diskdome_ui::{notices, settings_dialog};
use dome_ui_headless::Headless;
use slint::{ComponentHandle, Model};
use support::scan::{CAPACITY, FREE, GIB, found, open_main_with, scan_to_the_end, wait_until};
use support::tree::{add, empty};

/// The serial every fake drive answers.
const SERIAL: u32 = 0x1234_ABCD;
const DAY: u64 = DAY_SECONDS as u64;

/// A folder of the temporary directory holding DiskDome's summaries, removed with everything in it when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("diskdome-changes-{name}-{}", std::process::id()));
        if path.exists() {
            std::fs::remove_dir_all(&path).expect("a scratch folder left by a crash");
        }
        std::fs::create_dir_all(&path).expect("the scratch folder");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{}: {error}", self.0.display());
        }
    }
}

fn serial(_root: &str) -> Option<u32> {
    Some(SERIAL)
}

/// Every fake drive's capacity and free space, as the fake volumes say them.
fn space(_root: &str) -> Option<(u64, u64)> {
    Some((CAPACITY, FREE))
}

/// C:'s root as the walk names it.
fn root() -> String {
    format!("C:{MAIN_SEPARATOR}")
}

/// C: as a walk found it once, its photo in «Users» `photo` bytes.
fn c_then(photo: u64) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, &root(), 0, 0, true);
    let users = add(&mut tree, "Users", top, 0, true);
    add(&mut tree, "photo.jpg", users, photo, false);
    add(&mut tree, "pagefile.sys", top, GIB, false);
    tree.finish(top);
    tree
}

/// Saves `tree`'s summary at `time` among C:'s.
fn save(base: &Path, tree: &Tree, time: u64) -> PathBuf {
    save_free(base, tree, time, FREE)
}

/// [`save`] with the drive's free space then `free`.
fn save_free(base: &Path, tree: &Tree, time: u64, free: u64) -> PathBuf {
    let folder = scans_folder_in(base, SERIAL).expect("C:'s summaries' folder");
    let summary = Summary::of(tree, &stats(tree), time, Some((CAPACITY, free)));
    let path = folder.join(summary.file_name());
    summary
        .write_to(std::fs::File::create(&path).expect("a summary file"))
        .expect("written");
    path
}

/// The times of C:'s summaries: two weeks ago, a week ago, now.
struct Saved {
    two_weeks: (u64, PathBuf),
    week: (u64, PathBuf),
}

/// C: scanned (the walk finds `found`'s tree: a 2 GB photo) with its three summaries saved in `scratch`, the photo
/// 1 GB two weeks ago and 1.5 GB a week ago; `section` shown and the comparison counted.
fn scanned(scratch: &Scratch, section: Section) -> (Headless, MainWindow, Saved) {
    let now = u64::try_from(now()).expect("after 1970");
    let two_weeks = now - 14 * DAY;
    let week = now - 7 * DAY;
    let saved = Saved {
        two_weeks: (two_weeks, save(&scratch.0, &c_then(GIB), two_weeks)),
        week: (week, save(&scratch.0, &c_then(GIB + GIB / 2), week)),
    };
    save(&scratch.0, &found(&root()), now);
    let (headless, window) = scanned_over(scratch, section);
    (headless, window, saved)
}

/// C: scanned over the summaries already saved in `scratch`, `section` shown and the comparison counted.
fn scanned_over(scratch: &Scratch, section: Section) -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main_with(found);
    use_store(Some(Store {
        base: scratch.0.clone(),
        serial,
        space,
    }));
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(section);
    let api = window.global::<ChangesApi>();
    wait_until(&mut headless, || api.get_counted() && api.get_available());
    (headless, window)
}

/// The scan «compared with…» has checked, by its time.
fn compared(window: &MainWindow) -> Option<u64> {
    let scans = window.global::<ChangesApi>().get_scans();
    scans
        .iter()
        .find(|entry| entry.checked)
        .and_then(|entry| entry.id.parse().ok())
}

/// Settings › Saved summaries open, C:'s row open on its three scans.
fn summaries_open(headless: &mut Headless, window: &MainWindow) {
    settings_dialog::open(window, SettingsSection::SavedSummaries);
    let api = window.global::<SummariesApi>();
    wait_until(headless, || api.get_rows().row_count() == 1);
    api.invoke_toggled(format!("{SERIAL:08X}").into());
    wait_until(headless, || api.get_rows().row_count() == 4);
}

/// Settings › Saved summaries' «Delete» on the scan saved at `path`.
fn delete(window: &MainWindow, path: &Path) {
    window
        .global::<SummariesApi>()
        .invoke_scan_deleted(path.to_string_lossy().as_ref().into());
}

/// The week-old summary deleted from Settings, once the comparison has moved to the scan before it (the window's Toast
/// has shown its notice meanwhile).
fn week_deleted(headless: &mut Headless, window: &MainWindow, saved: &Saved) {
    delete(window, &saved.week.1);
    wait_until(headless, || compared(window) == Some(saved.two_weeks.0));
}

/// § 4.8: «The default is the scan before»; the scan of now is not offered.
#[test]
fn the_default_is_the_scan_before() {
    let scratch = Scratch::new("default");
    let (_headless, window, saved) = scanned(&scratch, Section::Timeline);
    assert_eq!(compared(&window), Some(saved.week.0));
    let scans = window
        .global::<ChangesApi>()
        .get_scans()
        .iter()
        .filter(|entry| entry.kind == MenuEntryKind::Radio)
        .count();
    assert_eq!(scans, 2, "the two scans before");
}

/// § 4.8: folder walks have no MFT numbers: the line says they match by path.
#[test]
fn a_walk_says_it_matches_by_path() {
    let scratch = Scratch::new("path");
    let (_headless, window, _saved) = scanned(&scratch, Section::Timeline);
    assert!(window.global::<ChangesApi>().get_matched_by_path());
}

/// § 4.8: every point of History is a target: a click compares with that scan, which gets the ring.
#[test]
fn a_history_point_compares() {
    let scratch = Scratch::new("point");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    let api = window.global::<ChangesApi>();
    assert_eq!(api.get_points().row_count(), 3, "two scans and now");
    api.invoke_point_activated(0);
    wait_until(&mut headless, || {
        compared(&window) == Some(saved.two_weeks.0)
    });
    assert_eq!(api.get_compared_index(), 0);
}

/// § 4.8, § 6.10: a deleted summary is hidden at once and the comparison moves to the scan before it; «Undo» brings it
/// back, its file never gone.
#[test]
fn a_deleted_summary_comes_back_with_undo() {
    let scratch = Scratch::new("undo");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    summaries_open(&mut headless, &window);
    let api = window.global::<SummariesApi>();
    week_deleted(&mut headless, &window, &saved);
    assert_eq!(api.get_rows().row_count(), 3, "hidden at once");
    assert!(saved.week.1.exists(), "not deleted while «Undo» can come");
    window
        .global::<NoticeApi>()
        .invoke_acted(notices::shown(&window));
    wait_until(&mut headless, || compared(&window) == Some(saved.week.0));
    assert!(saved.week.1.exists());
}

/// § 6.10: the summary goes for good once its notice closes without «Undo».
#[test]
fn a_deleted_summary_goes_when_its_notice_closes() {
    let scratch = Scratch::new("close");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    summaries_open(&mut headless, &window);
    week_deleted(&mut headless, &window, &saved);
    window.global::<NoticeApi>().invoke_closed(false);
    assert!(!saved.week.1.exists());
    assert_eq!(list_in(&scratch.0, SERIAL).expect("listed").len(), 2);
}

/// § 4.5: the Overview's line says since when and the folder where the space went.
#[test]
fn the_overview_says_where_the_space_went() {
    let scratch = Scratch::new("overview");
    let (_headless, window, _saved) = scanned(&scratch, Section::Overview);
    let since = window.global::<ChangesWords>().invoke_since();
    assert!(since.contains("Mostly Users ("), "{since}");
}

/// PM decision: deleted one after the other in Settings, the summaries wait together (the second notice replaces the
/// first through the window's Toast) and one «Undo» brings them all back.
#[test]
fn summaries_deleted_one_after_the_other_come_back_together() {
    let scratch = Scratch::new("stack");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    summaries_open(&mut headless, &window);
    let api = window.global::<SummariesApi>();
    week_deleted(&mut headless, &window, &saved);
    delete(&window, &saved.two_weeks.1);
    wait_until(&mut headless, || api.get_rows().row_count() == 2);
    assert_eq!(notices::shown(&window).count, 2, "the notice counts both");
    assert!(
        saved.week.1.exists(),
        "the first waits under the second's notice"
    );
    window
        .global::<NoticeApi>()
        .invoke_acted(notices::shown(&window));
    wait_until(&mut headless, || api.get_rows().row_count() == 4);
    assert!(saved.week.1.exists() && saved.two_weeks.1.exists());
}

/// § 6.10: the window's Toast putting the notice away deletes the summary for good (the `closed` hook of `app.slint`).
#[test]
fn a_summary_goes_when_the_toast_puts_its_notice_away() {
    let scratch = Scratch::new("toast");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    summaries_open(&mut headless, &window);
    week_deleted(&mut headless, &window, &saved);
    notices::withdraw(&window);
    wait_until(&mut headless, || !saved.week.1.exists());
    assert!(saved.two_weeks.1.exists());
}

/// § 6.10: a drive's «Delete…» deletes every summary of it for good, the one waiting for «Undo» too.
#[test]
fn a_drive_deleted_loses_every_summary() {
    let scratch = Scratch::new("drive");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    summaries_open(&mut headless, &window);
    delete(&window, &saved.week.1);
    window
        .global::<SummariesApi>()
        .invoke_drive_deleted(format!("{SERIAL:08X}").into());
    assert!(list_in(&scratch.0, SERIAL).expect("listed").is_empty());
    assert!(!saved.week.1.exists());
}

/// A summary waiting for «Undo» goes for good when the app exits.
#[test]
fn a_summary_waiting_goes_when_the_app_exits() {
    let scratch = Scratch::new("flush");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    summaries_open(&mut headless, &window);
    delete(&window, &saved.week.1);
    flush();
    assert!(!saved.week.1.exists());
    assert!(saved.two_weeks.1.exists());
}

/// History's capacity is the store's (the fake volume's), never the capacity of the PC's real C:.
#[test]
fn history_reads_the_capacity_from_the_store() {
    let scratch = Scratch::new("space");
    let (_headless, window, _saved) = scanned(&scratch, Section::Timeline);
    assert_eq!(
        window.global::<ChangesApi>().get_y_axis().max,
        CAPACITY as f32
    );
}

/// What changed's rows: each one's name and its change as written.
fn delta_rows(window: &MainWindow) -> Vec<(String, String)> {
    window
        .global::<ChangesApi>()
        .get_deltas()
        .iter()
        .map(|row| (row.label.to_string(), row.value_text.to_string()))
        .collect()
}

/// #284 (UAT step 3): another scan chosen in «compared with…» is the one compared, and What changed's rows change
/// with it: «Users» grew 0.5 GB since a week ago, 1 GB since two weeks ago.
#[test]
fn another_scan_chosen_changes_the_rows() {
    let scratch = Scratch::new("chosen");
    let (mut headless, window, saved) = scanned(&scratch, Section::Timeline);
    let before = delta_rows(&window);
    assert!(
        before.iter().any(|(name, _)| name.contains("Users")),
        "the week's rows name Users: {before:?}"
    );
    window
        .global::<ChangesApi>()
        .invoke_scan_chosen(saved.two_weeks.0.to_string().into());
    wait_until(&mut headless, || {
        compared(&window) == Some(saved.two_weeks.0)
    });
    wait_until(&mut headless, || delta_rows(&window) != before);
    let after = delta_rows(&window);
    assert!(
        after.iter().any(|(name, _)| name.contains("Users")),
        "the rows still name Users: {after:?}"
    );
}

/// How many weeks of scans History has in [`history_draws_a_point_per_scan_and_its_trend`]: at least the 4 the forecast
/// needs (§ 4.7).
const WEEKS: u64 = 5;

/// #284 (UAT step 4), § 4.7: with a scan a week for five weeks before the scan of now (whose own summary is saved, as
/// a scan read to its end leaves one), the used space growing 1 GB a week, History draws a point per scan and the scan
/// of now, the trend line over them, and the forecast.
#[test]
fn history_draws_a_point_per_scan_and_its_trend() {
    let scratch = Scratch::new("trend");
    let now = u64::try_from(now()).expect("after 1970");
    for week in 1..=WEEKS {
        save_free(
            &scratch.0,
            &c_then(GIB),
            now - week * 7 * DAY,
            FREE + week * GIB,
        );
    }
    save(&scratch.0, &found(&root()), now);
    let (_headless, window) = scanned_over(&scratch, Section::Timeline);
    let api = window.global::<ChangesApi>();
    assert_eq!(
        api.get_points().row_count(),
        WEEKS as usize + 1,
        "one point per scan and the scan of now"
    );
    assert!(api.get_trend().row_count() >= 2, "the trend line is drawn");
    assert!(api.get_forecast(), "the forecast is said");
    assert!(api.get_growing(), "the used space grows");
}

/// § 4.8 «The default is the scan before»: when the scan shown left no summary of its own (a stopped scan saves none,
/// a save can fail), the newest saved scan is the scan before and stays: compared by default and a point of History.
#[test]
#[ignore = "bug: the newest saved scan is dropped as the scan of now even when the scan shown left no summary (timeline_changes.rs `count`: `tree.generation() > 0` is always true after `Tree::finish`)"]
fn the_newest_saved_scan_stays_when_the_scan_shown_left_no_summary() {
    let scratch = Scratch::new("unsaved");
    let now = u64::try_from(now()).expect("after 1970");
    let (two_weeks, week) = (now - 14 * DAY, now - 7 * DAY);
    save(&scratch.0, &c_then(GIB), two_weeks);
    save(&scratch.0, &c_then(GIB + GIB / 2), week);
    let (_headless, window) = scanned_over(&scratch, Section::Timeline);
    assert_eq!(compared(&window), Some(week), "the scan before is compared");
    assert_eq!(
        window.global::<ChangesApi>().get_points().row_count(),
        3,
        "the two scans and now"
    );
}
