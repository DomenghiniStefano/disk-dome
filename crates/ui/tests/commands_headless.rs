//! The commands (`crates/ui/src/commands.rs`, `crates/ui/ui/screens/commands.slint`, `docs/screens.md` § 6.19, § 6.13)
//! in the main window over fake drives (`support/scan.rs`): a command with no handler yet is disabled with its reason,
//! in its state and in the app menu, which writes the shortcuts in the interface's words, as the toolbar's tooltips do;
//! Help and Report a problem open the browser through the fake one, from the registry and from F1; and a window opened
//! as every test opens it reaches only the silent browser, never the system's.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_ui::commands::{self, Browser, Command, CommandState};
use diskdome_ui::generated::{CommandReason, CommandsApi, MainWindow, MenuEntry};
use dome_ui_headless::Headless;
use dome_ui_headless::access::description;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::open_main;

/// The fake browser's Windows, as `commands::windows_text` writes a real one.
const WINDOWS: &str = "Windows 11 24H2 (26100.2605), x64";

/// The main window with a fake browser, and the addresses it was asked to open.
fn with_fake_browser() -> (Headless, MainWindow, Rc<RefCell<Vec<String>>>) {
    let (headless, window, _walks) = open_main();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&opened);
    commands::use_browser(Browser {
        open_url: Box::new(move |url: &str| seen.borrow_mut().push(url.to_owned())),
        windows_version: Box::new(|| WINDOWS.to_owned()),
    });
    (headless, window, opened)
}

/// The app menu's entry of `command`.
fn menu_entry(window: &MainWindow, command: Command) -> MenuEntry {
    window
        .global::<CommandsApi>()
        .get_app_menu()
        .iter()
        .find(|entry| entry.id == command.id().as_str())
        .expect("the command is in the app menu")
}

/// § 6.13: a disabled control stays, and says why; Export, the palette, Shortcuts, Settings and About have no handler
/// yet.
#[test]
fn a_command_with_no_handler_is_disabled_with_its_reason() {
    let (_headless, window, _opened) = with_fake_browser();
    for command in [
        Command::Export,
        Command::Palette,
        Command::Shortcuts,
        Command::Settings,
        Command::About,
    ] {
        assert_eq!(
            commands::state(&window, command),
            CommandState {
                enabled: false,
                reason: CommandReason::NotYet
            },
            "{command:?}"
        );
        let entry = menu_entry(&window, command);
        assert!(entry.disabled, "{command:?} is disabled in the menu");
        assert_eq!(entry.reason, "Not available yet", "{command:?}");
    }
    let help = menu_entry(&window, Command::Help);
    assert!(!help.disabled, "Help runs");
    assert_eq!(help.reason, "");
}

/// § 6.19: the app menu's shortcuts, written from the commands' keys and the key names of the interface.
#[test]
fn the_app_menu_writes_each_commands_shortcut() {
    let (_headless, window, _opened) = with_fake_browser();
    assert_eq!(
        menu_entry(&window, Command::Export).shortcut,
        "Ctrl+Shift+E"
    );
    assert_eq!(menu_entry(&window, Command::Palette).shortcut, "Ctrl+K");
    assert_eq!(menu_entry(&window, Command::Shortcuts).shortcut, "Ctrl+\\");
    assert_eq!(menu_entry(&window, Command::Settings).shortcut, "Ctrl+,");
    assert_eq!(menu_entry(&window, Command::Help).shortcut, "F1");
    assert_eq!(menu_entry(&window, Command::Report).shortcut, "");
}

/// § 6.19: Help opens the README, Report a problem a new issue with the versions written in.
#[test]
fn help_and_report_open_the_browser_through_the_seam() {
    let (_headless, window, opened) = with_fake_browser();
    commands::run(&window, Command::Help);
    commands::run(&window, Command::Report);
    assert_eq!(
        *opened.borrow(),
        vec![commands::help_url(), commands::report_url(WINDOWS)]
    );
}

/// F1 from anywhere in the window runs Help (§ 6.2).
#[test]
fn f1_opens_help() {
    let (mut headless, _window, opened) = with_fake_browser();
    headless.key(Key::F1);
    assert_eq!(*opened.borrow(), vec![commands::help_url()]);
}

/// A menu's choice runs its command by id (`CommandsApi.run`).
#[test]
fn the_menus_choice_runs_its_command() {
    let (_headless, window, opened) = with_fake_browser();
    window
        .global::<CommandsApi>()
        .invoke_run(Command::Report.id().into());
    assert_eq!(*opened.borrow(), vec![commands::report_url(WINDOWS)]);
}

/// No test may reach the system's browser (its window would take the owner's focus): the window as every test opens it
/// sends F1 to the silent browser, which opens nothing.
#[test]
fn a_test_window_reaches_only_the_silent_browser() {
    let (mut headless, _window, _walks) = open_main();
    headless.key(Key::F1);
    assert_eq!(
        commands::silent_opens(),
        1,
        "Help went to the silent browser"
    );
}

/// The toolbar's tooltips write their shortcuts from the list (§ 6.2), in the interface's words.
#[test]
fn the_toolbars_tooltips_take_their_shortcuts_from_the_list() {
    let (_headless, window, _opened) = with_fake_browser();
    for (button, keys) in [("Back", "Alt+←"), ("Settings", "Ctrl+,")] {
        assert!(
            description(&window, button, AccessibleRole::Button).contains(keys),
            "«{button}» says {keys}"
        );
    }
}
