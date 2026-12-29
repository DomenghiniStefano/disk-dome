//! What changed and History and forecast, Timeline's first two cards (`crates/ui/ui/screens/changes.slint`,
//! `docs/screens.md` § 4.7, § 4.8 «Comparing with a saved scan»), and the Overview's «Since the last scan» line (§ 4.5):
//! the drive shown as it is now against one of its saved scan summaries (`crate::saved_summaries`), by default the scan
//! before, compared by `diskdome_core::compare` and counted on a worker as the Timeline's dates are (`crate::counting`).
//! The scan of now is the drive's newest summary once it is written (or the tree has changed since, which takes a user's
//! act); until then nothing saved is the scan shown, and every summary can be compared with. The rows are the folders
//! where the change is (none of their folders holds more than `DOMINANT_PERCENT` of it), the moved ones one line each,
//! then «Other folders», so they add up to the net change. History draws every scan's used space and, with a steady
//! trend over the last 10 weeks, the forecast. A row opens its folder in Explore; a point, or «compared with…»'s menu,
//! compares with that scan. Nothing here changes a file (rule 3); deleting a summary is Settings' (§ 6.10).
//!
//! `show` is called where the Overview's and the Timeline's are, and when the saved summaries change.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::path::{MAIN_SEPARATOR, PathBuf};

use diskdome_core::protected::find;
use diskdome_core::views::DOMINANT_PERCENT;
use diskdome_core::{
    Change, LocalDays, MatchedBy, MovedFolder, SharedTree, Stats, Summary, compare,
};
use diskdome_platform::clock::offset_at;
use diskdome_platform::summaries::{self, Kept, SavedScan};
use slint::{ComponentHandle, SharedString, Weak};

use crate::counting::{Count, Counting, Key, Refresh};
use crate::explore_tree::read;
use crate::generated::{
    ChangesApi, ChangesWords, ChartAxis, ChartDelta, ChartPoint, ChartScale, ChartTick, MainWindow,
    MenuEntry, MenuEntryKind, NavApi, Section,
};
use crate::navigation::{self, Drill};
use crate::saved_summaries::{self, Store, when_text};
use crate::scan_time::local_time;
use crate::table_cells::size_text;
use crate::{explore, model};

/// What changed lists at most this many folders, and as many moved ones, before «Other folders» (§ 4.8).
pub const MAX_ROWS: usize = 8;
/// The steady trend (PM decision): a least-squares line over the summaries of the last `TREND_WEEKS` weeks, at least
/// `TREND_MIN_POINTS` of them spanning at least `TREND_MIN_WEEKS` weeks (§ 4.7: «at least 4 weeks of scans»), shown only
/// when it explains at least `TREND_MIN_R2` of their spread.
pub const TREND_WEEKS: u64 = 10;
pub const TREND_MIN_POINTS: usize = 4;
pub const TREND_MIN_WEEKS: u64 = 4;
pub const TREND_MIN_R2: f64 = 0.8;
const DAY: u64 = 86_400;
const WEEK: u64 = 7 * DAY;
/// The Overview's line names the largest rows, at most this many.
const TOP_ROWS: usize = 2;
/// The menu's entry that opens Settings › Saved summaries.
const MANAGE: &str = "manage";
/// A shrunk change's sign: the minus sign, not the hyphen.
const MINUS: &str = "\u{2212}";

/// What a worker is given.
struct Job {
    key: Key,
    chosen: Option<u64>,
    version: u64,
    tree: SharedTree,
    stats: Stats,
    store: Store,
    root: String,
    hidden: Vec<PathBuf>,
    now: u64,
}

/// What a worker counted.
struct Counted {
    key: Key,
    chosen: Option<u64>,
    version: u64,
    serial: Option<u32>,
    /// The saved scans that can be compared with, newest first: every one but the scan of now.
    scans: Vec<SavedScan>,
    /// Each scan's time, used and free space, oldest first, the drive as it is now last.
    history: Vec<(u64, u64, u64)>,
    compared: Option<Compared>,
}

impl Count for Counted {
    fn key(&self) -> &Key {
        &self.key
    }
}

/// The comparison with one saved scan.
struct Compared {
    time: u64,
    before_used: u64,
    changes: Changes,
}

/// What changed, as the card lists it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Changes {
    /// The change on disk of the whole drive, bytes.
    pub(crate) net: i64,
    /// The folders where the change is, the largest change first, never one inside another.
    pub(crate) rows: Vec<Row>,
    pub(crate) moved: Vec<MovedFolder>,
    /// What the rows leave of the net change.
    pub(crate) other: i64,
    pub(crate) matched_by: MatchedBy,
}

/// One folder's change on disk, by its path below the root.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) path: String,
    pub(crate) change: i64,
}

/// The count on screen: which, and what its rows and points open.
struct Shown {
    key: Key,
    chosen: Option<u64>,
    version: u64,
    serial: Option<u32>,
    /// Each row's folder (none for «Other folders»).
    targets: Vec<Option<String>>,
    /// Each point's scan time; the last is the drive now.
    times: Vec<u64>,
}

struct TimelineChanges {
    window: Weak<MainWindow>,
    counting: Counting<Job, Counted>,
    shown: Option<Shown>,
    /// The scan each drive is compared with, chosen by the user; the scan before when none.
    chosen: Vec<(SharedString, u64)>,
}

thread_local! {
    // shortcut: one per thread, the main window's, as the Timeline (`timeline::TIMELINE`).
    static CHANGES: RefCell<Option<TimelineChanges>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut TimelineChanges) -> T) -> Option<T> {
    CHANGES.with_borrow_mut(|changes| changes.as_mut().map(act))
}

/// Wires the main window's `ChangesApi`, with nothing counted yet.
pub fn install(window: &MainWindow) {
    CHANGES.set(Some(TimelineChanges {
        window: window.as_weak(),
        counting: Counting::new(count, poll),
        shown: None,
        chosen: Vec::new(),
    }));
    let api = window.global::<ChangesApi>();
    let weak = window.as_weak();
    api.on_scan_chosen(move |id| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        if id == MANAGE {
            let serial = with(|c| c.shown.as_ref().and_then(|s| s.serial)).flatten();
            saved_summaries::manage(&window, serial);
        } else if let Ok(time) = id.parse() {
            choose(&window, time);
        }
    });
    let weak = window.as_weak();
    api.on_point_activated(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        // The last point is the drive now: nothing to compare it with.
        let time = with(|c| {
            let times = &c.shown.as_ref()?.times;
            let at = usize::try_from(index).ok()?;
            (at + 1 < times.len()).then(|| times[at])
        })
        .flatten();
        if let Some(time) = time {
            choose(&window, time);
        }
    });
    let weak = window.as_weak();
    api.on_row_activated(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let target = with(|c| {
            let targets = &c.shown.as_ref()?.targets;
            targets.get(usize::try_from(index).ok()?).cloned().flatten()
        })
        .flatten();
        if let Some(path) = target {
            open_folder(&window, &path);
        }
    });
}

/// Compares the drive shown with its scan of `time`.
fn choose(window: &MainWindow, time: u64) {
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    with(|c| {
        c.chosen.retain(|(name, _)| *name != drive.name);
        c.chosen.push((drive.name.clone(), time));
    });
    show(window);
}

/// The folder at `path` below the root of the drive shown, selected in Explore (§ 4.8: «a click on a row opens it in
/// Explore»); nothing when the scan no longer holds it.
fn open_folder(window: &MainWindow, path: &str) {
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    let names: Vec<String> = path.split(MAIN_SEPARATOR).map(str::to_owned).collect();
    let entry = explore::with_scan(&drive.name, |tree, _| find(&read(tree), &names)).flatten();
    if let Some(entry) = entry {
        navigation::drill(
            window,
            Drill {
                section: Section::Explore,
                filter: None,
                select: Some(entry),
                zoom: None,
            },
        );
    }
}

/// What changed, History and the Overview's line for the drive shown, when the Timeline or the Overview is the section
/// shown: its last count at once when it is of the scan as it is, the scan chosen and the summaries saved; else a count,
/// the figures of the same scan staying meanwhile.
pub fn show(window: &MainWindow) {
    let section = window.global::<NavApi>().get_section();
    if section != Section::Timeline && section != Section::Overview {
        return;
    }
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    let api = window.global::<ChangesApi>();
    api.set_drive(drive.name.clone());
    api.set_offered(saved_summaries::is_letter(&drive.name));
    // A folder or a network path leaves no summary; without a store (a test) nothing is saved: nothing to compare.
    let Some((store, root)) = saved_summaries::source(&drive) else {
        with(|c| c.shown = None);
        api.set_available(false);
        api.set_counted(true);
        return;
    };
    let Some(tree) = explore::with_scan(&drive.name, |tree, _| tree.clone()) else {
        return;
    };
    let chosen = with(|c| {
        c.chosen
            .iter()
            .find(|(name, _)| *name == drive.name)
            .map(|(_, time)| *time)
    })
    .flatten();
    let version = saved_summaries::version();
    let refresh = with(|c| refresh(c, &drive.name, &tree, chosen, version));
    let wanted = refresh.unwrap_or(Refresh::Uncounted).apply(
        |at| show_kept(window, at),
        || {
            with(|c| c.shown = None);
            api.set_counted(false);
        },
    );
    if !wanted {
        return;
    }
    let Some(stats) = explore::with_scan(&drive.name, |_, stats| stats.clone()) else {
        return;
    };
    let job = Job {
        key: Key::new(&drive.name, &tree, None),
        chosen,
        version,
        tree,
        stats,
        store,
        root,
        hidden: saved_summaries::hidden(),
        now: u64::try_from(crate::scan_time::now()).unwrap_or(0),
    };
    with(|c| c.counting.want(job));
}

/// What `show` finds for `drive`'s `tree`: the count on screen when it is current, else the drive's kept count of the
/// same scan, current or not. Filters change nothing here: a summary holds no file to filter.
fn refresh(
    c: &TimelineChanges,
    drive: &str,
    tree: &SharedTree,
    chosen: Option<u64>,
    version: u64,
) -> Refresh {
    let current = |key: &Key, kept_chosen: Option<u64>, kept_version: u64| {
        key.is_of(drive, tree, None) && kept_chosen == chosen && kept_version == version
    };
    if c.shown
        .as_ref()
        .is_some_and(|s| current(&s.key, s.chosen, s.version))
    {
        return Refresh::OnScreen;
    }
    let kept = c
        .counting
        .counts
        .iter()
        .position(|kept| kept.key.drive == drive && kept.key.is_of_tree(tree));
    match kept {
        Some(at) => {
            let kept = &c.counting.counts[at];
            if current(&kept.key, kept.chosen, kept.version) {
                Refresh::Kept(at)
            } else {
                Refresh::KeptStale(at)
            }
        }
        None => Refresh::Uncounted,
    }
}

/// Every `scan::POLL` while a count runs: once it ended, the sections show again what is current.
fn poll() {
    let ended = with(|c| c.counting.ended().and(c.window.upgrade())).flatten();
    if let Some(window) = ended {
        show(&window);
    }
}

/// The saved scans of `job`'s drive against the drive as it is now, on a worker.
fn count(job: Job) -> Counted {
    let serial = (job.store.serial)(&job.root);
    let listed = serial.map_or_else(Vec::new, |serial| {
        summaries::list_in(&job.store.base, serial).unwrap_or_else(|error| {
            eprintln!("summaries: {} not listed: {error}", job.root);
            Vec::new()
        })
    });
    let mut scans: Vec<SavedScan> = listed
        .into_iter()
        .filter(|scan| !job.hidden.contains(&scan.path))
        .collect();
    let space = diskdome_platform::volume_space(&job.root).map(|s| (s.capacity, s.free));
    let (now, edited) = {
        let tree = read(&job.tree);
        (
            Summary::of(&tree, &job.stats, job.now, space),
            tree.generation() > 0,
        )
    };
    let newest = scans
        .first()
        .and_then(|scan| saved_summaries::read(&scan.path));
    if newest.is_some_and(|newest| edited || newest.folders.first() == now.folders.first()) {
        scans.remove(0);
    }
    let mut history: Vec<(u64, u64, u64)> = scans
        .iter()
        .rev()
        .filter_map(|scan| {
            saved_summaries::space_of(&scan.path).map(|(used, free)| (scan.time, used, free))
        })
        .collect();
    history.push((now.time, now.used, now.free));
    let times: Vec<u64> = scans.iter().map(|scan| scan.time).collect();
    let compared = compared_scan(&times, job.chosen)
        .and_then(|time| scans.iter().find(|scan| scan.time == time))
        .and_then(|scan| saved_summaries::read(&scan.path))
        .map(|before| Compared {
            time: before.time,
            before_used: before.used,
            changes: changes(&before, &now),
        });
    Counted {
        key: job.key,
        chosen: job.chosen,
        version: job.version,
        serial,
        scans,
        history,
        compared,
    }
}

/// The scan to compare with among `times` (newest first): the one `chosen`; once it is gone (deleted), the one before
/// it, or the newest when none is older (§ 4.8); with none chosen, the newest: the scan before.
pub(crate) fn compared_scan(times: &[u64], chosen: Option<u64>) -> Option<u64> {
    match chosen {
        Some(chosen) if times.contains(&chosen) => Some(chosen),
        Some(chosen) => times
            .iter()
            .copied()
            .find(|&time| time < chosen)
            .or_else(|| times.first().copied()),
        None => times.first().copied(),
    }
}

/// What changed from `before` to `after` (§ 4.8): the net change of the drive on disk, the folders where it is, the
/// moved folders and the rest.
pub(crate) fn changes(before: &Summary, after: &Summary) -> Changes {
    let root = |summary: &Summary| {
        summary.folders.first().map_or(0, |root| {
            i64::try_from(root.totals.alloc).unwrap_or(i64::MAX)
        })
    };
    let net = root(after).saturating_sub(root(before));
    let comparison = compare(before, after);
    let rows = rows(&comparison.folders, MAIN_SEPARATOR);
    let listed: i64 = rows.iter().map(|row| row.change).sum();
    let mut moved = comparison.moved;
    moved.truncate(MAX_ROWS);
    Changes {
        net,
        rows,
        moved,
        other: net.saturating_sub(listed),
        matched_by: comparison.matched_by,
    }
}

/// The folders where the change is, at most `MAX_ROWS`, the largest change first: a folder is listed only when none
/// of its own folders holds more than `DOMINANT_PERCENT` of its change the same way, and never with a folder inside it
/// or around it, so no byte counts twice.
fn rows(folders: &[Change<String>], separator: char) -> Vec<Row> {
    let changed: Vec<(&str, i64)> = folders
        .iter()
        .map(|change| (change.key.as_str(), change.alloc_change()))
        .filter(|&(_, change)| change != 0)
        .collect();
    let explained = |path: &str, change: i64| {
        changed.iter().any(|&(inner, inner_change)| {
            parent(inner, separator) == Some(path)
                && inner_change.signum() == change.signum()
                && u128::from(inner_change.unsigned_abs()) * 100
                    > u128::from(change.unsigned_abs()) * u128::from(DOMINANT_PERCENT)
        })
    };
    let mut candidates: Vec<(&str, i64)> = changed
        .iter()
        .copied()
        .filter(|&(path, change)| !explained(path, change))
        .collect();
    candidates.sort_by_key(|&(_, change)| Reverse(change.unsigned_abs()));
    let mut rows: Vec<Row> = Vec::new();
    for (path, change) in candidates {
        if rows.len() == MAX_ROWS {
            break;
        }
        let nested = rows
            .iter()
            .any(|row| inside(path, &row.path, separator) || inside(&row.path, path, separator));
        if !nested {
            rows.push(Row {
                path: path.to_owned(),
                change,
            });
        }
    }
    rows
}

/// The path of the folder holding `path`; the root's («») for a folder at the top.
fn parent(path: &str, separator: char) -> Option<&str> {
    Some(path.rsplit_once(separator).map_or("", |(above, _)| above))
}

/// Whether `path` is below `folder`.
fn inside(path: &str, folder: &str, separator: char) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with(separator))
}

/// A least-squares line of the used space over time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Trend {
    /// The first scan it fits, Unix seconds: the line's origin.
    pub(crate) start: u64,
    /// Bytes per second, and the used space at `start`.
    pub(crate) slope: f64,
    pub(crate) intercept: f64,
}

impl Trend {
    /// The used space the line gives at `time`.
    pub(crate) fn at(&self, time: u64) -> f64 {
        self.intercept + self.slope * (time as f64 - self.start as f64)
    }

    /// When the line reaches `capacity`; none when it does not grow.
    pub(crate) fn full_at(&self, capacity: u64) -> Option<u64> {
        (self.slope > 0.0).then(|| {
            let seconds = (capacity as f64 - self.intercept) / self.slope;
            self.start.saturating_add(seconds.max(0.0) as u64)
        })
    }
}

/// The steady trend of `points` (time, used space): the least-squares line of those in the last `TREND_WEEKS` weeks
/// before the newest, when they are at least `TREND_MIN_POINTS` over at least `TREND_MIN_WEEKS` weeks and the line
/// explains at least `TREND_MIN_R2` of their spread (R²; a flat series is steady). None otherwise.
pub(crate) fn trend(points: &[(u64, u64)]) -> Option<Trend> {
    let newest = points.iter().map(|&(time, _)| time).max()?;
    let recent: Vec<(u64, u64)> = points
        .iter()
        .copied()
        .filter(|&(time, _)| time.saturating_add(TREND_WEEKS * WEEK) >= newest)
        .collect();
    let start = recent.iter().map(|&(time, _)| time).min()?;
    if recent.len() < TREND_MIN_POINTS || newest - start < TREND_MIN_WEEKS * WEEK {
        return None;
    }
    let n = recent.len() as f64;
    let xy: Vec<(f64, f64)> = recent
        .iter()
        .map(|&(time, used)| ((time - start) as f64, used as f64))
        .collect();
    let mean_x = xy.iter().map(|p| p.0).sum::<f64>() / n;
    let mean_y = xy.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for &(x, y) in &xy {
        sxx += (x - mean_x) * (x - mean_x);
        sxy += (x - mean_x) * (y - mean_y);
        syy += (y - mean_y) * (y - mean_y);
    }
    let slope = sxy / sxx;
    let r2 = if syy == 0.0 {
        1.0
    } else {
        sxy * sxy / (sxx * syy)
    };
    (r2 >= TREND_MIN_R2).then_some(Trend {
        start,
        slope,
        intercept: mean_y - slope * mean_x,
    })
}

/// A change in bytes as the card writes it: «+2.40 GB», «−600 MB», «0 B».
fn signed_size(change: i64) -> String {
    let sign = match change.signum() {
        1 => "+",
        -1 => MINUS,
        _ => "",
    };
    format!("{sign}{}", size_text(change.unsigned_abs() as f64))
}

/// A folder's name and where it is: the folder above, or the drive for one at the top.
fn name_and_place<'a>(path: &'a str, drive: &'a str) -> (&'a str, &'a str) {
    match path.rsplit_once(MAIN_SEPARATOR) {
        Some((above, name)) => (name, above),
        None => (path, drive),
    }
}

/// The last folder's name of `path`'s parent, the drive for one at the top: where a moved folder was or went.
fn place_name<'a>(path: &'a str, drive: &'a str) -> &'a str {
    let (_, above) = name_and_place(path, drive);
    above.rsplit(MAIN_SEPARATOR).next().unwrap_or(above)
}

/// The count kept at `at` on screen: the rows, the menu, the points and the forecast with their words.
fn show_kept(window: &MainWindow, at: usize) {
    let api = window.global::<ChangesApi>();
    let words = window.global::<ChangesWords>();
    let local = LocalDays::new(offset_at);
    let day = |time: u64| local.day(u32::try_from(time).unwrap_or(u32::MAX));
    let date = |time: u64| {
        let unix = i64::try_from(time).unwrap_or(i64::MAX);
        SharedString::from(local_time(unix, offset_at(unix)).date_text())
    };
    let bytes = |b: u64| SharedString::from(size_text(b as f64));
    with(|c| {
        let counted = &c.counting.counts[at];
        let drive = counted.key.drive.clone();
        let (now, now_used, now_free) = counted.history.last().copied().unwrap_or_default();
        let today = day(now);
        let days_before = |time: u64| today - day(time);
        let used_of = |time: u64| {
            counted
                .history
                .iter()
                .find(|&&(at, _, _)| at == time)
                .map(|&(_, used, _)| used)
        };

        // What changed.
        let mut targets: Vec<Option<String>> = Vec::new();
        let mut deltas: Vec<ChartDelta> = Vec::new();
        if let Some(compared) = &counted.compared {
            let changes = &compared.changes;
            api.set_net_text(signed_size(changes.net).into());
            api.set_net_zero(changes.net == 0);
            api.set_compared_text(when_text(window, compared.time));
            api.set_compared_days(days_before(compared.time));
            api.set_before_used(bytes(compared.before_used));
            api.set_after_used(bytes(now_used));
            api.set_matched_by_path(changes.matched_by == MatchedBy::Path);
            for row in &changes.rows {
                let (name, place) = name_and_place(&row.path, &drive);
                deltas.push(ChartDelta {
                    value: row.change as f32,
                    label: name.into(),
                    detail: place.into(),
                    value_text: signed_size(row.change).into(),
                });
                targets.push(Some(row.path.clone()));
            }
            for moved in &changes.moved {
                let (name, _) = name_and_place(&moved.to, &drive);
                deltas.push(ChartDelta {
                    value: 0.0,
                    label: words.invoke_moved(
                        name.into(),
                        place_name(&moved.from, &drive).into(),
                        place_name(&moved.to, &drive).into(),
                    ),
                    detail: SharedString::default(),
                    value_text: words.invoke_moved_value(bytes(moved.totals.alloc)),
                });
                targets.push(Some(moved.to.clone()));
            }
            if changes.other != 0 {
                deltas.push(ChartDelta {
                    value: changes.other as f32,
                    label: words.get_other(),
                    detail: SharedString::default(),
                    value_text: signed_size(changes.other).into(),
                });
                targets.push(None);
            }
            let top: Vec<&Row> = changes.rows.iter().take(TOP_ROWS).collect();
            api.set_top_count(crate::to_int(top.len()));
            let top_text = |at: usize| {
                top.get(at).map_or_else(Default::default, |row| {
                    let (name, _) = name_and_place(&row.path, &drive);
                    (
                        SharedString::from(name),
                        SharedString::from(signed_size(row.change)),
                    )
                })
            };
            let (name, text) = top_text(0);
            api.set_top_name_1(name);
            api.set_top_text_1(text);
            let (name, text) = top_text(1);
            api.set_top_name_2(name);
            api.set_top_text_2(text);
        }
        api.set_available(counted.compared.is_some());
        api.set_deltas(model(deltas));

        // «compared with…»: the last scans, then the monthly ones, then «Manage saved scans…».
        let compared_time = counted.compared.as_ref().map(|compared| compared.time);
        let mut entries: Vec<MenuEntry> = Vec::new();
        for (group, kept) in [
            (words.get_last_scans(), Kept::Last),
            (words.get_monthly(), Kept::Monthly),
        ] {
            let mut group_entries: Vec<MenuEntry> = counted
                .scans
                .iter()
                .enumerate()
                .filter(|(_, scan)| scan.kept == kept)
                .map(|(place, scan)| MenuEntry {
                    id: scan.time.to_string().into(),
                    kind: MenuEntryKind::Radio,
                    label: when_text(window, scan.time),
                    hint: words.invoke_scan_hint(
                        place == 0,
                        days_before(scan.time),
                        used_of(scan.time).map(bytes).unwrap_or_default(),
                    ),
                    checked: compared_time == Some(scan.time),
                    ..MenuEntry::default()
                })
                .collect();
            if !group_entries.is_empty() {
                entries.push(MenuEntry {
                    kind: MenuEntryKind::Section,
                    label: group,
                    ..MenuEntry::default()
                });
                entries.append(&mut group_entries);
            }
        }
        entries.push(MenuEntry {
            kind: MenuEntryKind::Separator,
            ..MenuEntry::default()
        });
        entries.push(MenuEntry {
            id: MANAGE.into(),
            kind: MenuEntryKind::Item,
            label: words.get_manage(),
            ..MenuEntry::default()
        });
        api.set_scans(model(entries));

        // History and forecast: x in days since the first scan.
        let first = counted.history.first().map_or(now, |&(time, _, _)| time);
        let x_of = |time: u64| (time.saturating_sub(first) as f64 / DAY as f64) as f32;
        let capacity = (now_used + now_free).max(
            counted
                .history
                .iter()
                .map(|&(_, used, _)| used)
                .max()
                .unwrap_or(0),
        );
        let last = counted.history.len().saturating_sub(1);
        let points: Vec<ChartPoint> = counted
            .history
            .iter()
            .enumerate()
            .map(|(place, &(time, used, _))| {
                let when = when_text(window, time);
                ChartPoint {
                    x: x_of(time),
                    y: used as f32,
                    tooltip: words.invoke_point_tip(when.clone(), bytes(used), place == last),
                    label: when,
                }
            })
            .collect();
        let fitted = trend(
            &counted
                .history
                .iter()
                .map(|&(time, used, _)| (time, used))
                .collect::<Vec<_>>(),
        );
        let full = fitted.and_then(|line| line.full_at(capacity));
        // The line runs as far ahead as it looks back, or to the day the drive is full when that comes first.
        let end = full.map_or(now + TREND_WEEKS * WEEK, |full| {
            full.min(now + TREND_WEEKS * WEEK)
        });
        let trend_corners: Vec<ChartPoint> = fitted.map_or_else(Vec::new, |line| {
            [line.start, end]
                .into_iter()
                .map(|time| ChartPoint {
                    x: x_of(time),
                    y: line.at(time).clamp(0.0, capacity as f64) as f32,
                    ..ChartPoint::default()
                })
                .collect()
        });
        let x_max = x_of(if fitted.is_some() { end } else { now }).max(1.0);
        api.set_x_axis(ChartAxis {
            min: 0.0,
            max: x_max,
            scale: ChartScale::Linear,
        });
        api.set_y_axis(ChartAxis {
            min: 0.0,
            max: capacity.max(1) as f32,
            scale: ChartScale::Linear,
        });
        api.set_x_ticks(model(vec![
            ChartTick {
                value: 0.0,
                label: date(first),
            },
            ChartTick {
                value: x_of(now),
                label: date(now),
            },
        ]));
        api.set_y_ticks(model(vec![
            ChartTick {
                value: 0.0,
                label: bytes(0),
            },
            ChartTick {
                value: (capacity / 2) as f32,
                label: bytes(capacity / 2),
            },
        ]));
        api.set_references(model(vec![ChartTick {
            value: capacity as f32,
            label: words.invoke_capacity(bytes(capacity)),
        }]));
        let times: Vec<u64> = counted.history.iter().map(|&(time, _, _)| time).collect();
        api.set_compared_index(
            compared_time
                .and_then(|time| times.iter().position(|&at| at == time))
                .map_or(-1, crate::to_int),
        );
        api.set_points(model(points));
        api.set_trend(model(trend_corners));
        api.set_used_text(bytes(now_used));
        api.set_forecast(fitted.is_some());
        api.set_growing(full.is_some());
        api.set_full_text(full.map(date).unwrap_or_default());

        c.shown = Some(Shown {
            key: counted.key.clone(),
            chosen: counted.chosen,
            version: counted.version,
            serial: counted.serial,
            targets,
            times,
        });
    });
    api.set_counted(true);
}

#[cfg(test)]
mod tests {
    use std::path::MAIN_SEPARATOR;

    use diskdome_core::{Change, Summary, SummaryFolder, Totals, stats};

    use super::{
        DAY, MAX_ROWS, TREND_MIN_POINTS, TREND_WEEKS, WEEK, changes, compared_scan, rows,
        signed_size, trend,
    };
    use crate::test_tree::{add, empty};

    /// A change of `path` from `before` to `after` bytes on disk.
    fn change(path: &str, before: u64, after: u64) -> Change<String> {
        let totals = |alloc| {
            Some(Totals {
                files: 1,
                size: alloc,
                alloc,
            })
        };
        Change {
            key: path.replace('/', &MAIN_SEPARATOR.to_string()),
            before: totals(before),
            after: totals(after),
        }
    }

    fn paths(rows: &[super::Row]) -> Vec<String> {
        rows.iter()
            .map(|row| row.path.replace(MAIN_SEPARATOR, "/"))
            .collect()
    }

    /// § 4.8: the row is where the change is: a folder whose own folder holds most of its change gives way to it, and
    /// a folder is never listed with one inside it.
    #[test]
    fn a_row_is_the_folder_where_the_change_is() {
        let folders = [
            change("Users", 1_000, 4_000),
            change("Users/me", 900, 3_900),
            change("Users/me/Docker", 100, 2_500),
            change("Users/me/Temp", 0, 600),
            change("Games", 5_000, 4_000),
        ];
        let rows = rows(&folders, MAIN_SEPARATOR);
        assert_eq!(paths(&rows), ["Users/me/Docker", "Games", "Users/me/Temp"]);
        assert_eq!(rows[0].change, 2_400);
        assert_eq!(rows[1].change, -1_000);
    }

    #[test]
    fn at_most_max_rows_are_listed() {
        let folders: Vec<Change<String>> = (0..MAX_ROWS as u64 + 3)
            .map(|n| change(&format!("f{n}"), 0, 100 + n))
            .collect();
        assert_eq!(rows(&folders, MAIN_SEPARATOR).len(), MAX_ROWS);
    }

    /// A summary of a drive holding `games` and `docs` bytes, at `time`.
    fn drive(time: u64, games: u64, docs: u64, loose: u64) -> Summary {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let g = add(&mut tree, "Games", root, 0, true);
        add(&mut tree, "game.bin", g, games, false);
        let d = add(&mut tree, "Docs", root, 0, true);
        add(&mut tree, "doc.bin", d, docs, false);
        add(&mut tree, "loose.bin", root, loose, false);
        tree.finish(root);
        Summary::of(&tree, &stats(&tree), time, None)
    }

    /// § 4.8: «Other folders» takes the rest, so the rows add up to the net change (here a file in the root grew).
    #[test]
    fn the_rows_add_up_to_the_net_change() {
        let before = drive(1, 40_960, 8_192, 4_096);
        let after = drive(2, 81_920, 4_096, 409_600);
        let changes = changes(&before, &after);
        let listed: i64 = changes.rows.iter().map(|row| row.change).sum();
        assert_eq!(listed + changes.other, changes.net);
        assert_eq!(
            changes.net,
            (81_920 + 4_096 + 409_600) - (40_960 + 8_192 + 4_096)
        );
        assert_eq!(changes.other, 409_600 - 4_096, "the root's own file");
    }

    /// § 4.8: a moved folder is one line, not a minus and a plus (matched by its MFT reference).
    #[test]
    fn a_moved_folder_is_one_line() {
        let folder = |parent, name: &str, alloc, reference| SummaryFolder {
            parent,
            name: name.to_owned(),
            totals: Totals {
                files: 1,
                size: alloc,
                alloc,
            },
            reference: Some(reference),
        };
        let summary = |time, folders| Summary {
            time,
            used: 0,
            free: 0,
            folders,
            stats: diskdome_core::Stats::default(),
        };
        let before = summary(
            1,
            vec![
                folder(0, "C:", 300, 5),
                folder(0, "Downloads", 200, 6),
                folder(1, "ISO", 200, 7),
                folder(0, "Documents", 100, 8),
            ],
        );
        let after = summary(
            2,
            vec![
                folder(0, "C:", 300, 5),
                folder(0, "Downloads", 0, 6),
                folder(0, "Documents", 300, 8),
                folder(2, "ISO", 200, 7),
            ],
        );
        let changes = changes(&before, &after);
        assert_eq!(changes.moved.len(), 1);
        assert!(changes.rows.is_empty(), "{:?}", changes.rows);
        assert_eq!((changes.net, changes.other), (0, 0));
    }

    /// § 4.8: the default is the scan before; a scan chosen stays; once deleted, the one before it.
    #[test]
    fn the_scan_compared_is_the_one_before_by_default() {
        let times = [50, 40, 30];
        assert_eq!(compared_scan(&times, None), Some(50));
        assert_eq!(compared_scan(&times, Some(40)), Some(40));
        assert_eq!(
            compared_scan(&[50, 30], Some(40)),
            Some(30),
            "deleted: the one before"
        );
        assert_eq!(
            compared_scan(&[50], Some(40)),
            Some(50),
            "none older: the newest"
        );
        assert_eq!(compared_scan(&[], Some(40)), None);
    }

    /// `count` scans a week apart from day 0, the used space from `used`.
    fn weekly(count: u64, used: impl Fn(u64) -> u64) -> Vec<(u64, u64)> {
        (0..count).map(|week| (week * WEEK, used(week))).collect()
    }

    #[test]
    fn a_steady_growth_is_a_trend_that_reaches_the_capacity() {
        let points = weekly(6, |week| 100 + 10 * week);
        let line = trend(&points).expect("a steady trend");
        assert!((line.slope * WEEK as f64 - 10.0).abs() < 1e-6);
        // 100 + 10 per week reaches 200 after 10 weeks (to the second: the fit is in floating point).
        let full = line.full_at(200).expect("growing");
        assert!(full.abs_diff(10 * WEEK) <= 1, "{full}");
    }

    #[test]
    fn a_flat_series_is_steady_and_never_full() {
        let line = trend(&weekly(5, |_| 100)).expect("steady");
        assert_eq!(line.full_at(200), None);
    }

    #[test]
    fn a_scattered_series_has_no_trend() {
        let points = weekly(6, |week| if week % 2 == 0 { 100 } else { 300 });
        assert_eq!(trend(&points), None);
    }

    #[test]
    fn a_trend_needs_its_points_and_its_weeks() {
        let few = weekly(TREND_MIN_POINTS as u64 - 1, |week| 100 + week);
        assert_eq!(trend(&few), None, "too few points");
        let days: Vec<(u64, u64)> = (0..10).map(|d| (d * DAY, 100 + d)).collect();
        assert_eq!(trend(&days), None, "under four weeks of scans");
    }

    /// Scans older than the last ten weeks before the newest do not bend the line.
    #[test]
    fn only_the_last_ten_weeks_count() {
        let mut points = vec![(0, 5_000)];
        let start = (TREND_WEEKS + 5) * WEEK;
        points.extend(
            weekly(6, |week| 100 + 10 * week)
                .iter()
                .map(|&(t, u)| (start + t, u)),
        );
        let line = trend(&points).expect("the recent scans' trend");
        assert_eq!(line.start, start);
    }

    #[test]
    fn a_change_says_its_sign() {
        assert!(signed_size(2_048).starts_with('+'));
        assert!(signed_size(-2_048).starts_with('\u{2212}'));
        assert!(!signed_size(0).starts_with(['+', '\u{2212}']));
    }
}
