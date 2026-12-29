//! The keyboard shortcuts dialog (`ui/screens/shortcuts-dialog.slint`, `docs/screens.md` § 6.19 «Keyboard
//! shortcuts», § 6.2): Ctrl+\ or the app menu open it. Every command with a shortcut, from the one list
//! (`crate::commands`), and the keys of § 6.2 that no command has (the table's, the map's, the selection's), by area in
//! two columns, each row the action and its keys one cap each in the interface's words. The search keeps the rows whose
//! action has a word starting with each word typed, or whose keys start as typed («ctrl+e», «f5»).

use dome_ui::menu::fold;
use slint::{ComponentHandle, Model, SharedString};

use crate::commands::{self, ALL, Command};
use crate::generated::{
    CommandTexts, MainWindow, ShortcutArea, ShortcutGroup, ShortcutKey, ShortcutRow, ShortcutsApi,
    ShortcutsTexts,
};
use crate::{model, palette};

/// Between the keys of a shortcut, as `commands::shortcut_text` writes them («Ctrl+Maiusc+E»).
const JOIN: char = '+';

/// § 6.19's areas, in the dialog's order.
const AREAS: [ShortcutArea; 6] = [
    ShortcutArea::General,
    ShortcutArea::Drives,
    ShortcutArea::Search,
    ShortcutArea::Explore,
    ShortcutArea::Selection,
    ShortcutArea::Files,
];

/// § 6.2's keys that no command has, and their area.
const OTHER_KEYS: [(ShortcutKey, ShortcutArea); 10] = [
    (ShortcutKey::NextZone, ShortcutArea::General),
    (ShortcutKey::MoveInTable, ShortcutArea::Explore),
    (ShortcutKey::ExpandCollapse, ShortcutArea::Explore),
    (ShortcutKey::ExpandSubtree, ShortcutArea::Explore),
    (ShortcutKey::SortColumn, ShortcutArea::Explore),
    (ShortcutKey::TableHeader, ShortcutArea::Explore),
    (ShortcutKey::MapUp, ShortcutArea::Explore),
    (ShortcutKey::SelectLevel, ShortcutArea::Selection),
    (ShortcutKey::Escape, ShortcutArea::Selection),
    (ShortcutKey::ContextMenu, ShortcutArea::Selection),
];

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

/// One shortcut, before it is shown: its area, what it does and its keys.
struct Shortcut {
    area: ShortcutArea,
    action: SharedString,
    keys: Vec<SharedString>,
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
            keys: commands::shortcut_text(window, command)
                .split(JOIN)
                .map(SharedString::from)
                .collect(),
        });
    let others = OTHER_KEYS.iter().map(|&(key, area)| Shortcut {
        area,
        action: texts.invoke_label(key),
        keys: texts.invoke_keys(key).iter().collect(),
    });
    commands.chain(others).collect()
}

/// Whether `keys` (one cap each) are what `query` types: the caps joined with `+` start with it («ctrl+e» is Ctrl+E,
/// not Ctrl+Maiusc+E; «ctrl» every Ctrl shortcut), or, for a single key typed, one of the caps is it («f5»); whatever the
/// case, the accents and the spaces.
pub fn keys_match(query: &str, keys: &[&str]) -> bool {
    let typed: String = fold(query).chars().filter(|c| !c.is_whitespace()).collect();
    if typed.is_empty() {
        return false;
    }
    let caps: Vec<String> = keys.iter().map(|key| fold(key)).collect();
    caps.join(&JOIN.to_string()).starts_with(&typed)
        || (!typed.contains(JOIN) && caps.iter().any(|cap| *cap == typed))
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
                let keys: Vec<&str> = shortcut.keys.iter().map(SharedString::as_str).collect();
                !searching
                    || palette::matches(query, &[shortcut.action.as_str()])
                    || keys_match(query, &keys)
            })
            .map(|shortcut| ShortcutRow {
                action: shortcut.action.clone(),
                spoken: shortcut
                    .keys
                    .iter()
                    .map(SharedString::as_str)
                    .collect::<Vec<_>>()
                    .join(&JOIN.to_string())
                    .into(),
                keys: model(shortcut.keys.clone()),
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
