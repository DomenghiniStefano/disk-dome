//! The app's commands (`ui/screens/commands.slint`, `docs/screens.md` § 6.19, § 6.2, § 6.3, § 6.13): one list, `ALL`,
//! with each command's id, shortcut and keywords, the one source for the app menu, the window's keys, the toolbar's and
//! the section bar's shortcuts and, later, the command palette and the shortcuts dialog. A command runs through the
//! handler its area registers with [`on`]; one with no handler yet is disabled with its reason («Not available yet»),
//! and so is one that cannot run now (§ 6.13). The words (names, reasons, key names) are the interface's
//! (`CommandTexts`). Help and Report open the browser [`use_browser`] gave: the system's only from the app's `main`, a
//! silent one everywhere else, so no test opens a window. The handlers live on the interface's thread, one set per
//! thread (each test runs its own), as the navigation's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use diskdome_platform::shell::{Arch, WindowsVersion};
use slint::platform::Key;
use slint::{ComponentHandle, SharedString};

use crate::drives::separator;
use crate::generated::{
    CommandLook, CommandName, CommandReason, CommandTexts, CommandsApi, DriveScanState, DrivesApi,
    ExploreApi, ExploreView, MainWindow, MenuEntry, MenuItemVariant, NavApi, ScanApi, Section,
    TabCommand, TableKind,
};
use crate::{model, navigation};

/// The repository, where Help and Report a problem lead (§ 6.19); the workspace's `repository`.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// Help opens the user guide: the README until a guide exists (§ 6.19).
const HELP_PATH: &str = "#readme";
/// A new issue, its body already written.
const NEW_ISSUE_PATH: &str = "/issues/new?body=";
/// The bytes a URL query carries as they are (RFC 3986's unreserved ones besides letters and digits).
const UNRESERVED: &[u8] = b"-_.~";
/// The arrows as every language writes them in a shortcut (the commands', and the table's and map's own keys in the
/// shortcuts dialog, `crate::shortcuts`).
pub(crate) const LEFT_ARROW: &str = "←";
pub(crate) const RIGHT_ARROW: &str = "→";
pub(crate) const UP_ARROW: &str = "↑";
pub(crate) const DOWN_ARROW: &str = "↓";
/// Between the keys of a shortcut («Ctrl+Maiusc+E»).
pub(crate) const SHORTCUT_JOIN: &str = "+";

/// Every command of the app (§ 6.19: «one source for the menus, the palette and the shortcuts dialog»).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Back,
    Forward,
    Section(Section),
    ScanAgain,
    Stop,
    Search,
    Filters,
    Settings,
    Export,
    Palette,
    Shortcuts,
    Help,
    Report,
    About,
    Open,
    OpenInNewTab,
    ShowInExplorer,
    OpenTerminal,
    Properties,
    Copy,
    CopyPath,
    CopyName,
    CopyParent,
    CopyList,
    ExportSelection,
    Rescan,
    RescanDrive,
    ZoomHere,
    ShowInTree,
    FilterExtension,
    FilterFolder,
    Rename,
    MoveTo,
    Cut,
    Paste,
    Recycle,
    DeletePermanently,
    Undo,
    Layout(ExploreView),
    TableKind(TableKind),
    SidePanel,
    NextTab,
    PrevTab,
    NewTab,
    CloseTab,
    ReopenTab,
    OpenFolder,
    MoveTabLeft,
    MoveTabRight,
}

/// Every command, in § 6.19's groups: places, the app's own, then a selection's verbs in the context menu's order
/// (§ 6.3), Explore's views and the tabs'.
pub const ALL: &[Command] = &[
    Command::Back,
    Command::Forward,
    Command::Section(Section::Overview),
    Command::Section(Section::Explore),
    Command::Section(Section::Cleanup),
    Command::Section(Section::Timeline),
    Command::Section(Section::Statistics),
    Command::Section(Section::Activity),
    Command::ScanAgain,
    Command::Stop,
    Command::Search,
    Command::Filters,
    Command::Settings,
    Command::Export,
    Command::Palette,
    Command::Shortcuts,
    Command::Help,
    Command::Report,
    Command::About,
    Command::Open,
    Command::OpenInNewTab,
    Command::ShowInExplorer,
    Command::OpenTerminal,
    Command::Properties,
    Command::Copy,
    Command::CopyPath,
    Command::CopyName,
    Command::CopyParent,
    Command::CopyList,
    Command::ExportSelection,
    Command::Rescan,
    Command::RescanDrive,
    Command::ZoomHere,
    Command::ShowInTree,
    Command::FilterExtension,
    Command::FilterFolder,
    Command::Rename,
    Command::MoveTo,
    Command::Cut,
    Command::Paste,
    Command::Recycle,
    Command::DeletePermanently,
    Command::Undo,
    Command::Layout(ExploreView::Table),
    Command::Layout(ExploreView::Both),
    Command::Layout(ExploreView::Map),
    Command::TableKind(TableKind::Tree),
    Command::TableKind(TableKind::List),
    Command::SidePanel,
    Command::NextTab,
    Command::PrevTab,
    Command::NewTab,
    Command::CloseTab,
    Command::ReopenTab,
    Command::OpenFolder,
    Command::MoveTabLeft,
    Command::MoveTabRight,
];

/// The app menu (§ 6.19), its groups apart: it never changes, and holds only the app's commands, never a file's.
pub const APP_MENU: &[&[Command]] = &[
    &[Command::Export, Command::Palette, Command::Shortcuts],
    &[Command::Settings],
    &[Command::Help, Command::Report],
    &[Command::About],
];

/// The key of a shortcut, besides its modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyName {
    /// A character key, written as its capital (`E`, `1`, `,`, `\`).
    Char(char),
    F1,
    F2,
    F5,
    Enter,
    Delete,
    Left,
    Right,
    PageUp,
    PageDown,
    Tab,
}

impl KeyName {
    /// The text Slint gives a key event for it.
    fn code(self) -> char {
        match self {
            Self::Char(character) => character,
            Self::F1 => Key::F1.into(),
            Self::F2 => Key::F2.into(),
            Self::F5 => Key::F5.into(),
            Self::Enter => Key::Return.into(),
            Self::Delete => Key::Delete.into(),
            Self::Left => Key::LeftArrow.into(),
            Self::Right => Key::RightArrow.into(),
            Self::PageUp => Key::PageUp.into(),
            Self::PageDown => Key::PageDown.into(),
            Self::Tab => Key::Tab.into(),
        }
    }

    /// Its name in a shortcut, in the interface's language where Windows translates it (Canc, Invio, PagSu).
    fn text(self, texts: &CommandTexts<'_>) -> SharedString {
        match self {
            Self::Char(character) => character.to_string().into(),
            Self::F1 => "F1".into(),
            Self::F2 => "F2".into(),
            Self::F5 => "F5".into(),
            Self::Enter => texts.get_enter(),
            Self::Delete => texts.get_delete(),
            Self::Left => LEFT_ARROW.into(),
            Self::Right => RIGHT_ARROW.into(),
            Self::PageUp => texts.get_page_up(),
            Self::PageDown => texts.get_page_down(),
            Self::Tab => texts.get_tab(),
        }
    }
}

/// A shortcut of § 6.2: its modifiers and its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: KeyName,
}

impl Keys {
    const fn new(ctrl: bool, alt: bool, shift: bool, key: KeyName) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            key,
        }
    }

    /// Whether a key event (its text and its modifiers) is this shortcut: letters in either case, and Shift+Tab as some
    /// platforms send it (`Key.Backtab`, `docs/slint.md` › Slint 1.19 traps).
    fn matches(self, typed: char, ctrl: bool, alt: bool, shift: bool) -> bool {
        let (typed, shift) = if typed == char::from(Key::Backtab) {
            (char::from(Key::Tab), true)
        } else {
            (typed, shift)
        };
        self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
            && typed.to_uppercase().eq(self.key.code().to_uppercase())
    }
}

const fn plain(key: KeyName) -> Option<Keys> {
    Some(Keys::new(false, false, false, key))
}

const fn ctrl(key: KeyName) -> Option<Keys> {
    Some(Keys::new(true, false, false, key))
}

const fn ctrl_shift(key: KeyName) -> Option<Keys> {
    Some(Keys::new(true, false, true, key))
}

const fn ctrl_alt(key: KeyName) -> Option<Keys> {
    Some(Keys::new(true, true, false, key))
}

const fn alt(key: KeyName) -> Option<Keys> {
    Some(Keys::new(false, true, false, key))
}

const fn shift(key: KeyName) -> Option<Keys> {
    Some(Keys::new(false, false, true, key))
}

/// What the list says of a command: its name for the interface's words, its shortcut, and the words the palette finds
/// it by besides its name, English ones included, which also find it in the Italian interface (§ 6.19).
struct Spec {
    name: CommandName,
    keys: Option<Keys>,
    keywords: &'static str,
}

const fn spec(name: CommandName, keys: Option<Keys>, keywords: &'static str) -> Spec {
    Spec {
        name,
        keys,
        keywords,
    }
}

impl Command {
    /// The list's line for the command: § 6.2's shortcuts, § 6.3's and § 6.19's names.
    fn spec(self) -> Spec {
        use CommandName as N;
        use KeyName as K;
        match self {
            Self::Back => spec(N::Back, alt(K::Left), "back previous history"),
            Self::Forward => spec(N::Forward, alt(K::Right), "forward next history"),
            Self::Section(section) => section_spec(section),
            Self::ScanAgain => spec(N::ScanAgain, None, "scan again analyze refresh"),
            Self::Stop => spec(N::Stop, None, "stop scan cancel"),
            Self::Search => spec(N::Search, ctrl(K::Char('F')), "search find name"),
            Self::Filters => spec(N::Filters, ctrl_shift(K::Char('F')), "filters panel"),
            Self::Settings => spec(
                N::Settings,
                ctrl(K::Char(',')),
                "settings options preferences",
            ),
            Self::Export => spec(
                N::Export,
                ctrl_shift(K::Char('E')),
                "export save csv json html png report",
            ),
            Self::Palette => spec(N::Palette, ctrl(K::Char('K')), "command palette"),
            Self::Shortcuts => spec(N::Shortcuts, ctrl(K::Char('\\')), "keyboard shortcuts keys"),
            Self::Help => spec(N::Help, plain(K::F1), "help guide readme"),
            Self::Report => spec(N::Report, None, "report problem bug issue"),
            Self::About => spec(N::About, None, "about version licence license"),
            Self::Open => spec(N::Open, plain(K::Enter), "open"),
            Self::OpenInNewTab => spec(N::OpenInNewTab, None, "open new tab folder scan"),
            Self::ShowInExplorer => {
                spec(N::ShowInExplorer, ctrl(K::Char('E')), "show file explorer")
            }
            Self::OpenTerminal => spec(N::OpenTerminal, None, "open terminal powershell console"),
            Self::Properties => spec(N::Properties, alt(K::Enter), "windows properties"),
            Self::Copy => spec(N::Copy, ctrl(K::Char('C')), "copy files"),
            Self::CopyPath => spec(N::CopyPath, ctrl_shift(K::Char('C')), "copy full path"),
            Self::CopyName => spec(N::CopyName, None, "copy name"),
            Self::CopyParent => spec(N::CopyParent, None, "copy parent folder"),
            Self::CopyList => spec(N::CopyList, None, "copy selection list table excel"),
            Self::ExportSelection => spec(N::ExportSelection, None, "export selection"),
            Self::Rescan => spec(N::Rescan, plain(K::F5), "rescan folder refresh"),
            Self::RescanDrive => spec(N::RescanDrive, ctrl(K::F5), "rescan drive refresh"),
            Self::ZoomHere => spec(N::ZoomHere, None, "zoom here map"),
            Self::ShowInTree => spec(N::ShowInTree, None, "show tree"),
            Self::FilterExtension => spec(N::FilterExtension, None, "filter extension type"),
            Self::FilterFolder => spec(N::FilterFolder, None, "filter folder"),
            Self::Rename => spec(N::Rename, plain(K::F2), "rename"),
            Self::MoveTo => spec(N::MoveTo, ctrl_shift(K::Char('M')), "move to folder"),
            Self::Cut => spec(N::Cut, ctrl(K::Char('X')), "cut move"),
            Self::Paste => spec(N::Paste, ctrl(K::Char('V')), "paste"),
            Self::Recycle => spec(N::Recycle, plain(K::Delete), "delete recycle bin trash"),
            Self::DeletePermanently => spec(
                N::DeletePermanently,
                shift(K::Delete),
                "delete permanently erase remove",
            ),
            Self::Undo => spec(N::Undo, ctrl(K::Char('Z')), "undo"),
            Self::Layout(view) => layout_spec(view),
            Self::TableKind(TableKind::Tree) => {
                spec(N::TableTree, ctrl_alt(K::Char('T')), "tree table")
            }
            Self::TableKind(TableKind::List) => {
                spec(N::TableList, ctrl_alt(K::Char('L')), "file list table")
            }
            Self::SidePanel => spec(
                N::SidePanel,
                ctrl_alt(K::Char('P')),
                "side panel file types extensions",
            ),
            Self::NextTab => spec(N::NextTab, ctrl(K::Tab), "next tab drive"),
            Self::PrevTab => spec(N::PreviousTab, ctrl_shift(K::Tab), "previous tab drive"),
            Self::NewTab => spec(N::NewTab, ctrl(K::Char('T')), "new tab drive folder open"),
            Self::CloseTab => spec(N::CloseTab, ctrl(K::Char('W')), "close tab"),
            Self::ReopenTab => spec(N::ReopenTab, ctrl_shift(K::Char('T')), "reopen closed tab"),
            Self::OpenFolder => spec(N::OpenFolder, ctrl(K::Char('O')), "scan folder open choose"),
            Self::MoveTabLeft => spec(N::MoveTabLeft, ctrl_shift(K::PageUp), "move tab left"),
            Self::MoveTabRight => spec(N::MoveTabRight, ctrl_shift(K::PageDown), "move tab right"),
        }
    }

    /// Its name, for its words in the interface (`CommandTexts`, `CommandLook`).
    pub fn name(self) -> CommandName {
        self.spec().name
    }

    /// Its id in menus (`MenuEntry.id`), `CommandsApi.run` and the recent commands kept between sessions: its name's,
    /// so it stays the same from one version to the next.
    pub fn id(self) -> String {
        format!("{:?}", self.name())
    }

    /// Its shortcut (§ 6.2), if it has one.
    pub fn keys(self) -> Option<Keys> {
        self.spec().keys
    }

    /// Whether a key event (its text and its modifiers, as Slint gives them) is this command's shortcut. A popup holds
    /// the keys while it is open, so one that answers its own shortcut (the Filters panel, Ctrl+Shift+F) asks here.
    pub fn is_key(self, text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> bool {
        let mut characters = text.chars();
        let (Some(typed), None) = (characters.next(), characters.next()) else {
            return false;
        };
        !meta
            && self
                .keys()
                .is_some_and(|keys| keys.matches(typed, ctrl, alt, shift))
    }

    /// The command whose id is `id`.
    pub fn from_id(id: &str) -> Option<Self> {
        ALL.iter().copied().find(|command| command.id() == id)
    }

    /// The command the interface names `name`.
    pub fn from_name(name: CommandName) -> Option<Self> {
        ALL.iter().copied().find(|command| command.name() == name)
    }
}

/// The words the palette finds `command` by besides its name, space-separated, English ones included (§ 6.19).
pub fn keywords(command: Command) -> &'static str {
    command.spec().keywords
}

/// Ctrl+1…6 in the section bar's order (§ 6.11).
fn section_spec(section: Section) -> Spec {
    use CommandName as N;
    use KeyName as K;
    match section {
        Section::Overview => spec(N::Overview, ctrl(K::Char('1')), "overview summary"),
        Section::Explore => spec(N::Explore, ctrl(K::Char('2')), "explore tree map"),
        Section::Cleanup => spec(
            N::Cleanup,
            ctrl(K::Char('3')),
            "clean up cleanup free space",
        ),
        Section::Timeline => spec(N::Timeline, ctrl(K::Char('4')), "timeline dates history"),
        Section::Statistics => spec(N::Statistics, ctrl(K::Char('5')), "statistics numbers"),
        Section::Activity => spec(N::Activity, ctrl(K::Char('6')), "activity live changes"),
    }
}

/// Ctrl+Alt+1 / 2 / 3 in the ViewSwitch's order.
fn layout_spec(view: ExploreView) -> Spec {
    use CommandName as N;
    use KeyName as K;
    match view {
        ExploreView::Table => spec(N::LayoutTable, ctrl_alt(K::Char('1')), "layout table only"),
        ExploreView::Both => spec(
            N::LayoutBoth,
            ctrl_alt(K::Char('2')),
            "layout table map both",
        ),
        ExploreView::Map => spec(
            N::LayoutMap,
            ctrl_alt(K::Char('3')),
            "layout map only treemap",
        ),
    }
}

/// Whether a command can run now, and why not (§ 6.13).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommandState {
    pub enabled: bool,
    pub reason: CommandReason,
}

/// What a command does, registered by the area that owns it.
type Handler = Rc<dyn Fn(&MainWindow)>;

thread_local! {
    static HANDLERS: RefCell<Vec<(Command, Handler)>> = RefCell::default();
}

/// Makes `handler` what `command` does, in place of any handler it had.
pub fn on(command: Command, handler: Box<dyn Fn(&MainWindow)>) {
    let handler: Handler = Rc::from(handler);
    HANDLERS.with_borrow_mut(|handlers| {
        handlers.retain(|(registered, _)| *registered != command);
        handlers.push((command, handler));
    });
}

fn handler(command: Command) -> Option<Handler> {
    HANDLERS.with_borrow(|handlers| {
        handlers
            .iter()
            .find(|(registered, _)| *registered == command)
            .map(|(_, handler)| Rc::clone(handler))
    })
}

/// Whether `command` can run now in `window`: not without a handler, nor where § 6.13 disables it.
pub fn state(window: &MainWindow, command: Command) -> CommandState {
    let reason = if handler(command).is_none() {
        CommandReason::NotYet
    } else {
        blocker(window, command)
    };
    CommandState {
        enabled: reason == CommandReason::None,
        reason,
    }
}

/// What keeps a command with a handler from running now; `None` when nothing does.
fn blocker(window: &MainWindow, command: Command) -> CommandReason {
    if let Some(reason) = crate::context_menu::blocker(command) {
        return reason;
    }
    let shown = navigation::shown_drive(window);
    let rescanning = shown
        .as_ref()
        .is_some_and(|drive| drive.state == DriveScanState::Scanning);
    // A folder of the drive read again (F5): the drive is not read twice at once, and its file actions wait.
    let folder_read = shown
        .as_ref()
        .is_some_and(|drive| crate::scan::rescanning(&drive.name));
    let reading = rescanning || folder_read;
    match command {
        Command::Back if !window.global::<NavApi>().get_can_back() => CommandReason::NothingBack,
        Command::Forward if !window.global::<NavApi>().get_can_forward() => {
            CommandReason::NothingForward
        }
        Command::Section(_)
        | Command::TableKind(_)
        | Command::Layout(_)
        | Command::SidePanel
        | Command::ScanAgain
        | Command::RescanDrive
        | Command::Stop
        | Command::Search
        | Command::Filters
            if shown.is_none() =>
        {
            CommandReason::ScanFirst
        }
        Command::ScanAgain | Command::RescanDrive | Command::Rescan if reading => {
            CommandReason::ScanRunning
        }
        Command::Stop if !rescanning => CommandReason::NoScanRunning,
        // § 6.13: a drive whose files are being deleted, put back, renamed or moved is not read again, and its file
        // actions wait: the job edits the scan shown by its entries.
        Command::Recycle
        | Command::DeletePermanently
        | Command::Rename
        | Command::MoveTo
        | Command::ScanAgain
        | Command::Rescan
        | Command::RescanDrive
            if shown
                .as_ref()
                .is_some_and(|drive| crate::file_actions::running_on(&drive.name)) =>
        {
            CommandReason::FileActionRunning
        }
        // § 6.13: no delete, rename or move while the drive or one of its folders is read again, nor while the filters
        // count what they hide (rule 3: what they hide is not known until the count ends).
        Command::Recycle | Command::DeletePermanently | Command::Rename | Command::MoveTo
            if reading =>
        {
            CommandReason::ScanRunning
        }
        Command::Recycle | Command::DeletePermanently | Command::Rename | Command::MoveTo
            if shown
                .as_ref()
                .is_some_and(|drive| crate::filters::counting(&drive.name)) =>
        {
            CommandReason::FiltersCounting
        }
        Command::Undo
            if !shown
                .as_ref()
                .is_some_and(|drive| crate::file_actions::can_undo(&drive.name)) =>
        {
            CommandReason::NothingToUndo
        }
        // § 6.17: what Undo puts back may be inside the folder read again, whose content is about to be replaced.
        Command::Undo if folder_read => CommandReason::ScanRunning,
        Command::CloseTab if !current_tab_closes(window) => CommandReason::TabStaysOpen,
        Command::MoveTabLeft if !current_tab_moves(window, -1) => CommandReason::TabAtEnd,
        Command::MoveTabRight if !current_tab_moves(window, 1) => CommandReason::TabAtEnd,
        Command::Back
        | Command::Forward
        | Command::Section(_)
        | Command::ScanAgain
        | Command::Stop
        | Command::Search
        | Command::Filters
        | Command::Settings
        | Command::Export
        | Command::Palette
        | Command::Shortcuts
        | Command::Help
        | Command::Report
        | Command::About
        | Command::Open
        | Command::OpenInNewTab
        | Command::ShowInExplorer
        | Command::OpenTerminal
        | Command::Properties
        | Command::Copy
        | Command::CopyPath
        | Command::CopyName
        | Command::CopyParent
        | Command::CopyList
        | Command::ExportSelection
        | Command::Rescan
        | Command::RescanDrive
        | Command::ZoomHere
        | Command::ShowInTree
        | Command::FilterExtension
        | Command::FilterFolder
        | Command::Rename
        | Command::MoveTo
        | Command::Cut
        | Command::Paste
        | Command::Recycle
        | Command::DeletePermanently
        | Command::Undo
        | Command::Layout(_)
        | Command::TableKind(_)
        | Command::SidePanel
        | Command::NextTab
        | Command::PrevTab
        | Command::NewTab
        | Command::CloseTab
        | Command::ReopenTab
        | Command::OpenFolder
        | Command::MoveTabLeft
        | Command::MoveTabRight => CommandReason::None,
    }
}

/// Whether the current tab closes: a folder's or a network path's, never Start nor a drive's (§ 2.1).
fn current_tab_closes(window: &MainWindow) -> bool {
    let api = window.global::<DrivesApi>();
    let tabs = crate::drives::rows(&api.get_tabs());
    crate::drives::tab_at(&tabs, api.get_current_index())
        .and_then(|at| tabs.get(at))
        .is_some_and(|tab| tab.closable)
}

/// Whether the current tab can move `by` places, as the bar moves it (`DriveTabs.move-tab`): never Start, never past
/// either end.
fn current_tab_moves(window: &MainWindow, by: i32) -> bool {
    let api = window.global::<DrivesApi>();
    let tabs = crate::drives::rows(&api.get_tabs());
    let current = api.get_current_index();
    crate::drives::tab_at(&tabs, current).is_some()
        && crate::drives::tab_at(&tabs, current + by).is_some()
}

/// Runs `command` in `window` if it can run now; nothing otherwise.
pub fn run(window: &MainWindow, command: Command) {
    if !state(window, command).enabled {
        return;
    }
    if let Some(handler) = handler(command) {
        handler(window);
    }
}

/// A key the window's own handler did not take (`CommandsApi.key-pressed`): the command with a handler whose shortcut
/// it is runs, if it can now, and the key is taken; a key no such command has passes on (the drive tabs' own keys).
fn key_pressed(
    window: &MainWindow,
    text: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
) -> bool {
    let Some(command) =
        keyed(text, ctrl, alt, shift, meta).filter(|command| handler(*command).is_some())
    else {
        return false;
    };
    run(window, command);
    true
}

/// The drive tabs' commands and what the tabs run for each (`DriveTabs.run`).
const TAB_COMMANDS: [(Command, TabCommand); 7] = [
    (Command::NextTab, TabCommand::Next),
    (Command::PrevTab, TabCommand::Previous),
    (Command::NewTab, TabCommand::Picker),
    (Command::CloseTab, TabCommand::Close),
    (Command::ReopenTab, TabCommand::Reopen),
    (Command::MoveTabLeft, TabCommand::MoveLeft),
    (Command::MoveTabRight, TabCommand::MoveRight),
];

/// The drive tabs' command a key event is, by the list's shortcuts (`DriveNav.tab-command`); `None` for any other key.
pub fn tab_key(text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> TabCommand {
    keyed(text, ctrl, alt, shift, meta)
        .and_then(|command| {
            TAB_COMMANDS
                .iter()
                .find(|(listed, _)| *listed == command)
                .map(|(_, tab)| *tab)
        })
        .unwrap_or(TabCommand::None)
}

/// Asks the title bar's tabs to run `command` (`DrivesApi.tab-asked`, `title-bar.slint`).
fn ask_tabs(window: &MainWindow, command: TabCommand) {
    let api = window.global::<DrivesApi>();
    api.set_tab_command(command);
    api.set_tab_asked(api.get_tab_asked().wrapping_add(1));
}

/// The command whose shortcut a key event is (its text and its modifiers, as Slint gives them), handler or not; no two
/// commands share one.
pub fn keyed(text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> Option<Command> {
    ALL.iter()
        .copied()
        .find(|command| command.is_key(text, ctrl, alt, shift, meta))
}

/// `command`'s shortcut as the interface writes it («Ctrl+Maiusc+E» in Italian); empty when it has none. Any window
/// with the commands' words: the main window, and the Kit, whose samples show the commands' shortcuts.
pub fn shortcut_text<T>(window: &T, command: Command) -> String
where
    T: ComponentHandle,
    for<'a> CommandTexts<'a>: slint::Global<'a, T>,
{
    joined(&shortcut_caps(window, command))
}

/// A shortcut's caps as one text («Ctrl+Maiusc+E»): a menu's shortcut, what a screen reader says.
pub(crate) fn joined(caps: &[SharedString]) -> String {
    caps.iter()
        .map(SharedString::as_str)
        .collect::<Vec<_>>()
        .join(SHORTCUT_JOIN)
}

/// `command`'s shortcut one key each, its modifiers first, in the interface's words; none without a shortcut.
pub fn shortcut_caps<T>(window: &T, command: Command) -> Vec<SharedString>
where
    T: ComponentHandle,
    for<'a> CommandTexts<'a>: slint::Global<'a, T>,
{
    let Some(keys) = command.keys() else {
        return Vec::new();
    };
    let texts = window.global::<CommandTexts>();
    let modifiers = [
        (keys.ctrl, texts.get_ctrl()),
        (keys.alt, texts.get_alt()),
        (keys.shift, texts.get_shift()),
    ];
    let mut caps: Vec<SharedString> = modifiers
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, name)| name)
        .collect();
    caps.push(keys.key.text(&texts));
    caps
}

/// `command` as a menu's item: its name, icon, shortcut and keywords, disabled with its reason when it cannot run now;
/// a permanent delete is `danger` (§ 6.3).
fn entry(window: &MainWindow, command: Command) -> MenuEntry {
    let name = command.name();
    let texts = window.global::<CommandTexts>();
    let now = state(window, command);
    MenuEntry {
        id: command.id().into(),
        label: texts.invoke_label(name),
        icon: window.global::<CommandLook>().invoke_icon(name),
        shortcut: shortcut_text(window, command).into(),
        keywords: keywords(command).into(),
        variant: if command == Command::DeletePermanently {
            MenuItemVariant::Danger
        } else {
            MenuItemVariant::Normal
        },
        disabled: !now.enabled,
        reason: texts.invoke_reason(now.reason),
        ..Default::default()
    }
}

/// A menu of `groups` of commands, a separator between two groups.
pub fn menu_entries(window: &MainWindow, groups: &[&[Command]]) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for (at, group) in groups.iter().enumerate() {
        if at > 0 {
            entries.push(separator());
        }
        entries.extend(group.iter().map(|command| entry(window, *command)));
    }
    entries
}

/// Lists the app menu again with its commands' states now; an area whose change enables or disables one of them calls
/// it.
pub fn refresh(window: &MainWindow) {
    window
        .global::<CommandsApi>()
        .set_app_menu(model(menu_entries(window, APP_MENU)));
}

/// How Help and Report a problem reach the browser and Windows' version. Only the app's `main` gives the system's
/// (`main_window::run`); every other path (the tests' windows, `install`) keeps [`Browser::silent`] unless a test gives
/// its own fake: a browser window would take the owner's focus.
pub struct Browser {
    pub open_url: Box<dyn Fn(&str)>,
    pub windows_version: Box<dyn Fn() -> String>,
}

impl Browser {
    /// The system's browser and this PC's Windows.
    pub fn system() -> Self {
        Self {
            open_url: Box::new(|url: &str| {
                if !diskdome_platform::shell::open_url(url) {
                    eprintln!("commands: the browser did not open {url}");
                }
            }),
            windows_version: Box::new(
                || windows_text(&diskdome_platform::shell::windows_version()),
            ),
        }
    }

    /// A browser that opens nothing and only counts what it was asked to open ([`silent_opens`]).
    pub fn silent() -> Self {
        Self {
            open_url: Box::new(|_: &str| SILENT_OPENS.set(SILENT_OPENS.get() + 1)),
            windows_version: Box::new(String::new),
        }
    }
}

thread_local! {
    static BROWSER: RefCell<Rc<Browser>> = RefCell::new(Rc::new(Browser::silent()));
    static SILENT_OPENS: Cell<usize> = const { Cell::new(0) };
}

/// Makes `browser` the one Help and Report a problem open, on this thread.
pub fn use_browser(browser: Browser) {
    BROWSER.set(Rc::new(browser));
}

/// How many addresses the silent browser was asked to open on this thread: the tests' proof that no real one was.
pub fn silent_opens() -> usize {
    SILENT_OPENS.get()
}

fn browser() -> Rc<Browser> {
    BROWSER.with_borrow(Rc::clone)
}

/// This PC's Windows as the browser's side says it (empty from the silent browser).
pub fn windows_now() -> String {
    (browser().windows_version)()
}

/// Opens the repository, About's «Source code».
pub fn open_source() {
    (browser().open_url)(REPOSITORY);
}

/// Windows' version as an issue says it: «Windows 11 24H2 (26100.2605), x64».
pub fn windows_text(version: &WindowsVersion) -> String {
    let arch = match version.arch {
        Arch::X64 => "x64",
        Arch::Arm64 => "arm64",
        Arch::X86 => "x86",
        Arch::Unknown => "unknown architecture",
    };
    let release = if version.release.is_empty() {
        String::new()
    } else {
        format!(" {}", version.release)
    };
    format!(
        "Windows {}{release} ({}.{}), {arch}",
        version.product(),
        version.build,
        version.revision
    )
}

/// Help's address: the README until a user guide exists (§ 6.19).
pub fn help_url() -> String {
    format!("{REPOSITORY}{HELP_PATH}")
}

/// A new issue with DiskDome's version and `windows` already written (§ 6.19); DiskDome itself sends nothing.
pub fn report_url(windows: &str) -> String {
    let body = format!("{}\n\nWhat happened:\n", crate::about::report_text(windows));
    format!("{REPOSITORY}{NEW_ISSUE_PATH}{}", percent_encoded(&body))
}

/// `text` as a URL query's value: UTF-8, every byte but letters, digits and `UNRESERVED` as `%XX`.
fn percent_encoded(text: &str) -> String {
    text.bytes().fold(String::new(), |mut encoded, byte| {
        if byte.is_ascii_alphanumeric() || UNRESERVED.contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
        encoded
    })
}

/// Wires the window's commands: the handlers built so far (Back, Forward, the sections, Tree and File list, Explore's
/// layouts and side panel, the drive tabs' but Reopen, Scan again, Rescan this folder and the drive, Stop, Help, Report
/// a problem), the menu's choices, the window's keys and the shortcuts' texts, and lists the app menu. Help and Report
/// open the silent browser until `use_browser` gives another.
pub fn install(window: &MainWindow) {
    HANDLERS.set(Vec::new());
    use_browser(Browser::silent());
    on(
        Command::Back,
        Box::new(|window: &MainWindow| window.global::<NavApi>().invoke_back()),
    );
    on(
        Command::Forward,
        Box::new(|window: &MainWindow| window.global::<NavApi>().invoke_forward()),
    );
    for command in ALL {
        if let Command::Section(section) = *command {
            on(
                *command,
                Box::new(move |window: &MainWindow| window.global::<NavApi>().invoke_go(section)),
            );
        }
        // Ctrl+Alt+T / L (§ 6.2): Explore, its table listing the tree or every file (`src/file_list.rs`).
        if let Command::TableKind(kind) = *command {
            on(
                *command,
                Box::new(move |window: &MainWindow| {
                    window.global::<NavApi>().invoke_go(Section::Explore);
                    window.global::<ExploreApi>().set_table_kind(kind);
                }),
            );
        }
        // Ctrl+Alt+1 / 2 / 3 (§ 6.2): Explore, in that layout.
        if let Command::Layout(view) = *command {
            on(
                *command,
                Box::new(move |window: &MainWindow| {
                    window.global::<NavApi>().invoke_go(Section::Explore);
                    window.global::<ExploreApi>().set_view(view);
                }),
            );
        }
    }
    // The drive tabs' (§ 6.2), run by the tabs themselves. Reopen waits for the main window to keep its closed tabs:
    // without a handler it says «Not available yet».
    for (command, tab) in TAB_COMMANDS {
        if command != Command::ReopenTab {
            on(
                command,
                Box::new(move |window: &MainWindow| ask_tabs(window, tab)),
            );
        }
    }
    // Ctrl+Alt+P (§ 6.2): Explore, its side panel shown or hidden.
    on(
        Command::SidePanel,
        Box::new(|window: &MainWindow| {
            window.global::<NavApi>().invoke_go(Section::Explore);
            let api = window.global::<ExploreApi>();
            api.set_panel_hidden(!api.get_panel_hidden());
        }),
    );
    // Ctrl+F5 (§ 6.2) scans the drive again as «Scan again» does.
    for command in [Command::ScanAgain, Command::RescanDrive] {
        on(
            command,
            Box::new(|window: &MainWindow| {
                if let Some(drive) = navigation::shown_drive(window) {
                    window.global::<DrivesApi>().invoke_scan_requested(drive);
                }
            }),
        );
    }
    on(Command::Rescan, Box::new(crate::scan::rescan));
    on(
        Command::Stop,
        Box::new(|window: &MainWindow| {
            if let Some(drive) = navigation::shown_drive(window) {
                window.global::<ScanApi>().invoke_stop_requested(drive);
            }
        }),
    );
    on(
        Command::Help,
        Box::new(|_: &MainWindow| (browser().open_url)(&help_url())),
    );
    on(
        Command::Report,
        Box::new(|_: &MainWindow| {
            let browser = browser();
            (browser.open_url)(&report_url(&(browser.windows_version)()));
        }),
    );

    let api = window.global::<CommandsApi>();
    let weak = window.as_weak();
    api.on_run(move |id| {
        if let Some(window) = weak.upgrade()
            && let Some(command) = Command::from_id(&id)
        {
            run(&window, command);
        }
    });
    let weak = window.as_weak();
    api.on_run_named(move |name| {
        if let Some(window) = weak.upgrade()
            && let Some(command) = Command::from_name(name)
        {
            run(&window, command);
        }
    });
    let weak = window.as_weak();
    api.on_key_pressed(move |text, ctrl, alt, shift, meta| {
        weak.upgrade()
            .is_some_and(|window| key_pressed(&window, &text, ctrl, alt, shift, meta))
    });
    refresh(window);
    wire_shortcuts(window);
}

/// Wires `CommandsApi.shortcut`, the commands' shortcuts in the interface's words, on any window that writes them: the
/// main window, and the Kit, whose samples (the ViewSwitch, the drive tabs' «+») show the commands' shortcuts.
pub fn wire_shortcuts<T>(window: &T)
where
    T: ComponentHandle + 'static,
    for<'a> CommandTexts<'a>: slint::Global<'a, T>,
    for<'a> CommandsApi<'a>: slint::Global<'a, T>,
{
    let api = window.global::<CommandsApi>();
    let weak = window.as_weak();
    api.on_shortcut(move |name| {
        weak.upgrade()
            .zip(Command::from_name(name))
            .map_or_else(SharedString::new, |(window, command)| {
                shortcut_text(&window, command).into()
            })
    });
    // Last: the bindings that asked for a shortcut before it was wired ask again now.
    api.set_wired(true);
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use diskdome_platform::shell::{Arch, WindowsVersion};

    use super::{ALL, Command, KeyName, Keys, percent_encoded, report_url, windows_text};

    /// The values of `CommandName` (`ui/screens/commands.slint`).
    const NAMES: usize = 57;

    #[test]
    fn every_command_has_its_own_id_and_the_list_has_every_name() {
        let ids: HashSet<String> = ALL.iter().map(|command| command.id()).collect();
        assert_eq!(ids.len(), ALL.len(), "two commands share an id");
        assert_eq!(ALL.len(), NAMES, "every name of the interface, once");
        for command in ALL {
            assert_eq!(Command::from_id(&command.id()), Some(*command));
        }
    }

    #[test]
    fn no_two_commands_share_a_shortcut() {
        let shortcuts: Vec<(Keys, Command)> = ALL
            .iter()
            .filter_map(|command| command.keys().map(|keys| (keys, *command)))
            .collect();
        for (at, (keys, command)) in shortcuts.iter().enumerate() {
            let other = shortcuts[at + 1..].iter().find(|(taken, _)| taken == keys);
            assert!(other.is_none(), "{command:?} and {other:?} share {keys:?}");
        }
    }

    /// A letter matches in either case, a modifier more or less never does, and Shift+Tab sent as Backtab is Shift+Tab.
    #[test]
    fn a_shortcut_matches_its_key_in_either_case_and_its_modifiers_exactly() {
        let export = Command::Export.keys().expect("Ctrl+Shift+E");
        assert!(export.matches('e', true, false, true));
        assert!(export.matches('E', true, false, true));
        assert!(
            !export.matches('E', true, false, false),
            "Ctrl+E is another command"
        );
        assert!(
            !export.matches('E', true, true, true),
            "Alt too is another key"
        );
        let previous = Command::PrevTab.keys().expect("Ctrl+Shift+Tab");
        assert!(previous.matches(slint::platform::Key::Backtab.into(), true, false, false));
        assert_eq!(previous.key, KeyName::Tab);
    }

    /// § 6.19's «Windows 11 24H2, x64», with the build for the report; build 22000 on is Windows 11.
    #[test]
    fn windows_is_named_by_its_product_release_and_architecture() {
        let version = WindowsVersion {
            major: 10,
            minor: 0,
            build: 26_100,
            revision: 2605,
            release: "24H2".to_owned(),
            arch: Arch::X64,
        };
        assert_eq!(windows_text(&version), "Windows 11 24H2 (26100.2605), x64");
        let ten = WindowsVersion {
            build: 19_045,
            release: String::new(),
            arch: Arch::Unknown,
            ..version
        };
        assert_eq!(
            windows_text(&ten),
            "Windows 10 (19045.2605), unknown architecture"
        );
    }

    #[test]
    fn a_new_issue_carries_the_versions_encoded() {
        assert_eq!(percent_encoded("a b/ü-_.~"), "a%20b%2F%C3%BC-_.~");
        let url = report_url("Windows 11 24H2, x64");
        assert!(
            url.starts_with(
                "https://github.com/DomenghiniStefano/disk-dome/issues/new?body=DiskDome%20"
            ),
            "{url}"
        );
        assert!(url.contains("Windows%2011%2024H2%2C%20x64"), "{url}");
        assert!(!url.contains(' '), "{url}");
    }
}
