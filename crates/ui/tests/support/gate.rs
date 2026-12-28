//! A gate a fake worker passes before it goes on: open unless the test holds it, to see the window while the work runs.
//! The fake walks (`scan`) and the fake file actions (`file_ops`) wait at one.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// How often a held worker looks whether it may go on or was asked to stop.
const HOLD_CHECK: Duration = Duration::from_millis(5);

#[derive(Default)]
pub struct Gate {
    held: Mutex<bool>,
    opened: Condvar,
    /// The workers inside `pass` now.
    waiting: AtomicUsize,
}

impl Gate {
    /// The workers that pass from now on wait, until `open` or their stop.
    pub fn hold(&self) {
        *self.held.lock().expect("the gate") = true;
    }

    pub fn open(&self) {
        *self.held.lock().expect("the gate") = false;
        self.opened.notify_all();
    }

    /// Whether a worker waits at the gate: it is in the middle of its item.
    pub fn reached(&self) -> bool {
        self.waiting.load(Ordering::SeqCst) > 0
    }

    /// Waits while the gate is held and `stopped` says no.
    pub fn pass(&self, stopped: impl Fn() -> bool) {
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let mut held = self.held.lock().expect("the gate");
        while *held && !stopped() {
            held = self
                .opened
                .wait_timeout(held, HOLD_CHECK)
                .expect("the gate")
                .0;
        }
        drop(held);
        self.waiting.fetch_sub(1, Ordering::SeqCst);
    }
}
