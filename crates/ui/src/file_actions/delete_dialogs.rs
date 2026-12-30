//! The delete confirmations (`docs/screens.md` § 6.4, rule 3): the first one over what `crate::delete_plan` sorts out
//! (`ui/screens/delete-dialog.slint`), the system items asked a second time (`delete-system-dialog.slint`), and the
//! items too large for the Recycle Bin asked again as a permanent delete; nothing is touched before the answer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use diskdome_core::protected::{SystemPlaces, is_locked};
use diskdome_core::{SharedTree, Tree};
use slint::ComponentHandle;

use super::{STATE, is_shown, ops, start};
use crate::context_menu;
use crate::delete_plan::{Include, Plan, special};
use crate::explore_selection::top_level;
use crate::explore_tree::{in_tree, read};
use crate::file_queue::{Act, To};
use crate::generated::{
    CheckboxState, DeleteApi, DeleteBlock, DeleteKind, DeleteRow, DeleteSpecial, ListedItems,
    MainWindow,
};
use crate::table_cells::{size_text, whole_count_text};
use crate::{explore, filters, model, navigation, scan, to_int};

/// A dialog lists this many items, then «and 12 more» (§ 6.4 point 1, § 6.5 Move to…).
pub(crate) const LISTED: usize = 5;

/// The confirmation open now, and its boxes.
pub(super) struct Asking {
    drive: String,
    root: PathBuf,
    tree: SharedTree,
    places: SystemPlaces,
    plan: Plan,
    include: Include,
}

/// An action confirmed once, waiting for the system items' second answer (§ 6.4 point 3).
pub(super) struct Confirmed {
    act: Act,
    drive: String,
    root: PathBuf,
    tree: SharedTree,
    entries: Vec<u32>,
}

/// The items too large for the Recycle Bin, asked again as a permanent delete once the first confirmation has closed
/// (§ 6.4 point 1).
pub(super) struct TooLarge {
    drive: String,
    root: PathBuf,
    tree: SharedTree,
    entries: Vec<u32>,
}

/// Opens the Recycle Bin's confirmation for `entries` of `drive`'s scan (§ 6.4 point 1); nothing is touched before the
/// answer.
pub fn recycle(window: &MainWindow, drive: &str, entries: Vec<u32>) {
    ask(window, drive, entries, DeleteKind::Recycle);
}

/// Opens the permanent delete's confirmation for `entries` of `drive`'s scan (§ 6.4 point 2), «Cancel» its default.
pub fn delete_permanently(window: &MainWindow, drive: &str, entries: Vec<u32>) {
    ask(window, drive, entries, DeleteKind::Permanent);
}

/// The drive shown and its selected entries; none before a scan is shown.
pub(super) fn selected(window: &MainWindow) -> Option<(String, Vec<u32>)> {
    let drive = navigation::shown_drive(window)?.name.to_string();
    let entries = explore::selection(&drive);
    Some((drive, entries))
}

/// Opens the first confirmation of `kind` for `entries` of the scan `drive`'s Explore shows.
fn ask(window: &MainWindow, drive: &str, entries: Vec<u32>, kind: DeleteKind) {
    let Some(row) = navigation::drive_row(window, drive) else {
        return;
    };
    let Some(tree) = explore::with_scan(drive, |tree, _| tree.clone()) else {
        return;
    };
    ask_on(window, drive, scan::root_of(&row), tree, entries, kind);
}

/// Opens the first confirmation of `kind` for `entries` of `tree`, `drive`'s scan below `root`: nested ones counted
/// once, the root and the items a file action already works on left out, the folders it works inside listed as
/// waiting. Rule 3: never while the filters count what they hide, nor on a scan no longer shown.
fn ask_on(
    window: &MainWindow,
    drive: &str,
    root: PathBuf,
    tree: SharedTree,
    entries: Vec<u32>,
    kind: DeleteKind,
) {
    if filters::counting(drive) || !is_shown(drive, &Arc::downgrade(&tree)) {
        return;
    }
    let entries = explore::without_pending(drive, &entries);
    let places = diskdome_platform::places::system_places(&root.display().to_string());
    let plan = {
        let shown = read(&tree);
        let kept: Vec<u32> = entries
            .into_iter()
            .filter(|&entry| entry != shown.root && in_tree(&shown, entry))
            .collect();
        let items = top_level(&shown, &kept);
        let mut hidden = filters::hidden_selected(drive, &items);
        hidden.sort_unstable();
        let busy = explore::pending_below(drive, &items);
        let fits = recycle_bin_fits(kind, &root, &shown, &items);
        Plan::new(kind, &shown, &items, &places, &hidden, &busy, fits)
    };
    if plan.items.is_empty() {
        return;
    }
    STATE.with_borrow_mut(|state| {
        state.asking = Some(Asking {
            drive: drive.to_owned(),
            root,
            tree,
            places,
            plan,
            include: Include::default(),
        });
    });
    let api = window.global::<DeleteApi>();
    api.set_include_system(CheckboxState::Unchecked);
    api.set_include_hidden(CheckboxState::Unchecked);
    show_asking(window);
    api.set_shown(true);
}

/// Whether the Recycle Bin takes an entry of `tree` (§ 6.4 point 1): its limit read once for the drive of `items`, then
/// each entry's size compared with it. Every entry fits a permanent delete.
fn recycle_bin_fits<'a>(
    kind: DeleteKind,
    root: &Path,
    tree: &'a Tree,
    items: &[u32],
) -> impl Fn(u32) -> bool + use<'a> {
    let limit = match (kind, items.first()) {
        (DeleteKind::Recycle, Some(&first)) => {
            ops().recycle_bin_limit(&context_menu::full_path(root, tree, first))
        }
        (DeleteKind::Recycle | DeleteKind::Permanent, _) => Some(u64::MAX),
    };
    move |entry| {
        let bytes = tree.size.get(entry as usize).copied().unwrap_or(0);
        limit.is_some_and(|max| bytes <= max)
    }
}

/// What the first confirmation shows for its items and boxes now.
struct AskView {
    count: usize,
    rows: Vec<DeleteRow>,
    more: usize,
    total: u64,
    block: DeleteBlock,
    others: bool,
    asks_twice: bool,
    system: usize,
    hidden: usize,
    hidden_name: String,
    hidden_size: u64,
    busy: usize,
    too_large: Vec<u32>,
    special: Option<(DeleteSpecial, String)>,
}

/// The confirmation's content: the items the action takes, or with none those the boxes decide on, or with none of
/// those every item; and what it leaves out.
fn view_of(asking: &Asking) -> AskView {
    let tree = read(&asking.tree);
    let plan = &asking.plan;
    let chosen = plan.chosen(asking.include);
    let hidden = plan.hidden();
    let listed = if chosen.is_empty() {
        let waiting: Vec<u32> = plan
            .items
            .iter()
            .filter(|item| !item.too_large && !item.busy)
            .map(|item| item.entry)
            .collect();
        if waiting.is_empty() {
            plan.items.iter().map(|item| item.entry).collect()
        } else {
            waiting
        }
    } else {
        chosen.clone()
    };
    let size = |entry: u32| tree.size.get(entry as usize).copied().unwrap_or(0);
    AskView {
        count: listed.len(),
        rows: rows_of(&tree, &listed, &hidden),
        more: listed.len().saturating_sub(LISTED),
        total: listed.iter().map(|&entry| size(entry)).sum(),
        block: plan.block(asking.include),
        others: !chosen.is_empty() && chosen.len() < plan.items.len(),
        asks_twice: plan.asks_twice(asking.include),
        system: plan.system().len(),
        hidden: hidden.len(),
        hidden_name: hidden
            .first()
            .map(|&entry| tree.name(entry).to_owned())
            .unwrap_or_default(),
        hidden_size: hidden.first().map_or(0, |&entry| size(entry)),
        busy: plan.busy().len(),
        too_large: plan.too_large(),
        special: special(&tree, &listed).map(|(kind, entry)| (kind, tree.name(entry).to_owned())),
    }
}

/// The first [`LISTED`] of `entries` as a dialog lists them, those in `hidden` with their badge (Move to… lists its
/// items with it too).
pub(crate) fn rows_of(tree: &Tree, entries: &[u32], hidden: &[u32]) -> Vec<DeleteRow> {
    let mut hidden = hidden.to_vec();
    hidden.sort_unstable();
    entries
        .iter()
        .take(LISTED)
        .map(|&entry| DeleteRow {
            name: tree.name(entry).into(),
            size_text: size_text(tree.size.get(entry as usize).copied().unwrap_or(0) as f64).into(),
            folder: tree.is_dir(entry),
            hidden: hidden.binary_search(&entry).is_ok(),
        })
        .collect()
}

/// What a dialog lists of `count` items: `rows` (the first [`LISTED`]), how many more, and their size together.
pub(crate) fn listed_items(
    count: usize,
    rows: Vec<DeleteRow>,
    more: usize,
    total: u64,
) -> ListedItems {
    ListedItems {
        count: to_int(count),
        count_text: whole_count_text(count as u64).into(),
        rows: model(rows),
        more: to_int(more),
        more_text: whole_count_text(more as u64).into(),
        total_text: size_text(total as f64).into(),
    }
}

/// Shows the open confirmation as its items and boxes are now.
fn show_asking(window: &MainWindow) {
    let Some((view, kind, names)) = STATE.with_borrow(|state| {
        state.asking.as_ref().map(|asking| {
            let view = view_of(asking);
            let tree = read(&asking.tree);
            let names = filters::listed_in(
                window,
                view.too_large
                    .iter()
                    .map(|&entry| tree.name(entry).to_owned()),
            );
            (view, asking.plan.kind, names)
        })
    }) else {
        return;
    };
    let api = window.global::<DeleteApi>();
    api.set_kind(kind);
    api.set_items(listed_items(view.count, view.rows, view.more, view.total));
    api.set_block(view.block);
    api.set_others(view.others);
    api.set_asks_twice(view.asks_twice);
    api.set_system(to_int(view.system));
    api.set_hidden(to_int(view.hidden));
    api.set_hidden_name(view.hidden_name.into());
    api.set_hidden_size_text(size_text(view.hidden_size as f64).into());
    api.set_busy(to_int(view.busy));
    api.set_too_large(to_int(view.too_large.len()));
    api.set_too_large_names(names.into());
    let (special, name) = view.special.unwrap_or((DeleteSpecial::None, String::new()));
    api.set_special(special);
    api.set_special_name(name.into());
}

/// A box was ticked or unticked: the items are counted again.
pub(super) fn ticked(window: &MainWindow) {
    let api = window.global::<DeleteApi>();
    let include = Include {
        system: api.get_include_system() == CheckboxState::Checked,
        hidden: api.get_include_hidden() == CheckboxState::Checked,
    };
    STATE.with_borrow_mut(|state| {
        if let Some(asking) = state.asking.as_mut() {
            asking.include = include;
        }
    });
    show_asking(window);
}

/// What a confirmation of `kind` starts.
fn act_of(kind: DeleteKind) -> Act {
    match kind {
        DeleteKind::Recycle => Act::Recycle,
        DeleteKind::Permanent => Act::Delete,
    }
}

/// The first confirmation's answer: the chosen items go, or the system items are asked about first.
pub(super) fn answered(window: &MainWindow, confirm: bool) {
    let Some(asking) = STATE.with_borrow_mut(|state| state.asking.take()) else {
        return;
    };
    let chosen = asking.plan.chosen(asking.include);
    if !confirm || chosen.is_empty() {
        return;
    }
    let act = act_of(asking.plan.kind);
    if asking.plan.asks_twice(asking.include) {
        let mut sorted = chosen.clone();
        sorted.sort_unstable();
        let system: Vec<u32> = asking
            .plan
            .system()
            .into_iter()
            .filter(|entry| sorted.binary_search(entry).is_ok())
            .collect();
        show_system(window, &asking.tree, &asking.places, &system);
        STATE.with_borrow_mut(|state| {
            state.confirmed = Some(Confirmed {
                act,
                drive: asking.drive,
                root: asking.root,
                tree: asking.tree,
                entries: chosen,
            });
        });
        window.global::<DeleteApi>().set_system_shown(true);
        return;
    }
    start(
        window,
        act,
        asking.drive,
        asking.root,
        &asking.tree,
        here(chosen),
    );
}

/// The second dialog's list: the system items alone, and whether one is a page file at the drive's root (locked while
/// Windows runs, shrunk in its own settings, § 6.4 point 3).
fn show_system(window: &MainWindow, tree: &SharedTree, places: &SystemPlaces, system: &[u32]) {
    let tree = read(tree);
    let api = window.global::<DeleteApi>();
    api.set_system_count(to_int(system.len()));
    api.set_system_count_text(whole_count_text(system.len() as u64).into());
    api.set_system_rows(model(rows_of(&tree, system, &[])));
    let more = system.len().saturating_sub(LISTED);
    api.set_system_more(to_int(more));
    api.set_system_more_text(whole_count_text(more as u64).into());
    api.set_locked_files(system.iter().any(|&entry| is_locked(&tree, entry, places)));
}

/// The second dialog's answer: only «Delete system files» starts the action.
pub(super) fn system_answered(window: &MainWindow, confirm: bool) {
    let Some(confirmed) = STATE.with_borrow_mut(|state| state.confirmed.take()) else {
        return;
    };
    if confirm {
        start(
            window,
            confirmed.act,
            confirmed.drive,
            confirmed.root,
            &confirmed.tree,
            here(confirmed.entries),
        );
    }
}

/// The InfoBar's «Delete these permanently…»: the dialog closes, and once it has closed ([`closed`]) opens again as the
/// permanent delete of the items too large for the Recycle Bin, read on the scan it asked about, «Cancel» its default.
pub(super) fn too_large_requested(window: &MainWindow) {
    let Some(asking) = STATE.with_borrow_mut(|state| state.asking.take()) else {
        return;
    };
    let entries = asking.plan.too_large();
    STATE.with_borrow_mut(|state| {
        state.too_large = Some(TooLarge {
            drive: asking.drive,
            root: asking.root,
            tree: asking.tree,
            entries,
        });
    });
    window.global::<DeleteApi>().set_shown(false);
}

/// The first confirmation has closed. Opened again at once, before the dialog saw it close, it would keep the buttons
/// and the focus of the first one: the permanent delete «Delete these permanently…» asked for opens only now.
pub(super) fn closed(window: &MainWindow) {
    let Some(too_large) = STATE.with_borrow_mut(|state| state.too_large.take()) else {
        return;
    };
    ask_on(
        window,
        &too_large.drive,
        too_large.root,
        too_large.tree,
        too_large.entries,
        DeleteKind::Permanent,
    );
}

/// `entries` staying where they are, as the Recycle Bin and a permanent delete take them.
fn here(entries: Vec<u32>) -> Vec<(u32, To)> {
    entries.into_iter().map(|entry| (entry, To::Here)).collect()
}
