//! The window's notices (`crates/ui/ui/screens/notice-api.slint`, `src/notices.rs`, `docs/screens.md` § 6.9, § 6.11)
//! in the main window over fake drives (`support/scan.rs`): a scan read to its end says so with its counts, a stopped
//! one says nothing; the notice hides under the window menu and comes back after it; F6 reaches it and gives the focus
//! back to the drive tabs; Esc closes it. The Toast's own behaviour is tested on the Kit (`kit_notice_headless.rs`).

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::generated::{DriveScanState, DrivesApi, MainWindow, ScanApi};
use dome_ui_headless::access::named;
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use slint::ComponentHandle;
use slint::platform::Key;
use support::scan::{open_main, scan_to_the_end, tab, wait_until};

/// § 6.11's notice after C:'s scan, with the fake walk's counts.
const DONE: &str = "Analysis of C: complete · 3,789,066 files in 270,761 folders";

/// Whether the notice `text` is shown: its card announced, not one fading out (announced `off`).
fn shown(window: &MainWindow, text: &str) -> bool {
    named(window, text, AccessibleRole::Groupbox)
        .iter()
        .any(|card| card.accessible_live_region() == Some(AccessibleLiveness::Polite))
}

#[test]
fn a_finished_scan_says_its_counts() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    assert!(shown(&window, DONE));
}

/// A stopped walk shows what it read with its own info bar (§ 2.2 «Scan stopped»), not a notice that it is complete.
#[test]
fn a_stopped_scan_says_nothing() {
    let (mut headless, window, walks) = open_main();
    walks.hold();
    window
        .global::<DrivesApi>()
        .invoke_scan_requested(tab(&window, 0));
    wait_until(&mut headless, || {
        tab(&window, 0).state == DriveScanState::Scanning
    });
    window
        .global::<ScanApi>()
        .invoke_stop_requested(tab(&window, 0));
    wait_until(&mut headless, || {
        tab(&window, 0).state != DriveScanState::Scanning
    });
    headless.wait(PAST_BASE);
    assert!(!shown(&window, DONE));
    walks.open();
}

/// The notice sits under popups: hidden while the window menu is open, back once it closes.
#[test]
fn the_notice_waits_under_the_window_menu() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    window.invoke_open_window_menu();
    headless.wait(PAST_BASE);
    assert!(!shown(&window, DONE), "hidden under the menu");
    headless.key(Key::Escape);
    headless.wait(PAST_BASE);
    assert!(shown(&window, DONE), "back after it");
}

/// § 6.2: F6 moves the focus to the notice, whose `x` closes it.
#[test]
fn f6_reaches_the_notice() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    headless.key(Key::F6);
    headless.key(Key::Space);
    headless.wait(PAST_FAST);
    assert!(!shown(&window, DONE), "its x had the focus");
}

/// F6 again gives the focus back to the drive tabs: → then moves to the next tab.
#[test]
fn f6_again_gives_the_focus_back_to_the_drive_tabs() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    headless.key(Key::F6);
    headless.key(Key::F6);
    headless.key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        window.global::<DrivesApi>().get_current_index(),
        2,
        "D:'s tab"
    );
    assert!(shown(&window, DONE), "F6 leaves the notice open");
}

#[test]
fn esc_closes_the_notice() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);
    assert!(!shown(&window, DONE));
}
