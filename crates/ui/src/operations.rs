//! The answers DiskDome's ActionProgress cannot compute in Slint (`ui/components/operation.slint`,
//! `crates/ui/ui/components/action-progress.slint`): each running operation's figures and all of them together weighted
//! by size, as the formatting helpers write them (`table_cells`), and the status bar item's tooltip, one line per
//! operation worded by `OperationLook`; and whether an operation is still running, for the popup's focus. It also owns
//! the status bar's rows: one model, their ids, and Stop sent by each row's kind; `install` and `install_rows` wire
//! them on a window.
//!
//! The main window's status bar has one owner of its operations ([`install_rows`]): the scans' rows (`crate::scan`)
//! and the file actions' (`crate::file_actions`) in one model, their ids from one count, each «Stop» sent by the row's
//! kind to what runs it. The rows change in place: a new model at every change would build the popup's rows again and
//! take the focus from a «Stop» (`docs/slint.md`, Slint 1.19 traps).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::generated::{
    MainWindow, Operation, OperationFigures, OperationKind, OperationLook, OperationNav,
    OperationsApi,
};
use crate::table_cells::{percent_text, size_of_text, size_text};
use dome_ui::model::tracked;

/// Wires the window's `OperationNav` global: call it once per window that shows ActionProgress.
pub fn install<T>(window: &T)
where
    T: ComponentHandle + 'static,
    for<'a> OperationNav<'a>: slint::Global<'a, T>,
    for<'a> OperationLook<'a>: slint::Global<'a, T>,
{
    let nav = window.global::<OperationNav>();
    nav.on_figures(|operation| figures(f64::from(operation.done), f64::from(operation.total)));
    nav.on_summary(|operations| summary(&tracked(&operations)));
    nav.on_has_operation(|operations, id| {
        tracked(&operations)
            .iter()
            .any(|operation| operation.id == id)
    });
    let weak = window.as_weak();
    nav.on_tooltip(move |operations| {
        weak.upgrade()
            .map(|window| tooltip(&window.global::<OperationLook>(), &operations))
            .unwrap_or_default()
    });
    // Last: the bindings that read an answer before it was wired read it again now.
    nav.set_wired(true);
}

thread_local! {
    // The main window's operations, one per thread (each test runs its own), and the last id given.
    static ROWS: RefCell<Rc<VecModel<Operation>>> = RefCell::default();
    static LAST_ID: Cell<i32> = const { Cell::new(0) };
}

/// Gives the main window's status bar its operations (`OperationsApi`) and sends each «Stop» to what runs its row: call
/// it before `scan::install` and `file_actions::install`, which add rows.
pub fn install_rows(window: &MainWindow) {
    let rows = Rc::new(VecModel::default());
    let api = window.global::<OperationsApi>();
    api.set_operations(ModelRc::from(rows.clone()));
    ROWS.set(rows);
    LAST_ID.set(0);
    api.on_stop_requested(stop);
}

/// A new operation's id, counted up from 1, one count for every kind: a «Stop» names one row.
pub fn new_id() -> i32 {
    let id = LAST_ID.get() + 1;
    LAST_ID.set(id);
    id
}

/// Adds `row` to the status bar, its id from [`new_id`].
pub fn push(row: Operation) {
    rows().push(row);
}

/// Changes the status bar's row `id`, if it has one.
pub fn update(id: i32, change: impl FnOnce(&mut Operation)) {
    let rows = rows();
    if let Some(at) = position(&rows, id)
        && let Some(mut row) = rows.row_data(at)
    {
        change(&mut row);
        rows.set_row_data(at, row);
    }
}

/// Takes the status bar's row `id` away.
pub fn remove(id: i32) {
    let rows = rows();
    if let Some(at) = position(&rows, id) {
        rows.remove(at);
    }
}

/// The model, cloned out: no borrow spans a call into Slint.
fn rows() -> Rc<VecModel<Operation>> {
    ROWS.with_borrow(Rc::clone)
}

fn position(rows: &VecModel<Operation>, id: i32) -> Option<usize> {
    rows.iter().position(|row| row.id == id)
}

/// «Stop» on the row `id`: its kind says what runs it.
fn stop(id: i32) {
    let rows = rows();
    let Some(kind) = position(&rows, id)
        .and_then(|at| rows.row_data(at))
        .map(|row| row.kind)
    else {
        return;
    };
    match kind {
        OperationKind::Scan => crate::scan::stop_operation(id),
        OperationKind::Recycle
        | OperationKind::Delete
        | OperationKind::Restore
        | OperationKind::Move => crate::file_actions::stop(id),
        // Nothing in the app runs these yet: only the Kit shows them.
        OperationKind::Copy | OperationKind::Compare | OperationKind::Export => {}
    }
}

/// `done` of `total` bytes: the ratio, «1.20» of «4.20 GB» and «28.6%»; with no `total` known, the bytes done alone
/// («1.20 GB», nothing before the first byte) and no measure.
pub fn figures(done: f64, total: f64) -> OperationFigures {
    if total <= 0.0 {
        return OperationFigures {
            done_text: if done > 0.0 {
                size_text(done).into()
            } else {
                SharedString::default()
            },
            ..Default::default()
        };
    }
    let done = done.clamp(0.0, total);
    let (done_text, total_text) = size_of_text(done, total);
    OperationFigures {
        known: true,
        ratio: (done / total) as f32,
        done_text: done_text.into(),
        total_text: total_text.into(),
        // Whole bytes: a fraction of a byte changes no percentage.
        percent_text: percent_text(done as u64, total as u64).into(),
    }
}

/// Every operation together, weighted by size (`crates/ui/ui/components/action-progress.slint`): their bytes done of
/// their bytes in all. Not known while any one's whole is not: a percentage over the others would fall back when that
/// whole arrives.
pub fn summary(operations: &[Operation]) -> OperationFigures {
    let done: f64 = operations
        .iter()
        .map(|operation| {
            let done = operation.done.max(0.0);
            f64::from(if operation.total > 0.0 {
                done.min(operation.total)
            } else {
                done
            })
        })
        .sum();
    let known = !operations.is_empty() && operations.iter().all(|operation| operation.total > 0.0);
    let total: f64 = if known {
        operations
            .iter()
            .map(|operation| f64::from(operation.total))
            .sum()
    } else {
        0.0
    };
    figures(done, total)
}

/// One line per operation, what it does and how far, worded by Slint (the words are translated there).
fn tooltip(look: &OperationLook<'_>, operations: &ModelRc<Operation>) -> SharedString {
    tracked(operations)
        .into_iter()
        .map(|operation| {
            let figures = figures(f64::from(operation.done), f64::from(operation.total));
            look.invoke_line(operation, figures).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .into()
}

#[cfg(test)]
mod tests {
    use super::{figures, summary};
    use crate::generated::Operation;
    use crate::table_cells;

    /// `table_cells::GIB` as an operation's `f32` bytes.
    const GIB: f32 = table_cells::GIB as f32;

    fn operation(done: f32, total: f32) -> Operation {
        Operation {
            done,
            total,
            ..Default::default()
        }
    }

    #[test]
    fn one_operation_says_its_part_in_the_wholes_unit() {
        let half = figures(f64::from(1.2 * GIB), f64::from(4.2 * GIB));
        assert!(half.known);
        assert_eq!(
            (half.done_text.as_str(), half.total_text.as_str()),
            ("1.20", "4.20 GB")
        );
        assert_eq!(half.percent_text, "28.6%");
        assert!((half.ratio - 1.2 / 4.2).abs() < 1e-4);
    }

    #[test]
    fn an_unknown_whole_has_no_measure() {
        let counting = figures(f64::from(1.2 * GIB), 0.0);
        assert!(!counting.known);
        assert_eq!(counting.ratio, 0.0);
        assert_eq!(counting.done_text, "1.20 GB", "the bytes done so far");
        assert_eq!(counting.percent_text, "");
        assert_eq!(
            figures(0.0, 0.0).done_text,
            "",
            "nothing before the first byte"
        );
    }

    #[test]
    fn done_stays_within_its_whole() {
        assert_eq!(figures(5.0, 4.0).percent_text, "100%");
        assert_eq!(figures(-1.0, 4.0).percent_text, "0.0%");
    }

    #[test]
    fn several_are_weighted_by_size() {
        // 1 of 1 GiB and 0 of 3 GiB: a quarter, not the half an average of percentages would say.
        let all = summary(&[operation(GIB, GIB), operation(0.0, 3.0 * GIB)]);
        assert!(all.known);
        assert_eq!(all.percent_text, "25.0%");
        assert_eq!(
            (all.done_text.as_str(), all.total_text.as_str()),
            ("1.00", "4.00 GB")
        );
    }

    #[test]
    fn several_wait_while_one_whole_is_unknown() {
        let all = summary(&[operation(GIB, 2.0 * GIB), operation(GIB, 0.0)]);
        assert!(!all.known, "one whole not known yet");
        assert_eq!(all.done_text, "2.00 GB", "the bytes done so far");
        assert!(!summary(&[]).known, "nothing running");
    }
}
