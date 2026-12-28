//! The Overview (`crates/ui/ui/screens/overview.slint`, `overview-api.slint`, `docs/screens.md` § 4.5 «Overview», § 6.11,
//! § 6.15 rows 5–7): the figures of the drive shown, counted on a worker from its scan as Explore keeps it and under the
//! tab's filters (§ 6.6): the totals per file type, `diskdome_core::views::places` (where the space goes, the largest
//! files), Clean-up's groups and their total through `diskdome_core::cleanup::{groups, can_free_total}`, the one function
//! Clean-up's header says too, and what Windows keeps for itself. They reach `OverviewApi` as numbers and figures; the
//! screen writes the sentences. The small map is a second `MapView` over Explore's map colours, drawn at the card's size
//! with Explore's map options (`explore_map::options`). A folder or a file drills into Explore (`navigation::drill`); a
//! file type is highlighted in Explore's map (`explore::highlight`). A row of Windows' space opens Windows' own tool,
//! never elevated (rule 4, `diskdome_platform::windows_tools`). Nothing here deletes, moves or renames anything (rule 3).
//!
//! `show` is called wherever what the Overview shows may change: a section or a tab shown (`navigation`), a scan shown
//! or a filter counted (`explore`). Each drive keeps its last count, shown at once while its scan, the scan's edits and
//! the filter are the same (§ 2.1: switching tabs is instant); otherwise one count runs at a time (`filters::Slot`), the
//! latest wanted waiting. A count takes passes over every entry (places, Clean-up's groups and, under a filter, the file
//! types): hundreds of milliseconds on 14 million entries, so off the interface's thread. `forget` lets a closed or
//! rescanned drive's tree go.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, RwLock, Weak as WeakArc};
use std::thread::JoinHandle;

use diskdome_core::cleanup::{self, CleanupGroups};
use diskdome_core::views::{Scope, places};
use diskdome_core::{FileCategory, FilteredTotals, SharedTree, Stats, Tree};
use diskdome_platform::windows_tools::WindowsTool;
use diskdome_treemap::NamesMode;
use slint::{ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, Weak};

use crate::explore_map::{self, map_colours};
use crate::explore_tree::read;
use crate::file_types::{FileTypes, Highlight, Look, WindowLook, ui_category};
use crate::filters::{self, Slot};
use crate::generated::{
    ChartSegment, DataShade, Drive, ExploreApi, ExploreView, FileTypesMode, MainWindow, NavApi,
    OverviewApi, OverviewCategory, OverviewGroup, OverviewGroupRow, OverviewItem, OverviewPartRow,
    Section, TextJoin, WindowsPart,
};
use crate::map_view::{MapOptions, MapView};
use crate::navigation::{self, Drill};
use crate::scan::POLL;
use crate::table_cells::{percent_text, size_text};
use crate::{explore, model};

/// Clean-up's groups in `CleanupGroups::totals`' order.
const GROUPS: [OverviewGroup; 3] = [
    OverviewGroup::Rebuildable,
    OverviewGroup::Temporary,
    OverviewGroup::OldDownloads,
];
/// Where each part of Windows' space lies below a drive's root, as Windows names it (§ 4.5 «Windows' space»): the
/// updates and components are three folders of `Windows`.
const PARTS: [(WindowsPart, &[&[&str]]); 5] = [
    (WindowsPart::PageFile, &[&["pagefile.sys"]]),
    (WindowsPart::Hibernation, &[&["hiberfil.sys"]]),
    (
        WindowsPart::RestorePoints,
        &[&["System Volume Information"]],
    ),
    (
        WindowsPart::Components,
        &[
            &["Windows", "WinSxS"],
            &["Windows", "SoftwareDistribution"],
            &["Windows", "Installer"],
        ],
    ),
    (WindowsPart::RecycleBin, &[&["$Recycle.Bin"]]),
];
/// The parts «You can free» lists with Windows' tools (§ 4.5): the Recycle Bin on every drive, hibernation and
/// Windows Update on the system drive.
const FREEABLE_PARTS: [WindowsPart; 3] = [
    WindowsPart::RecycleBin,
    WindowsPart::Hibernation,
    WindowsPart::Components,
];

/// A scan's tree, held without keeping it.
type WeakTree = WeakArc<RwLock<Tree>>;

/// What a count was made of: the drive, its tree, the tree's edits and the filter. The tree and the filter are held
/// weakly, so a count kept never keeps a closed or replaced scan in memory, and compared by `Arc::ptr_eq`.
#[derive(Clone)]
struct Key {
    drive: SharedString,
    tree: WeakTree,
    generation: u64,
    filter: Option<WeakArc<FilteredTotals>>,
}

impl Key {
    fn new(drive: &str, tree: &SharedTree, filter: Option<&Arc<FilteredTotals>>) -> Self {
        Self {
            drive: drive.into(),
            tree: Arc::downgrade(tree),
            generation: read(tree).generation(),
            filter: filter.map(Arc::downgrade),
        }
    }

    /// Whether this count is of `drive`'s `tree` as it is now, under `filter`.
    fn is_of(&self, drive: &str, tree: &SharedTree, filter: Option<&Arc<FilteredTotals>>) -> bool {
        self.drive == drive
            && self.is_of_tree(tree)
            && self.generation == read(tree).generation()
            && match (&self.filter, filter) {
                (Some(kept), Some(now)) => {
                    kept.upgrade().is_some_and(|kept| Arc::ptr_eq(&kept, now))
                }
                (None, None) => true,
                (Some(_), None) | (None, Some(_)) => false,
            }
    }

    /// Whether this count is of `tree`, whatever its edits and filter: of this scan, not of one replaced.
    fn is_of_tree(&self, tree: &SharedTree) -> bool {
        self.tree
            .upgrade()
            .is_some_and(|kept| Arc::ptr_eq(&kept, tree))
    }
}

/// An entry the Overview lists, with what its row says.
struct Item {
    entry: u32,
    name: String,
    /// Its folder, below the drive.
    folder: String,
    size: u64,
}

/// What a worker is given.
struct Job {
    key: Key,
    tree: SharedTree,
    filtered: Option<Arc<FilteredTotals>>,
    /// The whole scan's totals per file type, which a filter replaces with its own.
    stats: Stats,
    /// The scanned root as Windows names it (`C:\`), where Clean-up finds the user's Temp and Downloads.
    scanned: String,
    now: u32,
}

/// What a worker counted.
struct Counted {
    key: Key,
    /// The bytes counted below the root.
    total: u64,
    stats: Stats,
    places: Vec<Item>,
    files: Vec<Item>,
    groups: CleanupGroups,
    can_free: u64,
    /// Windows' space: each part found, its bytes on disk.
    parts: Vec<(WindowsPart, u64)>,
}

/// The small map, of a drive's tree.
struct SmallMap {
    drive: SharedString,
    tree: WeakTree,
    view: MapView,
    /// Whether it was laid out at its size: until then there is nothing to paint again.
    laid_out: bool,
}

/// The rows on screen and what is behind them, for the clicks.
struct Shown {
    key: Key,
    categories: Vec<FileCategory>,
    legend: Rc<FileTypes>,
    places: Vec<u32>,
    files: Vec<u32>,
    /// Each group's largest item.
    groups: [Option<u32>; 3],
}

struct Overview {
    window: Weak<MainWindow>,
    /// The last count of each drive.
    counts: Vec<Counted>,
    shown: Option<Shown>,
    map: Option<SmallMap>,
    /// The legend's room, for its columns.
    legend_room: f32,
    slot: Slot<Job>,
    sender: Sender<Counted>,
    receiver: Receiver<Counted>,
    worker: Option<JoinHandle<()>>,
}

/// Opens a tool of Windows: `false` when it did not open.
pub type ToolOpener = fn(WindowsTool) -> bool;

thread_local! {
    // shortcut: one Overview per thread, the main window's, as one Explore (`explore::EXPLORER`).
    static OVERVIEW: RefCell<Option<Overview>> = const { RefCell::new(None) };
    static TIMER: Timer = Timer::default();
    static OPEN_TOOL: Cell<ToolOpener> = const { Cell::new(silent_tool) };
    static SILENT_TOOLS: RefCell<Vec<WindowsTool>> = const { RefCell::new(Vec::new()) };
}

/// Makes `open` the way Windows' tools open, on this thread: the system's only from the app's own run
/// (`main_window::run`); everywhere else a silent one, so no test opens a window of Windows.
// shortcut: its own injection, not a field of `context_menu::Shell`, while the file actions' work owns that file; merge
// it there once both have landed.
pub fn use_tools(open: ToolOpener) {
    OPEN_TOOL.set(open);
}

/// The tools the silent opener was asked to open on this thread, in order.
pub fn silent_tools() -> Vec<WindowsTool> {
    SILENT_TOOLS.with_borrow(Clone::clone)
}

fn silent_tool(tool: WindowsTool) -> bool {
    SILENT_TOOLS.with_borrow_mut(|tools| tools.push(tool));
    true
}

fn with<T>(act: impl FnOnce(&mut Overview) -> T) -> Option<T> {
    OVERVIEW.with_borrow_mut(|overview| overview.as_mut().map(act))
}

/// Wires the main window's `OverviewApi`, with nothing counted yet.
pub fn install(window: &MainWindow) {
    let (sender, receiver) = channel();
    OVERVIEW.set(Some(Overview {
        window: window.as_weak(),
        counts: Vec::new(),
        shown: None,
        map: None,
        legend_room: 0.0,
        slot: Slot::default(),
        sender,
        receiver,
        worker: None,
    }));
    let api = window.global::<OverviewApi>();
    let weak = window.as_weak();
    api.on_map_resized(move |width, height| {
        if let Some(window) = weak.upgrade() {
            draw_map(&window, |map| map.resize(width, height));
        }
    });
    let weak = window.as_weak();
    api.on_map_restyled(move || {
        if let Some(window) = weak.upgrade() {
            draw_map(&window, |_| true);
        }
    });
    let weak = window.as_weak();
    api.on_map_repainted(move || {
        if let Some(window) = weak.upgrade() {
            paint_map(&window);
        }
    });
    let weak = window.as_weak();
    api.on_legend_room(move |room| {
        with(|o| o.legend_room = room);
        if let Some(window) = weak.upgrade() {
            show_legend_columns(&window);
        }
    });
    let weak = window.as_weak();
    api.on_category_activated(move |index| {
        let category = shown(|s| at(&s.categories, index));
        if let (Some(window), Some(category)) = (weak.upgrade(), category) {
            highlight(&window, Highlight::Category(category));
        }
    });
    let weak = window.as_weak();
    api.on_legend_activated(move |row| {
        let target = shown(|s| s.legend.target(usize::try_from(row).ok()?));
        if let (Some(window), Some(target)) = (weak.upgrade(), target) {
            highlight(&window, target);
        }
    });
    let weak = window.as_weak();
    api.on_place_activated(move |index| {
        if let Some(window) = weak.upgrade() {
            drill(&window, shown(|s| at(&s.places, index)));
        }
    });
    let weak = window.as_weak();
    api.on_file_activated(move |index| {
        if let Some(window) = weak.upgrade() {
            drill(&window, shown(|s| at(&s.files, index)));
        }
    });
    let weak = window.as_weak();
    api.on_group_shown(move |group| {
        if let Some(window) = weak.upgrade() {
            let slot = GROUPS.iter().position(|&g| g == group);
            drill(&window, slot.and_then(|slot| shown(|s| s.groups[slot])));
        }
    });
    api.on_tool_opened(|part| {
        let tool = tool(part);
        if !OPEN_TOOL.get()(tool) {
            eprintln!("overview: Windows did not open {tool:?}");
        }
    });
}

/// `read` of the rows on screen; none before a count is shown.
fn shown<T>(read: impl FnOnce(&Shown) -> Option<T>) -> Option<T> {
    with(|o| o.shown.as_ref().and_then(read)).flatten()
}

/// The item at `index` of a list shown.
fn at<T: Copy>(list: &[T], index: i32) -> Option<T> {
    usize::try_from(index)
        .ok()
        .and_then(|i| list.get(i).copied())
}

/// Explore with `select` selected, a step of the tab's history (§ 6.11).
fn drill(window: &MainWindow, select: Option<u32>) {
    if select.is_none() {
        return;
    }
    navigation::drill(
        window,
        Drill {
            section: Section::Explore,
            filter: None,
            select,
            zoom: None,
        },
    );
}

/// A file type of the bar or the legend: Explore's map with it highlighted, as the side panel's click does (§ 4.5,
/// § 4.4); the search and the filters stay as they are.
fn highlight(window: &MainWindow, highlight: Highlight) {
    window.global::<NavApi>().invoke_go(Section::Explore);
    window.global::<ExploreApi>().set_view(ExploreView::Map);
    explore::highlight(highlight);
}

/// The tool that manages `part` (§ 4.5 «Windows' space»).
fn tool(part: WindowsPart) -> WindowsTool {
    match part {
        WindowsPart::PageFile => WindowsTool::PerformanceOptions,
        WindowsPart::Hibernation => WindowsTool::PowerOptions,
        WindowsPart::RestorePoints => WindowsTool::SystemProtection,
        WindowsPart::Components => WindowsTool::DiskCleanup,
        WindowsPart::RecycleBin => WindowsTool::RecycleBin,
    }
}

/// `drive`'s tab closed or its scan replaced: its count, its rows and its small map go, and with them every hold on its
/// tree. The figures on screen stay until the next `show`.
pub fn forget(drive: &str) {
    with(|o| {
        o.counts.retain(|counted| counted.key.drive != drive);
        if o.shown
            .as_ref()
            .is_some_and(|shown| shown.key.drive == drive)
        {
            o.shown = None;
        }
        if o.map.as_ref().is_some_and(|map| map.drive == drive) {
            o.map = None;
        }
    });
}

/// The Overview of the drive shown, when it is the section shown: Windows' figures of the drive at once; the drive's
/// last count at once when it is of the scan as it is; else a count, the last figures of the same scan staying meanwhile.
pub fn show(window: &MainWindow) {
    if window.global::<NavApi>().get_section() != Section::Overview {
        return;
    }
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    let Some((tree, stats)) =
        explore::with_scan(&drive.name, |tree, stats| (tree.clone(), stats.clone()))
    else {
        return;
    };
    let filtered = filters::totals(&drive.name);
    show_drive(window, &drive);
    small_map(window, &drive.name, &tree, filtered.clone());
    let on_screen = shown(|s| Some(s.key.is_of(&drive.name, &tree, filtered.as_ref())));
    if on_screen == Some(true) {
        return;
    }
    let kept = with(|o| {
        let at = o.counts.iter().position(|c| c.key.drive == drive.name)?;
        let key = &o.counts[at].key;
        key.is_of_tree(&tree)
            .then(|| (at, key.is_of(&drive.name, &tree, filtered.as_ref())))
    })
    .flatten();
    match kept {
        Some((at, current)) => {
            show_kept(window, at);
            if current {
                return;
            }
        }
        None => window.global::<OverviewApi>().set_counted(false),
    }
    let job = Job {
        key: Key::new(&drive.name, &tree, filtered.as_ref()),
        tree,
        filtered,
        stats,
        scanned: drive.path.to_string(),
        now: u32::try_from(crate::scan_time::now()).unwrap_or(0),
    };
    if let Some(job) = with(|o| o.slot.want(job)).flatten() {
        start(job);
    }
}

/// Starts `job` on a worker, and the poll that hears its end.
fn start(job: Job) {
    with(|o| {
        let sender = o.sender.clone();
        o.worker = Some(std::thread::spawn(move || {
            if sender.send(count(job)).is_err() {
                eprintln!("overview: counted for a window that has closed");
            }
        }));
    });
    TIMER.with(|timer| {
        if !timer.running() {
            timer.start(TimerMode::Repeated, POLL, poll);
        }
    });
}

/// The headline's figures of the drive, Windows' (used and free are the section bar's, `NavApi`).
fn show_drive(window: &MainWindow, drive: &Drive) {
    let api = window.global::<OverviewApi>();
    api.set_drive(drive.name.clone());
    api.set_system(drive.system);
    api.set_has_capacity(drive.total > 0.0);
    api.set_used(drive.used);
    api.set_capacity(drive.total);
    api.set_capacity_text(drive.total_text.clone());
    api.set_full_text(percent_text(drive.used as u64, drive.total as u64).into());
}

/// The small map of `tree`, over Explore's colours: a new one when the tree is another, drawn at the size the last one
/// had; else painted again when the filter that dims it changed.
fn small_map(
    window: &MainWindow,
    drive: &str,
    tree: &SharedTree,
    dim: Option<Arc<FilteredTotals>>,
) {
    let size = with(|o| match &o.map {
        Some(map)
            if map
                .tree
                .upgrade()
                .is_some_and(|kept| Arc::ptr_eq(&kept, tree)) =>
        {
            None
        }
        Some(map) => Some(map.view.size),
        None => Some((0, 0)),
    })
    .flatten();
    if let Some((width, height)) = size {
        let Some(colours) = explore::map_drive(drive) else {
            return;
        };
        let mut view = MapView::new(colours);
        view.dim = dim;
        with(|o| {
            o.map = Some(SmallMap {
                drive: drive.into(),
                tree: Arc::downgrade(tree),
                view,
                laid_out: false,
            });
        });
        let pixels = |side: u32| i32::try_from(side).unwrap_or(0);
        draw_map(window, |map| map.resize(pixels(width), pixels(height)));
        return;
    }
    let dimmed_again = with(|o| {
        let map = o.map.as_mut()?;
        let same = match (&map.view.dim, &dim) {
            (Some(kept), Some(now)) => Arc::ptr_eq(kept, now),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        map.view.dim = dim;
        Some(!same)
    })
    .flatten();
    if dimmed_again == Some(true) {
        paint_map(window);
    }
}

/// Runs `change` on the small map and lays it out and draws it again when it says so and it has a size: with Explore's
/// map options (`explore_map::options`), names on the largest rectangles at most (§ 4.5).
fn draw_map(window: &MainWindow, change: impl FnOnce(&mut MapView) -> bool) {
    let explore = window.global::<ExploreApi>();
    let scale = window.window().scale_factor();
    let look = WindowLook(window.as_weak());
    let drawn = with(|o| {
        let map = o.map.as_mut()?;
        if !change(&mut map.view) || map.view.size == (0, 0) {
            return None;
        }
        let options = explore_map::options(&explore, scale, &map.view);
        map.view.set_options(MapOptions {
            names: few_names(options.names),
            ..options
        });
        let buffer = map.view.draw(&map_colours(&explore, &look));
        map.laid_out = true;
        Some((buffer, map.view.labels(scale)))
    })
    .flatten();
    if let Some((buffer, labels)) = drawn {
        let api = window.global::<OverviewApi>();
        api.set_map_buffer(Image::from_rgba8(buffer));
        api.set_map_labels(model(labels));
    }
}

/// The small map painted again over its layout: the filter's dim or the theme's colours changed.
fn paint_map(window: &MainWindow) {
    let explore = window.global::<ExploreApi>();
    let look = WindowLook(window.as_weak());
    let buffer = with(|o| {
        let map = o.map.as_mut().filter(|map| map.laid_out)?;
        Some(map.view.paint(&map_colours(&explore, &look)))
    })
    .flatten();
    if let Some(buffer) = buffer {
        window
            .global::<OverviewApi>()
            .set_map_buffer(Image::from_rgba8(buffer));
    }
}

/// Explore's choice of names, at most the largest rectangles': the card is small.
fn few_names(names: NamesMode) -> NamesMode {
    match names {
        NamesMode::None => NamesMode::None,
        NamesMode::Few | NamesMode::Many | NamesMode::All => NamesMode::Few,
    }
}

/// The counts of `job`, on a worker.
fn count(job: Job) -> Counted {
    let tree = read(&job.tree);
    let filtered = job.filtered.as_deref();
    let root = tree.root;
    let scope = Scope::new(&tree, root, filtered);
    let found = places(&tree, root, filtered);
    let item = |entry: u32| Item {
        entry,
        name: tree.name(entry).to_owned(),
        folder: tree.path(tree.parent[entry as usize], '\\'),
        size: scope.size(entry as usize),
    };
    let user = diskdome_platform::places::user_places(&job.scanned);
    let groups = cleanup::groups(&tree, root, &user, job.now, filtered);
    Counted {
        total: scope.size(root as usize),
        stats: filtered.map_or(job.stats, |f| f.stats(&tree)),
        places: found.where_space_goes.iter().map(|&e| item(e)).collect(),
        files: found.largest_files.iter().map(|&e| item(e)).collect(),
        can_free: cleanup::can_free_total(&groups, 0),
        groups,
        parts: windows_parts(&tree),
        key: job.key,
    }
}

/// Windows' space below the drive's root: each part found with its bytes on disk, whatever the filter (§ 4.5: what
/// Windows keeps, not what the user looks for).
fn windows_parts(tree: &Tree) -> Vec<(WindowsPart, u64)> {
    let child = |folder: u32, name: &str| {
        tree.children(folder)
            .iter()
            .copied()
            .find(|&c| tree.name(c).eq_ignore_ascii_case(name))
    };
    PARTS
        .iter()
        .filter_map(|&(part, paths)| {
            let found: Vec<u32> = paths
                .iter()
                .filter_map(|names| {
                    names
                        .iter()
                        .try_fold(tree.root, |folder, name| child(folder, name))
                })
                .collect();
            (!found.is_empty()).then(|| (part, found.iter().map(|&e| tree.alloc_bytes(e)).sum()))
        })
        .collect()
}

/// Every `POLL` while a count runs. Once it ended: the count that waited starts (or the timer stops), and the one that
/// ended is kept for its drive unless its tree was replaced or closed meanwhile, and shown when it is of the drive shown
/// as it is now.
fn poll() {
    let Some((window, done)) = with(|o| {
        if o.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            return None;
        }
        // Finished: its count was sent before it ended.
        o.worker = None;
        Some((o.window.clone(), o.receiver.try_recv().ok()))
    })
    .flatten() else {
        return;
    };
    match with(|o| o.slot.ended()).flatten() {
        Some(next) => start(next),
        None => TIMER.with(Timer::stop),
    }
    let (Some(window), Some(done)) = (window.upgrade(), done) else {
        return;
    };
    let Some(at) = keep(done) else {
        return;
    };
    let current = navigation::shown_drive(&window).and_then(|drive| {
        let tree = explore::with_scan(&drive.name, |tree, _| tree.clone())?;
        let filtered = filters::totals(&drive.name);
        with(|o| {
            o.counts[at]
                .key
                .is_of(&drive.name, &tree, filtered.as_ref())
        })
    });
    if current == Some(true) && window.global::<NavApi>().get_section() == Section::Overview {
        show_kept(&window, at);
    }
}

/// Keeps `counted` as its drive's last count, unless its tree is gone; where it is kept.
fn keep(counted: Counted) -> Option<usize> {
    counted.key.tree.upgrade()?;
    with(|o| {
        o.counts.retain(|kept| kept.key.drive != counted.key.drive);
        o.counts.push(counted);
        o.counts.len() - 1
    })
}

/// The count kept at `at` on screen, and the entries behind its rows kept for the clicks.
fn show_kept(window: &MainWindow, at: usize) {
    let api = window.global::<OverviewApi>();
    let join = window.global::<TextJoin>();
    let look = WindowLook(window.as_weak());
    let system = api.get_system();
    let capacity = f64::from(api.get_capacity()) as u64;
    let shown = with(|o| {
        let counted = &o.counts[at];
        let mut categories: Vec<(FileCategory, u64)> = FileCategory::ALL
            .iter()
            .map(|&c| (c, counted.stats.categories[c as usize].size))
            .filter(|&(_, size)| size > 0)
            .collect();
        categories.sort_by_key(|&(c, size)| (std::cmp::Reverse(size), c as usize));
        let files_size: u64 = categories.iter().map(|&(_, size)| size).sum();
        api.set_categories(model(
            categories
                .iter()
                .map(|&(category, size)| OverviewCategory {
                    category: ui_category(category),
                    size_text: size_text(size as f64).into(),
                })
                .collect(),
        ));
        api.set_segments(model(
            categories
                .iter()
                .map(|&(category, size)| ChartSegment {
                    value: size as f32,
                    color: look.colour(category, DataShade::Base),
                    label: look.category_name(category).into(),
                    detail: join.invoke_pair(
                        size_text(size as f64).into(),
                        percent_text(size, files_size).into(),
                    ),
                })
                .collect(),
        ));
        let file_count: u64 = counted.stats.categories.iter().map(|t| t.files).sum();
        api.set_file_count(i32::try_from(file_count).unwrap_or(i32::MAX));
        // The side panel's list of the same figures, by category: the legend's swatch rows.
        let legend = FileTypes::new(&counted.stats, Box::new(WindowLook(window.as_weak())));
        legend.set_mode(FileTypesMode::Categories);
        api.set_legend_rows(ModelRc::from(legend.clone()));
        api.set_places(model(counted.places.iter().map(item_row).collect()));
        api.set_places_text(size_text(sum(&counted.places) as f64).into());
        api.set_files(model(counted.files.iter().map(item_row).collect()));
        api.set_files_text(size_text(sum(&counted.files) as f64).into());
        api.set_groups(model(
            GROUPS
                .iter()
                .zip(counted.groups.totals.iter())
                .map(|(&group, totals)| OverviewGroupRow {
                    group,
                    count: i32::try_from(totals.files).unwrap_or(i32::MAX),
                    size_text: size_text(totals.alloc as f64).into(),
                })
                .collect(),
        ));
        api.set_tools(model(
            counted
                .parts
                .iter()
                .filter(|(part, _)| {
                    FREEABLE_PARTS.contains(part) && (system || *part == WindowsPart::RecycleBin)
                })
                .map(part_row)
                .collect(),
        ));
        let windows_total: u64 = counted.parts.iter().map(|&(_, bytes)| bytes).sum();
        api.set_windows(model(counted.parts.iter().map(part_row).collect()));
        api.set_windows_total_text(size_text(windows_total as f64).into());
        api.set_windows_share_text(percent_text(windows_total, capacity).into());
        api.set_total_text(size_text(counted.total as f64).into());
        api.set_can_free(counted.can_free > 0);
        api.set_can_free_text(size_text(counted.can_free as f64).into());
        let first = |list: &[u32]| list.first().copied();
        o.shown = Some(Shown {
            key: counted.key.clone(),
            categories: categories.iter().map(|&(c, _)| c).collect(),
            legend,
            places: counted.places.iter().map(|p| p.entry).collect(),
            files: counted.files.iter().map(|f| f.entry).collect(),
            groups: [
                first(&counted.groups.rebuildable),
                first(&counted.groups.temp),
                first(&counted.groups.old_downloads),
            ],
        });
    });
    if shown.is_some() {
        show_legend_columns(window);
        api.set_counted(true);
    }
}

/// The legend's columns laid out in the room it reported.
fn show_legend_columns(window: &MainWindow) {
    let Some((columns, width)) = shown(|s| Some(s.legend.clone()))
        .zip(with(|o| o.legend_room))
        .map(|(legend, room)| legend.columns(room))
    else {
        return;
    };
    let api = window.global::<OverviewApi>();
    api.set_legend_columns(model(columns));
    api.set_legend_columns_width(width);
}

fn item_row(item: &Item) -> OverviewItem {
    OverviewItem {
        name: item.name.as_str().into(),
        folder: item.folder.as_str().into(),
        size_text: size_text(item.size as f64).into(),
    }
}

fn part_row(&(part, bytes): &(WindowsPart, u64)) -> OverviewPartRow {
    OverviewPartRow {
        part,
        size_text: size_text(bytes as f64).into(),
    }
}

fn sum(items: &[Item]) -> u64 {
    items.iter().map(|item| item.size).sum()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use super::{Key, PARTS, windows_parts};
    use crate::generated::WindowsPart;
    use crate::test_tree::{add, empty};

    /// § 4.5: each part is found by its names, any case, the three component folders added up; a part missing is left
    /// out.
    #[test]
    fn windows_parts_are_found_by_name_and_added_up() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        add(&mut tree, "PAGEFILE.SYS", root, 8192, false);
        let windows = add(&mut tree, "Windows", root, 0, true);
        for folder in ["WinSxS", "Installer"] {
            let inner = add(&mut tree, folder, windows, 0, true);
            add(&mut tree, "a.dll", inner, 4096, false);
        }
        tree.finish(root);
        assert_eq!(PARTS.len(), 5);
        assert_eq!(
            windows_parts(&tree),
            [
                (WindowsPart::PageFile, 8192),
                (WindowsPart::Components, 8192)
            ]
        );
    }

    /// A count of a tree a rescan replaced is not of the new one, and does not keep the old one: `poll` and `keep` drop
    /// it.
    #[test]
    fn a_count_of_a_replaced_tree_is_dropped() {
        let old = Arc::new(RwLock::new(empty()));
        let key = Key::new("C:", &old, None);
        assert!(key.is_of("C:", &old, None), "a count of the tree as it is");
        let new = Arc::new(RwLock::new(empty()));
        assert!(!key.is_of("C:", &new, None), "not of the rescan's tree");
        drop(old);
        assert!(
            key.tree.upgrade().is_none(),
            "the count does not hold the old tree"
        );
        assert!(!key.is_of_tree(&new));
    }
}
