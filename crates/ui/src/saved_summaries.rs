//! The saved scan summaries as the interface reads them (`docs/screens.md` § 4.8, § 6.10 «Saved summaries»): where they
//! are (the [`Store`], `%LOCALAPPDATA%` only from the app's own run, none anywhere else, so no test reads the user's), a
//! summary read with its used and free space remembered, the deletion of one with «Undo», and Settings › Saved summaries
//! (`crates/ui/ui/screens/settings-summaries.slint`). The engine's delete is final (`diskdome_platform::summaries::delete`):
//! a summary deleted here is hidden at once, and deleted for good only when its notice closes without «Undo» or the app
//! exits ([`flush`]). Every list and read runs on a worker: a drive slow to answer never holds the window.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{TryRecvError, channel};
use std::sync::{LazyLock, Mutex};

use diskdome_core::{KEPT_LAST, Summary};
use diskdome_platform::clock::offset_at;
use diskdome_platform::summaries::{self, APP, Kept, SavedScan};
use slint::{ComponentHandle, SharedString, Timer, TimerMode};

use crate::generated::{
    Drive, MainWindow, NoticeApi, NoticeData, NoticeWhat, SettingsSection, ShellVerb, SummariesApi,
    SummaryKept, SummaryRow,
};
use crate::scan_time::{LocalTime, local_time};
use crate::table_cells::{size_text, whole_count_text};
use crate::{main_window, model, notices, scan, settings_dialog, to_int};

/// Where the summaries are: the folder holding DiskDome's own (`%LOCALAPPDATA%` in the app, a temporary one in a test),
/// how a drive's root («C:\») gives its volume's serial number, and its volume's capacity and free space, bytes.
#[derive(Clone)]
pub struct Store {
    pub base: PathBuf,
    pub serial: fn(&str) -> Option<u32>,
    pub space: fn(&str) -> Option<(u64, u64)>,
}

impl Store {
    /// The app's own: `%LOCALAPPDATA%`, Windows' serial numbers and free space; none when Windows has no such folder.
    pub fn system() -> Option<Self> {
        Some(Self {
            base: diskdome_platform::places::local_app_data()?,
            serial: diskdome_platform::volumes::volume_serial,
            space: |root| {
                diskdome_platform::volumes::volume_space(root)
                    .map(|space| (space.capacity, space.free))
            },
        })
    }
}

/// One drive's summaries as a worker listed them for Settings: its serial, its letter when it is connected, and each
/// summary with its used space when it could be read.
struct Listed {
    serial: u32,
    name: String,
    scans: Vec<(SavedScan, Option<u64>)>,
}

#[derive(Default)]
struct State {
    store: Option<Store>,
    /// Deleted, waiting for their notice to close: one notice's «Undo» brings them all back (deleted one after the other
    /// in Settings, which holds the notice until it closes, PM decision).
    pending: Vec<SavedScan>,
    /// Steps at every summary hidden, put back or deleted: a count of the summaries made before is stale.
    version: u64,
    listed: Vec<Listed>,
    /// The drives whose rows are open in Settings, by serial.
    open: Vec<u32>,
}

thread_local! {
    // shortcut: one per thread, the main window's (each test its own window and store), as the notices' notifier.
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Polls the worker listing Settings' summaries, every `scan::POLL` while one runs.
    static LISTING: Timer = Timer::default();
}

/// Each summary file's used and free space, read once: History and Settings show them for every scan.
static SPACES: LazyLock<Mutex<HashMap<PathBuf, (u64, u64)>>> = LazyLock::new(Mutex::default);

/// Makes `store` where this thread's window reads the summaries; none reads none.
pub fn use_store(store: Option<Store>) {
    STATE.with_borrow_mut(|state| state.store = store);
}

/// Where `drive`'s summaries are, and its root to ask its serial with (on a worker); none for a folder or a network
/// path, which leave no summary (`docs/architecture.md` › Saved scan summaries), or without a store.
pub(crate) fn source(drive: &Drive) -> Option<(Store, String)> {
    if !is_letter(&drive.name) {
        return None;
    }
    let store = STATE.with_borrow(|state| state.store.clone())?;
    Some((store, scan::root_of(drive).to_string_lossy().into_owned()))
}

/// Whether `name` is a drive's letter («C:»): only a drive leaves summaries.
pub(crate) fn is_letter(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(letter), Some(':'), None) if letter.is_ascii_alphabetic()
    )
}

/// The summaries deleted but not yet for good: no screen shows them.
pub(crate) fn hidden() -> Vec<PathBuf> {
    STATE.with_borrow(|state| state.pending.iter().map(|scan| scan.path.clone()).collect())
}

/// Steps whenever the summaries a screen may show change.
pub(crate) fn version() -> u64 {
    STATE.with_borrow(|state| state.version)
}

/// The summary saved at `path`, its space remembered; none when it cannot be read (said in the log: § 6.14
/// `SummaryCorrupt`).
pub(crate) fn read(path: &Path) -> Option<Summary> {
    let summary = std::fs::File::open(path)
        .map_err(|error| format!("{error}"))
        .and_then(|file| {
            Summary::read_from(std::io::BufReader::new(file)).map_err(|error| format!("{error:?}"))
        });
    match summary {
        Ok(summary) => {
            if let Ok(mut spaces) = SPACES.lock() {
                spaces.insert(path.to_path_buf(), (summary.used, summary.free));
            }
            Some(summary)
        }
        Err(error) => {
            eprintln!("summaries: {} cannot be read: {error}", path.display());
            None
        }
    }
}

/// The used and free space the summary at `path` saved, read only the first time.
pub(crate) fn space_of(path: &Path) -> Option<(u64, u64)> {
    let known = SPACES
        .lock()
        .ok()
        .and_then(|spaces| spaces.get(path).copied());
    known.or_else(|| read(path).map(|summary| (summary.used, summary.free)))
}

fn local(time: u64) -> LocalTime {
    let unix = i64::try_from(time).unwrap_or(i64::MAX);
    local_time(unix, offset_at(unix))
}

/// A scan's date and time as the interface writes them («2026-11-17 21:14»).
pub(crate) fn when_text(time: u64) -> SharedString {
    local(time).date_time_text().into()
}

/// A scan's date («2026-11-17»).
pub(crate) fn date_text(time: u64) -> SharedString {
    local(time).date_text().into()
}

/// Hides `scan` of `drive` at once and offers «Undo» in a notice; it is deleted for good when that notice closes
/// without it. The notice counts the summaries waiting, which its «Undo» brings back together.
pub(crate) fn delete_later(window: &MainWindow, scan: SavedScan, drive: SharedString) {
    let name = when_text(scan.time);
    let count = STATE.with_borrow_mut(|state| {
        state.pending.push(scan);
        state.version += 1;
        state.pending.len()
    });
    notices::show(
        window,
        NoticeData {
            what: NoticeWhat::SummaryDeleted,
            drive,
            name,
            count: to_int(count),
            count_text: whole_count_text(count as u64).into(),
            ..NoticeData::default()
        },
    );
    changed(window);
}

/// «Undo» on a summary's notice: every summary waiting comes back.
pub fn undo(window: &MainWindow) {
    let undone = STATE.with_borrow_mut(|state| {
        let undone = !state.pending.is_empty();
        state.pending.clear();
        state.version += 1;
        undone
    });
    if undone {
        changed(window);
    }
}

/// The window's notice went: every summary waiting is deleted for good, unless the notice was replaced by another
/// summary's, whose «Undo» covers them all.
fn notice_closed(window: &MainWindow, replaced: bool) {
    if replaced && notices::shown(window).what == NoticeWhat::SummaryDeleted {
        return;
    }
    flush();
}

/// Every summary waiting deleted for good: its notice went, or the app exits, so no «Undo» can take one back any more.
pub fn flush() {
    let gone = STATE.with_borrow_mut(|state| std::mem::take(&mut state.pending));
    delete_for_good(&gone);
}

/// Deletes `scans` through the engine, which refuses anything but a summary in the store's folder; one that fails is
/// said in the log and does not stop the others.
fn delete_for_good(scans: &[SavedScan]) {
    let Some(base) =
        STATE.with_borrow(|state| state.store.as_ref().map(|store| store.base.clone()))
    else {
        return;
    };
    for scan in scans {
        if let Err(error) = summaries::delete_in(&base, scan) {
            eprintln!(
                "summaries: {} was not deleted: {error}",
                scan.path.display()
            );
        }
        if let Ok(mut spaces) = SPACES.lock() {
            spaces.remove(&scan.path);
        }
    }
    STATE.with_borrow_mut(|state| {
        for listed in &mut state.listed {
            listed
                .scans
                .retain(|(kept, _)| scans.iter().all(|gone| gone.path != kept.path));
        }
    });
}

/// The summaries changed: the screens that show them show them again.
fn changed(window: &MainWindow) {
    crate::timeline_changes::show(window);
    show_rows(window);
}

/// Settings › Saved summaries with `serial`'s drive open («Manage saved scans…», § 4.8).
pub(crate) fn manage(window: &MainWindow, serial: Option<u32>) {
    STATE.with_borrow_mut(|state| {
        if let Some(serial) = serial
            && !state.open.contains(&serial)
        {
            state.open.push(serial);
        }
    });
    settings_dialog::open(window, SettingsSection::SavedSummaries);
}

/// Wires Settings › Saved summaries and the notices' end, which deletes for good what waited for it.
pub fn install(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<NoticeApi>().on_closed(move |replaced| {
        if let Some(window) = weak.upgrade() {
            notice_closed(&window, replaced);
        }
    });
    let api = window.global::<SummariesApi>();
    api.set_kept_last(to_int(KEPT_LAST));
    let weak = window.as_weak();
    api.on_toggled(move |id| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let Ok(serial) = u32::from_str_radix(&id, 16) else {
            return;
        };
        STATE.with_borrow_mut(
            |state| match state.open.iter().position(|&open| open == serial) {
                Some(at) => {
                    state.open.remove(at);
                }
                None => state.open.push(serial),
            },
        );
        show_rows(&window);
    });
    let weak = window.as_weak();
    api.on_scan_deleted(move |id| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        // The scan of now, its drive's newest, is never deleted alone (§ 4.8).
        let found = STATE.with_borrow(|state| {
            state.listed.iter().find_map(|listed| {
                let at = listed
                    .scans
                    .iter()
                    .position(|(scan, _)| scan.path.as_os_str() == id.as_str())?;
                // A drive not connected now is named by its serial, as its row.
                let drive = if listed.name.is_empty() {
                    format!("{:08X}", listed.serial)
                } else {
                    listed.name.clone()
                };
                (at > 0).then(|| (listed.scans[at].0.clone(), drive))
            })
        });
        if let Some((scan, drive)) = found {
            delete_later(&window, scan, drive.into());
        }
    });
    let weak = window.as_weak();
    api.on_drive_deleted(move |id| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let Ok(serial) = u32::from_str_radix(&id, 16) else {
            return;
        };
        let (scans, none_waits) = STATE.with_borrow_mut(|state| {
            let scans: Vec<SavedScan> = state
                .listed
                .iter()
                .filter(|listed| listed.serial == serial)
                .flat_map(|listed| listed.scans.iter().map(|(scan, _)| scan.clone()))
                .collect();
            state
                .pending
                .retain(|pending| scans.iter().all(|scan| scan.path != pending.path));
            state.version += 1;
            (scans, state.pending.is_empty())
        });
        // A summary's notice left with nothing to bring back would offer an «Undo» that does nothing.
        if none_waits && notices::shown(&window).what == NoticeWhat::SummaryDeleted {
            notices::withdraw(&window);
        }
        delete_for_good(&scans);
        changed(&window);
    });
    let weak = window.as_weak();
    api.on_folder_opened(move || {
        let base = STATE.with_borrow(|state| state.store.as_ref().map(|store| store.base.clone()));
        if let Some(base) = base
            && let Some(window) = weak.upgrade()
        {
            crate::context_menu::report(
                &window,
                ShellVerb::Open,
                (crate::context_menu::shell().open)(&base.join(APP)),
            );
        }
    });
}

/// Settings › Saved summaries opened: every drive's summaries listed and read on a worker, then shown.
pub fn show(window: &MainWindow) {
    let api = window.global::<SummariesApi>();
    // DiskDome's folder as Settings names it (§ 6.10), whoever the user is.
    api.set_folder(format!("%LOCALAPPDATA%\\{APP}").into());
    let Some(store) = STATE.with_borrow(|state| state.store.clone()) else {
        api.set_rows(model(Vec::new()));
        api.set_total_text(size_text(0.0).into());
        return;
    };
    let drives: Vec<(String, String)> = main_window::all_drives()
        .iter()
        .filter(|drive| is_letter(&drive.name))
        .map(|drive| {
            (
                drive.name.to_string(),
                scan::root_of(drive).to_string_lossy().into_owned(),
            )
        })
        .collect();
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let named: Vec<(u32, String)> = drives
            .into_iter()
            .filter_map(|(name, root)| Some(((store.serial)(&root)?, name)))
            .collect();
        let listed: Vec<Listed> = summaries::list_all_in(&store.base)
            .into_iter()
            .map(|(serial, scans)| Listed {
                serial,
                name: named
                    .iter()
                    .find(|(known, _)| *known == serial)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_default(),
                scans: scans
                    .into_iter()
                    .map(|scan| {
                        let used = space_of(&scan.path).map(|(used, _)| used);
                        (scan, used)
                    })
                    .collect(),
            })
            .collect();
        if sender.send(listed).is_err() {
            eprintln!("summaries: a listing no longer wanted, Settings opened again meanwhile");
        }
    });
    // Polled like every other worker of the window, never posted to the event loop: the off-screen tests' platform has
    // none to post to. Opened again meanwhile, the newer listing replaces this one.
    let weak = window.as_weak();
    LISTING.with(|timer| {
        timer.start(TimerMode::Repeated, scan::POLL, move || {
            let listed = match receiver.try_recv() {
                Ok(listed) => listed,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    LISTING.with(Timer::stop);
                    return;
                }
            };
            LISTING.with(Timer::stop);
            if let Some(window) = weak.upgrade() {
                STATE.with_borrow_mut(|state| state.listed = listed);
                show_rows(&window);
            }
        });
    });
}

/// The rows of Settings › Saved summaries from what was listed, the summaries waiting for their notice left out: each
/// drive with its scans under it when open, the newest first.
fn show_rows(window: &MainWindow) {
    let mut total = 0;
    let rows: Vec<SummaryRow> = STATE.with_borrow(|state| {
        let mut rows = Vec::new();
        for listed in &state.listed {
            let scans: Vec<&(SavedScan, Option<u64>)> = listed
                .scans
                .iter()
                .filter(|(scan, _)| state.pending.iter().all(|gone| gone.path != scan.path))
                .collect();
            let Some((oldest, _)) = scans.last() else {
                continue;
            };
            let bytes: u64 = scans.iter().map(|(scan, _)| scan.bytes).sum();
            total += bytes;
            let open = state.open.contains(&listed.serial);
            rows.push(SummaryRow {
                drive_row: true,
                id: format!("{:08X}", listed.serial).into(),
                name: listed.name.as_str().into(),
                open,
                count: to_int(scans.len()),
                count_text: whole_count_text(scans.len() as u64).into(),
                size_text: size_text(bytes as f64).into(),
                since: date_text(oldest.time),
                ..SummaryRow::default()
            });
            if !open {
                continue;
            }
            for (at, (scan, used)) in scans.iter().enumerate() {
                rows.push(SummaryRow {
                    id: scan.path.to_string_lossy().as_ref().into(),
                    name: when_text(scan.time),
                    kept: match (at, scan.kept) {
                        (0, Kept::Last | Kept::Monthly) => SummaryKept::Now,
                        (_, Kept::Last) => SummaryKept::Last,
                        (_, Kept::Monthly) => SummaryKept::Monthly,
                    },
                    used_text: used
                        .map(|used| size_text(used as f64).into())
                        .unwrap_or_default(),
                    ..SummaryRow::default()
                });
            }
        }
        rows
    });
    let api = window.global::<SummariesApi>();
    api.set_rows(model(rows));
    api.set_total_text(size_text(total as f64).into());
}

#[cfg(test)]
mod tests {
    use super::is_letter;

    #[test]
    fn only_a_drive_letter_has_summaries() {
        assert!(is_letter("C:"));
        assert!(!is_letter("emu-dome"));
        assert!(!is_letter("\\\\server\\share"));
        assert!(!is_letter("C:\\"));
    }
}
