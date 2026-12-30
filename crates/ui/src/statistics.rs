//! Statistics (`crates/ui/ui/screens/statistics.slint`, `docs/screens.md` § 4.6, § 4.7 «Concentration», § 6.6 «Where
//! filters come from»): every number of the drive shown, counted on a worker from its scan as Explore keeps it and under
//! the tab's filters (`diskdome_core::views::statistics`, and the side tables' facts: the owners, the links' kinds, the
//! alternate streams, the downloads and the volume's facts, `Tree::owner` and the other accessors of `side.rs`), as the
//! Timeline counts (`crate::counting`): one count at a time, the latest wanted waiting, each drive's last count kept and
//! shown at once while its scan, the scan's edits and the filter are the same, a count of a scan replaced or closed
//! dropped. A walk keeps no side table: those cards say «Not available folder by folder».
//!
//! Each card's rows reach `StatisticsApi` as table rows built from `StatisticsWords`. A row opened (Enter, a
//! double-click) drills into Explore › File list with its written filter as a chip added to the filters in force
//! (`attr:hidden`, `size:<4KB`, `owner:SYSTEM`), or into the tree with its entry selected (the folder with most files,
//! the longest path, the deepest folder); Back returns with the filters of before (`navigation::drill`). A row with no
//! written key (empty folders, long paths, streams, downloads), or whose list would not be exactly what it counts (the
//! link kinds, the most common name), opens nothing (decisions of 2026-12-28 and 2026-12-29). Windows' names of the
//! owners, which come after the count, are shown when they come (`owners_named`). «Copy the numbers» puts every row on
//! the clipboard through the app's shell (`context_menu::shell`, silent outside the app's own run), the text built by
//! [`numbers_text`]. Nothing here changes a file (rule 3).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Arc;

use diskdome_core::views::{BAND_EDGES, Scope, Statistics, statistics};
use diskdome_core::{
    AttrState, Attribute, DAY, Filter, FilteredTotals, LinkKind, SharedTree, Tree, VolumeFacts,
    flag,
};
use diskdome_platform::clock::offset_at;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};

use crate::context_menu::{self, CELL, LINE};
use crate::counting::{self, Count, CountedSection, Counting, Job, Key};
use crate::explore_tree::read;
use crate::generated::{
    ChartBar, ChartPoint, ChartTick, Drive, ExploreApi, InkTone, MainWindow, NavApi, Section,
    ShellVerb, StatCard, StatRow, StatisticsApi, StatisticsWords, TableCell, TableEntryKind,
    TableKind, TableRow,
};
use crate::navigation::{self, Drill};
use crate::owners::Owner;
use crate::table_cells::{MISSING, cell, flat_row, percent_text, size_text, whole_count_text};
use crate::{model, owners, to_int};

/// «Older than a year» among the downloads.
const YEAR: u32 = 365 * DAY;
/// The Concentration curve is drawn from this many files on (§ 4.7: «at least 1,000 files»).
const CONCENTRATION_FILES: u64 = 1_000;
/// The owners named with a bar of their own; the others share one bar.
const OWNER_BARS: usize = 4;
/// The y axis's ticks: every quarter of the space.
const QUARTERS: u64 = 4;
/// A share as `percent_text` takes it: hundred-thousandths, so 0.1 % is 100 of them.
const SHARE_STEPS: u64 = 100_000;
/// The lowest decade the x axis labels, as a power of ten of a percent: below 0.1 % `percent_text` says «<0.1%».
const LOWEST_LABELLED: i32 = -1;
/// A share as a percent, the end of both axes.
const PERCENT: f32 = 100.0;
/// 100 % as a power of ten: the x axis's last decade.
const WHOLE_DECADE: i32 = 2;
/// One decade further on a log axis.
const DECADE: f32 = 10.0;
/// Between the scheme and the host of a download's source.
const SCHEME_END: &str = "://";
/// Where a source's host ends.
const HOST_END: [char; 3] = ['/', '?', '#'];
/// Between the parts of a row in its tooltip.
const ROW_JOIN: &str = " · ";
/// The longest path's separator, as Windows writes a path.
const PATH_SEPARATOR: char = '\\';

/// What the side tables say, under the filter: none of it on a walk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideFacts {
    /// Per owner number: its files and their bytes.
    pub owners: Vec<(u64, u64)>,
    /// Per link kind (`LinkKind::code`): how many entries.
    pub links: [u64; LinkKind::ALL.len()],
    /// Entries with an alternate data stream.
    pub streams: u64,
    /// Downloaded files and their bytes; those older than a year; the host most of them came from, with its count.
    pub downloads: (u64, u64),
    pub old_downloads: (u64, u64),
    pub source: Option<(String, u64)>,
}

/// The side tables' facts of the entries below the drive's root that pass `filtered`, at `now` (Unix seconds).
pub fn side_facts(tree: &Tree, filtered: Option<&FilteredTotals>, now: u32) -> SideFacts {
    let scope = Scope::new(tree, tree.root, filtered);
    let counted = |i: u32| {
        let at = i as usize;
        tree.flags.get(at).is_some_and(|&f| f & flag::LINKED != 0)
            && i != tree.root
            && scope.passes(at)
    };
    let mut facts = SideFacts {
        owners: vec![(0, 0); tree.side.owner_sids.len()],
        ..SideFacts::default()
    };
    scope.files(|i| {
        if let Some(slot) = tree
            .owner(i as u32)
            .and_then(|owner| facts.owners.get_mut(usize::from(owner)))
        {
            slot.0 += 1;
            slot.1 += tree.size[i];
        }
    });
    for (&entry, kind) in tree.side.links.keys.iter().zip(&tree.side.links.values) {
        if counted(entry) {
            facts.links[usize::from(kind.code())] += 1;
        }
    }
    facts.streams = tree
        .side
        .streams
        .keys
        .iter()
        .filter(|&&entry| counted(entry))
        .count() as u64;
    let mut hosts: HashMap<&str, u64> = HashMap::new();
    for (k, &entry) in tree.side.downloads.iter().enumerate() {
        if !counted(entry) || tree.is_dir(entry) {
            continue;
        }
        let size = tree.size[entry as usize];
        facts.downloads.0 += 1;
        facts.downloads.1 += size;
        if tree.mtime[entry as usize].saturating_add(YEAR) < now {
            facts.old_downloads.0 += 1;
            facts.old_downloads.1 += size;
        }
        if let Some(host) = tree.side.download_sources.text(k).and_then(host) {
            *hosts.entry(host).or_default() += 1;
        }
    }
    // The most files; on a tie the host first in alphabetical order, so the same scan always names the same.
    facts.source = hosts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(host, count)| (host.to_owned(), count));
    facts
}

/// The host of a download's source («example.com» of «https://example.com/x.zip»); none for a source naming none.
fn host(source: &str) -> Option<&str> {
    let rest = source
        .split_once(SCHEME_END)
        .map_or(source, |(_, rest)| rest);
    rest.split(HOST_END).next().filter(|host| !host.is_empty())
}

/// What a row opens: Explore › File list with a written filter (none: every file, the largest first), or the tree with
/// an entry selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    List(Option<String>),
    Select(u32),
}

/// The names a count's rows show, read from the tree on the worker.
struct Names {
    most_files: String,
    longest_path: String,
    deepest_folder: String,
    common_name: String,
}

/// What a worker counted, at `now`.
pub(crate) struct Counted {
    key: Key,
    now: u32,
    stats: Statistics,
    side: SideFacts,
    volume: Option<VolumeFacts>,
    names: Names,
}

impl Count for Counted {
    fn key(&self) -> &Key {
        &self.key
    }
}

/// One card's rows on screen: the model the table draws, what each row opens, and its texts for the clipboard.
struct Table {
    card: StatCard,
    model: Rc<VecModel<TableRow>>,
    targets: Vec<Option<Target>>,
    texts: Vec<[String; 3]>,
}

/// The count on screen.
struct Shown {
    key: Key,
    tables: Vec<Table>,
    /// The owners' bars: their chips, and their texts for the clipboard.
    owners: Vec<(Option<String>, [String; 3])>,
    headline: String,
}

pub(crate) struct Stats {
    window: Weak<MainWindow>,
    counting: Counting<Job, Counted>,
    shown: Option<Shown>,
}

thread_local! {
    // shortcut: one Statistics per thread, the main window's, as one Timeline (`timeline::TIMELINE`).
    static STATISTICS: RefCell<Option<Stats>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Stats) -> T) -> Option<T> {
    STATISTICS.with_borrow_mut(|stats| stats.as_mut().map(act))
}

/// Wires the main window's `StatisticsApi`, with nothing counted yet.
pub fn install(window: &MainWindow) {
    STATISTICS.set(Some(Stats {
        window: window.as_weak(),
        counting: Counting::new(count, poll),
        shown: None,
    }));
    let api = window.global::<StatisticsApi>();
    api.on_row_selected(select);
    let weak = window.as_weak();
    api.on_row_activated(move |card, row| {
        let target = with(|s| {
            let table = s.shown.as_ref()?.tables.iter().find(|t| t.card == card)?;
            table.targets.get(usize::try_from(row).ok()?)?.clone()
        })
        .flatten();
        open(&weak, target);
    });
    let weak = window.as_weak();
    api.on_curve_activated(move |_| open(&weak, Some(Target::List(None))));
    let weak = window.as_weak();
    api.on_owner_activated(move |index| {
        let chip = with(|s| {
            let owners = &s.shown.as_ref()?.owners;
            owners.get(usize::try_from(index).ok()?)?.0.clone()
        })
        .flatten();
        open(&weak, chip.map(|chip| Target::List(Some(chip))));
    });
    let weak = window.as_weak();
    api.on_copy_requested(move || copy(&weak));
}

/// The row at `row` of `card` chosen, every other row of every card not.
fn select(card: StatCard, row: i32) {
    with(|s| {
        let Some(shown) = &s.shown else {
            return;
        };
        for table in &shown.tables {
            for at in 0..table.model.row_count() {
                let chosen = table.card == card && usize::try_from(row).ok() == Some(at);
                if let Some(mut data) = table.model.row_data(at)
                    && data.selected != chosen
                {
                    data.selected = chosen;
                    table.model.set_row_data(at, data);
                }
            }
        }
    });
}

/// Explore as `target` says (§ 6.6 «Where filters come from»): a chip added to the filters in force and the File list,
/// or an entry selected in the tree; a step of the tab's history, so Back returns as it was (§ 6.11).
fn open(window: &Weak<MainWindow>, target: Option<Target>) {
    let (Some(shown), Some(target)) = (window.upgrade(), target) else {
        return;
    };
    let kind = match target {
        Target::List(Some(chip)) => {
            navigation::drill_with_chip(&shown, &chip);
            TableKind::List
        }
        Target::List(None) => {
            navigation::drill(&shown, Drill::explore(None));
            TableKind::List
        }
        Target::Select(entry) => {
            navigation::drill(&shown, Drill::explore(Some(entry)));
            TableKind::Tree
        }
    };
    if shown.global::<NavApi>().get_section() == Section::Explore {
        shown.global::<ExploreApi>().set_table_kind(kind);
    }
}

/// «Copy the numbers»: every row on the clipboard as text.
fn copy(window: &Weak<MainWindow>) {
    let Some(window) = window.upgrade() else {
        return;
    };
    let words = window.global::<StatisticsWords>();
    let drive = window.global::<StatisticsApi>().get_drive();
    let text = with(|s| {
        let shown = s.shown.as_ref()?;
        let mut cards: Vec<CardText> = shown
            .tables
            .iter()
            .map(|table| CardText {
                title: words.invoke_card(table.card).to_string(),
                rows: table.texts.clone(),
            })
            .collect();
        cards.push(CardText {
            title: words.get_owners_title().to_string(),
            rows: shown.owners.iter().map(|(_, text)| text.clone()).collect(),
        });
        Some(numbers_text(
            &words.invoke_copy_title(drive),
            &shown.headline,
            &cards,
        ))
    })
    .flatten();
    if let Some(text) = text {
        context_menu::report(
            &window,
            ShellVerb::Copy,
            (context_menu::shell().set_text)(&text),
        );
    }
}

/// A card's title and its rows (label, detail, value), as the clipboard gets them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardText {
    pub title: String,
    pub rows: Vec<[String; 3]>,
}

/// The numbers as text: the title and the headline, then each card with rows, its title and a line per row, its cells
/// a tab apart for a spreadsheet, a blank line between the cards. A card with no row is left out.
pub fn numbers_text(title: &str, headline: &str, cards: &[CardText]) -> String {
    let mut lines = vec![title.to_owned(), headline.to_owned()];
    for card in cards.iter().filter(|card| !card.rows.is_empty()) {
        lines.push(String::new());
        lines.push(card.title.clone());
        lines.extend(card.rows.iter().map(|row| row.join(CELL)));
    }
    lines.join(LINE)
}

impl CountedSection for Stats {
    const SECTION: Section = Section::Statistics;
    type Job = Job;
    type Counted = Counted;

    fn with_counting<T>(
        act: impl FnOnce(&mut Counting<Job, Counted>, Option<&Key>) -> T,
    ) -> Option<T> {
        with(|s| act(&mut s.counting, s.shown.as_ref().map(|shown| &shown.key)))
    }

    fn show_at_once(
        window: &MainWindow,
        drive: &Drive,
        _: &SharedTree,
        _: Option<&Arc<FilteredTotals>>,
    ) {
        window
            .global::<StatisticsApi>()
            .set_drive(drive.name.clone());
    }

    fn show_count(window: &MainWindow, at: usize) {
        show_kept(window, at);
    }

    fn uncounted(window: &MainWindow) {
        with(|s| s.shown = None);
        window.global::<StatisticsApi>().set_counted(false);
    }

    fn job(_: &Drive, job: Job) -> Option<Job> {
        Some(job)
    }
}

/// The numbers of `job`, on a worker.
fn count(job: Job) -> Counted {
    let tree = read(&job.tree);
    let filtered = job.filtered.as_deref();
    let stats = statistics(&tree, tree.root, filtered);
    let side = side_facts(&tree, filtered, job.now);
    let name = |entry: Option<u32>| entry.map_or_else(String::new, |i| tree.name(i).to_owned());
    let names = Names {
        most_files: name(stats.content.most_files.map(|(i, _)| i)),
        longest_path: stats
            .names
            .longest_path
            .map_or_else(String::new, |(i, _)| tree.path(i, PATH_SEPARATOR)),
        deepest_folder: name(stats.names.deepest_folder.map(|(i, _)| i)),
        common_name: name(stats.names.most_common_name.map(|(i, _)| i)),
    };
    Counted {
        volume: tree.volume,
        key: job.key,
        now: job.now,
        stats,
        side,
        names,
    }
}

/// Every `scan::POLL` while a count runs: the count that ended shown when it is current and the section is shown.
fn poll() {
    let ended = with(|s| s.counting.ended_shown(&s.window)).flatten();
    counting::show_ended(ended, Section::Statistics, show_kept);
}

/// One row before it is a table row.
struct Row {
    label: SharedString,
    detail: SharedString,
    value: SharedString,
    kind: TableEntryKind,
    target: Option<Target>,
}

impl Row {
    fn new(label: SharedString, value: impl Into<SharedString>) -> Self {
        Self {
            label,
            detail: SharedString::default(),
            value: value.into(),
            kind: TableEntryKind::File,
            target: None,
        }
    }

    fn detail(self, detail: impl Into<SharedString>) -> Self {
        Self {
            detail: detail.into(),
            ..self
        }
    }

    fn kind(self, kind: TableEntryKind) -> Self {
        Self { kind, ..self }
    }

    /// Opens `target` when `any` says it holds something to show.
    fn opens(self, target: Target, any: bool) -> Self {
        Self {
            target: any.then_some(target),
            ..self
        }
    }
}

/// `filter` as the search field writes it, a chip of the File list.
fn chip(filter: &Filter) -> Target {
    Target::List(Some(filter.written(&[], offset_at)))
}

/// `attr:name`: the attribute must be there.
fn attr_chip(attribute: Attribute) -> Target {
    let mut filter = Filter::default();
    filter.attributes[attribute as usize] = AttrState::Only;
    chip(&filter)
}

/// `size:` over `bytes` (`size:<4KB`, `size:4KB..65535B`, `size:>1073741823B`).
fn size_chip(bytes: RangeInclusive<u64>) -> Target {
    chip(&Filter {
        size: bytes,
        ..Filter::default()
    })
}

/// The sizes of band `band` (`BAND_EDGES`: a size on an edge is in the upper band).
fn band_sizes(band: usize) -> RangeInclusive<u64> {
    let low = band
        .checked_sub(1)
        .and_then(|b| BAND_EDGES.get(b))
        .copied()
        .unwrap_or(0);
    let high = BAND_EDGES.get(band).map_or(u64::MAX, |&edge| edge - 1);
    low..=high
}

/// A share (0 to 1) as `percent_text` writes it.
fn share_text(share: f32) -> String {
    percent_text(
        (f64::from(share) * SHARE_STEPS as f64).round() as u64,
        SHARE_STEPS,
    )
}

fn bytes(b: u64) -> SharedString {
    size_text(b as f64).into()
}

fn whole(count: u64) -> SharedString {
    whole_count_text(count).into()
}

/// A count as Slint's plurals take it.
fn plural(count: u64) -> i32 {
    to_int(usize::try_from(count).unwrap_or(usize::MAX))
}

/// A row's label.
fn label(words: &StatisticsWords, row: StatRow) -> SharedString {
    words.invoke_label(row)
}

/// «1,234 files».
fn files(words: &StatisticsWords, count: u64) -> SharedString {
    words.invoke_files(plural(count), whole(count))
}

fn missing() -> SharedString {
    SharedString::from(MISSING)
}

/// The count kept at `at` on screen: its rows, its curve and its bars.
fn show_kept(window: &MainWindow, at: usize) {
    let api = window.global::<StatisticsApi>();
    let words = window.global::<StatisticsWords>();
    let named = owners::of(&api.get_drive());
    with(|s| {
        let counted = &s.counting.counts[at];
        let indexed = counted.volume.is_some();
        let tables = show_tables(&api, card_rows(&words, counted), indexed);
        show_card_texts(&api, &words, counted);
        show_curve(&api, &words, &counted.stats);
        let owners = show_owners(&api, &words, counted, &named);
        let headline = show_headline(&api, &words, &counted.stats);
        api.set_indexed(indexed);
        api.set_has_files(counted.stats.content.files > 0);
        s.shown = Some(Shown {
            key: counted.key.clone(),
            tables,
            owners,
            headline: headline.to_string(),
        });
    });
    api.set_counted(true);
}

/// Every card's rows, in the screen's order.
fn card_rows(words: &StatisticsWords, counted: &Counted) -> [(StatCard, Vec<Row>); 8] {
    let st = &counted.stats;
    [
        (StatCard::Content, content_rows(words, counted)),
        (StatCard::Sizes, size_rows(words, st)),
        (StatCard::Space, space_rows(words, st)),
        (StatCard::Attributes, attribute_rows(words, st)),
        (StatCard::Links, link_rows(words, counted)),
        (StatCard::Names, name_rows(words, counted)),
        (StatCard::Internet, internet_rows(words, &counted.side)),
        (StatCard::Ntfs, ntfs_rows(words, counted)),
    ]
}

/// The cards' tables on screen. A walk's From the internet and NTFS say they are not available instead of rows.
fn show_tables(api: &StatisticsApi, cards: [(StatCard, Vec<Row>); 8], indexed: bool) -> Vec<Table> {
    let tables: Vec<Table> = cards
        .into_iter()
        .filter(|(card, _)| indexed || !matches!(card, StatCard::Internet | StatCard::Ntfs))
        .map(|(card, rows)| table(card, rows))
        .collect();
    for table in &tables {
        let rows = ModelRc::from(table.model.clone());
        match table.card {
            StatCard::Content => api.set_content_rows(rows),
            StatCard::Sizes => api.set_sizes_rows(rows),
            StatCard::Space => api.set_space_rows(rows),
            StatCard::Attributes => api.set_attribute_rows(rows),
            StatCard::Links => api.set_link_rows(rows),
            StatCard::Names => api.set_name_rows(rows),
            StatCard::Internet => api.set_internet_rows(rows),
            StatCard::Ntfs => api.set_ntfs_rows(rows),
        }
    }
    tables
}

/// Content: the files and folders, their sizes, the empty ones, the fullest folder, the extensions.
fn content_rows(words: &StatisticsWords, counted: &Counted) -> Vec<Row> {
    let c = &counted.stats.content;
    vec![
        Row::new(label(words, StatRow::Files), whole(c.files)).opens(Target::List(None), true),
        Row::new(label(words, StatRow::Folders), whole(c.folders)).kind(TableEntryKind::Folder),
        Row::new(label(words, StatRow::MeanSize), bytes(c.mean_size)),
        Row::new(label(words, StatRow::MedianSize), bytes(c.median_size)),
        Row::new(label(words, StatRow::EmptyFiles), whole(c.empty_files))
            .opens(size_chip(0..=0), c.empty_files > 0),
        Row::new(label(words, StatRow::EmptyFolders), whole(c.empty_folders))
            .kind(TableEntryKind::Folder),
        match c.most_files {
            Some((folder, n)) => Row::new(label(words, StatRow::MostFiles), whole(n))
                .detail(counted.names.most_files.as_str())
                .opens(Target::Select(folder), true),
            None => Row::new(label(words, StatRow::MostFiles), missing()),
        }
        .kind(TableEntryKind::Folder),
        Row::new(label(words, StatRow::Extensions), whole(c.extensions)),
        Row::new(
            label(words, StatRow::WithoutExtension),
            whole(c.without_extension),
        ),
    ]
}

/// File sizes: one row per size band.
fn size_rows(words: &StatisticsWords, st: &Statistics) -> Vec<Row> {
    st.bands
        .iter()
        .enumerate()
        .map(|(band, totals)| {
            Row::new(words.invoke_band(to_int(band)), bytes(totals.size))
                .detail(files(words, totals.files))
                .opens(size_chip(band_sizes(band)), totals.files > 0)
        })
        .collect()
}

/// Space: size against allocation, and what rounding, compression, sparse files, hard links and the cloud make of it.
fn space_rows(words: &StatisticsWords, st: &Statistics) -> Vec<Row> {
    let (sp, a) = (&st.space, &st.attributes);
    let (sparse, online_only) = (a.of(Attribute::Sparse), a.of(Attribute::Online));
    vec![
        Row::new(label(words, StatRow::Size), bytes(sp.size)),
        Row::new(label(words, StatRow::Allocated), bytes(sp.allocated)),
        Row::new(
            label(words, StatRow::LostToRounding),
            bytes(sp.lost_to_rounding),
        ),
        Row::new(
            label(words, StatRow::SavedByCompression),
            bytes(sp.saved_by_compression),
        )
        .opens(
            attr_chip(Attribute::Compressed),
            a.of(Attribute::Compressed).files > 0,
        ),
        Row::new(label(words, StatRow::Sparse), bytes(sparse.alloc))
            .detail(words.invoke_of(bytes(sparse.size)))
            .opens(attr_chip(Attribute::Sparse), sparse.files > 0),
        Row::new(label(words, StatRow::HardLinks), bytes(sp.extra_links.size))
            .detail(words.invoke_names(plural(sp.extra_links.files), whole(sp.extra_links.files))),
        Row::new(label(words, StatRow::OnlineOnly), bytes(online_only.size))
            .detail(files(words, online_only.files))
            .kind(TableEntryKind::OnlineFile)
            .opens(attr_chip(Attribute::Online), online_only.files > 0),
    ]
}

/// Attributes: one row per attribute, its files and their bytes.
fn attribute_rows(words: &StatisticsWords, st: &Statistics) -> Vec<Row> {
    let a = &st.attributes;
    [
        (StatRow::Hidden, Attribute::Hidden),
        (StatRow::System, Attribute::System),
        (StatRow::Compressed, Attribute::Compressed),
        (StatRow::Encrypted, Attribute::Encrypted),
        (StatRow::ReadOnly, Attribute::ReadOnly),
        (StatRow::Temporary, Attribute::Temporary),
    ]
    .into_iter()
    .map(|(row, attribute)| {
        let totals = a.of(attribute);
        Row::new(label(words, row), bytes(totals.size))
            .detail(files(words, totals.files))
            .opens(attr_chip(attribute), totals.files > 0)
    })
    .collect()
}

/// Links: each kind of link, the cloud's placeholders, the alternate streams.
fn link_rows(words: &StatisticsWords, counted: &Counted) -> Vec<Row> {
    let side = &counted.side;
    let indexed = counted.volume.is_some();
    // A fact known only from the drive's index: on a walk, «Not available folder by folder».
    let indexed_count = |row: StatRow, n: u64| {
        if indexed {
            Row::new(label(words, row), whole(n))
        } else {
            Row::new(label(words, row), missing()).detail(words.get_not_available())
        }
    };
    let link = |row: StatRow, kind: LinkKind, entry: TableEntryKind| {
        indexed_count(row, side.links[usize::from(kind.code())]).kind(entry)
    };
    vec![
        link(
            StatRow::SymbolicLinks,
            LinkKind::SymbolicLink,
            TableEntryKind::FileLink,
        ),
        link(
            StatRow::Junctions,
            LinkKind::Junction,
            TableEntryKind::FolderLink,
        ),
        link(
            StatRow::AppAliases,
            LinkKind::AppAlias,
            TableEntryKind::FileLink,
        ),
        Row::new(
            label(words, StatRow::Placeholders),
            whole(counted.stats.links.cloud),
        )
        .kind(TableEntryKind::OnlineFile),
        indexed_count(StatRow::Streams, side.streams),
    ]
}

/// Names and paths: the longest path, the long ones, the deepest folder, the names outside Latin, the most common name.
fn name_rows(words: &StatisticsWords, counted: &Counted) -> Vec<Row> {
    let nm = &counted.stats.names;
    vec![
        match nm.longest_path {
            Some((entry, length)) => Row::new(
                label(words, StatRow::LongestPath),
                words.invoke_characters(plural(u64::from(length)), whole(u64::from(length))),
            )
            .detail(counted.names.longest_path.as_str())
            .opens(Target::Select(entry), true),
            None => Row::new(label(words, StatRow::LongestPath), missing()),
        },
        Row::new(label(words, StatRow::LongPaths), whole(nm.long_paths)),
        match nm.deepest_folder {
            Some((folder, depth)) => Row::new(
                label(words, StatRow::DeepestFolder),
                words.invoke_levels(plural(u64::from(depth)), whole(u64::from(depth))),
            )
            .detail(counted.names.deepest_folder.as_str())
            .opens(Target::Select(folder), true),
            None => Row::new(label(words, StatRow::DeepestFolder), missing()),
        }
        .kind(TableEntryKind::Folder),
        Row::new(label(words, StatRow::NonLatin), whole(nm.non_latin)),
        match nm.most_common_name {
            Some((_, n)) => Row::new(label(words, StatRow::CommonName), whole(n))
                .detail(counted.names.common_name.as_str()),
            None => Row::new(label(words, StatRow::CommonName), missing()),
        },
    ]
}

/// From the internet: the downloads, the old ones, the host most of them came from.
fn internet_rows(words: &StatisticsWords, side: &SideFacts) -> Vec<Row> {
    vec![
        Row::new(label(words, StatRow::Downloaded), bytes(side.downloads.1))
            .detail(files(words, side.downloads.0)),
        Row::new(
            label(words, StatRow::OldDownloads),
            bytes(side.old_downloads.1),
        )
        .detail(files(words, side.old_downloads.0)),
        match &side.source {
            Some((host, n)) => {
                Row::new(label(words, StatRow::MainSource), files(words, *n)).detail(host.as_str())
            }
            None => Row::new(label(words, StatRow::MainSource), missing()),
        },
    ]
}

/// NTFS: the volume's cluster, its `$MFT` and its USN journal with the days it reaches back.
fn ntfs_rows(words: &StatisticsWords, counted: &Counted) -> Vec<Row> {
    let volume = counted.volume.unwrap_or_default();
    let usn_days = (volume.usn_first_time > 0)
        .then(|| u64::from(counted.now.saturating_sub(volume.usn_first_time) / DAY));
    vec![
        Row::new(
            label(words, StatRow::Cluster),
            bytes(u64::from(volume.cluster)),
        ),
        Row::new(label(words, StatRow::Mft), bytes(volume.mft_bytes)).detail(words.invoke_records(
            plural(volume.mft_records_in_use),
            whole(volume.mft_records_in_use),
        )),
        Row::new(label(words, StatRow::Usn), bytes(volume.usn_bytes)).detail(
            usn_days.map_or_else(SharedString::default, |days| {
                words.invoke_days(plural(days), whole(days))
            }),
        ),
    ]
    .into_iter()
    .map(|row| row.kind(TableEntryKind::Swatch))
    .collect()
}

/// The figures the cards' headers sum up with.
fn show_card_texts(api: &StatisticsApi, words: &StatisticsWords, counted: &Counted) {
    let st = &counted.stats;
    api.set_content_text(files(words, st.content.files));
    api.set_space_text(bytes(st.space.allocated));
    api.set_links_text(whole(st.links.reparse_points));
    // A walk's card says it cannot know: no zero as if counted.
    api.set_internet_text(if counted.volume.is_some() {
        files(words, counted.side.downloads.0)
    } else {
        SharedString::default()
    });
}

/// Sizes: the key point and the curve (§ 4.7), from 1,000 files.
fn show_curve(api: &StatisticsApi, words: &StatisticsWords, st: &Statistics) {
    let key_point = words.invoke_key_point(
        share_text(st.key_point.0).into(),
        share_text(st.key_point.1).into(),
    );
    let shown_curve = st.content.files >= CONCENTRATION_FILES;
    api.set_concentration_shown(shown_curve);
    api.set_sizes_text(if shown_curve {
        key_point.clone()
    } else {
        bytes(st.space.size)
    });
    let curve: Vec<ChartPoint> = st
        .concentration
        .iter()
        .map(|&(f, b)| point(f * PERCENT, b * PERCENT, SharedString::default()))
        .collect();
    let lowest = curve
        .iter()
        .map(|p| p.x)
        .filter(|&x| x > 0.0)
        .fold(PERCENT, f32::min);
    let lowest = lowest_decade(lowest);
    api.set_x_min(DECADE.powi(lowest));
    api.set_share_max(PERCENT);
    api.set_curve(model(curve));
    api.set_key_points(model(vec![point(
        st.key_point.0 * PERCENT,
        st.key_point.1 * PERCENT,
        key_point,
    )]));
    api.set_x_ticks(model(decades(lowest)));
    api.set_y_ticks(model(
        (0..=QUARTERS)
            .map(|q| ChartTick {
                value: q as f32 * PERCENT / QUARTERS as f32,
                label: percent_text(q, QUARTERS).into(),
            })
            .collect(),
    ));
}

/// An owner's bar: its name, its chip (none for «Others» or an owner not named yet), its files and bytes.
type OwnerBar = (SharedString, Option<String>, (u64, u64));

/// Owners: the largest first, those past `OWNER_BARS` as one bar «Others», named with Windows' names at hand.
fn owner_bars(words: &StatisticsWords, side: &SideFacts, named: &[Owner]) -> Vec<OwnerBar> {
    let mut ranked: Vec<(usize, (u64, u64))> = side
        .owners
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, (n, _))| *n > 0)
        .collect();
    ranked.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(a.0.cmp(&b.0)));
    let others = ranked
        .get(OWNER_BARS..)
        .unwrap_or_default()
        .iter()
        .fold((0, 0), |sum, (_, (n, b))| (sum.0 + n, sum.1 + b));
    let mut bars: Vec<OwnerBar> = ranked
        .iter()
        .take(OWNER_BARS)
        .map(|&(owner, totals)| {
            let name = named
                .get(owner)
                .map_or_else(String::new, |o| o.short.clone());
            let chip = (!name.is_empty())
                .then(|| Filter::default().written(std::slice::from_ref(&name), offset_at));
            (name.into(), chip, totals)
        })
        .collect();
    if others.0 > 0 {
        bars.push((words.get_others(), None, others));
    }
    bars
}

/// The owners' bars on screen, with their total on a drive's index. Gives each bar's chip and its texts for the
/// clipboard.
fn show_owners(
    api: &StatisticsApi,
    words: &StatisticsWords,
    counted: &Counted,
    named: &[Owner],
) -> Vec<(Option<String>, [String; 3])> {
    let side = &counted.side;
    let bars = owner_bars(words, side, named);
    api.set_owners_text(if counted.volume.is_some() {
        bytes(side.owners.iter().map(|o| o.1).sum())
    } else {
        SharedString::default()
    });
    api.set_owners(model(
        bars.iter()
            .map(|(name, _, (n, b))| ChartBar {
                value: *b as f32,
                label: name.clone(),
                tooltip: words.invoke_owner_tip(name.clone(), bytes(*b), files(words, *n)),
                color: Color::default(),
            })
            .collect(),
    ));
    bars.into_iter()
        .map(|(name, chip, (n, b))| {
            (
                chip,
                [
                    name.to_string(),
                    files(words, n).to_string(),
                    size_text(b as f64),
                ],
            )
        })
        .collect()
}

/// The headline: files, folders and bytes counted.
fn show_headline(api: &StatisticsApi, words: &StatisticsWords, st: &Statistics) -> SharedString {
    let (c, sp) = (&st.content, &st.space);
    let headline = words.invoke_headline(
        files(words, c.files),
        words.invoke_folders(plural(c.folders), whole(c.folders)),
        bytes(sp.size),
    );
    api.set_headline(headline.clone());
    headline
}

fn point(x: f32, y: f32, tip: SharedString) -> ChartPoint {
    ChartPoint {
        x,
        y,
        label: tip.clone(),
        tooltip: tip,
    }
}

/// The decade, as a power of ten, that the smallest share of the files (in percent, above 0) falls in: where the x axis
/// starts.
fn lowest_decade(lowest: f32) -> i32 {
    (lowest.log10().floor() as i32).min(WHOLE_DECADE)
}

/// The x axis's ticks: each decade of the files' share from 10^`lowest` % to 100 %, from 0.1 % on («0.1%», «1.0%», …).
/// Counted in whole powers of ten, so the last tick is 100 % exactly, never a float step past it.
fn decades(lowest: i32) -> Vec<ChartTick> {
    (lowest.max(LOWEST_LABELLED)..=WHOLE_DECADE)
        .map(|power| {
            let d = DECADE.powi(power);
            ChartTick {
                value: d,
                label: share_text(d / PERCENT).into(),
            }
        })
        .collect()
}

/// Statistics' owners named again once Windows named them (`crate::owners`): the count on screen shown again with
/// the names at hand, without counting again.
pub fn owners_named(window: &MainWindow) {
    if window.global::<NavApi>().get_section() != Section::Statistics {
        return;
    }
    let at = with(|s| {
        let drive = &s.shown.as_ref()?.key.drive;
        s.counting
            .counts
            .iter()
            .position(|counted| counted.key.drive == *drive)
    })
    .flatten();
    if let Some(at) = at {
        show_kept(window, at);
    }
}

/// A card's rows as its table draws them: the label with the whole row as its tooltip, the detail faint, the value.
fn table(card: StatCard, rows: Vec<Row>) -> Table {
    let texts: Vec<[String; 3]> = rows
        .iter()
        .map(|row| {
            [
                row.label.to_string(),
                row.detail.to_string(),
                row.value.to_string(),
            ]
        })
        .collect();
    let table_rows: Vec<TableRow> = rows
        .iter()
        .zip(&texts)
        .map(|(row, text)| {
            let tip: Vec<&str> = text
                .iter()
                .map(String::as_str)
                .filter(|t| !t.is_empty())
                .collect();
            let name = TableCell {
                tooltip: tip.join(ROW_JOIN).into(),
                ..cell(text[0].clone(), InkTone::Normal)
            };
            let cells = vec![
                name,
                cell(text[1].clone(), InkTone::Faint),
                cell(text[2].clone(), InkTone::Normal),
            ];
            TableRow {
                kind: row.kind,
                ..flat_row(model(cells), false)
            }
        })
        .collect();
    Table {
        card,
        model: Rc::new(VecModel::from(table_rows)),
        targets: rows.into_iter().map(|row| row.target).collect(),
        texts,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CardText, PERCENT, YEAR, band_sizes, decades, host, lowest_decade, numbers_text, side_facts,
    };
    use crate::test_tree::{add, empty};
    use diskdome_core::views::BAND_EDGES;
    use diskdome_core::{Filter, FilteredTotals, Keyed, LinkKind, Tree};

    /// The moment the downloads' ages are counted from.
    const NOW: u32 = 2_000_000_000;
    const X_SIZE: u64 = 10;
    const Y_SIZE: u64 = 20;
    const Z_SIZE: u64 = 40;

    /// The root with a link on it, a junction folder `a` (marked downloaded too) holding `x` (a symbolic link, 2
    /// streams, downloaded from b.com a year and a second ago), `y` (1 stream, from a.com a year ago to the second) and
    /// `z` (from b.com, now).
    fn drive() -> Tree {
        let mut t = empty();
        let root = add(&mut t, "C:\\", 0, 0, true);
        let a = add(&mut t, "a", root, 0, true);
        let x = add(&mut t, "x", a, X_SIZE, false);
        let y = add(&mut t, "y", a, Y_SIZE, false);
        let z = add(&mut t, "z", a, Z_SIZE, false);
        t.finish(root);
        t.mtime[x as usize] = NOW - YEAR - 1;
        t.mtime[y as usize] = NOW - YEAR;
        t.mtime[z as usize] = NOW;
        t.side.links = Keyed::from_unsorted(vec![
            (root, LinkKind::Junction),
            (a, LinkKind::Junction),
            (x, LinkKind::SymbolicLink),
        ]);
        t.side.streams = Keyed::from_unsorted(vec![(x, 2), (y, 1)]);
        t.side.downloads = vec![a, x, y, z];
        for source in [
            &b"https://folder.com/"[..],
            b"https://b.com/x.zip",
            b"https://a.com/y.zip",
            b"https://b.com/z.zip",
        ] {
            t.side.download_sources.push(source);
        }
        t
    }

    #[test]
    fn the_side_tables_count_links_streams_and_downloads_below_the_root() {
        let facts = side_facts(&drive(), None, NOW);
        assert_eq!(
            facts.links[usize::from(LinkKind::Junction.code())],
            1,
            "the root is not counted"
        );
        assert_eq!(facts.links[usize::from(LinkKind::SymbolicLink.code())], 1);
        assert_eq!(facts.streams, 2, "entries with a stream, not streams");
        assert_eq!(
            facts.downloads,
            (3, X_SIZE + Y_SIZE + Z_SIZE),
            "a folder is no download"
        );
        assert_eq!(
            facts.old_downloads,
            (1, X_SIZE),
            "a year to the second is not older than a year"
        );
        assert_eq!(facts.source, Some(("b.com".to_owned(), 2)));
    }

    #[test]
    fn the_side_tables_count_only_what_passes_the_filter() {
        let tree = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(
            &tree,
            &Filter {
                size: Y_SIZE..=Y_SIZE,
                ..Filter::default()
            },
        );
        let facts = side_facts(&tree, Some(&totals), NOW);
        assert_eq!(facts.downloads, (1, Y_SIZE));
        assert_eq!(facts.streams, 1);
        assert_eq!(facts.source, Some(("a.com".to_owned(), 1)));
    }

    #[test]
    fn of_hosts_with_as_many_downloads_the_first_by_name_is_the_main_source() {
        let mut tree = drive();
        // x names no source, y comes from b.com and z from a.com: one each, a.com first by name.
        tree.side.download_sources = Default::default();
        for source in [
            &b""[..],
            b"",
            b"https://b.com/y.zip",
            b"https://a.com/z.zip",
        ] {
            tree.side.download_sources.push(source);
        }
        let facts = side_facts(&tree, None, NOW);
        assert_eq!(facts.source, Some(("a.com".to_owned(), 1)));
    }

    /// A drive of 3 million files: its smallest share is one file, 3.3e-5 %.
    const ONE_OF_3M: f32 = 100.0 / 3.0e6;

    #[test]
    fn a_typical_drives_axis_ends_at_100_percent() {
        let lowest = lowest_decade(ONE_OF_3M);
        assert_eq!(lowest, -5);
        let ticks = decades(lowest);
        let values: Vec<f32> = ticks.iter().map(|t| t.value).collect();
        assert_eq!(values.last(), Some(&PERCENT), "{values:?}");
        assert!(values.iter().all(|&v| v <= PERCENT), "{values:?}");
        assert_eq!(ticks.len(), 4, "0.1 %, 1 %, 10 %, 100 %");
    }

    #[test]
    fn the_numbers_are_a_title_then_each_card_with_its_rows() {
        let row = |cells: [&str; 3]| cells.map(str::to_owned);
        let cards = [
            CardText {
                title: "Content".to_owned(),
                rows: vec![
                    row(["Files", "", "3"]),
                    row(["Folder with most files", "Users", "2"]),
                ],
            },
            CardText {
                title: "Owners".to_owned(),
                rows: Vec::new(),
            },
            CardText {
                title: "Attributes".to_owned(),
                rows: vec![row(["Hidden", "1 file", "1.00 GB"])],
            },
        ];
        assert_eq!(
            numbers_text("Statistics of C:", "3 files · 2 folders · 3.00 GB", &cards),
            "Statistics of C:\r\n3 files · 2 folders · 3.00 GB\r\n\r\nContent\r\nFiles\t\t3\r\n\
             Folder with most files\tUsers\t2\r\n\r\nAttributes\r\nHidden\t1 file\t1.00 GB",
            "a card with no row is left out"
        );
    }

    #[test]
    fn a_band_holds_its_lower_edge_and_not_its_upper_one() {
        assert_eq!(band_sizes(0), 0..=BAND_EDGES[0] - 1);
        assert_eq!(band_sizes(1), BAND_EDGES[0]..=BAND_EDGES[1] - 1);
        assert_eq!(band_sizes(5), BAND_EDGES[4]..=u64::MAX);
    }

    #[test]
    fn a_download_names_its_host() {
        assert_eq!(host("https://example.com/x.zip"), Some("example.com"));
        assert_eq!(host("http://a.b:8080?q=1"), Some("a.b:8080"));
        assert_eq!(host(""), None);
    }
}
