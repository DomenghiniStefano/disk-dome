//! The window's notices (`ui/screens/notice-api.slint`, `docs/screens.md` § 6.9): Rust raises one with its facts, the
//! window words it and shows it in its one Toast, in place of the one shown. No notice has an action yet; the first one
//! that does adds it here.

use slint::ComponentHandle;

use crate::generated::{MainWindow, NoticeApi, NoticeData};

/// Shows `notice` in place of the one shown.
pub fn show(window: &MainWindow, notice: NoticeData) {
    let api = window.global::<NoticeApi>();
    api.set_notice(notice);
    api.set_raised(api.get_raised().wrapping_add(1));
}
