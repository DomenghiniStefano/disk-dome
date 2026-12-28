//! The counts of a section that counts the drive shown off the interface's thread (the Overview, `crate::overview`; the
//! Timeline, `crate::timeline`): one count at a time on a worker (`filters::Slot`), the latest wanted waiting; a poll
//! every `scan::POLL` while one runs, which hears its end; each drive's last count kept, and a count of a scan replaced
//! or closed meanwhile dropped. Each count carries its `Key`: what it was made of, held weakly, so a count kept never
//! keeps a closed or replaced scan in memory. What a count holds and how it is shown are the section's.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, RwLock, Weak as WeakArc};
use std::thread::JoinHandle;

use diskdome_core::{FilteredTotals, SharedTree, Tree};
use slint::{SharedString, Timer, TimerMode, Weak};

use crate::explore_tree::read;
use crate::filters::{self, Slot};
use crate::generated::MainWindow;
use crate::scan::POLL;
use crate::{explore, navigation};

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

    /// `drive`'s tab closed or its scan replaced: its count goes.
    pub(crate) fn forget(&mut self, drive: &str) {
        self.counts.retain(|counted| counted.key().drive != drive);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use super::Key;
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
}
