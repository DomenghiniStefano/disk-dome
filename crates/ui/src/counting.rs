//! The counts of a section that counts the drive shown off the interface's thread (the Overview, `crate::overview`; the
//! Timeline, `crate::timeline`; Statistics, `crate::statistics`): one count at a time on a worker (`filters::Slot`), the
//! latest wanted waiting; a poll every `scan::POLL` while one runs, which hears its end; each drive's last count kept,
//! and a count of a scan replaced or closed meanwhile dropped. Each count carries its `Key`: what it was made of, held
//! weakly, so a count kept never keeps a closed or replaced scan in memory. What a count holds and how it is shown are
//! the section's ([`CountedSection`]); [`refresh_shown`] is called wherever what they show may change: a section or a
//! tab shown (`navigation`), a scan shown or a filter counted (`explore`).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, RwLock, Weak as WeakArc};
use std::thread::JoinHandle;

use diskdome_core::{FilteredTotals, SharedTree, Tree};
use slint::{ComponentHandle, SharedString, Timer, TimerMode, Weak};

use crate::explore_tree::read;
use crate::filters::{self, Slot};
use crate::generated::{Drive, MainWindow, NavApi, Section};
use crate::overview::Overview;
use crate::scan::POLL;
use crate::statistics::Stats;
use crate::timeline::Timeline;
use crate::{explore, navigation, scan_time, timeline_changes};

/// A scan's tree, held without keeping it.
pub(crate) type WeakTree = WeakArc<RwLock<Tree>>;

/// What a count was made of: the drive, its tree, the tree's edits and the filter. The tree and the filter are held
/// weakly, so a count kept never keeps a closed or replaced scan in memory, and compared by `Arc::ptr_eq`.
#[derive(Clone)]
pub(crate) struct Key {
    pub(crate) drive: SharedString,
    pub(crate) tree: WeakTree,
    generation: u64,
    filter: Option<WeakArc<FilteredTotals>>,
}

impl Key {
    pub(crate) fn new(
        drive: &str,
        tree: &SharedTree,
        filter: Option<&Arc<FilteredTotals>>,
    ) -> Self {
        Self {
            drive: drive.into(),
            tree: Arc::downgrade(tree),
            generation: read(tree).generation(),
            filter: filter.map(Arc::downgrade),
        }
    }

    /// Whether this count is of `drive`'s `tree` as it is now, under `filter`.
    pub(crate) fn is_of(
        &self,
        drive: &str,
        tree: &SharedTree,
        filter: Option<&Arc<FilteredTotals>>,
    ) -> bool {
        self.drive == drive
            && self.is_of_tree(tree)
            && self.generation == read(tree).generation()
            && match (&self.filter, filter) {
                (Some(kept), Some(now)) => {
                    kept.upgrade().is_some_and(|kept| Arc::ptr_eq(&kept, now))
                }
                (None, None) => true,
                (Some(_), None) | (None, Some(_)) => false,
            }
    }

    /// Whether this count is of `tree`, whatever its edits and filter: of this scan, not of one replaced.
    pub(crate) fn is_of_tree(&self, tree: &SharedTree) -> bool {
        self.tree
            .upgrade()
            .is_some_and(|kept| Arc::ptr_eq(&kept, tree))
    }
}

/// What a worker counted, with the key it was made of.
pub(crate) trait Count: Send + 'static {
    fn key(&self) -> &Key;
}

/// A section's counts: the one running, the one waiting, the last of each drive.
pub(crate) struct Counting<J, C> {
    /// The work of one count, on the worker.
    count: fn(J) -> C,
    /// The section's poll, run every `POLL` while a count runs: it calls [`Counting::ended`].
    poll: fn(),
    slot: Slot<J>,
    sender: Sender<C>,
    receiver: Receiver<C>,
    worker: Option<JoinHandle<()>>,
    timer: Timer,
    /// The last count of each drive.
    pub(crate) counts: Vec<C>,
}

impl<J: Send + 'static, C: Count> Counting<J, C> {
    pub(crate) fn new(count: fn(J) -> C, poll: fn()) -> Self {
        let (sender, receiver) = channel();
        Self {
            count,
            poll,
            slot: Slot::default(),
            sender,
            receiver,
            worker: None,
            timer: Timer::default(),
            counts: Vec::new(),
        }
    }

    /// `job` wanted: started now when none runs, else it waits for the running one, in place of any that waited.
    pub(crate) fn want(&mut self, job: J) {
        if let Some(job) = self.slot.want(job) {
            self.start(job);
        }
    }

    /// Starts `job` on a worker, and the poll that hears its end.
    fn start(&mut self, job: J) {
        let (sender, count) = (self.sender.clone(), self.count);
        self.worker = Some(std::thread::spawn(move || {
            if sender.send(count(job)).is_err() {
                eprintln!("counting: counted for a window that has closed");
            }
        }));
        if !self.timer.running() {
            self.timer.start(TimerMode::Repeated, POLL, self.poll);
        }
    }

    /// At a poll: none while the count runs. Once it ended, the count that waited starts (or the poll stops), and the
    /// one that ended is kept as its drive's last, unless its tree was replaced or closed meanwhile: where it is kept.
    pub(crate) fn ended(&mut self) -> Option<usize> {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            return None;
        }
        // Finished: its count was sent before it ended.
        self.worker = None;
        let done = self.receiver.try_recv().ok();
        match self.slot.ended() {
            Some(next) => self.start(next),
            None => self.timer.stop(),
        }
        let done = done?;
        done.key().tree.upgrade()?;
        self.counts
            .retain(|kept| kept.key().drive != done.key().drive);
        self.counts.push(done);
        Some(self.counts.len() - 1)
    }

    /// At a poll: [`Counting::ended`], and the count that ended when it is to be shown: `window` open, showing the drive
    /// it is of, that drive's scan as it is now and under its filters.
    pub(crate) fn ended_shown(&mut self, window: &Weak<MainWindow>) -> Option<(MainWindow, usize)> {
        let at = self.ended()?;
        let window = window.upgrade()?;
        let key = self.counts[at].key();
        let current = navigation::shown_drive(&window).is_some_and(|drive| {
            explore::with_scan(&drive.name, |tree, _| {
                key.is_of(&drive.name, tree, filters::totals(&drive.name).as_ref())
            })
            .unwrap_or(false)
        });
        current.then_some((window, at))
    }

    /// `drive`'s last count when it is of `tree`, a scan not replaced: where it is kept, and whether it is of the tree
    /// as it is now, under `filter`.
    pub(crate) fn kept(
        &self,
        drive: &str,
        tree: &SharedTree,
        filter: Option<&Arc<FilteredTotals>>,
    ) -> Option<(usize, bool)> {
        let at = self.counts.iter().position(|c| c.key().drive == drive)?;
        let key = self.counts[at].key();
        key.is_of_tree(tree)
            .then(|| (at, key.is_of(drive, tree, filter)))
    }

    /// What a section's `show` finds once it has the drive shown, its tree and its filter (the Overview, the Timeline,
    /// Statistics), `shown` the key of the count on screen: nothing to do when that count is of them; else the drive's
    /// kept count of the same scan to show at once, current or not, or none ([`Refresh::apply`] does it).
    pub(crate) fn refresh(
        &self,
        shown: Option<&Key>,
        drive: &str,
        tree: &SharedTree,
        filter: Option<&Arc<FilteredTotals>>,
    ) -> Refresh {
        if shown.is_some_and(|key| key.is_of(drive, tree, filter)) {
            return Refresh::OnScreen;
        }
        match self.kept(drive, tree, filter) {
            Some((at, true)) => Refresh::Kept(at),
            Some((at, false)) => Refresh::KeptStale(at),
            None => Refresh::Uncounted,
        }
    }

    /// `drive`'s tab closed or its scan replaced: its count goes.
    pub(crate) fn forget(&mut self, drive: &str) {
        self.counts.retain(|counted| counted.key().drive != drive);
    }
}

/// What a section's `show` finds for the drive shown ([`Counting::refresh`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refresh {
    /// The count on screen is of the scan as it is, under its filter: nothing to do.
    OnScreen,
    /// The drive's kept count, current: shown, no count.
    Kept(usize),
    /// The drive's kept count, of the same scan but other edits or another filter: shown while a count runs.
    KeptStale(usize),
    /// Nothing kept of this scan: the section says it counts, and a count runs.
    Uncounted,
}

impl Refresh {
    /// Shows what can be shown at once, `show_kept` the kept count or `uncounted` with none, and says whether a count
    /// is wanted.
    pub(crate) fn apply(self, show_kept: impl FnOnce(usize), uncounted: impl FnOnce()) -> bool {
        match self {
            Refresh::OnScreen => false,
            Refresh::Kept(at) => {
                show_kept(at);
                false
            }
            Refresh::KeptStale(at) => {
                show_kept(at);
                true
            }
            Refresh::Uncounted => {
                uncounted();
                true
            }
        }
    }
}

/// A section's poll (`Counting::new`'s): the count that ended, `ended` from [`Counting::ended_shown`], shown with
/// `show_kept` when `section` is the one shown.
pub(crate) fn show_ended(
    ended: Option<(MainWindow, usize)>,
    section: Section,
    show_kept: fn(&MainWindow, usize),
) {
    if let Some((window, at)) = ended
        && window.global::<NavApi>().get_section() == section
    {
        show_kept(&window, at);
    }
}

/// What a section's worker is given (the whole job of the Timeline and Statistics, a part of the Overview's): the count's
/// key, the scan's tree, the tab's filter, and the moment ages count back from.
pub(crate) struct Job {
    pub(crate) key: Key,
    pub(crate) tree: SharedTree,
    pub(crate) filtered: Option<Arc<FilteredTotals>>,
    pub(crate) now: u32,
}

/// A section that counts the drive shown under the tab's filters: what [`show`] needs of it.
pub(crate) trait CountedSection {
    const SECTION: Section;
    type Job: Send + 'static;
    type Counted: Count;

    /// `act` on the section's counts and the key of the count on screen; none before the section is installed.
    fn with_counting<T>(
        act: impl FnOnce(&mut Counting<Self::Job, Self::Counted>, Option<&Key>) -> T,
    ) -> Option<T>;

    /// What the section shows of `drive` at once, before any count.
    fn show_at_once(
        window: &MainWindow,
        drive: &Drive,
        tree: &SharedTree,
        filtered: Option<&Arc<FilteredTotals>>,
    );

    /// The count kept at `at` on screen.
    fn show_count(window: &MainWindow, at: usize);

    /// Nothing kept of the drive's scan: the section says it counts.
    fn uncounted(window: &MainWindow);

    /// The worker's job for `drive`, made of `job`; none when the drive's scan is gone.
    fn job(drive: &Drive, job: Job) -> Option<Self::Job>;
}

/// Section `S` of the drive shown, when it is the section shown: the drive's last count at once when it is of the scan
/// as it is; else a count, the last figures of the same scan staying meanwhile.
pub(crate) fn show<S: CountedSection>(window: &MainWindow) {
    if window.global::<NavApi>().get_section() != S::SECTION {
        return;
    }
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    let Some(tree) = explore::with_scan(&drive.name, |tree, _| tree.clone()) else {
        return;
    };
    let filtered = filters::totals(&drive.name);
    S::show_at_once(window, &drive, &tree, filtered.as_ref());
    let refresh = S::with_counting(|counting, shown| {
        counting.refresh(shown, &drive.name, &tree, filtered.as_ref())
    });
    let wanted = refresh
        .unwrap_or(Refresh::Uncounted)
        .apply(|at| S::show_count(window, at), || S::uncounted(window));
    if !wanted {
        return;
    }
    let job = Job {
        key: Key::new(&drive.name, &tree, filtered.as_ref()),
        tree,
        filtered,
        now: scan_time::now_u32(),
    };
    if let Some(job) = S::job(&drive, job) {
        S::with_counting(|counting, _| counting.want(job));
    }
}

/// What the counted sections show may have changed: the section shown, What changed included
/// (`crate::timeline_changes`, on the Overview and the Timeline), shows it again or counts.
pub(crate) fn refresh_shown(window: &MainWindow) {
    timeline_changes::show(window);
    show::<Overview>(window);
    show::<Timeline>(window);
    show::<Stats>(window);
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use std::cell::Cell;

    use super::{Key, Refresh};
    use crate::test_tree::empty;

    /// A count of a tree a rescan replaced is not of the new one, and does not keep the old one: `Counting::ended` drops
    /// it.
    #[test]
    fn a_count_of_a_replaced_tree_is_dropped() {
        let old = Arc::new(RwLock::new(empty()));
        let key = Key::new("C:", &old, None);
        assert!(key.is_of("C:", &old, None), "a count of the tree as it is");
        let new = Arc::new(RwLock::new(empty()));
        assert!(!key.is_of("C:", &new, None), "not of the rescan's tree");
        drop(old);
        assert!(
            key.tree.upgrade().is_none(),
            "the count does not hold the old tree"
        );
        assert!(!key.is_of_tree(&new));
    }

    /// A count on screen does nothing; a kept count shows, and only a stale one or none wants a count.
    #[test]
    fn a_refresh_shows_what_is_kept_and_counts_only_what_is_not_current() {
        let cases = [
            (Refresh::OnScreen, None, false, false),
            (Refresh::Kept(2), Some(2), false, false),
            (Refresh::KeptStale(3), Some(3), false, true),
            (Refresh::Uncounted, None, true, true),
        ];
        for (refresh, shown, said_uncounted, wanted) in cases {
            let (kept, uncounted) = (Cell::new(None), Cell::new(false));
            let want = refresh.apply(|at| kept.set(Some(at)), || uncounted.set(true));
            assert_eq!(
                (kept.get(), uncounted.get(), want),
                (shown, said_uncounted, wanted),
                "{refresh:?}"
            );
        }
    }
}
