//! The command palette and the keyboard shortcuts (`crates/ui/src/palette.rs`, `crates/ui/src/shortcuts.rs`,
//! `docs/screens.md` § 6.19) in the main window over fake drives (`support/scan.rs`): Ctrl+K opens the palette on its
//! groups (not itself), typing lists the matching commands with a disabled one's reason in place of its shortcut, at most
//! 8 commands and 3 settings, Enter runs the highlighted row and remembers it, Esc closes it whatever its text, a file
//! found by name (accents aside) is highlighted once found and opens Explore with it selected, an older text's answer is
//! never shown, a setting, a saved filter and a drive each do their part, a saved filter waits for a scan; Ctrl+\ opens
//! the shortcuts by area, and their search finds an action by its keys, any of its ways to press it.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::commands::{self, Command};
use diskdome_ui::explore_tree::read;
use diskdome_ui::settings::Language;
use std::path::Path;

use diskdome_ui::generated::{
    DrivesApi, FiltersApi, MainWindow, MenuEntry, MenuEntryKind, PaletteApi, SettingsApi,
    SettingsSection, ShortcutsApi,
};
use diskdome_ui::{drives, explore, settings};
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
/// The same field in Italian (`lang/it/LC_MESSAGES/diskdome-ui.po`).
const FIELD_IT: &str = "Scrivi un comando, una cartella o un filtro…";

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

/// The labels of `rows`.
fn labels(rows: &[MenuEntry]) -> Vec<String> {
    rows.iter().map(|entry| entry.label.to_string()).collect()
}

/// The id of the row `label` among the palette's rows.
fn id_of(window: &MainWindow, label: &str) -> String {
    entries(window)
        .into_iter()
        .find(|entry| entry.label == label)
        .map(|entry| entry.id.to_string())
        .unwrap_or_else(|| panic!("a row {label}"))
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
    assert!(
        !labels(&group(&window, "DiskDome")).contains(&"Command palette".to_owned()),
        "the palette does not list itself"
    );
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
    // Nothing matched as it was typed: the row found later is highlighted as it arrives.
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

/// § 6.19 «Typing»: at most 8 commands and 3 settings.
#[test]
fn the_commands_and_the_settings_are_capped() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    headless.type_keys("c");
    assert_eq!(
        group(&window, "Commands").len(),
        8,
        "«c» starts more than 8"
    );
    headless.key(Key::Backspace);
    headless.type_keys("theme");
    assert_eq!(group(&window, "Settings").len(), 3, "4 rows hold «theme»");
}

/// § 6.19 «Keys»: Esc closes the palette at once, its text not cleared first.
#[test]
fn esc_closes_the_palette_whatever_its_text() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    headless.type_keys("export");
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);
    assert!(named(&window, FIELD, AccessibleRole::TextInput).is_empty());
}

/// The name search answers the latest text only: the answer for «pa», ended while «photo» waited, is dropped.
#[test]
fn an_older_texts_answer_is_never_shown() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    open_palette(&mut headless);
    // No clock moves while typing: no poll runs, and «photo» waits for «pa»'s search.
    headless.type_keys("pa");
    headless.key(Key::Backspace);
    headless.key(Key::Backspace);
    headless.type_keys("photo");
    // «pa»'s answer always comes first, at some poll: at every poll until «photo»'s, it must not show.
    wait_until(&mut headless, || {
        let found = labels(&group(&window, "Folders and files"));
        assert!(
            !found.contains(&"pagefile.sys".to_owned()),
            "«pa»'s answer is dropped"
        );
        found == ["photo.jpg"]
    });
}

/// A found file stays choosable while the tree is edited (a delete job takes items out one by one): it is the same
/// scan, and the file is still in it.
#[test]
fn a_found_file_is_chosen_while_the_tree_is_edited() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    let named = |name: &str| {
        explore::with_scan("C:", |tree, _| {
            let tree = read(tree);
            (0..u32::try_from(tree.len()).expect("a small tree")).find(|&i| tree.name(i) == name)
        })
        .flatten()
        .unwrap_or_else(|| panic!("the scan holds {name}"))
    };
    let (photo, pagefile) = (named("photo.jpg"), named("pagefile.sys"));
    open_palette(&mut headless);
    headless.type_keys("photo");
    wait_until(&mut headless, || {
        labels(&group(&window, "Folders and files")) == ["photo.jpg"]
    });
    // What a delete job does item by item: another item out of the model, the tree's edits counted.
    explore::with_scan("C:", |tree, _| {
        tree.write().expect("the tree").remove(pagefile);
    });
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(explore::selection("C:"), vec![photo]);
}

/// § 6.19: a drive is found by its letter alone, below the two letters other words need.
#[test]
fn a_drive_is_found_by_its_letter() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    headless.type_keys("d");
    assert_eq!(labels(&group(&window, "Drives and open folders")), ["D:"]);
    headless.type_keys(":");
    assert_eq!(labels(&group(&window, "Drives and open folders")), ["D:"]);
}

/// § 6.19 «Keys»: a setting opens Settings on its section.
#[test]
fn a_setting_opens_settings_on_its_section() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    headless.type_keys("theme dark");
    let id = id_of(&window, "Theme: Dark");
    window.global::<PaletteApi>().invoke_chosen(id.into());
    headless.settle();
    let api = window.global::<SettingsApi>();
    assert!(api.get_shown());
    assert_eq!(api.get_section(), SettingsSection::Appearance);
}

/// § 6.19: a saved filter applies to a scan: without one shown it waits, dimmed, with its reason; with one it applies.
#[test]
fn a_saved_filter_waits_for_a_scan_then_applies() {
    let (mut headless, window, _walks) = open_main();
    open_palette(&mut headless);
    headless.type_keys("size");
    let waiting = group(&window, "Saved filters");
    assert!(!waiting.is_empty());
    for row in &waiting {
        assert!(row.disabled, "{}", row.label);
        assert_eq!(row.shortcut, "Drive not scanned yet", "{}", row.label);
    }
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);

    scan_to_the_end(&mut headless, &window, 0);
    open_palette(&mut headless);
    headless.type_keys("size");
    let row = group(&window, "Saved filters").remove(0);
    assert!(!row.disabled);
    window.global::<PaletteApi>().invoke_chosen(row.id);
    headless.settle();
    assert!(window.global::<FiltersApi>().get_chips().row_count() > 0);
}

/// § 6.19: a drive or an open folder opens its tab.
#[test]
fn a_drive_row_opens_its_tab() {
    let (mut headless, window, _walks) = open_main();
    let place = drives::open_folder(&window, Path::new(r"C:\Users"));
    let api = window.global::<DrivesApi>();
    api.set_current_index(1);
    headless.settle();
    open_palette(&mut headless);
    headless.type_keys("users");
    let id = id_of(&window, "Users");
    window.global::<PaletteApi>().invoke_chosen(id.into());
    headless.settle();
    assert_eq!(api.get_current_index(), place);
}

/// § 6.19: a key with two ways to press it shows both, each said on its own, and either is found.
#[test]
fn a_shortcut_with_alternatives_is_found_by_either() {
    let (mut headless, window, _walks) = open_main();
    headless.chord(&[Key::Control], "\\");
    headless.wait(PAST_BASE);
    headless.type_keys("alt+↑");
    headless.wait(PAST_SEARCH_REST);
    let api = window.global::<ShortcutsApi>();
    let rows: Vec<_> = api
        .get_left()
        .iter()
        .chain(api.get_right().iter())
        .flat_map(|group| group.rows.iter().collect::<Vec<_>>())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].action, "Map: up one level");
    let spoken: Vec<String> = rows[0]
        .keys
        .iter()
        .map(|keys| keys.spoken.to_string())
        .collect();
    assert_eq!(spoken, ["Backspace", "Alt+↑"]);
}

/// #285 (UAT step 2): in Italian, «impostazioni» typed as the owner types it and Enter open Settings, and the palette
/// closes.
#[test]
fn in_italian_impostazioni_and_enter_open_settings() {
    let (mut headless, window, _walks) = open_main();
    settings::use_language(Language::Italian);
    headless.settle();
    open_palette(&mut headless);
    headless.type_keys("impostazioni");
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert!(window.global::<SettingsApi>().get_shown(), "Settings open");
    assert!(
        named(&window, FIELD_IT, AccessibleRole::TextInput).is_empty(),
        "the palette closed"
    );
}

/// #285 (UAT step 5): Esc closes the keyboard shortcuts; with a search typed, the first Esc clears it (the search field's
/// own rule, `SearchField`) and the second closes the dialog.
#[test]
fn esc_clears_the_shortcuts_search_then_closes_them() {
    let (mut headless, window, _walks) = open_main();
    headless.chord(&[Key::Control], "\\");
    headless.wait(PAST_BASE);
    headless.type_keys("alt");
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);
    let api = window.global::<ShortcutsApi>();
    assert!(api.get_shown(), "the first Esc clears the search");
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);
    assert!(!api.get_shown(), "the second closes the dialog");
}
