//! The commands (`crates/ui/src/commands.rs`, `crates/ui/ui/screens/commands.slint`, `docs/screens.md` § 6.19, § 6.13)
//! in the main window over fake drives (`support/scan.rs`): a command with no handler yet is disabled with its reason,
//! in its state and in the app menu, which writes the shortcuts in the interface's words, as the toolbar's tooltips do;
//! Help and Report a problem open the browser through the fake one, from the registry and from F1; and a window opened
//! as every test opens it reaches only the silent browser, never the system's; Explore's layouts and side panel and the
//! drive tabs' commands run from the list and from their keys in any section (#331); Reopen the closed tab reopens the
//! last closed first, walked again onto the section it closed on, leaves no section behind when closed again mid-walk,
//! and is disabled with none closed.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use diskdome_ui::commands::{self, Command, CommandState};
use diskdome_ui::drives;
use diskdome_ui::generated::{
    CommandReason, CommandsApi, Drive, DriveScanState, DrivesApi, ExploreApi, ExploreView,
    MainWindow, MenuEntry, NavApi, Section,
};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{description, only};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::browser::fake_browser;
use support::scan::{open_main, scan_to_the_end, tab, wait_until};
use support::table::{HEADER, ROW};

/// The fake browser's Windows, as `commands::windows_text` writes a real one.
const WINDOWS: &str = "Windows 11 24H2 (26100.2605), x64";
/// A folder of the fake D:.
const FOLDER: &str = r"D:\Projects\emu-dome";
/// Into the tree's name cell, past its chevron, from the table's left edge.
const TREE_NAME_X: f32 = 80.0;

/// The main window with a fake browser, and the addresses it was asked to open.
fn with_fake_browser() -> (Headless, MainWindow, Rc<RefCell<Vec<String>>>) {
    let (headless, window, _walks) = open_main();
    (headless, window, fake_browser(WINDOWS))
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

/// § 6.13: a disabled control stays, and says why; Export has no handler yet.
#[test]
fn a_command_with_no_handler_is_disabled_with_its_reason() {
    let (_headless, window, _opened) = with_fake_browser();
    let command = Command::Export;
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

/// C: scanned to its end: its tab shows the Overview.
fn scanned_c() -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    (headless, window)
}

/// #331: Explore's layouts and side panel run from the list (the palette, a menu), not only from keys Explore heard
/// itself: from the Overview each layout opens Explore in it; the side panel's command hides the panel, then shows it.
#[test]
fn the_layouts_and_the_side_panel_run_from_the_list() {
    let (mut headless, window) = scanned_c();
    let (explore, nav) = (window.global::<ExploreApi>(), window.global::<NavApi>());
    for view in [ExploreView::Table, ExploreView::Map, ExploreView::Both] {
        nav.invoke_go(Section::Overview);
        commands::run(&window, Command::Layout(view));
        headless.settle();
        assert_eq!(
            nav.get_section(),
            Section::Explore,
            "{view:?} opens Explore"
        );
        assert_eq!(explore.get_view(), view);
    }
    commands::run(&window, Command::SidePanel);
    assert!(explore.get_panel_hidden(), "the side panel hidden");
    commands::run(&window, Command::SidePanel);
    assert!(!explore.get_panel_hidden(), "and shown again");
}

/// § 6.2, #331: Ctrl+Alt+1 / 2 / 3 and Ctrl+Alt+P are the commands' keys, from any section: from the Overview, Ctrl+Alt+1
/// opens Explore on the table alone, Ctrl+Alt+3 the map alone, Ctrl+Alt+2 both; a modifier more or less is another key
/// (AltGr's own characters pass on).
#[test]
fn ctrl_alt_digits_and_p_run_from_any_section() {
    let (mut headless, window) = scanned_c();
    let (explore, nav) = (window.global::<ExploreApi>(), window.global::<NavApi>());
    headless.chord(&[Key::Control, Key::Alt], "1");
    headless.settle();
    assert_eq!(
        nav.get_section(),
        Section::Explore,
        "Ctrl+Alt+1 opens Explore"
    );
    assert_eq!(explore.get_view(), ExploreView::Table, "on the table alone");
    headless.chord(&[Key::Control, Key::Alt], "3");
    headless.settle();
    assert_eq!(explore.get_view(), ExploreView::Map, "Ctrl+Alt+3: the map");
    headless.chord(&[Key::Control, Key::Alt, Key::Shift], "2");
    headless.chord(&[Key::Alt], "2");
    headless.settle();
    assert_eq!(explore.get_view(), ExploreView::Map, "other chords pass on");
    headless.chord(&[Key::Control, Key::Alt], "2");
    headless.settle();
    assert_eq!(
        explore.get_view(),
        ExploreView::Both,
        "Ctrl+Alt+2: the table with the map"
    );
    headless.chord(&[Key::Control, Key::Alt], "p");
    headless.settle();
    assert!(
        explore.get_panel_hidden(),
        "Ctrl+Alt+P hides the side panel"
    );
}

/// A click on the first row of Explore's tree, which takes the focus into the table.
fn focus_the_tree(headless: &mut Headless, window: &MainWindow) {
    let tree = only(window, "Tree", AccessibleRole::Table);
    let at = tree.absolute_position();
    headless.click(at.x + TREE_NAME_X, at.y + HEADER + ROW / 2.0);
    headless.settle();
}

/// § 6.2, #331: from a focused row of the tree the window's Ctrl+Alt keys still run (the table passes Alt chords on):
/// Ctrl+Alt+P hides the side panel, Ctrl+Alt+1 keeps the table alone, Ctrl+Alt+3 the map.
#[test]
fn ctrl_alt_keys_run_from_a_focused_row() {
    let (mut headless, window) = scanned_c();
    let explore = window.global::<ExploreApi>();
    headless.chord(&[Key::Control, Key::Alt], "2");
    headless.settle();
    focus_the_tree(&mut headless, &window);
    assert!(
        explore.get_rows().iter().any(|row| row.selected),
        "the click chose a row of the tree"
    );
    headless.chord(&[Key::Control, Key::Alt], "p");
    headless.settle();
    assert!(explore.get_panel_hidden(), "Ctrl+Alt+P from the row");
    headless.chord(&[Key::Control, Key::Alt], "1");
    headless.settle();
    assert_eq!(
        explore.get_view(),
        ExploreView::Table,
        "Ctrl+Alt+1 from the row"
    );
    headless.chord(&[Key::Control, Key::Alt], "3");
    headless.settle();
    assert_eq!(
        explore.get_view(),
        ExploreView::Map,
        "Ctrl+Alt+3 from the row"
    );
}

/// § 6.13: before a scan the layouts and the side panel wait for one, as the table's kinds do.
#[test]
fn the_layouts_and_the_side_panel_wait_for_a_scan() {
    let (_headless, window, _walks) = open_main();
    for command in [
        Command::Layout(ExploreView::Table),
        Command::Layout(ExploreView::Both),
        Command::Layout(ExploreView::Map),
        Command::SidePanel,
    ] {
        assert_eq!(
            commands::state(&window, command).reason,
            CommandReason::ScanFirst,
            "{command:?}"
        );
    }
}

/// The tabs' names, Start left out.
fn tab_names(window: &MainWindow) -> Vec<String> {
    let tabs = window.global::<DrivesApi>().get_tabs();
    tabs.iter().map(|tab| tab.name.to_string()).collect()
}

/// #331: the drive tabs' commands run from the list (the palette, a menu), not only from keys the tabs heard
/// themselves: from C:'s tab Next tab chooses D:'s and Previous tab C:'s again; C: moves right, stays current, and moves
/// back; on a tab that closes (a folder's), Close tab closes it.
#[test]
fn the_tab_commands_run_from_the_list() {
    let (mut headless, window, _walks) = open_main();
    let api = window.global::<DrivesApi>();
    assert_eq!(api.get_current_index(), 1, "C:'s tab, recommended");
    commands::run(&window, Command::NextTab);
    headless.settle();
    assert_eq!(api.get_current_index(), 2, "Next tab: D:'s");
    commands::run(&window, Command::PrevTab);
    headless.settle();
    assert_eq!(api.get_current_index(), 1, "Previous tab: C:'s");
    commands::run(&window, Command::MoveTabRight);
    headless.settle();
    assert_eq!(tab_names(&window), ["D:", "C:"], "C: moved right");
    assert_eq!(api.get_current_index(), 2, "and stays current");
    commands::run(&window, Command::MoveTabLeft);
    headless.settle();
    assert_eq!(tab_names(&window), ["C:", "D:"], "and back");

    let last = api.get_tabs().row_data(1).expect("D:");
    api.get_tabs().set_row_data(
        1,
        Drive {
            closable: true,
            ..last
        },
    );
    api.set_current_index(2);
    commands::run(&window, Command::CloseTab);
    headless.settle();
    assert_eq!(tab_names(&window), ["C:"], "Close tab: D:'s closed");
}

/// § 6.13: a tab command that would do nothing is disabled with its reason: C:'s tab stays open, and as the first
/// tab moves no further left; Start neither closes nor moves.
#[test]
fn the_tab_commands_that_do_nothing_say_why() {
    let (_headless, window, _walks) = open_main();
    let reason = |command| commands::state(&window, command).reason;
    assert_eq!(reason(Command::CloseTab), CommandReason::TabStaysOpen);
    assert_eq!(reason(Command::MoveTabLeft), CommandReason::TabAtEnd);
    assert_eq!(
        reason(Command::MoveTabRight),
        CommandReason::None,
        "D: is on its right"
    );
    window.global::<DrivesApi>().set_current_index(0);
    assert_eq!(
        reason(Command::CloseTab),
        CommandReason::TabStaysOpen,
        "Start"
    );
    assert_eq!(
        reason(Command::MoveTabRight),
        CommandReason::TabAtEnd,
        "Start"
    );
}

fn reopen_reason(window: &MainWindow) -> CommandReason {
    commands::state(window, Command::ReopenTab).reason
}

/// § 6.2: Reopen the closed tab reopens the tabs closed, the last first, each the current tab; with none closed, or
/// every one reopened, it is disabled with its reason (§ 6.13).
#[test]
fn reopen_tab_reopens_the_closed_tabs_last_first() {
    let (mut headless, window, _walks) = open_main();
    assert_eq!(reopen_reason(&window), CommandReason::NothingToReopen);
    drives::open_folder(&window, Path::new(r"D:\a"));
    drives::open_folder(&window, Path::new(r"D:\b"));
    headless.settle();
    let api = window.global::<DrivesApi>();
    api.invoke_close_requested(4);
    api.invoke_close_requested(3);
    headless.settle();
    assert_eq!(tab_names(&window), ["C:", "D:"], "b closed, then a");
    assert_eq!(reopen_reason(&window), CommandReason::None);

    commands::run(&window, Command::ReopenTab);
    headless.settle();
    assert_eq!(
        tab_names(&window),
        ["C:", "D:", "a"],
        "the last closed first"
    );
    assert_eq!(api.get_current_index(), 3, "a is the current tab");
    commands::run(&window, Command::ReopenTab);
    headless.settle();
    assert_eq!(tab_names(&window), ["C:", "D:", "a", "b"]);
    assert_eq!(api.get_current_index(), 4, "b is the current tab");
    assert_eq!(
        reopen_reason(&window),
        CommandReason::NothingToReopen,
        "every one reopened"
    );
}

/// § 6.2: a folder's tab reopened is walked again and, read to its end, shows the section it closed on, not the
/// Explore a folder's scan opens on.
#[test]
fn a_reopened_tab_is_scanned_again_and_shows_the_section_it_closed_on() {
    let (mut headless, window, walks) = open_main();
    drives::open_folder(&window, Path::new(FOLDER));
    wait_until(&mut headless, || {
        tab(&window, 2).state == DriveScanState::Scanned
    });
    headless.settle();
    let section = || window.global::<NavApi>().get_section();
    assert_eq!(section(), Section::Explore, "a folder opens on Explore");
    commands::run(&window, Command::Section(Section::Timeline));
    headless.settle();
    assert_eq!(section(), Section::Timeline);

    window.global::<DrivesApi>().invoke_close_requested(3);
    headless.settle();
    commands::run(&window, Command::ReopenTab);
    headless.settle();
    wait_until(&mut headless, || {
        walks.walked().len() == 2 && tab(&window, 2).state == DriveScanState::Scanned
    });
    headless.settle();
    assert_eq!(
        tab(&window, 2).path.as_str(),
        FOLDER,
        "the folder's tab is back"
    );
    assert_eq!(section(), Section::Timeline, "where it closed");
}

/// § 6.2: a reopened tab closed again before its walk ends takes its section with it: another folder of the same name
/// opens on Explore, as any folder.
#[test]
fn a_reopened_tab_closed_mid_walk_leaves_no_section_behind() {
    let (mut headless, window, walks) = open_main();
    drives::open_folder(&window, Path::new(FOLDER));
    wait_until(&mut headless, || {
        tab(&window, 2).state == DriveScanState::Scanned
    });
    headless.settle();
    commands::run(&window, Command::Section(Section::Timeline));
    headless.settle();
    let api = window.global::<DrivesApi>();
    api.invoke_close_requested(3);
    headless.settle();

    walks.hold();
    commands::run(&window, Command::ReopenTab);
    headless.settle();
    wait_until(&mut headless, || walks.walked().len() == 2);
    api.invoke_close_requested(3);
    headless.settle();
    walks.open();

    let other = r"C:\Other\emu-dome";
    drives::open_folder(&window, Path::new(other));
    wait_until(&mut headless, || {
        let opened = tab(&window, 2);
        opened.path.as_str() == other && opened.state == DriveScanState::Scanned
    });
    headless.settle();
    assert_eq!(tab(&window, 2).name.as_str(), "emu-dome", "the same name");
    assert_eq!(
        window.global::<NavApi>().get_section(),
        Section::Explore,
        "a folder's scan opens on Explore"
    );
}

/// #331 (UAT step 3): in Italian, «pannello» typed in the palette finds the side panel's command enabled, and choosing
/// it hides the panel as Ctrl+Alt+P does.
#[test]
fn in_italian_the_palette_finds_the_side_panel_enabled_and_runs_it() {
    use diskdome_ui::generated::PaletteApi;
    use diskdome_ui::settings::{self, Language};
    use dome_ui_headless::waits::PAST_BASE;
    let (mut headless, window) = scanned_c();
    settings::use_language(Language::Italian);
    headless.settle();
    headless.chord(&[Key::Control], "k");
    headless.wait(PAST_BASE);
    headless.type_keys("pannello");
    let palette = window.global::<PaletteApi>();
    let row = palette
        .get_entries()
        .iter()
        .find(|entry| entry.label == "Mostra o nascondi il pannello laterale")
        .expect("the side panel's command is found");
    assert!(!row.disabled, "it is enabled");
    palette.invoke_chosen(row.id);
    headless.settle();
    assert!(window.global::<ExploreApi>().get_panel_hidden());
}
