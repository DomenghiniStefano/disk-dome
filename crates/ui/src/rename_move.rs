//! Rename (F2) and Move to… (`docs/screens.md` § 6.5 Rename, Move to…, Conflicts, «Partly done»; § 6.13; § 6.14
//! NameTaken / NameInvalid / NoSpace; rule 3): the commands, the rename field of Explore's table and of the map's popup,
//! the Move to… dialog with its recent destinations, and the conflicts asked one at a time; the jobs themselves run in
//! `crate::file_actions` ([`file_actions::rename`], [`file_actions::move_into`]). Rule 3: nothing is renamed or moved
//! before Enter or «Move»; a system item asks twice (a second dialog for a rename, the include box for a move); nothing
//! is written over: «Replace» sends the existing item to the Recycle Bin. The destination's facts and its conflicts are
//! read on a worker: a network folder may answer slowly.
//!
//! The rules they are checked with, written once and tested here: a new name as Windows checks it and against the names
//! of its folder ([`name_problem`]), where a destination is in the scan ([`folder_at`]), why «Move» cannot go now
//! ([`move_block`]) and what a conflict's answer asks of the engine ([`conflict_of`]).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use diskdome_core::protected::{find, same_name};
use diskdome_core::{NONE, SharedTree, Tree};
use diskdome_platform::file_ops::{Conflict, Existing, NameProblem, check_name};
use diskdome_platform::places::system_places;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::commands::{self, Command};
use crate::context_menu::full_path;
use crate::delete_plan::is_system_item;
use crate::explore_selection::top_level;
use crate::explore_tree::{in_tree, read};
use crate::generated::{
    CheckboxState, ConflictApi, ConflictChoice, ConflictNewer, ExploreApi, ExploreView, MainWindow,
    MoveApi, MoveBlock, MoveDestination, MoveWay, RenameApi, RenameProblem, TableKind,
};
use crate::table_cells::{date_cell, size_text, whole_count_text};
use crate::{
    drives, explore, file_actions, file_list, filters, folder_scan, navigation, scan, settings,
};

/// What is wrong with `typed` as entry `entry`'s new name (§ 6.5): Windows' rules first (`check_name`), then a name its
/// folder already holds, case ignored, the entry's own name in another case being no conflict. With the character
/// Windows refuses, for its words.
pub fn name_problem(tree: &Tree, entry: u32, typed: &str) -> (RenameProblem, Option<char>) {
    if let Err(problem) = check_name(typed) {
        return match problem {
            NameProblem::Empty => (RenameProblem::Empty, None),
            NameProblem::Character(c) => (RenameProblem::Character, Some(c)),
            NameProblem::Reserved => (RenameProblem::Reserved, None),
            NameProblem::TrailingDotOrSpace => (RenameProblem::TrailingDotOrSpace, None),
            NameProblem::TooLong => (RenameProblem::TooLong, None),
        };
    }
    let parent = tree.parent.get(entry as usize).copied().unwrap_or(NONE);
    let taken = parent != NONE
        && parent != entry
        && tree
            .children(parent)
            .iter()
            .any(|&other| other != entry && same_name(tree.name(other), typed));
    let problem = if taken {
        RenameProblem::Taken
    } else {
        RenameProblem::None
    };
    (problem, None)
}

/// `path`'s parts below `root`, compared as Windows compares names; `None` when `path` is neither `root` nor below it.
fn below(root: &Path, path: &Path) -> Option<Vec<String>> {
    let parts = |path: &Path| -> Vec<String> {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let (root, path) = (parts(root), parts(path));
    let within = path.len() >= root.len() && root.iter().zip(&path).all(|(a, b)| same_name(a, b));
    within.then(|| path[root.len()..].to_vec())
}

/// Whether `path` is `folder` or below it, names compared as Windows does.
pub fn inside(path: &Path, folder: &Path) -> bool {
    below(folder, path).is_some()
}

/// The folder of `tree`, a scan of `root`, at `path`: a move into it edits the tree in place (§ 6.5 «Moves and copies
/// too update the model»). `None` when the scan does not hold it (another drive, a folder not scanned).
pub fn folder_at(tree: &Tree, root: &Path, path: &Path) -> Option<u32> {
    find(tree, &below(root, path)?)
}

/// What a destination is, read off the interface's thread (`FileOps::is_folder`, `same_volume`, `free_space`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Destination {
    pub folder: bool,
    /// On the items' volume: the move is a rename and needs no room.
    pub same_volume: bool,
    /// The bytes this user may write there; `None` when Windows cannot say.
    pub free: Option<u64>,
}

/// Whether the item at `path` is already in `folder`.
fn already_in(path: &Path, folder: &Path) -> bool {
    path.parent()
        .is_some_and(|parent| below(folder, parent).is_some_and(|rest| rest.is_empty()))
}

/// The bytes a move of `items` (each item's path and size) into `into` copies: those not already there.
pub fn need(items: &[(PathBuf, u64)], into: &Path) -> u64 {
    items
        .iter()
        .filter(|(path, _)| !already_in(path, into))
        .map(|&(_, bytes)| bytes)
        .sum()
}

/// Why a move of `items` (each item's path and size; the system items not included already left out) into `into`
/// cannot go now (§ 6.5, § 6.14 NoSpace), `destination` being what `into` is (`None` while it is read). `none` when it
/// can.
pub fn move_block(
    items: &[(PathBuf, u64)],
    into: &Path,
    destination: Option<Destination>,
) -> MoveBlock {
    if into.as_os_str().is_empty() {
        return MoveBlock::NoFolder;
    }
    if items.is_empty() {
        return MoveBlock::OnlySystem;
    }
    let Some(destination) = destination else {
        return MoveBlock::Checking;
    };
    if !destination.folder {
        return MoveBlock::NotFolder;
    }
    if items.iter().any(|(path, _)| inside(into, path)) {
        return MoveBlock::IntoItself;
    }
    if items.iter().all(|(path, _)| already_in(path, into)) {
        return MoveBlock::AlreadyThere;
    }
    let short = destination
        .free
        .is_some_and(|free| free < need(items, into));
    if !destination.same_volume && short {
        return MoveBlock::NoSpace;
    }
    MoveBlock::None
}

/// The engine's choice for a conflict answered `choice` (§ 6.5 Conflicts): «Replace» is «Merge» when both items are
/// folders. `None` for «Cancel all».
pub fn conflict_of(choice: ConflictChoice, folders: bool) -> Option<Conflict> {
    match choice {
        ConflictChoice::KeepBoth => Some(Conflict::KeepBoth),
        ConflictChoice::Replace if folders => Some(Conflict::Merge),
        ConflictChoice::Replace => Some(Conflict::Replace),
        ConflictChoice::Skip => Some(Conflict::Skip),
        ConflictChoice::CancelAll => None,
    }
}

/// Where an action acts: the drive shown, its root and the scan Explore shows of it.
#[derive(Clone)]
struct Scan {
    drive: String,
    root: PathBuf,
    tree: SharedTree,
}

impl Scan {
    /// The scan the window shows; none before one is shown.
    fn shown(window: &MainWindow) -> Option<Self> {
        let drive = navigation::shown_drive(window)?;
        let tree = explore::with_scan(&drive.name, |tree, _| tree.clone())?;
        Some(Self {
            drive: drive.name.to_string(),
            root: scan::root_of(&drive),
            tree,
        })
    }

    /// Whether Explore still shows this scan: entries name its slots, never those of a scan that replaced it.
    fn still_shown(&self) -> bool {
        explore::with_scan(&self.drive, |tree, _| Arc::ptr_eq(tree, &self.tree)).unwrap_or(false)
    }

    /// What `file_actions` acts on.
    fn place(&self) -> (String, PathBuf, &SharedTree) {
        (self.drive.clone(), self.root.clone(), &self.tree)
    }

    fn path(&self, entry: u32) -> PathBuf {
        full_path(&self.root, &read(&self.tree), entry)
    }
}

/// A system item's rename waiting for its second answer: the item and its new name.
struct Waiting {
    scan: Scan,
    entry: u32,
    name: String,
}

/// Move to… while its dialog is open: the items it may move (the top ones, not hidden by the filters), the system
/// items among them, the destination typed and what it is, once read.
struct Moving {
    scan: Scan,
    items: Vec<u32>,
    system: Vec<u32>,
    hidden: usize,
    asked: PathBuf,
    destination: Option<Destination>,
    /// The destination's last read: an older answer is dropped.
    ticket: u64,
}

/// The conflicts of a confirmed move, asked one at a time: the items already decided and those left.
struct Resolving {
    scan: Scan,
    folder: PathBuf,
    dest: u32,
    decided: Vec<(u32, Conflict)>,
    conflicts: VecDeque<(u32, Existing)>,
}

#[derive(Default)]
struct State {
    /// The item the map's popup renames.
    renaming: Option<(Scan, u32)>,
    waiting: Option<Waiting>,
    moving: Option<Moving>,
    resolving: Option<Resolving>,
    tickets: u64,
}

thread_local! {
    // One main window per thread (each test its own).
    static STATE: RefCell<State> = RefCell::default();
}

/// Wires Rename and Move to… (after `commands::install`, which clears the handlers, and `file_actions::install`): the
/// commands, the rename fields, the system item's second question, the Move to… dialog and the conflicts.
pub fn install(window: &MainWindow) {
    STATE.set(State::default());
    commands::on(Command::Rename, Box::new(start_rename));
    commands::on(Command::MoveTo, Box::new(open_move));

    let api = window.global::<RenameApi>();
    let weak = window.as_weak();
    api.on_edited(move |row, text| {
        if let Some(window) = weak.upgrade() {
            row_typed(&window, row, &text, false);
        }
    });
    let weak = window.as_weak();
    api.on_committed(move |row, text| {
        if let Some(window) = weak.upgrade() {
            row_typed(&window, row, &text, true);
        }
    });
    let weak = window.as_weak();
    api.on_popup_edited(move |text| {
        if let Some(window) = weak.upgrade() {
            popup_typed(&window, &text, false);
        }
    });
    let weak = window.as_weak();
    api.on_popup_committed(move |text| {
        if let Some(window) = weak.upgrade() {
            popup_typed(&window, &text, true);
        }
    });
    let weak = window.as_weak();
    api.on_system_answered(move |confirm| {
        let waiting = STATE.with_borrow_mut(|state| state.waiting.take());
        if let (true, Some(waiting), Some(window)) = (confirm, waiting, weak.upgrade())
            && waiting.scan.still_shown()
        {
            file_actions::rename(&window, waiting.scan.place(), waiting.entry, waiting.name);
        }
    });

    let api = window.global::<MoveApi>();
    let weak = window.as_weak();
    api.on_path_edited(move |text| {
        if let Some(window) = weak.upgrade() {
            destination_typed(&window, &text);
        }
    });
    let weak = window.as_weak();
    api.on_browse_requested(move || {
        if let Some(window) = weak.upgrade() {
            folder_scan::pick_folder(&window, |window, folder| {
                destination_chosen(window, &folder.display().to_string());
            });
        }
    });
    let weak = window.as_weak();
    api.on_recent_chosen(move |index| {
        if let Some(window) = weak.upgrade() {
            let recent = window.global::<MoveApi>().get_recent();
            if let Some(chosen) = usize::try_from(index)
                .ok()
                .and_then(|at| recent.row_data(at))
            {
                destination_chosen(&window, &chosen.path);
            }
        }
    });
    let weak = window.as_weak();
    api.on_include_toggled(move || {
        if let Some(window) = weak.upgrade() {
            show_moving(&window);
        }
    });
    let weak = window.as_weak();
    api.on_answered(move |confirm| {
        if let Some(window) = weak.upgrade() {
            move_answered(&window, confirm);
        }
    });

    let weak = window.as_weak();
    window.global::<ConflictApi>().on_chosen(move |choice| {
        if let Some(window) = weak.upgrade() {
            conflict_chosen(&window, choice);
        }
    });
}

/// The one item selected in the drive shown, if it can be renamed: not the scan's root, not worked on by a file action.
fn one_item(window: &MainWindow) -> Option<(Scan, u32)> {
    let scan = Scan::shown(window)?;
    let selected = explore::without_pending(&scan.drive, &explore::selection(&scan.drive));
    let [entry] = selected.as_slice() else {
        return None;
    };
    let entry = *entry;
    let fits = {
        let tree = read(&scan.tree);
        entry != tree.root && in_tree(&tree, entry)
    };
    fits.then_some((scan, entry))
}

/// F2 or «Rename» (§ 6.5): the table's field over the item's row when the table shows it, else the map's popup over its
/// rectangle.
fn start_rename(window: &MainWindow) {
    let Some((scan, entry)) = one_item(window) else {
        return;
    };
    let explore_api = window.global::<ExploreApi>();
    let view = explore_api.get_view();
    let row = match explore_api.get_table_kind() {
        TableKind::Tree => explore::row_of(&scan.drive, entry),
        TableKind::List => file_list::row_of(entry),
    };
    let api = window.global::<RenameApi>();
    api.set_problem(RenameProblem::None);
    if let (Some(row), ExploreView::Table | ExploreView::Both) = (row, view) {
        api.set_editing_row(dome_ui::to_int(row));
        return;
    }
    let rect = explore_api.get_map_selected_rects().row_data(0);
    let (Some(rect), ExploreView::Map | ExploreView::Both) = (rect, view) else {
        return;
    };
    let (name, folder) = {
        let tree = read(&scan.tree);
        (tree.name(entry).to_owned(), tree.is_dir(entry))
    };
    // A file's name selected without its extension, as the table's field does.
    let stem = if folder {
        name.len()
    } else {
        dome_ui::table::stem_end(&name)
    };
    api.set_popup_rect(rect);
    api.set_popup_name(name.as_str().into());
    api.set_popup_stem(dome_ui::to_int(stem));
    api.set_popup_asked(api.get_popup_asked().wrapping_add(1));
    STATE.with_borrow_mut(|state| state.renaming = Some((scan, entry)));
}

/// A name typed in the table's field over `row` (`commit`: Enter).
fn row_typed(window: &MainWindow, row: i32, text: &str, commit: bool) {
    let Some(scan) = Scan::shown(window) else {
        return;
    };
    let Ok(row) = usize::try_from(row) else {
        return;
    };
    let entry = match window.global::<ExploreApi>().get_table_kind() {
        TableKind::Tree => explore::entry_at(&scan.drive, row),
        TableKind::List => file_list::entry_at(row),
    };
    if let Some(entry) = entry {
        typed(window, scan, entry, text, commit);
    }
}

/// A name typed in the map's popup (`commit`: Enter); a name taken closes it, a name refused keeps it open.
fn popup_typed(window: &MainWindow, text: &str, commit: bool) {
    let Some((scan, entry)) = STATE.with_borrow(|state| state.renaming.clone()) else {
        return;
    };
    typed(window, scan, entry, text, commit);
    if commit && window.global::<RenameApi>().get_problem() == RenameProblem::None {
        STATE.with_borrow_mut(|state| state.renaming = None);
    }
}

/// `text` typed as `entry`'s new name: what is wrong with it is shown under the field (`RenameApi.problem`, read by
/// the field in the same handler); Enter on a good name renames, a system item after its second question. The same name
/// renames nothing.
fn typed(window: &MainWindow, scan: Scan, entry: u32, text: &str, commit: bool) {
    let (problem, character, same, system) = {
        let tree = read(&scan.tree);
        if !in_tree(&tree, entry) {
            return;
        }
        let (problem, character) = name_problem(&tree, entry, text);
        let places = system_places(&scan.root.display().to_string());
        (
            problem,
            character,
            tree.name(entry) == text,
            is_system_item(&tree, entry, &places),
        )
    };
    let api = window.global::<RenameApi>();
    api.set_problem(problem);
    api.set_character(character.map(String::from).unwrap_or_default().into());
    if !commit || problem != RenameProblem::None || same {
        return;
    }
    if system {
        api.set_system_name(read(&scan.tree).name(entry).into());
        STATE.with_borrow_mut(|state| {
            state.waiting = Some(Waiting {
                scan,
                entry,
                name: text.to_owned(),
            });
        });
        api.set_system_shown(true);
        return;
    }
    file_actions::rename(window, scan.place(), entry, text.to_owned());
}

/// Move to… (Ctrl+Shift+M, § 6.5): the dialog over the selected items, the top ones counted once, the scan's root and
/// those a file action works on left out; nothing while the filters count what they hide (rule 3).
fn open_move(window: &MainWindow) {
    let Some(scan) = Scan::shown(window) else {
        return;
    };
    if filters::counting(&scan.drive) {
        return;
    }
    let selected = explore::without_pending(&scan.drive, &explore::selection(&scan.drive));
    let places = system_places(&scan.root.display().to_string());
    let (items, system, hidden) = {
        let tree = read(&scan.tree);
        let kept: Vec<u32> = selected
            .into_iter()
            .filter(|&entry| entry != tree.root && in_tree(&tree, entry))
            .collect();
        let top = top_level(&tree, &kept);
        let mut hidden = filters::hidden_selected(&scan.drive, &top);
        hidden.sort_unstable();
        let items: Vec<u32> = top
            .into_iter()
            .filter(|entry| hidden.binary_search(entry).is_err())
            .collect();
        let mut system: Vec<u32> = items
            .iter()
            .copied()
            .filter(|&entry| is_system_item(&tree, entry, &places))
            .collect();
        // `chosen` looks them up.
        system.sort_unstable();
        (items, system, hidden.len())
    };
    if items.is_empty() {
        return;
    }
    STATE.with_borrow_mut(|state| {
        state.moving = Some(Moving {
            scan,
            items,
            system,
            hidden,
            asked: PathBuf::new(),
            destination: None,
            ticket: 0,
        });
    });
    let api = window.global::<MoveApi>();
    api.set_path(SharedString::new());
    api.set_include_system(CheckboxState::Unchecked);
    show_recent(window);
    show_moving(window);
    api.set_shown(true);
}

/// The last destinations, newest first, their free space read on a worker.
fn show_recent(window: &MainWindow) {
    let recent = settings::current(window).recent_destinations;
    let paths: Vec<PathBuf> = recent.iter().map(PathBuf::from).collect();
    let listed = move |free: &[Option<u64>]| -> ModelRc<MoveDestination> {
        ModelRc::new(VecModel::from(
            recent
                .iter()
                .enumerate()
                .map(|(at, path)| MoveDestination {
                    path: path.as_str().into(),
                    free_text: free
                        .get(at)
                        .copied()
                        .flatten()
                        .map(|bytes| size_text(bytes as f64))
                        .unwrap_or_default()
                        .into(),
                })
                .collect::<Vec<_>>(),
        ))
    };
    window.global::<MoveApi>().set_recent(listed(&[]));
    let ops = file_actions::ops();
    let weak = window.as_weak();
    folder_scan::on_worker(
        move || {
            paths
                .iter()
                .map(|path| ops.free_space(path))
                .collect::<Vec<_>>()
        },
        move |free| {
            if let Some(window) = weak.upgrade() {
                window.global::<MoveApi>().set_recent(listed(&free));
            }
        },
    );
}

/// The items the dialog moves now: the system ones only once ticked.
fn chosen(moving: &Moving, include_system: bool) -> Vec<u32> {
    moving
        .items
        .iter()
        .copied()
        .filter(|entry| include_system || moving.system.binary_search(entry).is_err())
        .collect()
}

/// The paths and sizes of `entries`, as [`move_block`] weighs them.
fn weighed(scan: &Scan, entries: &[u32]) -> Vec<(PathBuf, u64)> {
    let tree = read(&scan.tree);
    entries
        .iter()
        .map(|&entry| {
            (
                full_path(&scan.root, &tree, entry),
                tree.size.get(entry as usize).copied().unwrap_or(0),
            )
        })
        .collect()
}

/// Shows the dialog as its items, box and destination are now.
fn show_moving(window: &MainWindow) {
    let api = window.global::<MoveApi>();
    let include = api.get_include_system() == CheckboxState::Checked;
    STATE.with_borrow(|state| {
        let Some(moving) = state.moving.as_ref() else {
            return;
        };
        let chosen = chosen(moving, include);
        let listed = if chosen.is_empty() {
            moving.items.clone()
        } else {
            chosen.clone()
        };
        let items = weighed(&moving.scan, &chosen);
        let tree = read(&moving.scan.tree);
        let total: u64 = listed
            .iter()
            .map(|&entry| tree.size.get(entry as usize).copied().unwrap_or(0))
            .sum();
        api.set_count(dome_ui::to_int(listed.len()));
        api.set_count_text(whole_count_text(listed.len() as u64).into());
        api.set_rows(ModelRc::new(VecModel::from(file_actions::rows_of(
            &tree,
            &listed,
            &[],
        ))));
        let more = listed.len().saturating_sub(file_actions::LISTED);
        api.set_more(dome_ui::to_int(more));
        api.set_more_text(whole_count_text(more as u64).into());
        api.set_total_text(size_text(total as f64).into());
        api.set_system(dome_ui::to_int(moving.system.len()));
        api.set_hidden(dome_ui::to_int(moving.hidden));
        let block = move_block(&items, &moving.asked, moving.destination);
        api.set_block(block);
        api.set_way(match moving.destination {
            Some(destination) if destination.same_volume => MoveWay::SameDrive,
            Some(_) => MoveWay::OtherDrive,
            None => MoveWay::Unknown,
        });
        let drive = moving
            .asked
            .components()
            .next()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default();
        api.set_drive_text(drive.into());
        let free = moving.destination.and_then(|destination| destination.free);
        api.set_free_text(
            free.map(|bytes| size_text(bytes as f64))
                .unwrap_or_default()
                .into(),
        );
        api.set_need_text(size_text(need(&items, &moving.asked) as f64).into());
    });
}

/// A destination chosen by «Browse…» or among the recent ones: written in the field, then read.
fn destination_chosen(window: &MainWindow, path: &str) {
    window.global::<MoveApi>().set_path(path.into());
    destination_typed(window, path);
}

/// The destination typed: «Move» waits while a worker reads what it is (a folder, on which volume, its free space).
fn destination_typed(window: &MainWindow, text: &str) {
    let asked = PathBuf::from(text.trim());
    let Some((ticket, first)) = STATE.with_borrow_mut(|state| {
        state.tickets += 1;
        let ticket = state.tickets;
        let moving = state.moving.as_mut()?;
        moving.asked = asked.clone();
        moving.destination = None;
        moving.ticket = ticket;
        let first = moving.items.first().map(|&entry| moving.scan.path(entry))?;
        Some((ticket, first))
    }) else {
        return;
    };
    show_moving(window);
    if asked.as_os_str().is_empty() {
        return;
    }
    let ops = file_actions::ops();
    let weak = window.as_weak();
    folder_scan::on_worker(
        move || Destination {
            folder: ops.is_folder(&asked),
            same_volume: ops.same_volume(&first, &asked),
            free: ops.free_space(&asked),
        },
        move |destination| {
            let current = STATE.with_borrow_mut(|state| {
                let moving = state
                    .moving
                    .as_mut()
                    .filter(|moving| moving.ticket == ticket)?;
                moving.destination = Some(destination);
                Some(())
            });
            if let (Some(()), Some(window)) = (current, weak.upgrade()) {
                show_moving(&window);
            }
        },
    );
}

/// «Move» or «Cancel». «Move» keeps the destination among the recent ones and looks, on a worker, for the items of the
/// same names already there: none, the move starts; else they are asked one at a time.
fn move_answered(window: &MainWindow, confirm: bool) {
    let include = window.global::<MoveApi>().get_include_system() == CheckboxState::Checked;
    let Some(moving) = STATE.with_borrow_mut(|state| state.moving.take()) else {
        return;
    };
    let chosen = chosen(&moving, include);
    let items = weighed(&moving.scan, &chosen);
    let can = move_block(&items, &moving.asked, moving.destination) == MoveBlock::None;
    if !confirm || !can || !moving.scan.still_shown() {
        return;
    }
    let folder = moving.asked;
    let text = folder.display().to_string();
    settings::update(window, |settings| {
        settings::push_recent(
            &mut settings.recent_destinations,
            &text,
            drives::RECENT,
            drives::same_path,
        );
    });
    let dest = folder_at(&read(&moving.scan.tree), &moving.scan.root, &folder).unwrap_or(NONE);
    // An item already in the folder stays out: it has nowhere to go.
    let entries: Vec<(u32, PathBuf)> = chosen
        .into_iter()
        .zip(items)
        .filter(|(_, (path, _))| !already_in(path, &folder))
        .map(|(entry, (path, _))| (entry, path))
        .collect();
    let ops = file_actions::ops();
    let scan = moving.scan;
    let weak = window.as_weak();
    let into = folder.clone();
    folder_scan::on_worker(
        move || {
            entries
                .into_iter()
                .map(|(entry, path)| (entry, ops.existing(&path, &into)))
                .collect::<Vec<_>>()
        },
        move |found| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if !scan.still_shown() {
                return;
            }
            let mut decided = Vec::new();
            let mut conflicts = VecDeque::new();
            for (entry, existing) in found {
                match existing {
                    // A free place now is kept both if something takes it meanwhile: nothing is written over.
                    None => decided.push((entry, Conflict::KeepBoth)),
                    Some(existing) => conflicts.push_back((entry, existing)),
                }
            }
            STATE.with_borrow_mut(|state| {
                state.resolving = Some(Resolving {
                    scan,
                    folder,
                    dest,
                    decided,
                    conflicts,
                });
            });
            window
                .global::<ConflictApi>()
                .set_same_for_others(CheckboxState::Unchecked);
            next_conflict(&window);
        },
    );
}

/// Shows the next conflict, or, with none left, closes the dialog and starts the move.
fn next_conflict(window: &MainWindow) {
    let api = window.global::<ConflictApi>();
    let shown = STATE.with_borrow(|state| {
        let resolving = state.resolving.as_ref()?;
        let (entry, existing) = resolving.conflicts.front()?;
        let tree = read(&resolving.scan.tree);
        let folder = tree.is_dir(*entry);
        let mtime = tree.mtime.get(*entry as usize).copied().unwrap_or(0);
        let theirs = u32::try_from(existing.modified).unwrap_or(0);
        api.set_name(tree.name(*entry).into());
        api.set_folders(folder && existing.folder);
        api.set_moving_size_text(if folder {
            SharedString::new()
        } else {
            size_text(tree.size.get(*entry as usize).copied().unwrap_or(0) as f64).into()
        });
        api.set_moving_modified_text(date_cell(mtime).text);
        api.set_existing_size_text(if existing.folder {
            SharedString::new()
        } else {
            size_text(existing.size as f64).into()
        });
        api.set_existing_modified_text(date_cell(theirs).text);
        api.set_newer(match mtime.cmp(&theirs) {
            std::cmp::Ordering::Greater => ConflictNewer::Moving,
            std::cmp::Ordering::Less => ConflictNewer::Existing,
            std::cmp::Ordering::Equal => ConflictNewer::None,
        });
        api.set_others(dome_ui::to_int(resolving.conflicts.len() - 1));
        Some(())
    });
    if shown.is_some() {
        api.set_shown(true);
        return;
    }
    api.set_shown(false);
    let Some(resolving) = STATE.with_borrow_mut(|state| state.resolving.take()) else {
        return;
    };
    if !resolving.decided.is_empty() && resolving.scan.still_shown() {
        file_actions::move_into(
            window,
            resolving.scan.place(),
            &resolving.folder,
            resolving.dest,
            resolving.decided,
        );
    }
}

/// A conflict's answer, for the others too when the box is ticked: «Skip» leaves the item where it is, «Cancel all»
/// moves nothing.
fn conflict_chosen(window: &MainWindow, choice: ConflictChoice) {
    let api = window.global::<ConflictApi>();
    let for_all = api.get_same_for_others() == CheckboxState::Checked;
    let cancelled = STATE.with_borrow_mut(|state| {
        let resolving = state.resolving.as_mut()?;
        let count = if for_all {
            resolving.conflicts.len()
        } else {
            1
        };
        let tree = read(&resolving.scan.tree);
        for _ in 0..count {
            let Some((entry, existing)) = resolving.conflicts.pop_front() else {
                break;
            };
            let folders = tree.is_dir(entry) && existing.folder;
            let Some(conflict) = conflict_of(choice, folders) else {
                return Some(true);
            };
            if conflict != Conflict::Skip {
                resolving.decided.push((entry, conflict));
            }
        }
        Some(false)
    });
    if cancelled == Some(true) {
        STATE.with_borrow_mut(|state| state.resolving = None);
        api.set_shown(false);
        return;
    }
    next_conflict(window);
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use diskdome_platform::file_ops::Conflict;

    use super::{Destination, conflict_of, folder_at, move_block, name_problem, need};
    use crate::generated::{ConflictChoice, MoveBlock, RenameProblem};
    use crate::test_tree::{add, empty};

    /// The drive's root as the scans name it, and paths below it joined as the app joins them.
    const ROOT: &str = "C:\\";

    fn at(parts: &[&str]) -> PathBuf {
        parts
            .iter()
            .fold(PathBuf::from(ROOT), |path, part| path.join(part))
    }

    /// § 6.5: Windows' rules, a name its folder holds in any case, and the entry's own name in another case.
    #[test]
    fn a_new_name_is_checked_as_windows_does_and_against_its_folder() {
        let mut tree = empty();
        let root = add(&mut tree, ROOT, 0, 0, true);
        let report = add(&mut tree, "Report.pdf", root, 10, false);
        add(&mut tree, "notes.txt", root, 10, false);
        tree.finish(root);
        let cases: [(&str, RenameProblem, Option<char>); 7] = [
            ("Budget.pdf", RenameProblem::None, None),
            ("report.PDF", RenameProblem::None, None),
            ("NOTES.txt", RenameProblem::Taken, None),
            ("a:b", RenameProblem::Character, Some(':')),
            ("COM1.txt", RenameProblem::Reserved, None),
            ("draft.", RenameProblem::TrailingDotOrSpace, None),
            ("", RenameProblem::Empty, None),
        ];
        for (typed, problem, character) in cases {
            assert_eq!(
                name_problem(&tree, report, typed),
                (problem, character),
                "{typed:?}"
            );
        }
    }

    /// A destination inside the scan is found by its names in any case; one outside it is not.
    #[test]
    fn a_destination_in_the_scan_is_found_by_its_names() {
        let mut tree = empty();
        let root = add(&mut tree, ROOT, 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let archive = add(&mut tree, "Archive", users, 0, true);
        tree.finish(root);
        let root_path = Path::new(ROOT);
        assert_eq!(
            folder_at(&tree, root_path, &at(&["users", "ARCHIVE"])),
            Some(archive)
        );
        assert_eq!(folder_at(&tree, root_path, root_path), Some(root));
        assert_eq!(folder_at(&tree, root_path, Path::new("D:\\Archive")), None);
        assert_eq!(
            folder_at(&tree, root_path, &at(&["Users", "Missing"])),
            None
        );
    }

    /// § 6.5, § 6.14: no destination, a folder being read or missing, into itself, already there, and the room another
    /// drive needs (the same drive needs none).
    #[test]
    fn move_waits_for_a_folder_that_can_take_the_items() {
        let items = vec![
            (at(&["Videos", "film.mkv"]), 50),
            (at(&["Videos", "Clips"]), 30),
        ];
        let other = |free| {
            Some(Destination {
                folder: true,
                same_volume: false,
                free: Some(free),
            })
        };
        let same = Some(Destination {
            folder: true,
            same_volume: true,
            free: Some(0),
        });
        let archive = Path::new("D:\\Archive");
        assert_eq!(move_block(&items, Path::new(""), same), MoveBlock::NoFolder);
        assert_eq!(move_block(&[], archive, same), MoveBlock::OnlySystem);
        assert_eq!(move_block(&items, archive, None), MoveBlock::Checking);
        let missing = Some(Destination {
            folder: false,
            same_volume: false,
            free: None,
        });
        assert_eq!(move_block(&items, archive, missing), MoveBlock::NotFolder);
        assert_eq!(
            move_block(&items, &at(&["Videos", "clips", "2024"]), same),
            MoveBlock::IntoItself
        );
        assert_eq!(
            move_block(&items, &at(&["videos"]), same),
            MoveBlock::AlreadyThere
        );
        assert_eq!(move_block(&items, archive, other(79)), MoveBlock::NoSpace);
        assert_eq!(move_block(&items, archive, other(80)), MoveBlock::None);
        assert_eq!(move_block(&items, &at(&["Archive"]), same), MoveBlock::None);
        assert_eq!(need(&items, archive), 80);
    }

    /// § 6.5 Conflicts: «Replace» is «Merge» for two folders; «Cancel all» asks for nothing.
    #[test]
    fn a_conflicts_answer_is_the_engines_choice() {
        assert_eq!(
            conflict_of(ConflictChoice::KeepBoth, true),
            Some(Conflict::KeepBoth)
        );
        assert_eq!(
            conflict_of(ConflictChoice::Replace, false),
            Some(Conflict::Replace)
        );
        assert_eq!(
            conflict_of(ConflictChoice::Replace, true),
            Some(Conflict::Merge)
        );
        assert_eq!(
            conflict_of(ConflictChoice::Skip, false),
            Some(Conflict::Skip)
        );
        assert_eq!(conflict_of(ConflictChoice::CancelAll, false), None);
    }
}
