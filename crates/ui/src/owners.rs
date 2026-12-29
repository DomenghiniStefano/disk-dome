//! The owners of a drive's files by name (`docs/screens.md` § 6.6 «Owner», `owner:`): the scan keeps each owner's SID
//! (`Tree::owner_sid`), and Windows names it (`diskdome_platform::accounts::name_of`), which can wait seconds on a
//! domain controller out of reach: the names are looked up on a worker, once per scan, and kept per owner. Until they
//! come, and for an account Windows no longer knows, an owner is said by its SID («S-1-5-21-…»), which `owner:` also
//! takes. A walk keeps no owner: its drive has none.
//!
//! `owner:` names become the drive's owner numbers (`Filter::owners`) through [`ids`]; when the names come, the drive's
//! filters are counted again ([`crate::filters::refilter`]).

use std::cell::{Cell, RefCell};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{RwLock, Weak};
use std::thread::JoinHandle;

use diskdome_core::{OwnerId, Tree};
use slint::{SharedString, Timer, TimerMode};

use crate::explore;
use crate::explore_tree::read;
use crate::file_list::POLL;
use crate::generated::MainWindow;

/// An owner number no drive gives: an `owner:` name the drive does not have filters every file out, never none.
pub const NO_OWNER: OwnerId = OwnerId::MAX;

/// What a SID's text starts with.
const SID_PREFIX: &str = "S-";
/// Between the parts of a SID's text.
const SID_DASH: char = '-';
/// Where a SID's sub-authorities start, after its revision, count and 6-byte authority.
const SID_HEAD: usize = 8;
const SID_AUTHORITY: std::ops::Range<usize> = 2..8;

/// One owner: the name `owner:` writes and the list shows, and the full one (`DOMAIN\name`), its SID's text until
/// Windows names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub short: String,
    pub full: String,
    pub sid: String,
}

impl Owner {
    /// Whether `name` (as `owner:` writes it) is this owner: its name, its full name or its SID, case ignored.
    pub fn is(&self, name: &str) -> bool {
        [&self.short, &self.full, &self.sid]
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
    }
}

/// A drive's owners, numbered as its tree numbers them.
struct Drive {
    drive: SharedString,
    tree: Weak<RwLock<Tree>>,
    owners: Vec<Owner>,
}

struct Owners {
    drives: Vec<Drive>,
    sender: Sender<(SharedString, Weak<RwLock<Tree>>, Vec<Owner>)>,
    receiver: Receiver<(SharedString, Weak<RwLock<Tree>>, Vec<Owner>)>,
    workers: Vec<JoinHandle<()>>,
    window: slint::Weak<MainWindow>,
}

/// Who names an owner's SID: Windows' lookup in the app.
pub type NameOf = fn(&[u8]) -> Option<diskdome_platform::accounts::AccountName>;

thread_local! {
    // shortcut: one table per thread, the main window's, as the filters' (`crate::filters`).
    static OWNERS: RefCell<Option<Owners>> = const { RefCell::new(None) };
    static TIMER: Timer = Timer::default();
    static NAME_OF: Cell<NameOf> = const { Cell::new(diskdome_platform::accounts::name_of) };
}

/// Names the owners with `name_of` instead of Windows' lookup: a test's fake, which decides when the names come.
pub fn use_name_of(name_of: NameOf) {
    NAME_OF.set(name_of);
}

fn with<T>(act: impl FnOnce(&mut Owners) -> T) -> Option<T> {
    OWNERS.with_borrow_mut(|owners| owners.as_mut().map(act))
}

/// A SID's bytes as Windows writes them («S-1-5-21-…»); empty for bytes that are not one.
pub fn sid_text(sid: &[u8]) -> String {
    let (Some(&revision), Some(authority)) = (sid.first(), sid.get(SID_AUTHORITY)) else {
        return String::new();
    };
    let authority = authority
        .iter()
        .fold(0u64, |value, &byte| (value << u8::BITS) | u64::from(byte));
    let mut text = format!("{SID_PREFIX}{revision}{SID_DASH}{authority}");
    for part in sid.get(SID_HEAD..).unwrap_or_default().as_chunks::<4>().0 {
        text.push(SID_DASH);
        text.push_str(&u32::from_le_bytes(*part).to_string());
    }
    text
}

/// The SIDs of `tree`'s owners, in their numbers' order.
fn sids(tree: &Tree) -> Vec<Vec<u8>> {
    (0..=NO_OWNER - 1)
        .map_while(|owner| tree.owner_sid(owner).map(<[u8]>::to_vec))
        .collect()
}

/// The owners of `sids`, named by `name_of` (Windows' lookup in the app); an owner it cannot name keeps its SID.
pub fn named(
    sids: &[Vec<u8>],
    name_of: impl Fn(&[u8]) -> Option<diskdome_platform::accounts::AccountName>,
) -> Vec<Owner> {
    sids.iter()
        .map(|sid| {
            let text = sid_text(sid);
            match name_of(sid) {
                Some(name) => Owner {
                    short: name.short,
                    full: name.full,
                    sid: text,
                },
                None => Owner {
                    short: text.clone(),
                    full: text.clone(),
                    sid: text,
                },
            }
        })
        .collect()
}

/// `drive`'s owners as known now: by SID until Windows names them; none for a walk, or before Explore shows it.
pub fn of(drive: &str) -> Vec<Owner> {
    let tree = explore::with_scan(drive, |tree, _| std::sync::Arc::downgrade(tree));
    let known = with(|owners| {
        owners
            .drives
            .iter()
            .find(|kept| {
                kept.drive == drive && tree.as_ref().is_some_and(|tree| kept.tree.ptr_eq(tree))
            })
            .map(|kept| kept.owners.clone())
    })
    .flatten();
    known.unwrap_or_else(|| {
        explore::with_scan(drive, |tree, _| named(&sids(&read(tree)), |_| None)).unwrap_or_default()
    })
}

/// The owner numbers of `names` on `drive`: each name its owners, [`NO_OWNER`] for one the drive does not have; none for
/// no name.
pub fn ids(drive: &str, names: &[String]) -> Vec<OwnerId> {
    if names.is_empty() {
        return Vec::new();
    }
    let owners = of(drive);
    let mut ids: Vec<OwnerId> = names
        .iter()
        .flat_map(|name| {
            owners
                .iter()
                .enumerate()
                .filter(|(_, owner)| owner.is(name))
                .filter_map(|(at, _)| OwnerId::try_from(at).ok())
        })
        .collect();
    if ids.is_empty() {
        ids.push(NO_OWNER);
    }
    ids
}

/// Explore shows a new tree of `drive`: its owners are named on a worker, unless they already are.
pub fn request(drive: &str) {
    let Some((tree, sids)) = explore::with_scan(drive, |tree, _| {
        (std::sync::Arc::downgrade(tree), sids(&read(tree)))
    }) else {
        return;
    };
    if sids.is_empty() {
        return;
    }
    let drive = SharedString::from(drive);
    let started = with(|owners| {
        if owners
            .drives
            .iter()
            .any(|kept| kept.drive == drive && kept.tree.ptr_eq(&tree))
        {
            return false;
        }
        let sender = owners.sender.clone();
        let name_of = NAME_OF.get();
        // Windows' lookup can wait on the network: never on the interface's thread.
        owners.workers.push(std::thread::spawn(move || {
            let owners = named(&sids, name_of);
            if sender.send((drive, tree, owners)).is_err() {
                eprintln!("owners: named for a window that has closed");
            }
        }));
        true
    })
    .unwrap_or(false);
    if started {
        TIMER.with(|timer| {
            if !timer.running() {
                timer.start(TimerMode::Repeated, POLL, poll);
            }
        });
    }
}

/// The names that came: kept, the drive's filters counted again with them, and Statistics' owners named.
fn poll() {
    let Some((window, done, idle)) = with(|owners| {
        owners.workers.retain(|worker| !worker.is_finished());
        let done: Vec<_> = owners.receiver.try_iter().collect();
        for (drive, tree, found) in &done {
            owners.drives.retain(|kept| kept.drive != *drive);
            owners.drives.push(Drive {
                drive: drive.clone(),
                tree: tree.clone(),
                owners: found.clone(),
            });
        }
        (owners.window.clone(), done, owners.workers.is_empty())
    }) else {
        return;
    };
    if idle {
        TIMER.with(Timer::stop);
    }
    let Some(window) = window.upgrade() else {
        return;
    };
    let came = !done.is_empty();
    for (drive, _, _) in done {
        crate::filters::refilter(&window, &drive);
    }
    if came {
        crate::statistics::owners_named(&window);
    }
}

/// Starts the table for `window`.
pub fn install(window: &MainWindow) {
    let (sender, receiver) = channel();
    OWNERS.set(Some(Owners {
        drives: Vec::new(),
        sender,
        receiver,
        workers: Vec::new(),
        window: slint::ComponentHandle::as_weak(window),
    }));
}

#[cfg(test)]
mod tests {
    use diskdome_platform::accounts::AccountName;

    use super::{Owner, named, sid_text};

    /// LocalSystem, S-1-5-18: revision 1, one sub-authority, authority 5.
    const SYSTEM: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];

    /// A SID is written as Windows writes it.
    #[test]
    fn a_sid_is_written_as_windows_does() {
        assert_eq!(sid_text(&SYSTEM), "S-1-5-18");
        assert_eq!(sid_text(&[]), "");
    }

    /// An owner Windows names takes its names; one it cannot keeps its SID; `owner:` finds either, case ignored.
    #[test]
    fn an_owner_is_named_or_keeps_its_sid() {
        let sids = vec![SYSTEM.to_vec(), vec![1, 1, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0]];
        let owners = named(&sids, |sid| {
            (sid == SYSTEM).then(|| AccountName {
                short: "SYSTEM".to_owned(),
                full: r"NT AUTHORITY\SYSTEM".to_owned(),
            })
        });
        assert_eq!(owners[0].short, "SYSTEM");
        assert!(owners[0].is("system") && owners[0].is(r"nt authority\system"));
        assert!(owners[0].is("S-1-5-18"));
        assert_eq!(
            owners[1],
            Owner {
                short: "S-1-5-32".to_owned(),
                full: "S-1-5-32".to_owned(),
                sid: "S-1-5-32".to_owned(),
            }
        );
    }
}
