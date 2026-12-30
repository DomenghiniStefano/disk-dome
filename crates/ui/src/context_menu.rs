//! The selected items' verbs and what shows them (`ui/screens/item-menu.slint`, `ui/screens/selection-bar.slint`,
//! `ui/screens/open-many-dialog.slint`, `docs/screens.md` § 6.1, § 6.3, § 6.5, § 6.13): the menu of the selected items
//! in § 6.3's order, from the command list (`crate::commands`, one list for every menu), with a header line for several
//! items; Explore's bar and the status bar counting the selection; and the read-only verbs, registered as the
//! commands' handlers: Open (asking above 10 items), Open in a new tab (`drives::open_folder`), Show in File Explorer,
//! Open terminal here, Properties, Copy, the copy verbs and Zoom here (the Bin and Delete are `crate::file_actions`',
//! Rename and Move to… `crate::rename_move`'s). Cut and Paste keep no handler, so they stay disabled with their reason
//! until their cards. Every verb
//! runs with the user's own rights (rule 4) and reaches Windows through the [`Shell`] [`use_shell`] gave: the system's
//! only from the app's `main`, a silent one everywhere else, so no test opens a window or touches the session's
//! clipboard.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use diskdome_core::{SharedTree, Tree, category_of};
use diskdome_platform::clipboard::ClipEffect;
use diskdome_platform::places::system_places;
use diskdome_platform::shell::{ShellCause, ShellError};
use diskdome_platform::windows_tools::WindowsTool;
use slint::{ComponentHandle, Weak};

use crate::commands::{self, Command};
use crate::explore_selection::{self, SelectionSummary, summary, top_level};
use crate::explore_tree::read;
use crate::file_types::ui_category;
use crate::generated::{
    CommandReason, ExploreApi, MainWindow, MenuEntry, MenuEntryKind, NoticeData, NoticeWhat,
    SelectionApi, SelectionTexts, ShellApi, ShellProblem, ShellVerb,
};
use crate::scan_time::local_at;
use crate::table_cells::{count_text, size_text, whole_count_text};
use crate::{explore, model, navigation, notices, to_int};

/// The menu of the selected items in Explorer's order (§ 6.3), its groups apart.
const MENU: &[&[Command]] = &[
    &[
        Command::Open,
        Command::OpenInNewTab,
        Command::ShowInExplorer,
        Command::OpenTerminal,
        Command::Properties,
    ],
    &[
        Command::Copy,
        Command::CopyPath,
        Command::CopyName,
        Command::CopyParent,
        Command::CopyList,
        Command::ExportSelection,
    ],
    &[
        Command::Rescan,
        Command::ZoomHere,
        Command::ShowInTree,
        Command::FilterExtension,
        Command::FilterFolder,
    ],
    &[
        Command::Rename,
        Command::MoveTo,
        Command::Cut,
        Command::Paste,
    ],
    &[Command::Recycle, Command::DeletePermanently],
];

/// The verbs that need one item (§ 6.1, § 6.13): disabled with «One item at a time» for several. Properties too: the
/// shell's Properties shows one item.
const ONE_ITEM: &[Command] = &[
    Command::OpenInNewTab,
    Command::OpenTerminal,
    Command::Properties,
    Command::Rescan,
    Command::ZoomHere,
    Command::Rename,
];

/// Open opens up to this many items without asking (§ 6.5, decision 24).
const OPEN_WITHOUT_ASKING: usize = 10;

/// Between two lines of a copied text: Windows' own.
pub(crate) const LINE: &str = "\r\n";
/// Between two cells of a copied list, which spreadsheets split on.
pub(crate) const CELL: &str = "\t";

/// What Windows answered a verb: its cause when it did not run it.
pub type Done = Result<(), ShellError>;
/// A verb on one path or several.
type OnPath = Box<dyn Fn(&Path) -> Done>;
type OnPaths = Box<dyn Fn(&[PathBuf]) -> Done>;
type OnFiles = Box<dyn Fn(&[PathBuf], ClipEffect) -> Done>;
/// A command and the verb that runs it.
type Handler = (Command, fn(&MainWindow));

/// How the verbs reach Windows. Only the app's `main` gives the system's (`main_window::run`); every other path (the
/// tests' windows, `install`) keeps [`Shell::silent`] unless a test gives its own fake: Explorer, a terminal or
/// Properties would take the owner's focus, and the clipboard is the session's.
pub struct Shell {
    pub open: OnPath,
    pub show_in_explorer: OnPaths,
    pub properties: OnPath,
    pub open_terminal: OnPath,
    pub set_text: Box<dyn Fn(&str) -> Done>,
    pub set_files: OnFiles,
    /// A tool of Windows, from the Overview's Windows' space (§ 4.5); `false` when it did not open.
    pub open_tool: Box<dyn Fn(WindowsTool) -> bool>,
}

impl Shell {
    /// Windows' shell, clipboard and tools.
    pub fn system() -> Self {
        use diskdome_platform::{clipboard, shell, windows_tools};
        Self {
            open: Box::new(shell::open),
            show_in_explorer: Box::new(shell::show_in_explorer),
            properties: Box::new(shell::properties),
            open_terminal: Box::new(shell::open_terminal),
            set_text: Box::new(clipboard::set_text),
            set_files: Box::new(clipboard::set_files),
            open_tool: Box::new(windows_tools::open),
        }
    }

    /// A shell that does nothing.
    pub fn silent() -> Self {
        Self {
            open: Box::new(|_: &Path| Ok(())),
            show_in_explorer: Box::new(|_: &[PathBuf]| Ok(())),
            properties: Box::new(|_: &Path| Ok(())),
            open_terminal: Box::new(|_: &Path| Ok(())),
            set_text: Box::new(|_: &str| Ok(())),
            set_files: Box::new(|_: &[PathBuf], _: ClipEffect| Ok(())),
            open_tool: Box::new(|_: WindowsTool| true),
        }
    }
}

/// The platform's cause as the interface words it; none for a cancel, the user's own choice, which is never said.
fn problem_of(cause: ShellCause) -> Option<ShellProblem> {
    match cause {
        ShellCause::NotFound => Some(ShellProblem::NotFound),
        ShellCause::NoProgram => Some(ShellProblem::NoProgram),
        ShellCause::AccessDenied => Some(ShellProblem::AccessDenied),
        ShellCause::ClipboardBusy => Some(ShellProblem::ClipboardBusy),
        ShellCause::Cancelled => None,
        ShellCause::Other => Some(ShellProblem::Other),
    }
}

/// Says in the window's notice that Windows did not run `verb` (§ 6.14), when `done` failed: the notice says the title,
/// the cause and what to do, its details Windows' own message, which goes to the log too and never into a sentence. A
/// cancel (a UAC prompt declined, Windows' own dialog closed) is the user's choice: the log only.
pub(crate) fn report(window: &MainWindow, verb: ShellVerb, done: Done) {
    let Err(error) = done else {
        return;
    };
    let message = error.message();
    eprintln!(
        "context menu: Windows did not run {verb:?}: {:?} {message}",
        error.cause
    );
    let Some(problem) = problem_of(error.cause) else {
        return;
    };
    let api = window.global::<ShellApi>();
    api.set_verb(verb);
    api.set_problem(problem);
    api.set_message(message.into());
    notices::show(
        window,
        NoticeData {
            what: NoticeWhat::ShellFailed,
            verb,
            problem,
            ..Default::default()
        },
    );
}

thread_local! {
    static SHELL: RefCell<Rc<Shell>> = RefCell::new(Rc::new(Shell::silent()));
    /// The items of the selection last shown, which the verbs' states read (`blocker`).
    static ITEMS: Cell<usize> = const { Cell::new(0) };
    /// A refresh is scheduled.
    static DUE: Cell<bool> = const { Cell::new(false) };
    /// What Open waits to open until the question is answered (§ 6.5).
    static TO_OPEN: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Makes `shell` the one the verbs reach, on this thread.
pub fn use_shell(shell: Shell) {
    SHELL.set(Rc::new(shell));
}

pub(crate) fn shell() -> Rc<Shell> {
    SHELL.with_borrow(Rc::clone)
}

/// What keeps a verb on the selected items from running now (§ 6.13): nothing selected, or several items for a verb of
/// one. `None` for a command that is not such a verb, or can run.
pub(crate) fn blocker(command: Command) -> Option<CommandReason> {
    if !MENU.iter().any(|group| group.contains(&command)) {
        return None;
    }
    match ITEMS.get() {
        0 => Some(CommandReason::SelectFirst),
        1 => None,
        _ => ONE_ITEM
            .contains(&command)
            .then_some(CommandReason::OneAtATime),
    }
}

/// The header row of «Copy the selection as a list», in the interface's language.
pub struct ListTexts {
    pub name: String,
    pub folder: String,
    pub size: String,
    pub bytes: String,
    pub allocated: String,
    pub modified: String,
}

impl ListTexts {
    fn of(texts: &SelectionTexts<'_>) -> Self {
        Self {
            name: texts.get_name_title().into(),
            folder: texts.get_folder_title().into(),
            size: texts.get_size_title().into(),
            bytes: texts.get_bytes_title().into(),
            allocated: texts.get_allocated_title().into(),
            modified: texts.get_modified_title().into(),
        }
    }
}

/// The path of `entry` of a scan of `root`.
pub(crate) fn full_path(root: &Path, tree: &Tree, entry: u32) -> PathBuf {
    if entry == tree.root {
        root.to_path_buf()
    } else {
        root.join(tree.path(entry, MAIN_SEPARATOR))
    }
}

/// The folder `entry` is in (the root's is the root).
fn parent_of(tree: &Tree, entry: u32) -> u32 {
    tree.parent
        .get(entry as usize)
        .copied()
        .unwrap_or(tree.root)
}

/// «Copy the selection as a list» (§ 6.3): a tab-separated table with a header row, then one row per item of
/// `entries` in their order, nested items counted once: name, folder, size as shown (in the units setting), exact
/// bytes, bytes allocated, modified (ISO 8601 local date and time, empty when unknown). Paths are whole, however long.
pub fn copy_list(tree: &Tree, root: &Path, entries: &[u32], texts: &ListTexts) -> String {
    let header = [
        texts.name.as_str(),
        &texts.folder,
        &texts.size,
        &texts.bytes,
        &texts.allocated,
        &texts.modified,
    ]
    .join(CELL);
    let rows = top_level(tree, entries).into_iter().map(|entry| {
        let at = entry as usize;
        let (name, folder) = if entry == tree.root {
            (root.display().to_string(), String::new())
        } else {
            let folder = full_path(root, tree, parent_of(tree, entry));
            (tree.name(entry).to_owned(), folder.display().to_string())
        };
        let modified = match tree.mtime[at] {
            0 => String::new(),
            unix => {
                let unix = i64::from(unix);
                local_at(unix).exact_text()
            }
        };
        [
            name,
            folder,
            size_text(tree.size[at] as f64),
            tree.size[at].to_string(),
            tree.alloc_bytes(entry).to_string(),
            modified,
        ]
        .join(CELL)
    });
    std::iter::once(header)
        .chain(rows)
        .collect::<Vec<_>>()
        .join(LINE)
}

/// The selection a verb acts on: the drive's root, its scan, and its items (nested ones counted once) in the order on
/// screen.
struct Target {
    root: PathBuf,
    tree: SharedTree,
    items: Vec<u32>,
}

impl Target {
    /// The selection of the scan shown; none with nothing selected.
    fn now(window: &MainWindow) -> Option<Self> {
        let drive = navigation::shown_drive(window)?;
        let shown = explore_selection::shown::<MainWindow>()?;
        let items = top_level(&read(&shown.tree), &shown.entries);
        (!items.is_empty()).then(|| Self {
            root: crate::scan::root_of(&drive),
            tree: shown.tree,
            items,
        })
    }

    /// One text per item.
    fn each(&self, text: impl Fn(&Tree, u32) -> String) -> Vec<String> {
        let tree = read(&self.tree);
        self.items.iter().map(|&entry| text(&tree, entry)).collect()
    }

    fn paths(&self) -> Vec<PathBuf> {
        let tree = read(&self.tree);
        self.items
            .iter()
            .map(|&entry| full_path(&self.root, &tree, entry))
            .collect()
    }

    /// The first item's folder: the item itself, or the file's folder.
    fn folder(&self) -> PathBuf {
        let tree = read(&self.tree);
        let entry = self.items[0];
        let folder = if tree.is_dir(entry) {
            entry
        } else {
            parent_of(&tree, entry)
        };
        full_path(&self.root, &tree, folder)
    }
}

/// Puts `lines` on the clipboard, one per line; a failure is said as `verb`'s.
fn copy_lines(window: &MainWindow, verb: ShellVerb, lines: &[String]) {
    report(window, verb, (shell().set_text)(&lines.join(LINE)));
}

/// Opens each of `paths` with its program, every one tried; the first that does not open is said.
fn open_all(window: &MainWindow, paths: &[PathBuf]) {
    let shell = shell();
    let done = paths
        .iter()
        .map(|path| (shell.open)(path))
        .fold(Ok(()), Result::and);
    report(window, ShellVerb::Open, done);
}

/// Open (§ 6.5): up to 10 items at once, more after the question.
fn open(window: &MainWindow) {
    let Some(target) = Target::now(window) else {
        return;
    };
    let paths = target.paths();
    if paths.len() <= OPEN_WITHOUT_ASKING {
        open_all(window, &paths);
        return;
    }
    let api = window.global::<SelectionApi>();
    api.set_open_many_count(to_int(paths.len()));
    TO_OPEN.set(paths);
    api.set_open_many_shown(true);
}

/// Show in File Explorer: one window per folder, its items selected (§ 6.1).
fn show_in_explorer(window: &MainWindow) {
    if let Some(target) = Target::now(window) {
        report(
            window,
            ShellVerb::ShowInExplorer,
            show_paths(&target.paths()),
        );
    }
}

/// Shows `paths` in File Explorer, one window per folder, each item selected (also what a delete could not do,
/// `crate::file_actions`, which keeps its own failure's notice in place of this one's).
pub(crate) fn show_paths(paths: &[PathBuf]) -> Done {
    (shell().show_in_explorer)(paths)
}

/// Open terminal here: in the folder, or in the file's folder.
fn open_terminal(window: &MainWindow) {
    let Some(target) = Target::now(window) else {
        return;
    };
    report(
        window,
        ShellVerb::OpenTerminal,
        (shell().open_terminal)(&target.folder()),
    );
}

/// Open in a new tab (§ 6.16): the folder, or the file's folder, walked in a closable tab of its own.
fn open_in_new_tab(window: &MainWindow) {
    if let Some(target) = Target::now(window) {
        crate::drives::open_folder(window, &target.folder());
    }
}

/// Windows' Properties of the item.
fn properties(window: &MainWindow) {
    if let Some(path) = Target::now(window).and_then(|target| target.paths().into_iter().next()) {
        report(window, ShellVerb::Properties, (shell().properties)(&path));
    }
}

/// Copy (Ctrl+C): the files, as File Explorer copies them (§ 6.5).
fn copy(window: &MainWindow) {
    if let Some(target) = Target::now(window) {
        report(
            window,
            ShellVerb::Copy,
            (shell().set_files)(&target.paths(), ClipEffect::Copy),
        );
    }
}

/// Copy full path: one per line (§ 6.3).
fn copy_path(window: &MainWindow) {
    if let Some(target) = Target::now(window) {
        let lines: Vec<String> = target
            .paths()
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        copy_lines(window, ShellVerb::CopyPath, &lines);
    }
}

/// Copy name: one per line.
fn copy_name(window: &MainWindow) {
    if let Some(target) = Target::now(window) {
        copy_lines(
            window,
            ShellVerb::Copy,
            &target.each(|tree, entry| tree.name(entry).to_owned()),
        );
    }
}

/// Copy parent folder: one per line, each folder once (§ 6.3).
fn copy_parent(window: &MainWindow) {
    let Some(target) = Target::now(window) else {
        return;
    };
    let lines: Vec<String> = {
        let tree = read(&target.tree);
        let mut seen = BTreeSet::new();
        target
            .items
            .iter()
            .map(|&entry| parent_of(&tree, entry))
            .filter(|&folder| seen.insert(folder))
            .map(|folder| full_path(&target.root, &tree, folder).display().to_string())
            .collect()
    };
    copy_lines(window, ShellVerb::Copy, &lines);
}

/// Copy the selection as a list (§ 6.3), and the notice «12 rows copied».
fn copy_list_verb(window: &MainWindow) {
    let Some(target) = Target::now(window) else {
        return;
    };
    let texts = ListTexts::of(&window.global::<SelectionTexts>());
    let list = copy_list(&read(&target.tree), &target.root, &target.items, &texts);
    if let Err(error) = (shell().set_text)(&list) {
        report(window, ShellVerb::Copy, Err(error));
        return;
    }
    let rows = target.items.len() as u64;
    notices::show(
        window,
        NoticeData {
            what: NoticeWhat::RowsCopied,
            count: i32::try_from(rows).unwrap_or(i32::MAX),
            count_text: whole_count_text(rows).into(),
            ..Default::default()
        },
    );
}

/// Zoom here in the map: to the folder, or the file's folder (§ 4.4).
fn zoom_here(window: &MainWindow) {
    if let Some(drive) = navigation::shown_drive(window)
        && let Some(target) = Target::now(window)
    {
        explore::zoom_to(window, &drive.name, target.items[0]);
    }
}

/// The menu of the selected items: «2 items · 349 GB» over it for several (§ 6.1), then § 6.3's groups.
fn menu(window: &MainWindow, picked: SelectionSummary) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    if picked.count > 1 {
        entries.push(MenuEntry {
            kind: MenuEntryKind::Section,
            label: window.global::<SelectionTexts>().invoke_items(
                to_int(picked.count),
                whole_count_text(picked.count as u64).into(),
                size_text(picked.bytes as f64).into(),
            ),
            ..Default::default()
        });
    }
    entries.extend(commands::menu_entries(window, MENU));
    entries
}

/// `command` as the bar's button shows it.
fn button(window: &MainWindow, command: Command) -> MenuEntry {
    commands::menu_entries(window, &[&[command]])
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// Shows the selection now in Explore's bar, the status bar and the menus (§ 2.1, § 6.1, § 6.3); the verbs' states
/// follow it.
pub fn refresh(window: &MainWindow) {
    let api = window.global::<SelectionApi>();
    let picked = match explore_selection::shown::<MainWindow>() {
        Some(shown) => {
            let places = navigation::shown_drive(window)
                .map(|drive| system_places(&crate::scan::root_of(&drive).display().to_string()))
                .unwrap_or_default();
            let tree = read(&shown.tree);
            let picked = summary(&tree, &shown.entries, &places);
            if picked.count == 1
                && let Some(&only) = top_level(&tree, &shown.entries).first()
            {
                api.set_name(tree.name(only).into());
                api.set_folder(tree.is_dir(only));
                api.set_category(ui_category(category_of(tree.name(only))));
            }
            let files = u64::from(tree.files_inside(tree.root).unwrap_or(0));
            api.set_files(i32::try_from(files).unwrap_or(i32::MAX));
            api.set_files_text(count_text(files).into());
            picked
        }
        None => SelectionSummary::default(),
    };
    ITEMS.set(picked.count);
    api.set_count(to_int(picked.count));
    api.set_count_text(whole_count_text(picked.count as u64).into());
    api.set_size_text(size_text(picked.bytes as f64).into());
    api.set_included(to_int(picked.included));
    api.set_system(to_int(picked.system));
    api.set_show(button(window, Command::ShowInExplorer));
    api.set_recycle(button(window, Command::Recycle));
    api.set_menu_entries(model(menu(window, picked)));
    crate::filters::show_hidden(window);
}

/// Refreshes once the event loop is free: Explore's state is borrowed while it shows a selection.
fn refresh_soon(window: Weak<MainWindow>) {
    if DUE.replace(true) {
        return;
    }
    slint::Timer::single_shot(Duration::ZERO, move || {
        DUE.set(false);
        if let Some(window) = window.upgrade() {
            refresh(&window);
        }
    });
}

/// Wires the selected items' verbs as the commands' handlers (after `commands::install`, which clears them), the menu
/// asked for on the table and the map, the bar's «Clear selection», the question before opening many items, and
/// shows the selection whenever Explore does. The verbs reach the silent shell until `use_shell` gives another.
pub fn install(window: &MainWindow) {
    use_shell(Shell::silent());
    let verbs: [Handler; 11] = [
        (Command::Open, open),
        (Command::OpenInNewTab, open_in_new_tab),
        (Command::ShowInExplorer, show_in_explorer),
        (Command::OpenTerminal, open_terminal),
        (Command::Properties, properties),
        (Command::Copy, copy),
        (Command::CopyPath, copy_path),
        (Command::CopyName, copy_name),
        (Command::CopyParent, copy_parent),
        (Command::CopyList, copy_list_verb),
        (Command::ZoomHere, zoom_here),
    ];
    for (command, verb) in verbs {
        commands::on(command, Box::new(verb));
    }

    let weak = window.as_weak();
    explore_selection::on_shown(move || refresh_soon(weak.clone()));

    let weak = window.as_weak();
    window
        .global::<ExploreApi>()
        .on_item_menu_requested(move |_source, x, y| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            // The press that opened it may have just changed the selection: its refresh is still due.
            refresh(&window);
            let api = window.global::<SelectionApi>();
            api.set_menu_x(x);
            api.set_menu_y(y);
            api.set_menu_requested(api.get_menu_requested().wrapping_add(1));
        });

    let api = window.global::<SelectionApi>();
    let weak = window.as_weak();
    api.on_clear_requested(move || {
        if let Some(window) = weak.upgrade()
            && let Some(drive) = navigation::shown_drive(&window)
        {
            explore::select(&window, &drive.name, &[]);
        }
    });
    let weak = window.as_weak();
    api.on_open_many_answered(move |open| {
        let paths = TO_OPEN.take();
        if open && let Some(window) = weak.upgrade() {
            open_all(&window, &paths);
        }
    });
    refresh(window);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ListTexts, copy_list};
    use crate::table_cells::size_text;
    use crate::test_tree::{add, empty};

    fn texts() -> ListTexts {
        ListTexts {
            name: "Name".to_owned(),
            folder: "Folder".to_owned(),
            size: "Size".to_owned(),
            bytes: "Bytes".to_owned(),
            allocated: "Allocated".to_owned(),
            modified: "Modified".to_owned(),
        }
    }

    /// § 6.3: a header row, then one row per item in the order given, the nested one counted once with its folder;
    /// sizes as shown and in exact bytes, the date in ISO 8601, empty when the file system has none.
    #[test]
    fn the_list_has_a_header_and_one_row_per_item_counted_once() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let photo = add(&mut tree, "photo.jpg", users, 5_000, false);
        let notes = add(&mut tree, "notes.txt", root, 1_234_567, false);
        // 2026-11-12 12:00:00 UTC.
        let modified: u32 = 1_794_484_800;
        tree.mtime[notes as usize] = modified;
        tree.finish(root);
        let root_path = Path::new("C:\\");

        let list = copy_list(&tree, root_path, &[notes, photo, users], &texts());

        let unix = i64::from(modified);
        let local = crate::scan_time::local_at(unix);
        let expected = [
            "Name\tFolder\tSize\tBytes\tAllocated\tModified".to_owned(),
            format!(
                "notes.txt\t{}\t{}\t1234567\t1236992\t{}",
                root_path.display(),
                size_text(1_234_567.0),
                local.exact_text()
            ),
            format!(
                "Users\t{}\t{}\t5000\t8192\t",
                root_path.display(),
                size_text(5_000.0)
            ),
        ]
        .join("\r\n");
        assert_eq!(list, expected);
        assert!(
            local.exact_text().starts_with("2026-11-1"),
            "an ISO date: {}",
            local.exact_text()
        );
    }
}
