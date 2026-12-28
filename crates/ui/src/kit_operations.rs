//! The Kit's «ActionProgress» sections (`docs/slint.md` › The Kit, `crates/ui/ui/components/action-progress.slint`): a
//! fake queue of operations that answers the buttons and «Stop» as a screen would, so the owner drives ActionProgress
//! in the Kit: operations start, advance, finish, fail and stop, and each that ends returns its notice for the Kit's
//! Toast (`crates/dome-ui/ui/components/notice/toast.slint`). Only with the `kit` feature.

use std::cell::Cell;
use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::generated::{
    KitOperationsData, KitWindow, NoticeKind, Operation, OperationKind, OperationState, ToastNotice,
};
use crate::{model, table_cells};

/// The fake sizes are written in GiB (`table_cells::GIB`), as an operation's `f32` bytes.
const GIB: f32 = table_cells::GIB as f32;
/// How far one click of «Advance» takes every operation, as a share of its total.
const STEP: f32 = 0.25;
/// The total a scan finds on its first step: until then it is not known.
const SCAN_TOTAL: f32 = 412.0 * GIB;
/// The seconds one step takes off the time left.
const STEP_SECONDS: i32 = 45;

type Queue = Rc<VecModel<Operation>>;

pub fn install(kit: &KitWindow) {
    let data = kit.global::<KitOperationsData>();
    let queue: Queue = Rc::new(VecModel::from(vec![moving(1), deleting(2)]));
    data.set_operations(ModelRc::from(queue.clone()));
    data.set_one(model(vec![moving(1)]));
    data.set_several(model(vec![moving(1), deleting(2), copying(3)]));
    data.set_waiting(model(vec![scanning(4), moving(5)]));
    let next_id = Rc::new(Cell::new(10));
    let started = |make: fn(i32) -> Operation| {
        let queue = queue.clone();
        let next_id = next_id.clone();
        move || {
            let id = next_id.get();
            next_id.set(id + 1);
            queue.push(make(id));
        }
    };
    data.on_start_move(started(moving));
    data.on_start_delete(started(deleting));
    data.on_start_scan(started(scanning));
    let weak = kit.as_weak();
    let went = move |what: String| {
        if let Some(kit) = weak.upgrade() {
            kit.global::<KitOperationsData>().set_went(what.into());
        }
    };
    data.on_advance({
        let queue = queue.clone();
        let went = went.clone();
        move || {
            let notice = advance(&queue);
            went(format!("advanced · {} running", queue.row_count()));
            notice
        }
    });
    data.on_finish_one({
        let queue = queue.clone();
        let went = went.clone();
        move || {
            went("finished the first".into());
            take_first(&queue).map_or_else(ToastNotice::default, |done| finished(&done))
        }
    });
    data.on_fail_one({
        let queue = queue.clone();
        let went = went.clone();
        move || {
            went("failed the first".into());
            take_first(&queue).map_or_else(ToastNotice::default, |_| failed())
        }
    });
    data.on_stop_all({
        let queue = queue.clone();
        let went = went.clone();
        move || {
            (0..queue.row_count()).for_each(|row| stop(&queue, row));
            went("stopping all: «Advance» ends them".into());
        }
    });
    data.on_stop_requested(move |id| {
        if let Some(row) = queue.iter().position(|operation| operation.id == id) {
            stop(&queue, row);
        }
        went(format!("stop {id}: «Advance» ends it"));
    });
}

fn take_first(queue: &Queue) -> Option<Operation> {
    (queue.row_count() > 0).then(|| queue.remove(0))
}

fn stop(queue: &Queue, row: usize) {
    if let Some(operation) = queue.row_data(row) {
        queue.set_row_data(
            row,
            Operation {
                state: OperationState::Stopping,
                ..operation
            },
        );
    }
}

/// One step for every operation: a scan learns its total, the others get nearer to theirs. Those that stop or reach
/// their total leave, the last of them raising its notice.
fn advance(queue: &Queue) -> ToastNotice {
    let mut notice = ToastNotice::default();
    let mut row = 0;
    while let Some(operation) = queue.row_data(row) {
        let step = stepped(&operation);
        let ended = match operation.state {
            OperationState::Stopping => Some(stopped()),
            OperationState::Running => {
                (step.total > 0.0 && step.done >= step.total).then(|| finished(&step))
            }
        };
        match ended {
            Some(ended) => {
                queue.remove(row);
                notice = ended;
            }
            None => {
                queue.set_row_data(row, step);
                row += 1;
            }
        }
    }
    notice
}

fn stepped(operation: &Operation) -> Operation {
    let total = if operation.total > 0.0 {
        operation.total
    } else {
        SCAN_TOTAL
    };
    Operation {
        total,
        done: (operation.done + STEP * total).min(total),
        seconds_left: (operation.seconds_left - STEP_SECONDS).max(1),
        ..operation.clone()
    }
}

/// The notice a screen raises when an operation ends well (`crates/dome-ui/ui/components/notice/toast.slint`).
fn finished(operation: &Operation) -> ToastNotice {
    let text = match operation.kind {
        OperationKind::Recycle => "3 items moved to the Recycle Bin · 1.20 GB freed",
        OperationKind::Delete => "1 item deleted permanently · 1.00 GB freed",
        OperationKind::Restore => "2 items put back from the Recycle Bin",
        OperationKind::Move => "3 items moved to D:\\Archive",
        OperationKind::Copy => "2 items copied to E:\\Backup",
        OperationKind::Scan => "Analysis of E: complete",
        OperationKind::Compare => "Comparison complete: 4 sets of duplicates",
        OperationKind::Export => "Export complete: C_2026-11-28.csv",
    };
    ToastNotice {
        text: text.into(),
        kind: NoticeKind::Success,
        ..Default::default()
    }
}

/// A failure stays until closed and offers its details (`crates/dome-ui/ui/components/notice/toast.slint`).
fn failed() -> ToastNotice {
    ToastNotice {
        text: "Could not move 2 items: access denied.".into(),
        kind: NoticeKind::Danger,
        action: "Show details".into(),
        sticky: true,
        ..Default::default()
    }
}

fn stopped() -> ToastNotice {
    ToastNotice {
        text: "Stopped. What was done stays done.".into(),
        kind: NoticeKind::Info,
        ..Default::default()
    }
}

fn moving(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Move,
        state: OperationState::Running,
        count: 3,
        target: "D:\\Archive".into(),
        done: 1.2 * GIB,
        total: 4.2 * GIB,
        seconds_left: 125,
        ..Default::default()
    }
}

fn deleting(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Delete,
        state: OperationState::Running,
        count: 1,
        done: 0.0,
        total: GIB,
        seconds_left: 40,
        ..Default::default()
    }
}

fn copying(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Copy,
        state: OperationState::Running,
        count: 2,
        target: "E:\\Backup".into(),
        done: 6.0 * GIB,
        total: 7.5 * GIB,
        seconds_left: 4000,
        ..Default::default()
    }
}

/// A scan of another drive: its total is not known until its first step.
fn scanning(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Scan,
        state: OperationState::Running,
        subject: SharedString::from("E:"),
        seconds_left: -1,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use slint::{Model, VecModel};

    use super::{GIB, Queue, advance, deleting, moving, scanning, stop};
    use crate::generated::{NoticeKind, OperationState};

    #[test]
    fn a_step_brings_each_nearer_and_ends_the_done_ones() {
        let queue: Queue = Rc::new(VecModel::from(vec![moving(1), deleting(2), scanning(3)]));
        // 1.2 + 1.05 of 4.2 GB; 0.25 of 1 GB; the scan learns its total.
        assert_eq!(advance(&queue).text, "", "nothing ended");
        assert!((queue.row_data(0).map_or(0.0, |op| op.done) - 2.25 * GIB).abs() < 1.0);
        assert!(queue.row_data(2).is_some_and(|op| op.total > 0.0));
        for _ in 0..3 {
            advance(&queue);
        }
        // The delete reached its total on the fourth step.
        assert!(queue.iter().all(|op| op.id != 2), "the delete ended");
    }

    #[test]
    fn a_stopping_one_leaves_on_the_next_step() {
        let queue: Queue = Rc::new(VecModel::from(vec![moving(1), deleting(2)]));
        stop(&queue, 0);
        assert_eq!(
            queue.row_data(0).map(|op| op.state),
            Some(OperationState::Stopping)
        );
        let notice = advance(&queue);
        assert_eq!(notice.kind, NoticeKind::Info);
        assert_eq!(queue.row_count(), 1);
        assert_eq!(queue.row_data(0).map(|op| op.id), Some(2));
    }
}
