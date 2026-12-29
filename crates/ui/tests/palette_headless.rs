//! The command palette and the keyboard shortcuts (`crates/ui/src/palette.rs`, `crates/ui/src/shortcuts.rs`,
//! `docs/screens.md` § 6.19) in the main window over fake drives (`support/scan.rs`): Ctrl+K opens the palette on its
//! groups, typing lists the matching commands with a disabled one's reason in place of its shortcut, Enter runs the
//! highlighted row and remembers it, a file found by name opens Explore with it selected; Ctrl+\ opens
//! the shortcuts by area, and their search finds an action by its keys.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::commands::{self, Command};
use diskdome_ui::explore_tree::read;
use diskdome_ui::generated::{MainWindow, MenuEntry, MenuEntryKind, PaletteApi, ShortcutsApi};
use diskdome_ui::{explore, settings};
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST, PAST_SEARCH_REST};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::browser::fake_browser;
use support::scan::{open_main, scan_to_the_end, wait_until};

/// The palette's field, named by its placeholder (§ 6.19).
const FIELD: &str = "Type a command, a folder or a filter…";

/// Ctrl+K, and the palette risen with the focus in its field.
fn open_palette(headless: &mut Headless) {
    headless.chord(&[Key::Control], "k");
    headless.wait(PAST_BASE);
}

/// The palette's rows now.
fn entries(window: &MainWindow) -> Vec<MenuEntry> {
    window.global::<PaletteApi>().get_entries().iter().collect()
}

/// The palette's group titles, in order.
fn titles(window: &MainWindow) -> Vec<String> {
    entries(window)
        .iter()
        .filter(|entry| entry.kind == MenuEntryKind::Section)
        .map(|entry| entry.label.to_string())
        .collect()
}

/// The rows of the group `title`.
fn group(window: &MainWindow, title: &str) -> Vec<MenuEntry> {
    entries(window)
        .into_iter()
        .skip_while(|entry| !(entry.kind == MenuEntryKind::Section && entry.label == title))
        .skip(1)
        .take_while(|entry| entry.kind != MenuEntryKind::Section)
        .collect()
}

/// § 6.19 «Empty»: the sections and the app menu's commands; «Recent» only once a command was run from it.
#[test]
fn ctrl_k_opens_the_palette_on_the_sections_and_the_app_menu() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    assert_eq!(
        named(&window, FIELD, AccessibleRole::TextInput).len(),
        1,
        "the palette is open"
    );
    assert_eq!(titles(&window), ["Sections", "DiskDome"]);
    let sections: Vec<String> = group(&window, "Sections")
        .iter()
        .map(|entry| entry.label.to_string())
        .collect();
    assert_eq!(
        sections,
        [
            "Overview",
            "Explore",
            "Clean-up",
            "Timeline",
            "Statistics",
            "Activity"
        ]
    );
}

/// § 6.19 «Rows»: a command that cannot run stays, its reason where its shortcut goes.
#[test]
fn typing_lists_the_matching_commands_with_their_reasons() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    headless.type_keys("export");
    assert_eq!(titles(&window), ["Commands"]);
    let rows = group(&window, "Commands");
    let labels: Vec<String> = rows.iter().map(|entry| entry.label.to_string()).collect();
    assert_eq!(labels, ["Export…", "Export the selection…"]);
    for row in &rows {
        assert!(row.disabled, "{} has no handler yet", row.label);
        assert_eq!(row.shortcut, "Not available yet", "{}", row.label);
    }
}

/// § 6.19 «Keys»: Enter runs the highlighted row and closes the palette; the command joins «Recent».
#[test]
fn enter_runs_the_highlighted_command_and_remembers_it() {
    let (mut headless, window, _walks) = open_main();
    let opened = fake_browser("");
    open_palette(&mut headless);
    headless.type_keys("help");
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(*opened.borrow(), vec![commands::help_url()]);
    assert!(
        named(&window, FIELD, AccessibleRole::TextInput).is_empty(),
        "it closed"
    );
    assert_eq!(
        settings::current(&window).recent_commands.first(),
        Some(&Command::Help.id())
    );
    open_palette(&mut headless);
    assert_eq!(titles(&window).first().map(String::as_str), Some("Recent"));
    assert_eq!(group(&window, "Recent")[0].label, "Help");
}

/// § 6.19: from two letters the palette finds the largest items by name on a worker; choosing one opens Explore with it
/// selected.
#[test]
fn a_file_found_by_name_opens_explore_with_it_selected() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    let pagefile = explore::with_scan("C:", |tree, _| {
        let tree = read(tree);
        (0..u32::try_from(tree.len()).expect("a small tree"))
            .find(|&i| tree.name(i) == "pagefile.sys")
    })
    .flatten()
    .expect("the scan holds pagefile.sys");
    open_palette(&mut headless);
    headless.type_keys("pagefile");
    wait_until(&mut headless, || {
        group(&window, "Folders and files")
            .iter()
            .any(|entry| entry.label == "pagefile.sys")
    });
    // Nothing matched as it was typed: the first row is highlighted by the arrow.
    headless.key(Key::DownArrow);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(explore::selection("C:"), vec![pagefile]);
}

/// The shortcuts' rows now, both columns: each area's title and its actions.
fn shortcut_areas(window: &MainWindow) -> Vec<(String, Vec<String>)> {
    let api = window.global::<ShortcutsApi>();
    api.get_left()
        .iter()
        .chain(api.get_right().iter())
        .map(|group| {
            (
                group.title.to_string(),
                group
                    .rows
                    .iter()
                    .map(|row| row.action.to_string())
                    .collect(),
            )
        })
        .collect()
}

/// § 6.19 «Keyboard shortcuts»: Ctrl+\ opens them by area, in the spec's order.
#[test]
fn ctrl_backslash_opens_the_shortcuts_by_area() {
    let (mut headless, window, _walks) = open_main();
    headless.chord(&[Key::Control], "\\");
    headless.wait(PAST_BASE);
    assert!(window.global::<ShortcutsApi>().get_shown());
    let areas: Vec<String> = shortcut_areas(&window)
        .into_iter()
        .map(|(title, _)| title)
        .collect();
    assert_eq!(
        areas,
        [
            "General",
            "Drives and sections",
            "Search and filter",
            "Explore",
            "Selection",
            "Files"
        ]
    );
}

/// § 6.19: the search finds an action by its keys («ctrl+e»), and says when nothing matches.
#[test]
fn the_shortcuts_search_finds_an_action_by_its_keys() {
    let (mut headless, window, _walks) = open_main();
    headless.chord(&[Key::Control], "\\");
    headless.wait(PAST_BASE);
    headless.type_keys("ctrl+e");
    headless.wait(PAST_SEARCH_REST);
    assert_eq!(
        shortcut_areas(&window),
        [("Files".to_owned(), vec!["Show in File Explorer".to_owned()])]
    );
    headless.type_keys("zz");
    headless.wait(PAST_SEARCH_REST);
    assert!(shortcut_areas(&window).is_empty());
    assert_eq!(
        named(
            &window,
            "No shortcut matches this search.",
            AccessibleRole::Text
        )
        .len(),
        1
    );
}
