//! About DiskDome off screen (`crates/ui/ui/screens/about-dialog.slint`, `src/about.rs`, `docs/screens.md` § 6.19) in
//! the main window over fake drives (`support/scan.rs`), with a fake browser and a fake clipboard (`support/shell.rs`):
//! the command opens it and Esc closes it, «Copy» puts the version and Windows on the clipboard, the links open the
//! browser, the Licence tab holds the GPL and a component's licence text expands and closes.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_ui::about::report_text;
use diskdome_ui::commands::{self, Browser, Command};
use diskdome_ui::generated::{AboutApi, MainWindow};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{delegated_focus, only, press_button};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::open_main;
use support::shell::fake_shell;

const WINDOWS: &str = "Windows 11 24H2 (26100.2605), x64";

/// The main window with About open, a fake browser, and the addresses it was asked to open.
fn open_about() -> (Headless, MainWindow, Rc<RefCell<Vec<String>>>) {
    let (mut headless, window, _walks) = open_main();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&opened);
    commands::use_browser(Browser {
        open_url: Box::new(move |url: &str| seen.borrow_mut().push(url.to_owned())),
        windows_version: Box::new(|| WINDOWS.to_owned()),
    });
    commands::run(&window, Command::About);
    headless.settle();
    headless.wait(PAST_BASE);
    (headless, window, opened)
}

fn show_tab(headless: &mut Headless, window: &MainWindow, name: &str) {
    only(window, name, AccessibleRole::Tab).invoke_accessible_default_action();
    headless.settle();
}

/// § 6.19: the app menu's «About DiskDome» opens the dialog, Esc closes it.
#[test]
fn about_opens_and_esc_closes_it() {
    let (mut headless, window, _opened) = open_about();
    let api = window.global::<AboutApi>();
    assert!(api.get_shown());
    assert_eq!(api.get_version(), env!("CARGO_PKG_VERSION"));
    assert_eq!(api.get_windows(), WINDOWS);
    headless.key(Key::Escape);
    headless.wait(PAST_BASE);
    assert!(!api.get_shown(), "Esc closes About");
}

/// § 6.19: «Copy» puts the version and Windows on the clipboard, and says it did.
#[test]
fn copy_puts_the_version_and_windows_on_the_clipboard() {
    let (mut headless, window, _opened) = open_about();
    let heard = fake_shell();
    press_button(&mut headless, &window, "Copy");
    assert_eq!(
        heard.borrow().texts,
        [report_text(WINDOWS).replace('\n', "\r\n")]
    );
    assert!(window.global::<AboutApi>().get_copied());
}

/// § 6.19: «Source code» and «Report a problem» open the browser.
#[test]
fn the_links_open_the_browser() {
    let (mut headless, window, opened) = open_about();
    press_button(&mut headless, &window, "Source code");
    press_button(&mut headless, &window, "Report a problem");
    assert_eq!(
        *opened.borrow(),
        vec![
            env!("CARGO_PKG_REPOSITORY").to_owned(),
            commands::report_url(WINDOWS)
        ]
    );
}

/// § 6.19: the Licence tab holds the full GNU GPL v3.
#[test]
fn the_licence_tab_holds_the_gpl() {
    let (mut headless, window, _opened) = open_about();
    show_tab(&mut headless, &window, "Licence");
    let text: Vec<String> = window
        .global::<AboutApi>()
        .get_licence()
        .iter()
        .map(String::from)
        .collect();
    assert!(text[0].contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(
        text.iter()
            .any(|part| part.contains("END OF TERMS AND CONDITIONS")),
        "to its end"
    );
}

/// § 6.19: a component's licence text expands under it, and closes.
#[test]
fn a_components_licence_text_expands_and_closes() {
    let (mut headless, window, _opened) = open_about();
    show_tab(&mut headless, &window, "Third-party components");
    let api = window.global::<AboutApi>();
    press_button(&mut headless, &window, "Lucide 1.71.0 · ISC");
    assert!(
        api.get_expanded_text()
            .iter()
            .any(|part| part.contains("ISC License")),
        "the icons' licence shows"
    );
    press_button(&mut headless, &window, "Lucide 1.71.0 · ISC");
    assert_eq!(api.get_expanded(), -1);
    assert_eq!(api.get_expanded_text().row_count(), 0);
}

/// An expanded licence text is the next Tab stop, scrolled by the keys (WCAG 2.1.1).
#[test]
fn an_expanded_licence_text_scrolls_by_the_keyboard() {
    let (mut headless, window, _opened) = open_about();
    show_tab(&mut headless, &window, "Third-party components");
    press_button(&mut headless, &window, "Lucide 1.71.0 · ISC");
    headless.key(Key::Tab);
    assert_eq!(
        delegated_focus(window.window()).as_deref(),
        Some("Licence of Lucide 1.71.0")
    );
    let first = window
        .global::<AboutApi>()
        .get_expanded_text()
        .row_data(0)
        .expect("the text's first paragraph");
    // Held from before End: once End scrolls it out of the area, Slint's test API no longer finds a clipped element by
    // its name, but its handle still reads where it went.
    let paragraph = only(&window, &first, AccessibleRole::Text);
    let before = paragraph.absolute_position().y;
    headless.key(Key::End);
    headless.settle();
    assert!(
        paragraph.absolute_position().y < before,
        "End scrolls the text"
    );
}

/// #291 (UAT step 2): the Licence tab's text is a Tab stop after the tabs, and ↓, Page Down and End each scroll it
/// further (WCAG 2.1.1).
#[test]
fn the_licence_text_scrolls_by_down_page_down_and_end() {
    let (mut headless, window, _opened) = open_about();
    show_tab(&mut headless, &window, "Licence");
    headless.key(Key::Tab);
    assert_eq!(
        delegated_focus(window.window()).as_deref(),
        Some("Licence"),
        "the text takes the focus"
    );
    // Held before it scrolls: once out of the area Slint's test API no longer finds it by name, its handle still
    // reads where it went.
    let note = only(
        &window,
        "The English text is the one that applies.",
        AccessibleRole::Text,
    );
    let mut last = note.absolute_position().y;
    for key in [Key::DownArrow, Key::PageDown, Key::End] {
        headless.key(key);
        headless.settle();
        let now = note.absolute_position().y;
        assert!(
            now < last,
            "{key:?} scrolls the licence: {now} after {last}"
        );
        last = now;
    }
}
