//! The keyboard shortcuts dialog (`ui/screens/shortcuts-dialog.slint`, `docs/screens.md` § 6.19 «Keyboard
//! shortcuts», § 6.2): Ctrl+\ or the app menu open it. Every command with a shortcut, from the one list
//! (`crate::commands`), and the keys of § 6.2 that no command has (the table's, the map's, the selection's), by area in
//! two columns, each row the action and its keys one cap each in the interface's words, one group per way to press it
//! («Backspace» or «Alt+↑»). The search keeps the rows whose action has a word starting with each word typed, or one of
//! whose ways to press it starts as typed («ctrl+e», «alt+↑», «f5»).

use dome_ui::fold::fold;
use slint::{ComponentHandle, SharedString};

use crate::commands::{
    self, ALL, Command, DOWN_ARROW, LEFT_ARROW, RIGHT_ARROW, SHORTCUT_JOIN, UP_ARROW,
};
use crate::generated::{
    CommandTexts, MainWindow, ShortcutArea, ShortcutGroup, ShortcutKey, ShortcutKeys, ShortcutRow,
    ShortcutsApi, ShortcutsTexts,
};
use crate::{model, palette};

/// The keys of § 6.2 written the same in every language, which no command has.
const DIGITS: &str = "1…9";
const LETTER_A: &str = "A";
const F6: &str = "F6";
const F10: &str = "F10";

/// A key of a shortcut no command has, named in the interface's words where Windows translates it.
#[derive(Debug, Clone, Copy)]
enum Cap {
    Ctrl,
    Alt,
    Shift,
    Tab,
    PageUp,
    PageDown,
    Home,
    End,
    NumStar,
    Backspace,
    Esc,
    Menu,
    /// The same in every language: an arrow, a digit, a letter, a function key.
    Same(&'static str),
}

/// § 6.19's areas, in the dialog's order.
const AREAS: [ShortcutArea; 6] = [
    ShortcutArea::General,
    ShortcutArea::Drives,
    ShortcutArea::Search,
    ShortcutArea::Explore,
    ShortcutArea::Selection,
    ShortcutArea::Files,
];

/// § 6.2's keys that no command has, their area and their keys, one list per way to press them.
const OTHER_KEYS: [(ShortcutKey, ShortcutArea, &[&[Cap]]); 10] = [
    (
        ShortcutKey::NextZone,
        ShortcutArea::General,
        &[&[Cap::Same(F6)]],
    ),
    (
        ShortcutKey::MoveInTable,
        ShortcutArea::Explore,
        &[
            &[Cap::Same(UP_ARROW)],
            &[Cap::Same(DOWN_ARROW)],
            &[Cap::PageUp],
            &[Cap::PageDown],
            &[Cap::Home],
            &[Cap::End],
        ],
    ),
    (
        ShortcutKey::ExpandCollapse,
        ShortcutArea::Explore,
        &[&[Cap::Same(RIGHT_ARROW)], &[Cap::Same(LEFT_ARROW)]],
    ),
    (
        ShortcutKey::ExpandSubtree,
        ShortcutArea::Explore,
        &[&[Cap::NumStar]],
    ),
    (
        ShortcutKey::SortColumn,
        ShortcutArea::Explore,
        &[&[Cap::Ctrl, Cap::Shift, Cap::Same(DIGITS)]],
    ),
    (
        ShortcutKey::TableHeader,
        ShortcutArea::Explore,
        &[&[Cap::Tab]],
    ),
    (
        ShortcutKey::MapUp,
        ShortcutArea::Explore,
        &[&[Cap::Backspace], &[Cap::Alt, Cap::Same(UP_ARROW)]],
    ),
    (
        ShortcutKey::SelectLevel,
        ShortcutArea::Selection,
        &[&[Cap::Ctrl, Cap::Same(LETTER_A)]],
    ),
    (ShortcutKey::Escape, ShortcutArea::Selection, &[&[Cap::Esc]]),
    (
        ShortcutKey::ContextMenu,
        ShortcutArea::Selection,
        &[&[Cap::Menu], &[Cap::Shift, Cap::Same(F10)]],
    ),
];

/// `cap` in the interface's words: the modifiers and the pages as the commands write them (`CommandTexts`).
fn cap_text(cap: Cap, names: &CommandTexts<'_>, texts: &ShortcutsTexts<'_>) -> SharedString {
    match cap {
        Cap::Ctrl => names.get_ctrl(),
        Cap::Alt => names.get_alt(),
        Cap::Shift => names.get_shift(),
        Cap::Tab => names.get_tab(),
        Cap::PageUp => names.get_page_up(),
        Cap::PageDown => names.get_page_down(),
        Cap::Home => texts.get_home(),
        Cap::End => texts.get_end(),
        Cap::NumStar => texts.get_num_star(),
        Cap::Backspace => texts.get_backspace(),
        Cap::Esc => texts.get_esc(),
        Cap::Menu => texts.get_menu_key(),
        Cap::Same(text) => text.into(),
    }
}

/// The area a command's shortcut is listed under (§ 6.19).
fn area_of(command: Command) -> ShortcutArea {
    match command {
        Command::Settings
        | Command::Export
        | Command::Palette
        | Command::Shortcuts
        | Command::Help
        | Command::Report
        | Command::About => ShortcutArea::General,
        Command::Back
        | Command::Forward
        | Command::Section(_)
        | Command::ScanAgain
        | Command::Stop
        | Command::RescanDrive
        | Command::NextTab
        | Command::PrevTab
        | Command::NewTab
        | Command::CloseTab
        | Command::ReopenTab
        | Command::OpenFolder
        | Command::MoveTabLeft
        | Command::MoveTabRight => ShortcutArea::Drives,
        Command::Search | Command::Filters | Command::FilterExtension | Command::FilterFolder => {
            ShortcutArea::Search
        }
        Command::Layout(_)
        | Command::TableKind(_)
        | Command::SidePanel
        | Command::Rescan
        | Command::ZoomHere
        | Command::ShowInTree => ShortcutArea::Explore,
        Command::Copy
        | Command::CopyPath
        | Command::CopyName
        | Command::CopyParent
        | Command::CopyList
        | Command::ExportSelection => ShortcutArea::Selection,
        Command::Open
        | Command::OpenInNewTab
        | Command::ShowInExplorer
        | Command::OpenTerminal
        | Command::Properties
        | Command::Rename
        | Command::MoveTo
        | Command::Cut
        | Command::Paste
        | Command::Recycle
        | Command::DeletePermanently
        | Command::Undo => ShortcutArea::Files,
    }
}

/// One shortcut, before it is shown: its area, what it does and its keys, one list per way to press it.
struct Shortcut {
    area: ShortcutArea,
    action: SharedString,
    keys: Vec<Vec<SharedString>>,
}

/// Every shortcut of § 6.2, in the interface's words: the commands' from their list, then the keys no command has.
fn shortcuts(window: &MainWindow) -> Vec<Shortcut> {
    let names = window.global::<CommandTexts>();
    let texts = window.global::<ShortcutsTexts>();
    let commands = ALL
        .iter()
        .filter(|command| command.keys().is_some())
        .map(|&command| Shortcut {
            area: area_of(command),
            action: names.invoke_label(command.name()),
            keys: vec![commands::shortcut_caps(window, command)],
        });
    let others = OTHER_KEYS.iter().map(|&(key, area, ways)| Shortcut {
        area,
        action: texts.invoke_label(key),
        keys: ways
            .iter()
            .map(|caps| {
                caps.iter()
                    .map(|&cap| cap_text(cap, &names, &texts))
                    .collect()
            })
            .collect(),
    });
    commands.chain(others).collect()
}

/// Whether `keys` (one way to press a shortcut, one cap each) are what `query` types: the caps joined with `+` start
/// with it («ctrl+e» is Ctrl+E, not Ctrl+Maiusc+E; «ctrl» every Ctrl shortcut), or, for a single key typed, one of the
/// caps is it («f5»); whatever the case, the accents and the spaces.
pub fn keys_match(query: &str, keys: &[&str]) -> bool {
    let typed: String = fold(query).chars().filter(|c| !c.is_whitespace()).collect();
    if typed.is_empty() {
        return false;
    }
    let caps: Vec<String> = keys.iter().map(|key| fold(key)).collect();
    caps.join(SHORTCUT_JOIN).starts_with(&typed)
        || (!typed.contains(SHORTCUT_JOIN) && caps.contains(&typed))
}

/// Whether one of `shortcut`'s ways to press it is what `query` types ([`keys_match`]).
fn any_keys_match(query: &str, shortcut: &Shortcut) -> bool {
    shortcut.keys.iter().any(|caps| {
        let caps: Vec<&str> = caps.iter().map(SharedString::as_str).collect();
        keys_match(query, &caps)
    })
}

/// Where the second column starts: at the first area whose middle row falls past half the rows (`rows`, each area's
/// count), so the two columns are about as long.
pub fn second_column(rows: &[usize]) -> usize {
    let total: usize = rows.iter().sum();
    let mut left = 0;
    rows.iter()
        .position(|&count| {
            let past = 2 * left + count > total;
            left += count;
            past
        })
        .unwrap_or(rows.len())
}

/// Lists the areas whose shortcuts match `query` (all of them with nothing typed) in the two columns.
fn show(window: &MainWindow, query: &str) {
    let texts = window.global::<ShortcutsTexts>();
    let all = shortcuts(window);
    let searching = !query.trim().is_empty();
    let mut groups: Vec<ShortcutGroup> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    for area in AREAS {
        let rows: Vec<ShortcutRow> = all
            .iter()
            .filter(|shortcut| shortcut.area == area)
            .filter(|shortcut| {
                !searching
                    || palette::matches(query, &[shortcut.action.as_str()])
                    || any_keys_match(query, shortcut)
            })
            .map(|shortcut| ShortcutRow {
                action: shortcut.action.clone(),
                keys: model(
                    shortcut
                        .keys
                        .iter()
                        .map(|caps| ShortcutKeys {
                            spoken: commands::joined(caps).into(),
                            caps: model(caps.clone()),
                        })
                        .collect(),
                ),
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        counts.push(rows.len());
        groups.push(ShortcutGroup {
            title: texts.invoke_area(area),
            rows: model(rows),
        });
    }
    let right = groups.split_off(second_column(&counts));
    let api = window.global::<ShortcutsApi>();
    api.set_left(model(groups));
    api.set_right(model(right));
}

/// Opens the dialog with nothing searched.
fn open(window: &MainWindow) {
    let api = window.global::<ShortcutsApi>();
    api.set_query(SharedString::new());
    show(window, "");
    api.set_shown(true);
}

/// Wires the dialog: Ctrl+\ and the app menu's «Keyboard shortcuts» (after `commands::install`, which clears the
/// handlers), and its search.
pub fn install(window: &MainWindow) {
    commands::on(Command::Shortcuts, Box::new(open));
    let weak = window.as_weak();
    window.global::<ShortcutsApi>().on_searched(move |text| {
        if let Some(window) = weak.upgrade() {
            show(&window, &text);
        }
    });
    commands::refresh(window);
}

#[cfg(test)]
mod tests {
    use super::{keys_match, second_column};

    /// § 6.19: «ctrl+e» finds Ctrl+E, not Ctrl+Maiusc+E; a key alone finds the shortcuts that use it; case, accents and
    /// spaces do not matter.
    #[test]
    fn keys_are_found_as_typed() {
        assert!(keys_match("ctrl+e", &["Ctrl", "E"]));
        assert!(keys_match("CTRL + E", &["Ctrl", "E"]));
        assert!(!keys_match("ctrl+e", &["Ctrl", "Maiusc", "E"]));
        assert!(keys_match("ctrl", &["Ctrl", "Maiusc", "E"]));
        assert!(keys_match("f5", &["F5"]));
        assert!(
            keys_match("f5", &["Ctrl", "F5"]),
            "a single key, in any shortcut"
        );
        assert!(!keys_match("ctrl+f5", &["F5"]));
        assert!(keys_match("maiusc+canc", &["Maiusc", "Canc"]));
        assert!(keys_match("alt+↑", &["Alt", "↑"]), "one way to press it");
        assert!(!keys_match("", &["F5"]));
    }

    /// The second column starts once the first holds half the rows.
    #[test]
    fn the_columns_share_the_rows() {
        assert_eq!(
            second_column(&[6, 10, 2, 9, 4, 10]),
            3,
            "18 rows left, 23 right"
        );
        assert_eq!(second_column(&[5, 5]), 1);
        assert_eq!(second_column(&[4]), 1, "one area stays on the left");
        assert_eq!(second_column(&[]), 0);
    }
}
