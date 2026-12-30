//! The settings kept on this PC (`docs/screens.md` § 6.10, with § 4.1's units, § 2.1's window, § 4.9's columns, § 6.6's
//! saved filters and recent searches, § 6.5's destinations, § 6.16's recent folders, § 6.19's recent commands): every
//! choice with its default, the file `%LOCALAPPDATA%\DiskDome\settings.txt` they live in, and the window's run-time
//! switches they set (theme, density, reduced motion, units). The file is UTF-8 `key = value` lines (decision of
//! 2026-12-27): a key it does not know is skipped, a value it cannot read keeps its default and says so in the log.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use diskdome_platform::appearance::{self, SystemTheme};
use diskdome_treemap::{MapStyle, NamesMode, Shape};
use slint::{ComponentHandle, LogicalSize, Timer, TimerMode};

use crate::generated::{
    Data, DataPalette, ExploreView, MainWindow, MapColouring, MotionSwitch, ScanMode, Size, Theme,
    ThemeMode, WindowApi,
};
use crate::map_view;
pub use crate::table_cells::Units;
use crate::table_cells::set_units;

/// The file, in DiskDome's folder, and the one written first and renamed over it, so a crash never leaves half a file.
const FILE: &str = "settings.txt";
const PART: &str = "settings.txt.part";
/// The first line of the file, for whoever opens it.
const HEADER: &str = "# DiskDome's settings, one `key = value` per line, written by DiskDome.";
/// How often «Like Windows» looks at Windows' theme and «Animation effects» again: they change while DiskDome runs.
const SYSTEM_CHECK: Duration = Duration::from_secs(2);

/// The interface's language (§ 6.10 General): Windows' (Italian if Windows is Italian, else English) or forced. It
/// applies at the next launch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Language {
    #[default]
    LikeWindows,
    Italian,
    English,
}

/// The separator of exported CSV files (§ 6.10 General, § 6.18): Windows' regional list separator, or one chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CsvSeparator {
    #[default]
    LikeWindows,
    Comma,
    Semicolon,
    Tab,
}

/// The theme (§ 6.10 Appearance): Windows' app mode, following it when it changes, or one chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ThemeChoice {
    #[default]
    LikeWindows,
    Dark,
    Light,
}

/// The scan mode saved (§ 6.7, § 6.10 Scan): the recommended one (the drive's index only from Program Files), or one the
/// user chose. The service of «never asks» comes after v1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SavedScanMode {
    #[default]
    Recommended,
    Index,
    Folders,
}

/// The mode a scan uses with `saved` (§ 6.7): the drive's index where it is offered, when recommended or chosen;
/// folder by folder otherwise. The launch sets it (`scan::install`), Settings › Scan and «Restore» too.
pub fn mode_of(saved: SavedScanMode, index_offered: bool) -> ScanMode {
    match saved {
        SavedScanMode::Recommended | SavedScanMode::Index if index_offered => ScanMode::Index,
        SavedScanMode::Recommended | SavedScanMode::Index | SavedScanMode::Folders => {
            ScanMode::Folders
        }
    }
}

/// A table's column as the user left it (§ 4.9): its id (`table_columns`), width and whether it is shown; the columns in
/// the user's order. No column saved means the table's own.
#[derive(Clone, PartialEq, Debug)]
pub struct SavedColumn {
    pub id: String,
    pub width: f32,
    pub shown: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SavedColumns(pub Vec<SavedColumn>);

/// A table's sort as the user left it (§ 4.9): the column's id and whether it runs largest, newest or last first. None
/// saved means the table's own.
#[derive(Clone, PartialEq, Debug)]
pub struct SavedSort {
    pub id: String,
    pub descending: bool,
}

/// The main window as it was closed (§ 2.1): its size when not maximised (none: the default, `Size.window-w` ×
/// `Size.window-h`) and whether it was maximised.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SavedWindow {
    pub size: Option<(f32, f32)>,
    pub maximized: bool,
}

/// Explore's layout (§ 2.1): the view, the table's share of the height and the side panel's width once the user moved a
/// splitter (none: the defaults), and whether the side panel is hidden.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SavedLayout {
    pub view: ExploreView,
    pub table_share: Option<f32>,
    pub panel_width: Option<f32>,
    pub panel_hidden: bool,
}

impl Default for SavedLayout {
    fn default() -> Self {
        Self {
            view: ExploreView::Both,
            table_share: None,
            panel_width: None,
            panel_hidden: false,
        }
    }
}

/// A filter saved under a name (§ 6.6), kept in its written form.
#[derive(Clone, PartialEq, Debug)]
pub struct SavedFilter {
    pub name: String,
    pub written: String,
}

/// Every setting, each with its default from § 6.10.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub language: Language,
    pub units: Units,
    pub csv: CsvSeparator,
    /// «Tell me when a scan ends and DiskDome is not in front».
    pub notify_scan_end: bool,
    pub theme: ThemeChoice,
    pub compact: bool,
    pub map_style: MapStyle,
    pub map_palette: DataPalette,
    pub map_names: NamesMode,
    /// The map's shape, colours and free space (§ 4.4 options menu), the window's.
    pub map_shape: Shape,
    pub map_colours: MapColouring,
    pub map_free_space: bool,
    pub scan_mode: SavedScanMode,
    pub live_updates: bool,
    /// «Rescan NTFS drives when you open DiskDome».
    pub rescan_at_launch: bool,
    /// The drives unticked in Settings › Scan, by name («D:»): not shown in Start and in the «+» menu.
    pub hidden_drives: Vec<String>,
    /// «Show "Analyze with DiskDome" on folders and drives».
    pub explorer_entry: bool,
    pub tree_columns: SavedColumns,
    pub tree_sort: Option<SavedSort>,
    pub list_columns: SavedColumns,
    pub window: SavedWindow,
    pub explore_layout: SavedLayout,
    pub saved_filters: Vec<SavedFilter>,
    /// The ready-made filters were added to the saved ones once (§ 6.6), so deleting one keeps it deleted.
    pub ready_filters_added: bool,
    /// The recent lists, newest first.
    pub recent_searches: Vec<String>,
    pub recent_folders: Vec<String>,
    pub recent_network: Vec<String>,
    pub recent_destinations: Vec<String>,
    pub recent_commands: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            units: Units::default(),
            csv: CsvSeparator::default(),
            notify_scan_end: true,
            theme: ThemeChoice::default(),
            compact: false,
            map_style: map_view::STYLE,
            map_palette: DataPalette::Standard,
            map_names: map_view::NAMES,
            map_shape: Shape::Rectangles,
            map_colours: MapColouring::FileType,
            map_free_space: false,
            scan_mode: SavedScanMode::default(),
            live_updates: true,
            rescan_at_launch: true,
            hidden_drives: Vec::new(),
            explorer_entry: true,
            tree_columns: SavedColumns::default(),
            tree_sort: None,
            list_columns: SavedColumns::default(),
            window: SavedWindow::default(),
            explore_layout: SavedLayout::default(),
            saved_filters: Vec::new(),
            ready_filters_added: false,
            recent_searches: Vec::new(),
            recent_folders: Vec::new(),
            recent_network: Vec::new(),
            recent_destinations: Vec::new(),
            recent_commands: Vec::new(),
        }
    }
}

/// A setting with a fixed list of values, written in the file by key; `ALL` is also the order Settings lists them in
/// (`settings_dialog.rs`).
pub(crate) trait Choice: Copy + 'static {
    const ALL: &'static [Self];
    fn key(self) -> &'static str;
}

impl Choice for Language {
    const ALL: &'static [Self] = &[Self::LikeWindows, Self::Italian, Self::English];
    fn key(self) -> &'static str {
        match self {
            Self::LikeWindows => "like-windows",
            Self::Italian => "italian",
            Self::English => "english",
        }
    }
}

impl Choice for CsvSeparator {
    const ALL: &'static [Self] = &[Self::LikeWindows, Self::Comma, Self::Semicolon, Self::Tab];
    fn key(self) -> &'static str {
        match self {
            Self::LikeWindows => "like-windows",
            Self::Comma => "comma",
            Self::Semicolon => "semicolon",
            Self::Tab => "tab",
        }
    }
}

impl Choice for ThemeChoice {
    const ALL: &'static [Self] = &[Self::LikeWindows, Self::Dark, Self::Light];
    fn key(self) -> &'static str {
        match self {
            Self::LikeWindows => "like-windows",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

impl Choice for SavedScanMode {
    const ALL: &'static [Self] = &[Self::Recommended, Self::Index, Self::Folders];
    fn key(self) -> &'static str {
        match self {
            Self::Recommended => "recommended",
            Self::Index => "index",
            Self::Folders => "folders",
        }
    }
}

impl Choice for DataPalette {
    const ALL: &'static [Self] = &[Self::Standard, Self::Soft, Self::Vivid];
    fn key(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Soft => "soft",
            Self::Vivid => "vivid",
        }
    }
}

impl Choice for ExploreView {
    const ALL: &'static [Self] = &[Self::Table, Self::Both, Self::Map];
    fn key(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Both => "both",
            Self::Map => "map",
        }
    }
}

impl Choice for Units {
    const ALL: &'static [Self] = &Units::ALL;
    fn key(self) -> &'static str {
        Units::key(self)
    }
}

impl Choice for MapStyle {
    const ALL: &'static [Self] = &MapStyle::ALL;
    fn key(self) -> &'static str {
        MapStyle::key(self)
    }
}

impl Choice for NamesMode {
    const ALL: &'static [Self] = &NamesMode::ALL;
    fn key(self) -> &'static str {
        NamesMode::key(self)
    }
}

impl Choice for Shape {
    const ALL: &'static [Self] = &Shape::ALL;
    fn key(self) -> &'static str {
        match self {
            Self::Rectangles => "rectangles",
            Self::Rings => "rings",
            Self::Layers => "layers",
        }
    }
}

impl Choice for MapColouring {
    const ALL: &'static [Self] = &[Self::FileType, Self::Age];
    fn key(self) -> &'static str {
        match self {
            Self::FileType => "file-type",
            Self::Age => "age",
        }
    }
}

fn choice<T: Choice>(text: &str) -> Option<T> {
    T::ALL.iter().copied().find(|value| value.key() == text)
}

fn flag(text: &str) -> Option<bool> {
    match text {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

const SHOWN: &str = "shown";
const HIDDEN: &str = "hidden";
const DESCENDING: &str = "descending";
const ASCENDING: &str = "ascending";

fn flag_text(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

/// A length or a share: a finite number above zero.
fn positive(text: &str) -> Option<f32> {
    text.parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
}

/// A share of a height: above zero, at most the whole.
fn share(text: &str) -> Option<f32> {
    positive(text).filter(|value| *value <= 1.0)
}

/// «1500 900».
fn size(text: &str) -> Option<(f32, f32)> {
    let (width, height) = text.split_once(' ')?;
    Some((positive(width)?, positive(height.trim())?))
}

/// «size 96 shown».
fn column(text: &str) -> Option<SavedColumn> {
    let mut parts = text.split_whitespace();
    let (id, width, shown) = (parts.next()?, parts.next()?, parts.next()?);
    let shown = match shown {
        SHOWN => true,
        HIDDEN => false,
        _ => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(SavedColumn {
        id: id.to_owned(),
        width: positive(width)?,
        shown,
    })
}

/// «size descending».
fn sort(text: &str) -> Option<SavedSort> {
    let (id, direction) = text.split_once(' ')?;
    let descending = match direction.trim() {
        DESCENDING => true,
        ASCENDING => false,
        _ => return None,
    };
    Some(SavedSort {
        id: id.to_owned(),
        descending,
    })
}

/// «Big videos<TAB>size:>1GB type:video».
fn saved_filter(text: &str) -> Option<SavedFilter> {
    let (name, written) = text.split_once('\t')?;
    Some(SavedFilter {
        name: name.trim().to_owned(),
        written: written.trim().to_owned(),
    })
}

/// A text kept on one line of the file: a line break or a tab in it (none can be typed in DiskDome's fields) becomes a
/// space.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r', '\t'], " ")
}

/// The file's keys, each named once for `parse` and `write`.
mod key {
    pub const LANGUAGE: &str = "language";
    pub const UNITS: &str = "units";
    pub const CSV: &str = "csv";
    pub const NOTIFY_SCAN_END: &str = "notify_scan_end";
    pub const THEME: &str = "theme";
    pub const COMPACT: &str = "compact";
    pub const MAP_STYLE: &str = "map_style";
    /// Written by every DiskDome since «Folders» became the map's default: a file without it holds the old default,
    /// saved at close and never chosen, so its style gives way to Folders once.
    pub const FOLDERS_DEFAULT: &str = "map_style_since_folders";
    pub const MAP_PALETTE: &str = "map_palette";
    pub const MAP_NAMES: &str = "map_names";
    pub const MAP_SHAPE: &str = "map_shape";
    pub const MAP_COLOURS: &str = "map_colours";
    pub const MAP_FREE_SPACE: &str = "map_free_space";
    pub const SCAN_MODE: &str = "scan_mode";
    pub const LIVE_UPDATES: &str = "live_updates";
    pub const RESCAN_AT_LAUNCH: &str = "rescan_at_launch";
    pub const HIDDEN_DRIVE: &str = "hidden_drive";
    pub const EXPLORER_ENTRY: &str = "explorer_entry";
    pub const TREE_COLUMN: &str = "tree_column";
    pub const TREE_SORT: &str = "tree_sort";
    pub const LIST_COLUMN: &str = "list_column";
    pub const WINDOW_SIZE: &str = "window_size";
    pub const WINDOW_MAXIMIZED: &str = "window_maximized";
    pub const EXPLORE_VIEW: &str = "explore_view";
    pub const EXPLORE_TABLE_SHARE: &str = "explore_table_share";
    pub const EXPLORE_PANEL_WIDTH: &str = "explore_panel_width";
    pub const EXPLORE_PANEL_HIDDEN: &str = "explore_panel_hidden";
    pub const SAVED_FILTER: &str = "saved_filter";
    pub const READY_FILTERS_ADDED: &str = "ready_filters_added";
    pub const RECENT_SEARCH: &str = "recent_search";
    pub const RECENT_FOLDER: &str = "recent_folder";
    pub const RECENT_NETWORK: &str = "recent_network";
    pub const RECENT_DESTINATION: &str = "recent_destination";
    pub const RECENT_COMMAND: &str = "recent_command";
}

/// Reads the file's text; every line it cannot read is skipped, every value it cannot read keeps its default (§ 6.14:
/// the log says which).
pub fn parse(text: &str) -> Settings {
    let mut settings = Settings::default();
    let mut since_folders = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            eprintln!("settings: a line without «=» skipped: {line}");
            continue;
        };
        if key.trim() == key::FOLDERS_DEFAULT {
            since_folders = true;
            continue;
        }
        if !read_value(&mut settings, key.trim(), value.trim()) {
            eprintln!("settings: «{line}» cannot be read, its default stays");
        }
    }
    if !since_folders {
        settings.map_style = map_view::STYLE;
    }
    settings
}

/// Sets the value of `key` from `value`; false when the value cannot be read. An unknown key is skipped (a later
/// DiskDome's).
fn read_value(s: &mut Settings, key: &str, value: &str) -> bool {
    fn set<T>(field: &mut T, read: Option<T>) -> bool {
        read.map(|value| *field = value).is_some()
    }
    fn push<T>(list: &mut Vec<T>, read: Option<T>) -> bool {
        read.map(|value| list.push(value)).is_some()
    }
    let text = (!value.is_empty()).then(|| value.to_owned());
    match key {
        key::LANGUAGE => set(&mut s.language, choice(value)),
        key::UNITS => set(&mut s.units, choice(value)),
        key::CSV => set(&mut s.csv, choice(value)),
        key::NOTIFY_SCAN_END => set(&mut s.notify_scan_end, flag(value)),
        key::THEME => set(&mut s.theme, choice(value)),
        key::COMPACT => set(&mut s.compact, flag(value)),
        key::MAP_STYLE => set(&mut s.map_style, choice(value)),
        key::MAP_PALETTE => set(&mut s.map_palette, choice(value)),
        key::MAP_NAMES => set(&mut s.map_names, choice(value)),
        key::MAP_SHAPE => set(&mut s.map_shape, choice(value)),
        key::MAP_COLOURS => set(&mut s.map_colours, choice(value)),
        key::MAP_FREE_SPACE => set(&mut s.map_free_space, flag(value)),
        key::SCAN_MODE => set(&mut s.scan_mode, choice(value)),
        key::LIVE_UPDATES => set(&mut s.live_updates, flag(value)),
        key::RESCAN_AT_LAUNCH => set(&mut s.rescan_at_launch, flag(value)),
        key::HIDDEN_DRIVE => push(&mut s.hidden_drives, text),
        key::EXPLORER_ENTRY => set(&mut s.explorer_entry, flag(value)),
        key::TREE_COLUMN => push(&mut s.tree_columns.0, column(value)),
        key::TREE_SORT => set(&mut s.tree_sort, sort(value).map(Some)),
        key::LIST_COLUMN => push(&mut s.list_columns.0, column(value)),
        key::WINDOW_SIZE => set(&mut s.window.size, size(value).map(Some)),
        key::WINDOW_MAXIMIZED => set(&mut s.window.maximized, flag(value)),
        key::EXPLORE_VIEW => set(&mut s.explore_layout.view, choice(value)),
        key::EXPLORE_TABLE_SHARE => set(&mut s.explore_layout.table_share, share(value).map(Some)),
        key::EXPLORE_PANEL_WIDTH => {
            set(&mut s.explore_layout.panel_width, positive(value).map(Some))
        }
        key::EXPLORE_PANEL_HIDDEN => set(&mut s.explore_layout.panel_hidden, flag(value)),
        key::SAVED_FILTER => push(&mut s.saved_filters, saved_filter(value)),
        key::READY_FILTERS_ADDED => set(&mut s.ready_filters_added, flag(value)),
        key::RECENT_SEARCH => push(&mut s.recent_searches, text),
        key::RECENT_FOLDER => push(&mut s.recent_folders, text),
        key::RECENT_NETWORK => push(&mut s.recent_network, text),
        key::RECENT_DESTINATION => push(&mut s.recent_destinations, text),
        key::RECENT_COMMAND => push(&mut s.recent_commands, text),
        _ => true,
    }
}

/// The file's text: every setting, the lists one line per item in their order.
pub fn write(s: &Settings) -> String {
    let mut lines = vec![HEADER.to_owned()];
    let mut line = |key: &str, value: &str| lines.push(format!("{key} = {value}"));
    line(key::LANGUAGE, s.language.key());
    line(key::UNITS, Choice::key(s.units));
    line(key::CSV, s.csv.key());
    line(key::NOTIFY_SCAN_END, flag_text(s.notify_scan_end));
    line(key::THEME, s.theme.key());
    line(key::COMPACT, flag_text(s.compact));
    line(key::MAP_STYLE, Choice::key(s.map_style));
    line(key::FOLDERS_DEFAULT, flag_text(true));
    line(key::MAP_PALETTE, s.map_palette.key());
    line(key::MAP_NAMES, Choice::key(s.map_names));
    line(key::MAP_SHAPE, s.map_shape.key());
    line(key::MAP_COLOURS, s.map_colours.key());
    line(key::MAP_FREE_SPACE, flag_text(s.map_free_space));
    line(key::SCAN_MODE, s.scan_mode.key());
    line(key::LIVE_UPDATES, flag_text(s.live_updates));
    line(key::RESCAN_AT_LAUNCH, flag_text(s.rescan_at_launch));
    for drive in &s.hidden_drives {
        line(key::HIDDEN_DRIVE, &one_line(drive));
    }
    line(key::EXPLORER_ENTRY, flag_text(s.explorer_entry));
    for (key, columns) in [
        (key::TREE_COLUMN, &s.tree_columns),
        (key::LIST_COLUMN, &s.list_columns),
    ] {
        for column in &columns.0 {
            let shown = if column.shown { SHOWN } else { HIDDEN };
            line(key, &format!("{} {} {shown}", column.id, column.width));
        }
    }
    if let Some(sort) = &s.tree_sort {
        let direction = if sort.descending {
            DESCENDING
        } else {
            ASCENDING
        };
        line(key::TREE_SORT, &format!("{} {direction}", sort.id));
    }
    if let Some((width, height)) = s.window.size {
        line(key::WINDOW_SIZE, &format!("{width} {height}"));
    }
    line(key::WINDOW_MAXIMIZED, flag_text(s.window.maximized));
    let layout = &s.explore_layout;
    line(key::EXPLORE_VIEW, layout.view.key());
    if let Some(share) = layout.table_share {
        line(key::EXPLORE_TABLE_SHARE, &share.to_string());
    }
    if let Some(width) = layout.panel_width {
        line(key::EXPLORE_PANEL_WIDTH, &width.to_string());
    }
    line(key::EXPLORE_PANEL_HIDDEN, flag_text(layout.panel_hidden));
    for filter in &s.saved_filters {
        let value = format!("{}\t{}", one_line(&filter.name), one_line(&filter.written));
        line(key::SAVED_FILTER, &value);
    }
    line(key::READY_FILTERS_ADDED, flag_text(s.ready_filters_added));
    for (key, list) in [
        (key::RECENT_SEARCH, &s.recent_searches),
        (key::RECENT_FOLDER, &s.recent_folders),
        (key::RECENT_NETWORK, &s.recent_network),
        (key::RECENT_DESTINATION, &s.recent_destinations),
        (key::RECENT_COMMAND, &s.recent_commands),
    ] {
        for item in list {
            line(key, &one_line(item));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

/// DiskDome's folder, `%LOCALAPPDATA%\DiskDome`, where the settings file lives; `None` when Windows cannot say.
pub fn folder() -> Option<PathBuf> {
    diskdome_platform::summaries::local_app_data()
        .map(|base| base.join(diskdome_platform::summaries::APP))
}

/// The settings saved in `folder`: the defaults when there is no file yet, or when it cannot be read (said in the log).
pub fn load_from(folder: &Path) -> Settings {
    match std::fs::read_to_string(folder.join(FILE)) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Settings::default(),
        Err(error) => {
            eprintln!("settings: the file cannot be read, the defaults apply: {error}");
            Settings::default()
        }
    }
}

/// Saves `settings` in `folder`, created if missing: written beside the file, then renamed over it.
pub fn save_to(folder: &Path, settings: &Settings) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let part = folder.join(PART);
    std::fs::write(&part, write(settings))?;
    std::fs::rename(&part, folder.join(FILE))
}

/// Selects the interface's language (§ 6.10): nothing to do for Windows' own, which Slint picks at start (Italian if
/// Windows is Italian, else the English source). Call it once the window exists, before it shows.
pub fn use_language(language: Language) {
    let code = match language {
        Language::LikeWindows => return,
        Language::Italian => "it",
        Language::English => "en",
    };
    if let Err(error) = slint::select_bundled_translation(code) {
        eprintln!("settings: the language «{code}» cannot be selected: {error:?}");
    }
}

/// The theme `choice` gives while Windows' apps are `system`.
pub fn theme_mode(choice: ThemeChoice, system: SystemTheme) -> ThemeMode {
    match choice {
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::LikeWindows => match system {
            SystemTheme::Dark => ThemeMode::Dark,
            SystemTheme::Light => ThemeMode::Light,
        },
    }
}

/// The settings of the window's thread, where they were saved, and the timer that follows Windows.
#[derive(Default)]
struct State {
    settings: Settings,
    folder: Option<PathBuf>,
    // Held only to keep the timer running: a dropped Timer stops.
    _follow: Option<Timer>,
}

thread_local! {
    // One main window per thread (the app has one; each test its own thread): its settings live on its UI thread.
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Gives the window its settings: the switches they set, the saved size (maximised if it was), and Windows' theme and
/// animations followed while it runs. `update` saves them in `folder` from now on (none: kept for the run only, as the
/// tests do). Call it before the window shows; the language is `use_language`'s.
pub fn install(window: &MainWindow, settings: Settings, folder: Option<PathBuf>) {
    restore_window(window, settings.window);
    apply(window, &settings);
    let follow = Timer::default();
    let weak = window.as_weak();
    follow.start(TimerMode::Repeated, SYSTEM_CHECK, move || {
        if let Some(window) = weak.upgrade() {
            let theme = STATE.with_borrow(|state| state.settings.theme);
            follow_system(&window, theme);
        }
    });
    STATE.set(State {
        settings,
        folder,
        _follow: Some(follow),
    });
}

/// The settings now, as the window's thread holds them.
pub fn current(_window: &MainWindow) -> Settings {
    STATE.with_borrow(|state| state.settings.clone())
}

/// Changes the settings with `change`, saves them at once (a failure goes to the log) and applies them to the window's
/// switches.
pub fn update(window: &MainWindow, change: impl FnOnce(&mut Settings)) {
    let (settings, folder) = STATE.with_borrow_mut(|state| {
        change(&mut state.settings);
        (state.settings.clone(), state.folder.clone())
    });
    if let Some(folder) = folder
        && let Err(error) = save_to(&folder, &settings)
    {
        eprintln!("settings: not saved: {error}");
    }
    apply(window, &settings);
}

/// Puts `item` first in the recent list `recent`, once by `same` (a path whatever its case, a search as written),
/// keeping at most `cap` (every recent list, newest first).
pub fn push_recent(
    recent: &mut Vec<String>,
    item: &str,
    cap: usize,
    same: impl Fn(&str, &str) -> bool,
) {
    recent.retain(|kept| !same(kept, item));
    recent.insert(0, item.to_owned());
    recent.truncate(cap);
}

/// Keeps the window's size and whether it is maximised, as it closes. A minimised or maximised window keeps the size it
/// had before.
pub fn remember_window(window: &MainWindow) {
    let native = window.window();
    let maximized = native.is_maximized();
    let size = (!maximized && !native.is_minimized()).then(|| {
        let size = native.size().to_logical(native.scale_factor());
        (size.width, size.height)
    });
    update(window, |settings| {
        settings.window.maximized = maximized;
        if size.is_some() {
            settings.window.size = size;
        }
    });
}

fn restore_window(window: &MainWindow, saved: SavedWindow) {
    if let Some((width, height)) = saved.size {
        window.window().set_size(LogicalSize::new(width, height));
    }
    if saved.maximized {
        window.window().set_maximized(true);
        window.global::<WindowApi>().set_maximized(true);
    }
}

/// The run-time switches the settings set: density, units, the map's style and palette, then what also follows Windows.
fn apply(window: &MainWindow, settings: &Settings) {
    window.global::<Size>().set_compact(settings.compact);
    set_units(settings.units);
    let data = window.global::<Data>();
    data.set_style(crate::explore_map::ui_style(settings.map_style));
    data.set_palette(settings.map_palette);
    follow_system(window, settings.theme);
}

/// The theme (Windows' own when «Like Windows») and reduced motion when Windows' «Animation effects» are off. Run every
/// `SYSTEM_CHECK`: Slint redraws nothing when a property is set to the value it has.
fn follow_system(window: &MainWindow, theme: ThemeChoice) {
    window
        .global::<Theme>()
        .set_mode(theme_mode(theme, appearance::system_theme()));
    window
        .global::<MotionSwitch>()
        .invoke_set_reduced(!appearance::animations_on());
}

#[cfg(test)]
mod tests {
    use diskdome_platform::appearance::SystemTheme;
    use diskdome_treemap::{MapStyle, NamesMode, Shape};

    use super::{
        CsvSeparator, DataPalette, ExploreView, Language, MapColouring, SavedColumn, SavedColumns,
        SavedFilter, SavedLayout, SavedScanMode, SavedSort, SavedWindow, Settings, ThemeChoice,
        ThemeMode, Units, load_from, parse, save_to, theme_mode, write,
    };

    /// A temp folder of the test's own, removed when it ends: no test touches the real settings.
    struct TempFolder(std::path::PathBuf);

    impl TempFolder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("diskdome-settings-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Every value away from its default, the lists with two items and a path with spaces and backslashes.
    fn changed() -> Settings {
        Settings {
            language: Language::Italian,
            units: Units::Binary,
            csv: CsvSeparator::Semicolon,
            notify_scan_end: false,
            theme: ThemeChoice::Light,
            compact: true,
            map_style: MapStyle::Cushion,
            map_palette: DataPalette::Vivid,
            map_names: NamesMode::All,
            map_shape: Shape::Rings,
            map_colours: MapColouring::Age,
            map_free_space: true,
            scan_mode: SavedScanMode::Folders,
            live_updates: false,
            rescan_at_launch: false,
            hidden_drives: vec!["D:".into(), "E:".into()],
            explorer_entry: false,
            tree_columns: SavedColumns(vec![
                SavedColumn {
                    id: "name".into(),
                    width: 240.0,
                    shown: true,
                },
                SavedColumn {
                    id: "created".into(),
                    width: 120.5,
                    shown: false,
                },
            ]),
            tree_sort: Some(SavedSort {
                id: "modified".into(),
                descending: false,
            }),
            list_columns: SavedColumns(vec![SavedColumn {
                id: "size".into(),
                width: 96.0,
                shown: true,
            }]),
            window: SavedWindow {
                size: Some((1500.0, 900.0)),
                maximized: true,
            },
            explore_layout: SavedLayout {
                view: ExploreView::Map,
                table_share: Some(0.25),
                panel_width: Some(300.0),
                panel_hidden: true,
            },
            saved_filters: vec![SavedFilter {
                name: "Big videos".into(),
                written: "size:>1GB type:video".into(),
            }],
            ready_filters_added: true,
            recent_searches: vec!["vhdx".into(), "node_modules".into()],
            recent_folders: vec![r"C:\Users\me\My Projects".into()],
            recent_network: vec![r"\\nas\share".into()],
            recent_destinations: vec![r"D:\Archive".into()],
            recent_commands: vec!["export".into()],
        }
    }

    #[test]
    fn every_setting_comes_back_as_written() {
        assert_eq!(parse(&write(&changed())), changed());
        assert_eq!(parse(&write(&Settings::default())), Settings::default());
    }

    /// § 6.10's defaults: what a PC with no file gets.
    #[test]
    fn the_defaults_are_the_specs() {
        let s = Settings::default();
        assert_eq!(
            (s.language, s.units, s.csv, s.theme),
            (
                Language::LikeWindows,
                Units::LikeExplorer,
                CsvSeparator::LikeWindows,
                ThemeChoice::LikeWindows
            )
        );
        assert!(s.notify_scan_end && s.live_updates && s.rescan_at_launch && s.explorer_entry);
        assert!(!s.compact && !s.ready_filters_added && !s.window.maximized);
        assert_eq!(
            (s.map_style, s.map_palette, s.map_names),
            (MapStyle::Folders, DataPalette::Standard, NamesMode::Many)
        );
        assert_eq!(
            (s.map_shape, s.map_colours, s.map_free_space),
            (Shape::Rectangles, MapColouring::FileType, false),
            "the map's options: rectangles by file type, no free space (§ 4.4)"
        );
        assert_eq!(s.explore_layout.view, ExploreView::Both);
        assert_eq!(s.scan_mode, SavedScanMode::Recommended);
    }

    /// Saved in a folder that does not exist yet, read back the same; written through the `.part` file, which does not
    /// stay.
    #[test]
    fn saved_settings_load_back_and_leave_no_part_file() {
        let temp = TempFolder::new("round-trip");
        let folder = temp.0.join("DiskDome");
        assert_eq!(load_from(&folder), Settings::default(), "no file yet");
        save_to(&folder, &changed()).expect("saved");
        assert_eq!(load_from(&folder), changed());
        save_to(&folder, &Settings::default()).expect("saved over the first");
        assert_eq!(load_from(&folder), Settings::default());
        assert!(!folder.join(super::PART).exists());
    }

    /// A broken value keeps its default and the others still read; unknown keys and lines without «=» are skipped.
    #[test]
    fn a_broken_value_keeps_its_default() {
        let s = parse(
            "theme = purple\n\
             compact = true\n\
             units = decimal\n\
             window_size = 1500 tall\n\
             explore_table_share = 1.5\n\
             tree_column = size wide shown\n\
             tree_column = name 200 shown\n\
             saved_filter = no tab here\n\
             a later setting = 3\n\
             just words\n",
        );
        let expected = Settings {
            compact: true,
            units: Units::Decimal,
            tree_columns: SavedColumns(vec![SavedColumn {
                id: "name".into(),
                width: 200.0,
                shown: true,
            }]),
            ..Settings::default()
        };
        assert_eq!(s, expected);
    }

    /// A file written before «Folders» became the default holds the old default, never chosen: the map starts in
    /// Folders once; a style chosen since then stays.
    #[test]
    fn a_style_saved_before_folders_gives_way_to_folders_once() {
        assert_eq!(parse("map_style = vignette\n").map_style, MapStyle::Folders);
        let chosen = Settings {
            map_style: MapStyle::Cushion,
            ..Settings::default()
        };
        assert_eq!(parse(&write(&chosen)).map_style, MapStyle::Cushion);
    }

    /// A file that is not text at all (another program's, or damaged): the defaults.
    #[test]
    fn a_file_that_is_not_text_gives_the_defaults() {
        let temp = TempFolder::new("not-text");
        std::fs::create_dir_all(&temp.0).expect("folder");
        std::fs::write(temp.0.join(super::FILE), [0xff, 0xfe, 0x00, 0x9f]).expect("written");
        assert_eq!(load_from(&temp.0), Settings::default());
    }

    /// A line break in a recent search cannot split the file: it is kept on its line.
    #[test]
    fn a_line_break_stays_on_its_line() {
        let s = Settings {
            recent_searches: vec!["two\nlines".into()],
            ..Settings::default()
        };
        assert_eq!(
            parse(&write(&s)).recent_searches,
            vec!["two lines".to_owned()]
        );
    }

    /// «Like Windows» takes Windows' app mode; Dark and Light ignore it.
    #[test]
    fn like_windows_follows_the_system_theme() {
        assert_eq!(
            theme_mode(ThemeChoice::LikeWindows, SystemTheme::Light),
            ThemeMode::Light
        );
        assert_eq!(
            theme_mode(ThemeChoice::LikeWindows, SystemTheme::Dark),
            ThemeMode::Dark
        );
        assert_eq!(
            theme_mode(ThemeChoice::Dark, SystemTheme::Light),
            ThemeMode::Dark
        );
        assert_eq!(
            theme_mode(ThemeChoice::Light, SystemTheme::Dark),
            ThemeMode::Light
        );
    }
}
