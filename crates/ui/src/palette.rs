//! The command palette (`ui/screens/command-palette.slint`, `docs/screens.md` § 6.19 «The command palette»): Ctrl+K or
//! the app menu open it. Empty, it lists «Recent» (the last commands run from it, kept in the settings), «Sections»
//! and «DiskDome» (the app menu's commands); typing, «Commands» (up to 8), «Settings» (up to 3) and, from two letters,
//! «Folders and files» (the 5 largest whose name holds the words, found on a worker), «Saved filters» and «Drives and
//! open folders». Every command comes from the one list (`crate::commands`), its name, shortcut, keywords and state
//! included; a word matches the start of a word of a row's name or keywords, the English keywords too in the Italian
//! interface, whatever the case and the accents. A command that cannot run now stays, below those that can, its reason
//! where its shortcut goes. The name search answers the latest text only: one runs at a time, the latest wanted waits,
//! and a result for an older text is dropped.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use diskdome_core::views::Scope;
use diskdome_core::{MatchMode, NameQuery, SharedTree, Tree, flag};
use dome_ui::menu::fold;
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, Weak};

use crate::commands::{self, APP_MENU, Command};
use crate::counting::Key;
use crate::explore_tree::read;
use crate::filters::Slot;
use crate::generated::{
    CommandReason, CommandTexts, DriveLook, DrivesApi, MainWindow, MenuEntry, MenuEntryKind,
    PaletteApi, PaletteSetting, PaletteTexts, Section, SettingsSection, TextJoin,
};
use crate::navigation::{self, Drill};
use crate::scan::POLL;
use crate::{
    context_menu, drives, explore, filters, model, settings, settings_dialog, table_cells,
};

/// «Recent»: the last commands run from the palette (§ 6.19).
pub const RECENT: usize = 5;
/// The most rows of each group while typing (§ 6.19: Commands 8, Settings 3, Folders and files 5).
const COMMANDS: usize = 8;
const SETTINGS: usize = 3;
pub const FOUND: usize = 5;
/// The most saved filters and drives listed: the spec gives no number, a short list as Folders and files'.
const SAVED: usize = 5;
const DRIVES: usize = 5;
/// The letters typed from which the palette also looks among the files, the saved filters and the drives (§ 6.19).
const FROM_LETTERS: usize = 2;

/// The ids of the rows that are not commands (a command's id never holds a colon: `Command::id`).
const ITEM_ID: &str = "item:";
const FILTER_ID: &str = "filter:";
const DRIVE_ID: &str = "drive:";
const SETTING_ID: &str = "setting:";

/// The settings the palette finds (§ 6.19: «each section of Settings and the main choices»), the section each opens and
/// the words it is found by besides its name, English ones included.
const SETTINGS_FOUND: [(PaletteSetting, SettingsSection, &str); 10] = [
    (
        PaletteSetting::General,
        SettingsSection::General,
        "general language units csv notifications",
    ),
    (
        PaletteSetting::Appearance,
        SettingsSection::Appearance,
        "appearance theme density map colours colors style names",
    ),
    (
        PaletteSetting::Scan,
        SettingsSection::Scan,
        "scan drives mode index live updates",
    ),
    (
        PaletteSetting::Columns,
        SettingsSection::Columns,
        "columns table",
    ),
    (
        PaletteSetting::FileExplorer,
        SettingsSection::FileExplorer,
        "file explorer context menu analyze",
    ),
    (
        PaletteSetting::ThemeDark,
        SettingsSection::Appearance,
        "theme dark",
    ),
    (
        PaletteSetting::ThemeLight,
        SettingsSection::Appearance,
        "theme light",
    ),
    (
        PaletteSetting::ThemeSystem,
        SettingsSection::Appearance,
        "theme system windows",
    ),
    (
        PaletteSetting::DensityNormal,
        SettingsSection::Appearance,
        "density normal",
    ),
    (
        PaletteSetting::DensityCompact,
        SettingsSection::Appearance,
        "density compact",
    ),
];

/// The words of a text as the palette compares them: folded (`dome_ui::menu::fold`: no case, no accents) and cut at
/// every character that is not a letter or a digit («Clean-up» is «clean» and «up», «Export…» is «export»).
fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether every word of `query` starts a word of one of `texts` (a row's name, its keywords), as § 6.19 matches; a
/// query with no word matches nothing.
pub fn matches(query: &str, texts: &[&str]) -> bool {
    let typed = words(query);
    let known: Vec<String> = texts.iter().flat_map(|text| words(text)).collect();
    !typed.is_empty()
        && typed
            .iter()
            .all(|word| known.iter().any(|kept| kept.starts_with(word.as_str())))
}

/// How many letters and digits `query` holds: the files are searched from `FROM_LETTERS`.
fn letters(query: &str) -> usize {
    query.chars().filter(|c| c.is_alphanumeric()).count()
}

/// The `FOUND` largest entries of `tree` whose name `query` matches, the largest first, ties in the tree's order; an
/// extra hard link of a file is left out, as the Overview's largest files leave it (its size is the first link's).
pub fn largest_named(tree: &Tree, query: &NameQuery) -> Vec<u32> {
    let mut top: Vec<(u64, u32)> = Vec::with_capacity(FOUND + 1);
    Scope::new(tree, tree.root, None).entries(|i| {
        let size = tree.size[i];
        let full = top.len() == FOUND && top.last().is_some_and(|&(kept, _)| kept >= size);
        if full || tree.flags[i] & flag::EXTRA_LINK != 0 || !query.matches(tree.name(i as u32)) {
            return;
        }
        let at = top.partition_point(|&(kept, _)| kept >= size);
        top.insert(at, (size, i as u32));
        top.truncate(FOUND);
    });
    top.into_iter().map(|(_, i)| i).collect()
}

/// `entries` with those that cannot run below those that can, each side in its order (§ 6.19: «it sinks»).
pub fn sunk(mut entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    entries.sort_by_key(|entry| entry.disabled);
    entries
}

/// A row that cannot run says its reason where its shortcut goes (§ 6.19), as well as in its tooltip.
fn reason_in_place(entry: MenuEntry) -> MenuEntry {
    if entry.disabled {
        MenuEntry {
            shortcut: entry.reason.clone(),
            ..entry
        }
    } else {
        entry
    }
}

/// `commands` as the palette's rows, from the one list's menu entries.
fn command_rows(window: &MainWindow, commands: &[Command]) -> Vec<MenuEntry> {
    commands::menu_entries(window, &[commands])
        .into_iter()
        .map(reason_in_place)
        .collect()
}

/// Adds `rows` under the section title `title`; nothing when there is no row.
fn group(entries: &mut Vec<MenuEntry>, title: SharedString, rows: Vec<MenuEntry>) {
    if rows.is_empty() {
        return;
    }
    entries.push(MenuEntry {
        kind: MenuEntryKind::Section,
        label: title,
        ..MenuEntry::default()
    });
    entries.extend(rows);
}

/// What the name search found: an entry, its name, the folder it is in and its size.
#[derive(Clone)]
struct Found {
    entry: u32,
    name: String,
    folder: String,
    size: u64,
    dir: bool,
}

/// A name search to run: the tree it reads, the drive's root path, what it is of and the text it answers.
struct Job {
    tree: SharedTree,
    root: PathBuf,
    key: Key,
    query: NameQuery,
    ticket: u64,
}

/// A name search's answer.
struct Done {
    ticket: u64,
    key: Key,
    found: Vec<Found>,
}

struct State {
    /// Raised by every text typed: a search answers only the latest.
    ticket: u64,
    query: String,
    /// The latest text's files, and what they are of (a scan replaced or edited since leaves them unchosen).
    found: Vec<Found>,
    found_key: Option<Key>,
    searches: Slot<Job>,
    worker: Option<JoinHandle<()>>,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
}

impl Default for State {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Self {
            ticket: 0,
            query: String::new(),
            found: Vec::new(),
            found_key: None,
            searches: Slot::default(),
            worker: None,
            sender,
            receiver,
        }
    }
}

thread_local! {
    // One window per thread (the app has one; each test its own thread).
    static STATE: RefCell<State> = RefCell::new(State::default());
    static TIMER: Timer = Timer::default();
}

/// The palette's rows with nothing typed (§ 6.19 «Empty»).
fn empty_rows(window: &MainWindow) -> Vec<MenuEntry> {
    let texts = window.global::<PaletteTexts>();
    let recent: Vec<Command> = settings::current(window)
        .recent_commands
        .iter()
        .filter_map(|id| Command::from_id(id))
        .take(RECENT)
        .collect();
    let sections: Vec<Command> = commands::ALL
        .iter()
        .copied()
        .filter(|command| matches!(command, Command::Section(_)))
        .collect();
    let app: Vec<Command> = APP_MENU
        .iter()
        .flat_map(|group| group.iter().copied())
        .collect();
    let mut entries = Vec::new();
    group(
        &mut entries,
        texts.get_recent(),
        command_rows(window, &recent),
    );
    group(
        &mut entries,
        texts.get_sections(),
        command_rows(window, &sections),
    );
    group(
        &mut entries,
        texts.get_diskdome(),
        command_rows(window, &app),
    );
    entries
}

/// The palette's rows for `query` (§ 6.19 «Typing»), the files found for it given.
fn typed_rows(window: &MainWindow, query: &str, found: &[Found]) -> Vec<MenuEntry> {
    let texts = window.global::<PaletteTexts>();
    let labels = window.global::<CommandTexts>();
    let matching: Vec<Command> = commands::ALL
        .iter()
        .copied()
        .filter(|command| {
            matches(
                query,
                &[
                    labels.invoke_label(command.name()).as_str(),
                    commands::keywords(*command),
                ],
            )
        })
        .collect();
    let mut entries = Vec::new();
    let mut rows = sunk(command_rows(window, &matching));
    rows.truncate(COMMANDS);
    group(&mut entries, texts.get_commands(), rows);
    group(
        &mut entries,
        texts.get_settings(),
        setting_rows(window, query),
    );
    if letters(query) >= FROM_LETTERS {
        group(&mut entries, texts.get_files(), found_rows(window, found));
        group(
            &mut entries,
            texts.get_saved_filters(),
            saved_rows(window, query),
        );
        group(&mut entries, texts.get_drives(), drive_rows(window, query));
    }
    entries
}

fn setting_rows(window: &MainWindow, query: &str) -> Vec<MenuEntry> {
    let texts = window.global::<PaletteTexts>();
    SETTINGS_FOUND
        .iter()
        .enumerate()
        .filter_map(|(at, &(setting, _, keywords))| {
            let label = texts.invoke_setting(setting);
            if !matches(query, &[label.as_str(), keywords]) {
                return None;
            }
            Some(MenuEntry {
                id: format!("{SETTING_ID}{at}").into(),
                label,
                icon: texts.get_setting_icon(),
                ..MenuEntry::default()
            })
        })
        .take(SETTINGS)
        .collect()
}

fn found_rows(window: &MainWindow, found: &[Found]) -> Vec<MenuEntry> {
    let texts = window.global::<PaletteTexts>();
    let join = window.global::<TextJoin>();
    found
        .iter()
        .map(|item| MenuEntry {
            id: format!("{ITEM_ID}{}", item.entry).into(),
            label: item.name.as_str().into(),
            hint: join.invoke_pair(
                item.folder.as_str().into(),
                table_cells::size_text(item.size as f64).into(),
            ),
            icon: if item.dir {
                texts.get_folder_icon()
            } else {
                texts.get_file_icon()
            },
            ..MenuEntry::default()
        })
        .collect()
}

/// The saved filters whose name or filters match; they apply to a scan, so without one shown they wait with its
/// reason.
fn saved_rows(window: &MainWindow, query: &str) -> Vec<MenuEntry> {
    let texts = window.global::<PaletteTexts>();
    let scanned = navigation::shown_drive(window).is_some();
    let reason = window
        .global::<CommandTexts>()
        .invoke_reason(CommandReason::ScanFirst);
    settings::current(window)
        .saved_filters
        .iter()
        .enumerate()
        .filter(|(_, filter)| matches(query, &[filter.name.as_str(), filter.written.as_str()]))
        .take(SAVED)
        .map(|(at, filter)| {
            reason_in_place(MenuEntry {
                id: format!("{FILTER_ID}{at}").into(),
                label: filter.name.as_str().into(),
                hint: filter.written.as_str().into(),
                icon: texts.get_filter_icon(),
                disabled: !scanned,
                reason: if scanned {
                    SharedString::new()
                } else {
                    reason.clone()
                },
                ..MenuEntry::default()
            })
        })
        .collect()
}

/// The drives' and open folders' tabs and the «+» menu's drives whose name, label or path match.
fn drive_rows(window: &MainWindow, query: &str) -> Vec<MenuEntry> {
    let api = window.global::<DrivesApi>();
    let look = window.global::<DriveLook>();
    api.get_tabs()
        .iter()
        .chain(api.get_picker_drives().iter())
        .filter(|drive| matches(query, &[drives::title(drive).as_str(), drive.path.as_str()]))
        .take(DRIVES)
        .map(|drive| MenuEntry {
            id: format!("{DRIVE_ID}{}", drive.path).into(),
            label: drives::title(&drive).into(),
            hint: if drives::opened_path(&drive) {
                drive.path.clone()
            } else {
                SharedString::new()
            },
            icon: look.invoke_icon(drive.kind),
            ..MenuEntry::default()
        })
        .collect()
}

/// Lists the palette's rows for the text and the files found now.
fn show(window: &MainWindow) {
    let (query, found) = STATE.with_borrow(|state| (state.query.clone(), state.found.clone()));
    let entries = if query.trim().is_empty() {
        empty_rows(window)
    } else {
        typed_rows(window, &query, &found)
    };
    window.global::<PaletteApi>().set_entries(model(entries));
}

/// The text typed changed: the rows follow at once, the files once their search answers.
fn searched(window: &MainWindow, text: &str) {
    let ticket = STATE.with_borrow_mut(|state| {
        state.ticket += 1;
        state.query = text.to_owned();
        state.found.clear();
        state.found_key = None;
        state.ticket
    });
    show(window);
    if let Some(job) = name_search(window, text, ticket) {
        start(window, job);
    }
}

/// The name search `text` asks for on the drive shown, from `FROM_LETTERS`; none without a scan shown.
fn name_search(window: &MainWindow, text: &str, ticket: u64) -> Option<Job> {
    if letters(text) < FROM_LETTERS {
        return None;
    }
    let drive = navigation::shown_drive(window)?;
    let tree = explore::with_scan(&drive.name, |tree, _| tree.clone())?;
    let query = NameQuery::new(text.trim(), MatchMode::Words, false).ok()?;
    Some(Job {
        key: Key::new(&drive.name, &tree, None),
        tree,
        root: PathBuf::from(drive.path.as_str()),
        query,
        ticket,
    })
}

/// Runs `job` now when no search runs, else when the running one ends (`poll`).
fn start(window: &MainWindow, job: Job) {
    STATE.with_borrow_mut(|state| {
        if let Some(now) = state.searches.want(job) {
            state.worker = Some(spawn(now, state.sender.clone()));
        }
    });
    let weak = window.as_weak();
    TIMER.with(|timer| {
        if !timer.running() {
            timer.start(TimerMode::Repeated, POLL, move || poll(&weak));
        }
    });
}

/// Runs `job` on a worker, which sends what it found to the poll.
fn spawn(job: Job, sender: Sender<Done>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let found = {
            let tree = read(&job.tree);
            largest_named(&tree, &job.query)
                .into_iter()
                .map(|entry| Found {
                    entry,
                    name: tree.name(entry).to_owned(),
                    folder: context_menu::full_path(&job.root, &tree, tree.parent[entry as usize])
                        .display()
                        .to_string(),
                    size: tree.size[entry as usize],
                    dir: tree.is_dir(entry),
                })
                .collect()
        };
        let done = Done {
            ticket: job.ticket,
            key: job.key,
            found,
        };
        if sender.send(done).is_err() {
            eprintln!("palette: found files for a window that has closed");
        }
    })
}

/// Every `POLL` while a search runs: one that ended starts the one waiting, and the latest text's answer is shown; an
/// older text's is dropped. The timer stops with the last search.
fn poll(weak: &Weak<MainWindow>) {
    let answered = STATE.with_borrow_mut(|state| {
        // Read before the channel: a worker that ended after the read has sent its answer by then.
        let ended = state.worker.as_ref().is_none_or(JoinHandle::is_finished);
        let done: Vec<Done> = state.receiver.try_iter().collect();
        if ended {
            state.worker = state
                .searches
                .ended()
                .map(|next| spawn(next, state.sender.clone()));
        }
        if state.worker.is_none() {
            TIMER.with(Timer::stop);
        }
        let ticket = state.ticket;
        let Some(latest) = done.into_iter().find(|done| done.ticket == ticket) else {
            return false;
        };
        state.found = latest.found;
        state.found_key = Some(latest.key);
        true
    });
    if answered && let Some(window) = weak.upgrade() {
        show(&window);
    }
}

/// The row `id` chosen (`PaletteApi.chosen`, once the palette has closed): a command runs and joins «Recent»; an item
/// opens Explore with it selected; a saved filter applies; a drive opens its tab; a setting opens Settings on its
/// section (§ 6.19 «Keys»).
fn chosen(window: &MainWindow, id: &str) {
    if let Some(entry) = id.strip_prefix(ITEM_ID) {
        if let Ok(entry) = entry.parse() {
            select_found(window, entry);
        }
    } else if let Some(at) = id.strip_prefix(FILTER_ID) {
        let saved = settings::current(window).saved_filters;
        if let Some(filter) = at.parse::<usize>().ok().and_then(|at| saved.get(at)) {
            filters::put_chips(window, &filter.written);
        }
    } else if let Some(path) = id.strip_prefix(DRIVE_ID) {
        drives::open_folder(window, Path::new(path));
    } else if let Some(at) = id.strip_prefix(SETTING_ID) {
        if let Some((_, section, _)) = at
            .parse::<usize>()
            .ok()
            .and_then(|at| SETTINGS_FOUND.get(at))
        {
            settings_dialog::open(window, *section);
        }
    } else if let Some(command) = Command::from_id(id) {
        settings::update(window, |settings| {
            settings::push_recent(&mut settings.recent_commands, id, RECENT, |a, b| a == b);
        });
        commands::run(window, command);
    }
}

/// Explore with `entry` selected, if the files found are still of the scan shown as it is.
fn select_found(window: &MainWindow, entry: u32) {
    let Some(key) = STATE.with_borrow(|state| state.found_key.clone()) else {
        return;
    };
    let shown = navigation::shown_drive(window).is_some_and(|drive| drive.name == key.drive);
    let current = explore::with_scan(&key.drive, |tree, _| key.is_of(&key.drive, tree, None));
    if shown && current == Some(true) {
        navigation::drill(
            window,
            Drill {
                section: Section::Explore,
                filter: None,
                select: Some(entry),
                zoom: None,
            },
        );
    }
}

/// Opens the palette empty.
fn open(window: &MainWindow) {
    let api = window.global::<PaletteApi>();
    api.set_query(SharedString::new());
    searched(window, "");
    api.set_open_asked(api.get_open_asked() + 1);
}

/// Wires the palette: Ctrl+K and the app menu's «Command palette» (after `commands::install`, which clears the
/// handlers), the text typed and the row chosen.
pub fn install(window: &MainWindow) {
    STATE.set(State::default());
    commands::on(Command::Palette, Box::new(open));
    let api = window.global::<PaletteApi>();
    let weak = window.as_weak();
    api.on_searched(move |text| {
        if let Some(window) = weak.upgrade() {
            searched(&window, &text);
        }
    });
    let weak = window.as_weak();
    api.on_chosen(move |id| {
        if let Some(window) = weak.upgrade() {
            chosen(&window, &id);
        }
    });
    commands::refresh(window);
}

#[cfg(test)]
mod tests {
    use diskdome_core::{MatchMode, NameQuery};

    use super::{FOUND, largest_named, matches, sunk};
    use crate::generated::MenuEntry;
    use crate::test_tree::{add, empty};

    /// § 6.19: a word matches the start of a word of the name or of the keywords, whatever the case and the accents.
    #[test]
    fn a_word_matches_the_start_of_a_word_ignoring_case_and_accents() {
        assert!(matches("exp", &["Export…", ""]));
        assert!(matches("EXPORT", &["Export…", ""]));
        assert!(matches("perche", &["Perché no", ""]));
        assert!(matches("up", &["Clean-up", ""]), "a dash starts a word");
        assert!(!matches("port", &["Export…", ""]), "only at a word's start");
        assert!(matches("scan fold", &["Scan a folder…", ""]), "every word");
        assert!(!matches("scan drive", &["Scan a folder…", ""]));
        assert!(!matches("", &["Export…", ""]), "no word, no match");
        assert!(!matches(" … ", &["Export…", ""]));
    }

    /// § 6.19: the English keywords find a command in the Italian interface.
    #[test]
    fn the_english_keywords_match_in_the_italian_interface() {
        assert!(matches("rename", &["Rinomina", "rename"]));
        assert!(matches("rin", &["Rinomina", "rename"]));
        assert!(matches(
            "cestino",
            &["Sposta nel Cestino", "delete recycle bin trash"]
        ));
        assert!(matches(
            "trash",
            &["Sposta nel Cestino", "delete recycle bin trash"]
        ));
    }

    /// § 6.19: a command that cannot run sinks below those that can, each side keeping its order.
    #[test]
    fn a_disabled_row_sinks_below_the_enabled_ones() {
        let row = |label: &str, disabled: bool| MenuEntry {
            label: label.into(),
            disabled,
            ..MenuEntry::default()
        };
        let labels: Vec<String> = sunk(vec![
            row("a", true),
            row("b", false),
            row("c", true),
            row("d", false),
        ])
        .iter()
        .map(|entry| entry.label.to_string())
        .collect();
        assert_eq!(labels, ["b", "d", "a", "c"]);
    }

    /// § 6.19: the `FOUND` largest whose name holds the words, folders and files, the largest first.
    #[test]
    fn the_largest_items_whose_name_holds_the_words_are_found() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let photos = add(&mut tree, "Photos", root, 0, true);
        let mut named = Vec::new();
        for (at, size) in [10, 70, 30, 60, 20, 50, 40].into_iter().enumerate() {
            named.push(add(
                &mut tree,
                &format!("photo{at}.jpg"),
                photos,
                size,
                false,
            ));
        }
        add(&mut tree, "notes.txt", root, 1000, false);
        tree.finish(root);
        let query = NameQuery::new("photo", MatchMode::Words, false).expect("words");
        let found = largest_named(&tree, &query);
        assert_eq!(found.len(), FOUND);
        // «Photos» holds every photo, 280 bytes: the largest; then 70, 60, 50, 40.
        assert_eq!(found, [photos, named[1], named[3], named[5], named[6]]);
        let none = NameQuery::new("zzz", MatchMode::Words, false).expect("words");
        assert!(largest_named(&tree, &none).is_empty());
    }
}
