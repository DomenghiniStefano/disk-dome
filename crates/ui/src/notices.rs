//! The window's notices (`ui/screens/notice-api.slint`, `docs/screens.md` § 6.9): Rust raises one with its facts, the
//! window words it and shows it in its one Toast, in place of the one shown. A notice's actions («Undo», «Show
//! details», its row's «Try again», «Show in File Explorer») reach the handler `on_action` gave, with the facts of the
//! notice they belong to. A scan's end is also said by Windows' own notification while DiskDome is not in front, when
//! Settings › General lets it (§ 6.17), through the [`Notifier`] [`use_notifier`] gave: Windows' only from the app's
//! `main`, a silent one everywhere else, so no test shows a notification.

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_platform::elevated::Owner;
use slint::ComponentHandle;

use crate::generated::{
    MainWindow, NoticeApi, NoticeData, NoticeRowAction, NoticeWhat, NoticeWords, WindowApi,
};
use crate::{scan, settings};

/// Which of a notice's actions was chosen: the one beside its text, or one of its row under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoticeAction {
    Main,
    Row(NoticeRowAction),
}

/// How a notice reaches Windows: the window it comes from and its sentence.
pub type Notify = dyn Fn(Option<Owner>, &str);

/// [`Notify`], as the app gives it.
pub type Notifier = Box<Notify>;

thread_local! {
    // One main window per thread (each test its own): its notifier lives on its interface's thread.
    static NOTIFIER: RefCell<Rc<Notify>> = RefCell::new(Rc::new(|_: Option<Owner>, _: &str| {}));
}

/// Windows' notifications, for the app's own run.
pub fn system_notifier() -> Notifier {
    Box::new(|owner, text| {
        diskdome_platform::notify::notify(owner, diskdome_platform::summaries::APP, text)
    })
}

/// Makes `notifier` how the notices of this thread's window reach Windows.
pub fn use_notifier(notifier: Notifier) {
    NOTIFIER.set(Rc::from(notifier));
}

/// Shows `notice` in place of the one shown.
pub fn show(window: &MainWindow, notice: NoticeData) {
    if notice.what == NoticeWhat::ScanDone {
        tell_windows(window, &notice);
    }
    let api = window.global::<NoticeApi>();
    api.set_notice(notice);
    api.set_raised(api.get_raised().wrapping_add(1));
}

/// The notice shown, as Rust raised it last.
pub fn shown(window: &MainWindow) -> NoticeData {
    window.global::<NoticeApi>().get_notice()
}

/// Closes the notice shown: what it offered has started (its «Undo», from the notice or Ctrl+Z).
pub fn withdraw(window: &MainWindow) {
    let api = window.global::<NoticeApi>();
    api.set_withdrawn(api.get_withdrawn().wrapping_add(1));
}

/// Makes `act` what the notices' actions do in `window`: it hears the notice's facts and which action was chosen.
pub fn on_action(window: &MainWindow, act: fn(&MainWindow, NoticeData, NoticeAction)) {
    let api = window.global::<NoticeApi>();
    let weak = window.as_weak();
    api.on_acted(move |notice| {
        if let Some(window) = weak.upgrade() {
            act(&window, notice, NoticeAction::Main);
        }
    });
    let weak = window.as_weak();
    api.on_row_acted(move |notice, action| {
        if let Some(window) = weak.upgrade() {
            act(&window, notice, NoticeAction::Row(action));
        }
    });
}

/// A scan's end said by Windows too, when DiskDome is not the window in front and the settings let it (§ 6.17).
fn tell_windows(window: &MainWindow, notice: &NoticeData) {
    if window.global::<WindowApi>().get_active() || !settings::current(window).notify_scan_end {
        return;
    }
    let text = window.global::<NoticeWords>().invoke_text(notice.clone());
    let notifier = NOTIFIER.with_borrow(Rc::clone);
    notifier(scan::owner_of(window), &text);
}
