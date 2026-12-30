//! Search and written filters (`docs/screens.md` § 6.6, § 6.1, § 2.1; `ui/screens/filters-api.slint`): each tab's
//! search field, its chips and text, understood by the engine's parser (`diskdome_core::parse_search`) on the
//! interface's thread, then counted on a worker (`FilteredTotals`, the folders that stay, the file types), never on the
//! interface's thread: one count runs per drive, the latest one wanted waits for it, and each has a ticket so a stale
//! one is dropped. What comes back goes to Explore (`explore::set_filter`: the rows, the side panel, the map's dim; the
//! File list follows the dim), and to the filter bar, the status bar, the empty states and the selection's hidden badge.
//! A complete filter becomes a chip on Space or Enter; an error says what is wrong and blocks nothing. The recent
//! searches are kept in the settings.
//!
//! Gives the later parts [`set`], [`clear`], [`totals`] and [`hidden_selected`] (rule 3: the selected items a filter
//! hides are left out of actions, App 13); `crate::scan` calls [`forget`] when a tab closes and [`forget_scan`] when its
//! drive is scanned again, so no search keeps a tree alive.
//!
//! The Filters panel (`crate::filter_panel`) reads and writes the chips of the tab shown through
//! [`edit_shown_chips`], [`shown_chips`] and [`put_chips`]; it is shown again with every change here.
//! `owner:` names become the drive's owner numbers through `crate::owners`, which names them on a worker.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, RwLock};
use std::thread::JoinHandle;

use diskdome_core::stats::Stats;
use diskdome_core::{
    Case, FilterErrorKind, FilterKey, FilteredTotals, MatchMode, NameQuery, NameQueryErrorKind,
    SharedTree, Suggestion, SuggestionKind, Tree, filter_key, parse_search, search_words, suggest,
};
use diskdome_platform::clock::offset_at;
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};

use crate::commands::{self, Command};
use crate::explore::{self, Filtered};
use crate::explore_selection;
use crate::explore_tree::{RowFilter, read};
use crate::file_list::POLL;
use crate::file_types::Highlight;
use crate::generated::{
    ChipGroupItem, FilterKeyName, FilterProblem, FiltersApi, FiltersTexts, MainWindow, MenuEntry,
    NoticeData, NoticeWhat, SearchFieldChip, TextJoin,
};
use crate::settings;
use crate::table_cells::{size_text, whole_count_text};

/// How many recent searches the list keeps (§ 6.6): the newest first, one glance long.
pub const RECENT: usize = 10;

/// In front of a key: «without» (§ 6.6, Written filters).
pub(crate) const WITHOUT: char = '-';
/// Ends a filter's key.
pub(crate) const KEY_END: char = ':';
/// Between the words of the field and of a written search.
const SPACE: &str = " ";
/// Between the hidden items of the badge's tooltip, one a line.
const LINE: &str = "\n";
/// How many hidden items the badge's tooltip names before «and 5 more» (§ 6.1): a Ctrl+A can hide millions.
const LISTED: usize = 10;

/// A tree held without keeping it alive: a closed tab's or a replaced scan's leaves memory.
type TreeRef = std::sync::Weak<RwLock<Tree>>;

/// A tab's search as Back keeps it (§ 6.11): written as one line, with the field's options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    pub match_case: bool,
    pub regex: bool,
}

/// One tab's search: the field as the user left it, and what applies.
#[derive(Default)]
struct Search {
    drive: SharedString,
    /// The complete filters made chips, as written (`size:>1GB`).
    chips: Vec<String>,
    /// The field's text after them: the name, and filters not made chips yet.
    text: String,
    match_case: bool,
    regex: bool,
    /// What passes, once counted; none while nothing filters.
    totals: Option<Arc<FilteredTotals>>,
    /// The ticket of the recompute wanted; 0 with none running.
    ticket: u64,
    /// A name is searched in what applies, and nothing else filters.
    searching: bool,
    only_search: bool,
    /// The selected entries the notice already told about (§ 6.1: it says it once), sorted.
    told: Vec<u32>,
    /// The suggestions in the list, as `suggest` gave them.
    suggested: Vec<Suggestion>,
    /// The tree and its generation the last count read, not kept alive by it: another one is counted again.
    counted: Option<(TreeRef, u64)>,
    /// The count running on a worker and the latest one wanted after it.
    counts: Slot<Count>,
}

impl Search {
    /// The search as one written line: the chips, then the text.
    fn written(&self) -> String {
        let text = self.text.trim();
        let mut parts: Vec<&str> = self.chips.iter().map(String::as_str).collect();
        if !text.is_empty() {
            parts.push(text);
        }
        parts.join(SPACE)
    }

    /// Puts `written` in the field: its complete filters as chips, the rest as text.
    fn put(&mut self, written: &str) {
        (self.chips, self.text) = split(written);
    }

    /// Lets go of what was counted on a tree no longer shown (§ 6.1, rule 3: `hidden_selected` never reads another
    /// tree's entries): the totals, the entries told about and the count waiting.
    fn forget_tree(&mut self) {
        self.totals = None;
        self.told.clear();
        self.ticket = 0;
        self.counted = None;
        self.counts.pending = None;
    }
}

/// A count to run: the tree, the filter and the ticket it answers.
struct Count {
    tree: SharedTree,
    filter: diskdome_core::Filter,
    ticket: u64,
}

/// One drive's counts: one runs at a time, and the latest one wanted while it runs waits, replacing any that waited.
/// Memory holds the totals shown and one count in flight, however fast the user types.
pub(crate) struct Slot<J> {
    running: bool,
    pending: Option<J>,
}

impl<J> Default for Slot<J> {
    fn default() -> Self {
        Self {
            running: false,
            pending: None,
        }
    }
}

impl<J> Slot<J> {
    /// `job` wanted: given back to start now when none runs, else it waits.
    pub(crate) fn want(&mut self, job: J) -> Option<J> {
        if self.running {
            self.pending = Some(job);
            return None;
        }
        self.running = true;
        Some(job)
    }

    /// The running count ended: the one that waited, to start now.
    pub(crate) fn ended(&mut self) -> Option<J> {
        let next = self.pending.take();
        self.running = next.is_some();
        next
    }
}

/// A worker's count: its ticket, the drive, and what passes with its file types.
struct Done {
    ticket: u64,
    drive: SharedString,
    rows: Arc<RowFilter>,
    stats: Stats,
}

struct Filters {
    window: Weak<MainWindow>,
    searches: Vec<Search>,
    /// The drive whose scan the window shows; empty on Start.
    shown: SharedString,
    tickets: u64,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
    /// The counts running, each with its drive.
    workers: Vec<(SharedString, JoinHandle<()>)>,
}

impl Filters {
    fn new(window: Weak<MainWindow>) -> Self {
        let (sender, receiver) = channel();
        Self {
            window,
            searches: Vec::new(),
            shown: SharedString::new(),
            tickets: 0,
            sender,
            receiver,
            workers: Vec::new(),
        }
    }

    fn search(&self, drive: &str) -> Option<&Search> {
        self.searches.iter().find(|search| search.drive == drive)
    }

    /// `drive`'s search, if it has one: a count that ends after its tab closed makes none.
    fn found_mut(&mut self, drive: &str) -> Option<&mut Search> {
        self.searches
            .iter_mut()
            .find(|search| search.drive == drive)
    }

    /// `drive`'s search, made empty the first time.
    fn search_mut(&mut self, drive: &str) -> &mut Search {
        if let Some(at) = self
            .searches
            .iter()
            .position(|search| search.drive == drive)
        {
            return &mut self.searches[at];
        }
        self.searches.push(Search {
            drive: drive.into(),
            ..Search::default()
        });
        let last = self.searches.len() - 1;
        &mut self.searches[last]
    }
}

thread_local! {
    // shortcut: one search state per thread, the main window's, as one Explore (`explore::EXPLORER`).
    static FILTERS: RefCell<Option<Filters>> = const { RefCell::new(None) };
    static TIMER: Timer = Timer::default();
}

fn with<T>(act: impl FnOnce(&mut Filters) -> T) -> Option<T> {
    FILTERS.with_borrow_mut(|filters| filters.as_mut().map(act))
}

/// The drive whose tab is shown; none on Start.
pub(crate) fn shown_drive() -> Option<SharedString> {
    with(|filters| filters.shown.clone()).filter(|drive| !drive.is_empty())
}

/// `drive`'s search written as one line (`ext:mp4 vacanze`), with the field's options; empty without one. Back keeps
/// it (`crate::navigation`).
pub fn written(drive: &str) -> Written {
    with(|filters| {
        filters.search(drive).map(|search| Written {
            text: search.written(),
            match_case: search.match_case,
            regex: search.regex,
        })
    })
    .flatten()
    .unwrap_or_default()
}

/// Puts `written` in `drive`'s search field, its complete filters as chips, with its options, and applies it (a
/// drill-down, Back).
pub fn set(window: &MainWindow, drive: &str, written: &Written) {
    with(|filters| {
        let search = filters.search_mut(drive);
        search.put(&written.text);
        search.match_case = written.match_case;
        search.regex = written.regex;
    });
    apply(window, drive);
    write_field(window);
}

/// `drive`'s tab closed: its search goes, and with it what it held of the scan.
pub fn forget(drive: &str) {
    with(|filters| filters.searches.retain(|search| search.drive != drive));
}

/// `drive` scanned again: its field stays, what was counted on the tree replaced goes; the new tree is counted when
/// Explore shows it (`scan_shown`).
pub fn forget_scan(drive: &str) {
    with(|filters| {
        if let Some(search) = filters.found_mut(drive) {
            search.forget_tree();
        }
    });
}

/// «Clear filters» on `drive`: every filter goes, the name searched stays (§ 6.6).
pub fn clear(window: &MainWindow, drive: &str) {
    with(|filters| {
        let search = filters.search_mut(drive);
        search.chips.clear();
        search.text = parse_search(&search.text, now(), offset_at).text;
    });
    apply(window, drive);
    write_field(window);
}

/// What passes `drive`'s filters and search, once counted; none while nothing filters.
pub fn totals(drive: &str) -> Option<Arc<FilteredTotals>> {
    with(|filters| filters.search(drive)?.totals.clone()).flatten()
}

/// Whether a count of `drive`'s filters is wanted and its totals are not installed yet: running, waiting for one, or
/// ended with its totals still in the channel until the poll takes them. Until then what the filters hide is not
/// known (rule 3: an action on the selection waits for it).
pub fn counting(drive: &str) -> bool {
    with(|filters| {
        filters
            .search(drive)
            .is_some_and(|search| search.ticket != 0)
            || filters
                .workers
                .iter()
                .any(|(running, _)| running.as_str() == drive)
    })
    .unwrap_or(false)
}

/// Whether a count of `drive`'s filters ended on its worker and the poll has not taken it yet: still [`counting`].
pub fn count_ended(drive: &str) -> bool {
    with(|filters| {
        filters
            .workers
            .iter()
            .any(|(running, worker)| running.as_str() == drive && worker.is_finished())
    })
    .unwrap_or(false)
}

/// The entries of `entries` that `drive`'s filters hide (§ 6.1: they stay selected and actions leave them out).
pub fn hidden_selected(drive: &str, entries: &[u32]) -> Vec<u32> {
    let Some(totals) = totals(drive) else {
        return Vec::new();
    };
    entries
        .iter()
        .copied()
        .filter(|&entry| !totals.passes(entry))
        .collect()
}

/// `drive`'s tab is shown (empty: Start): the field, the bar and the counts are its own (§ 6.6, Per tab).
pub fn tab_shown(window: &MainWindow, drive: &str) {
    with(|filters| filters.shown = drive.into());
    show(window);
    write_field(window);
}

/// Explore shows a new tree of `drive` (a scan, an edit): what applies is counted again on it, and what was counted on
/// the old one is not read meanwhile.
pub fn scan_shown(window: &MainWindow, drive: &str) {
    crate::owners::request(drive);
    let Some((tree, generation)) = tree_of(drive) else {
        return;
    };
    let shown = Arc::downgrade(&tree);
    let stale = with(|filters| {
        let search = filters.found_mut(drive)?;
        let stale = understand(search).filtering
            && !search
                .counted
                .as_ref()
                .is_some_and(|(counted, at)| counted.ptr_eq(&shown) && *at == generation);
        if stale {
            search.forget_tree();
        }
        Some(stale)
    })
    .flatten();
    if stale == Some(true) {
        apply(window, drive);
    }
}

/// `drive`'s owners were named (`crate::owners`): its `owner:` filters are counted again with the names, and the
/// panel lists them.
pub(crate) fn refilter(window: &MainWindow, drive: &str) {
    let owned = with(|filters| {
        filters.search(drive).is_some_and(|search| {
            !parse_search(&search.written(), now(), offset_at)
                .owners
                .is_empty()
        })
    })
    .unwrap_or(false);
    if owned {
        apply(window, drive);
    } else {
        show(window);
    }
}

/// The tree Explore shows for `drive`, and its generation; none before Explore has it.
fn tree_of(drive: &str) -> Option<(SharedTree, u64)> {
    explore::with_scan(drive, |tree, _| (tree.clone(), read(tree).generation()))
}

/// The hidden badge and the status bar's «1 hidden» for the selection shown, and the notice once when a selected item
/// becomes hidden (§ 6.1). After every selection shown (`crate::context_menu::refresh`) and every count.
pub fn show_hidden(window: &MainWindow) {
    let Some(drive) = with(|filters| filters.shown.clone()) else {
        return;
    };
    let shown = explore_selection::shown::<MainWindow>();
    let hidden = shown
        .as_ref()
        .map(|shown| hidden_selected(&drive, &shown.entries))
        .unwrap_or_default();
    let api = window.global::<FiltersApi>();
    api.set_hidden(dome_ui::to_int(hidden.len()));
    api.set_hidden_text(whole_count_text(hidden.len() as u64).into());
    let Some(shown) = shown else {
        api.set_hidden_names(SharedString::new());
        return;
    };
    let tree = read(&shown.tree);
    let join = window.global::<TextJoin>();
    let names = listed_in(
        window,
        hidden.iter().map(|&entry| {
            join.invoke_pair(
                tree.name(entry).into(),
                size_text(tree.size[entry as usize] as f64).into(),
            )
            .to_string()
        }),
    );
    api.set_hidden_names(names.into());
    let (fresh, only_search) = with(|filters| {
        let search = filters.search_mut(&drive);
        let fresh = untold(&search.told, &hidden);
        search.told.clone_from(&hidden);
        search.told.sort_unstable();
        (fresh, search.only_search)
    })
    .unwrap_or_default();
    let Some(&first) = fresh.first() else {
        return;
    };
    let notice = NoticeData {
        what: if only_search {
            NoticeWhat::HiddenBySearch
        } else {
            NoticeWhat::HiddenByFilters
        },
        name: tree.name(first).into(),
        count: dome_ui::to_int(fresh.len()),
        count_text: whole_count_text(fresh.len() as u64).into(),
        ..NoticeData::default()
    };
    drop(tree);
    crate::notices::show(window, notice);
}

/// The first [`LISTED`] of `lines`, one a line, then what `more` says of how many it left out.
fn listed(
    lines: impl ExactSizeIterator<Item = String>,
    more: impl FnOnce(usize) -> String,
) -> String {
    let left = lines.len().saturating_sub(LISTED);
    let mut shown: Vec<String> = lines.take(LISTED).collect();
    if left > 0 {
        shown.push(more(left));
    }
    shown.join(LINE)
}

/// [`listed`] with «and 5 more» as the window words it (`FiltersTexts.more`): the hidden badge's tooltip, and the items
/// a delete confirmation leaves out (`crate::file_actions`).
pub(crate) fn listed_in(
    window: &MainWindow,
    lines: impl ExactSizeIterator<Item = String>,
) -> String {
    listed(lines, |more| {
        window
            .global::<FiltersTexts>()
            .invoke_more(dome_ui::to_int(more), whole_count_text(more as u64).into())
            .to_string()
    })
}

/// The entries of `hidden` that `told` (sorted) does not hold: those the notice has not told about yet.
fn untold(told: &[u32], hidden: &[u32]) -> Vec<u32> {
    hidden
        .iter()
        .copied()
        .filter(|entry| told.binary_search(entry).is_err())
        .collect()
}

/// Wires the search field and the filters of `window` (`FiltersApi`), Ctrl+F (after `commands::install`, which clears
/// the handlers), the side panel's double click (a file type's chip), and the recent searches from the settings.
pub fn install(window: &MainWindow) {
    FILTERS.set(Some(Filters::new(window.as_weak())));
    let api = window.global::<FiltersApi>();
    show_recent(window);
    commands::on(
        Command::Search,
        Box::new(|window: &MainWindow| {
            let api = window.global::<FiltersApi>();
            api.set_focus_asked(api.get_focus_asked().wrapping_add(1));
        }),
    );
    let weak = window.as_weak();
    explore::on_type_filter(move |drive, highlight| {
        // Files without an extension have no `ext:` to write.
        if let Some(chip) = type_chip(highlight)
            && let Some(window) = weak.upgrade()
            && complete(&chip)
        {
            add_chip(&window, drive, chip);
        }
    });
    wire(window, &api);
    commands::refresh(window);
}

/// The field's and the bar's requests, each on the tab shown.
fn wire(window: &MainWindow, api: &FiltersApi<'_>) {
    /// Runs `act` with the window and the drive shown, if any.
    fn on_shown<F: Fn(&MainWindow, &str) + 'static>(
        window: &MainWindow,
        act: F,
    ) -> impl Fn() + use<F> {
        let weak = window.as_weak();
        move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let Some(drive) = shown_drive() else {
                return;
            };
            act(&window, &drive);
        }
    }
    let typed = on_shown(window, suggestions);
    api.on_typed(move |_| typed());
    let searched = on_shown(window, |window, drive| {
        let api = window.global::<FiltersApi>();
        with(|filters| {
            let search = filters.search_mut(drive);
            search.text = api.get_text().to_string();
            search.match_case = api.get_match_case();
            search.regex = api.get_regex();
        });
        apply(window, drive);
    });
    api.on_search_requested(move |_| searched());
    let weak = window.as_weak();
    api.on_chip_requested(move |text| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        let Some(drive) = shown_drive() else {
            return false;
        };
        let Some((rest, chip)) = chip_of(&text) else {
            return false;
        };
        with(|filters| filters.search_mut(&drive).text = rest);
        add_chip(&window, &drive, chip);
        write_field(&window);
        true
    });
    let weak = window.as_weak();
    api.on_chip_removed(move |index| {
        if let Some(window) = weak.upgrade() {
            edit_chips(&window, |search| {
                remove_at(&mut search.chips, index);
            });
        }
    });
    let weak = window.as_weak();
    api.on_chip_clicked(move |index| {
        if let Some(window) = weak.upgrade() {
            edit_chips(&window, |search| {
                if let Some(chip) = remove_at(&mut search.chips, index) {
                    search.text = [chip.as_str(), search.text.trim()]
                        .join(SPACE)
                        .trim()
                        .to_owned();
                }
            });
            write_field(&window);
        }
    });
    let weak = window.as_weak();
    api.on_chips_cleared(move || {
        if let Some(window) = weak.upgrade() {
            edit_chips(&window, |search| search.chips.clear());
        }
    });
    let weak = window.as_weak();
    api.on_suggestion_chosen(move |index| {
        if let Some(window) = weak.upgrade() {
            choose(&window, index);
        }
    });
    let weak = window.as_weak();
    api.on_recent_chosen(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let recent = settings::current(&window).recent_searches;
        let (Some(drive), Some(written)) = (
            shown_drive(),
            usize::try_from(index).ok().and_then(|at| recent.get(at)),
        ) else {
            return;
        };
        // The field searches right after (`search-requested`): only the chips and the text are put in place here.
        with(|filters| filters.search_mut(&drive).put(written));
        show(&window);
        write_field(&window);
    });
    let weak = window.as_weak();
    api.on_recent_removed(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        settings::update(&window, |settings| {
            remove_at(&mut settings.recent_searches, index);
        });
        show_recent(&window);
    });
    let left = on_shown(window, |window, drive| {
        if let Some(written) = with(|filters| filters.search(drive).map(Search::written)).flatten()
        {
            remember(window, &written);
        }
    });
    api.on_search_left(left);
    let cleared = on_shown(window, clear);
    api.on_filters_cleared(cleared);
}

/// Takes element `index` out of `list`, if it has one there.
pub(crate) fn remove_at<T>(list: &mut Vec<T>, index: i32) -> Option<T> {
    let at = usize::try_from(index).ok().filter(|&at| at < list.len())?;
    Some(list.remove(at))
}

/// Changes the chips of the search shown with `edit`, then applies it.
fn edit_chips(window: &MainWindow, edit: impl FnOnce(&mut Search)) {
    let Some(drive) = shown_drive() else {
        return;
    };
    with(|filters| edit(filters.search_mut(&drive)));
    apply(window, &drive);
}

/// The chips of the search shown replaced by what `edit` makes of them, applied at once (the Filters panel,
/// `crate::filter_panel`).
pub(crate) fn edit_shown_chips(window: &MainWindow, edit: impl FnOnce(&[String]) -> Vec<String>) {
    edit_chips(window, |search| search.chips = edit(&search.chips));
}

/// The chips of the search shown, as written; none on Start.
pub(crate) fn shown_chips() -> Vec<String> {
    shown_drive()
        .and_then(|drive| with(|filters| filters.search(&drive).map(|search| search.chips.clone())))
        .flatten()
        .unwrap_or_default()
}

/// `written`'s filters in place of the search shown's (a saved filter chosen, § 6.6): the name searched stays, as with
/// «Clear filters».
pub(crate) fn put_chips(window: &MainWindow, written: &str) {
    edit_chips(window, |search| {
        search.chips = split(written).0;
        search.text = parse_search(&search.text, now(), offset_at).text;
    });
    write_field(window);
}

/// Adds `chip` to `drive`'s search, once, and applies it.
fn add_chip(window: &MainWindow, drive: &str, chip: String) {
    with(|filters| {
        let search = filters.search_mut(drive);
        if !search.chips.contains(&chip) {
            search.chips.push(chip);
        }
    });
    apply(window, drive);
}

/// A file type of the side panel as a written filter (§ 6.6: a double click on `.mp4` → «Extension: .mp4»); an age
/// bucket of the map's colours asks for none.
fn type_chip(highlight: Highlight) -> Option<String> {
    match highlight {
        Highlight::Extension(extension, _) => Some(format!(
            "{}{KEY_END}{}",
            FilterKey::Ext.name(),
            extension.as_str()
        )),
        Highlight::Category(category) => Some(format!(
            "{}{KEY_END}{}",
            FilterKey::Type.name(),
            category.name()
        )),
        Highlight::Age(_) => None,
    }
}

/// Whether `word` is one complete written filter, with nothing wrong in it.
fn complete(word: &str) -> bool {
    let parsed = parse_search(word, now(), offset_at);
    !word.is_empty() && parsed.errors.is_empty() && parsed.text.is_empty()
}

/// Space or Enter after `text`: its last word as a chip when it is a complete filter, and the text before it.
fn chip_of(text: &str) -> Option<(String, String)> {
    let &(at, word) = search_words(text).last()?;
    complete(word).then(|| (text[..at].trim_end().to_owned(), word.to_owned()))
}

/// A written search split into its complete filters (the chips) and the rest (the text).
pub(crate) fn split(written: &str) -> (Vec<String>, String) {
    let (mut chips, mut text) = (Vec::new(), Vec::new());
    for (_, word) in search_words(written) {
        if complete(word) {
            chips.push(word.to_owned());
        } else {
            text.push(word);
        }
    }
    (chips, text.join(SPACE))
}

/// Now, as `parse_search` counts ages back from it (its dates are local days, in this PC's zone: `offset_at`).
/// A clock outside the tree's range reads as 0, as everywhere else in the app.
pub(crate) fn now() -> u32 {
    u32::try_from(crate::scan_time::now()).unwrap_or(0)
}

/// What `search` asks for: the filter with its name search, whether a name is searched and alone, and the first problem
/// with its words.
fn understand(search: &Search) -> Understood {
    let written = search.written();
    let parsed = parse_search(&written, now(), offset_at);
    let mut filter = parsed.filter;
    filter.owners = crate::owners::ids(&search.drive, &parsed.owners);
    let mut problem = parsed.errors.first().map(|error| {
        let word = written
            .get(error.span.clone())
            .unwrap_or_default()
            .to_owned();
        let (problem, hint) = problem_of(error.kind);
        (problem, word, hint.to_owned())
    });
    if !parsed.text.is_empty() {
        let mode = if search.regex {
            MatchMode::Regex
        } else {
            MatchMode::Words
        };
        let case = if search.match_case {
            Case::Match
        } else {
            Case::Ignore
        };
        match NameQuery::new(&parsed.text, mode, case) {
            Ok(query) => filter.name = Some(query),
            Err(error) => {
                let kind = match error.kind {
                    NameQueryErrorKind::Syntax => FilterProblem::BadPattern,
                    NameQueryErrorKind::TooLarge => FilterProblem::PatternTooLarge,
                };
                problem = problem.or(Some((kind, String::new(), String::new())));
            }
        }
    }
    let searching = filter.name.is_some();
    let only_search = searching
        && diskdome_core::Filter {
            name: None,
            ..filter.clone()
        } == diskdome_core::Filter::default();
    Understood {
        filtering: filter != diskdome_core::Filter::default(),
        filter,
        searching,
        only_search,
        searched: parsed.text,
        problem,
    }
}

/// A search understood: see [`understand`].
struct Understood {
    filter: diskdome_core::Filter,
    filtering: bool,
    searching: bool,
    only_search: bool,
    searched: String,
    problem: Option<(FilterProblem, String, String)>,
}

/// The interface's problem for an error of the parser, and the key it suggests.
fn problem_of(kind: FilterErrorKind) -> (FilterProblem, &'static str) {
    match kind {
        FilterErrorKind::UnknownKey {
            suggestion: Some(key),
        } => (FilterProblem::UnknownKeyLike, key),
        FilterErrorKind::UnknownKey { suggestion: None } => (FilterProblem::UnknownKey, ""),
        FilterErrorKind::EmptyValue { .. } => (FilterProblem::EmptyValue, ""),
        FilterErrorKind::BadExtension => (FilterProblem::BadExtension, ""),
        FilterErrorKind::UnknownType => (FilterProblem::UnknownType, ""),
        FilterErrorKind::BadSize => (FilterProblem::BadSize, ""),
        FilterErrorKind::BadDate => (FilterProblem::BadDate, ""),
        FilterErrorKind::BadAge => (FilterProblem::BadAge, ""),
        FilterErrorKind::UnknownAttribute => (FilterProblem::UnknownAttribute, ""),
        FilterErrorKind::NotExcludable { .. } => (FilterProblem::NotExcludable, ""),
        FilterErrorKind::NoAlternatives { .. } => (FilterProblem::NoAlternatives, ""),
    }
}

/// Applies `drive`'s search: nothing filters → Explore shows every entry at once; else its count starts on a worker,
/// and the one before it, still running, is dropped when it comes back.
fn apply(window: &MainWindow, drive: &str) {
    let Some(understood) = with(|filters| understand(filters.search_mut(drive))) else {
        return;
    };
    let start = understood.filtering.then_some(()).and(tree_of(drive));
    let was_filtering = with(|filters| {
        let tickets = filters.tickets.wrapping_add(1);
        filters.tickets = tickets;
        let search = filters.search_mut(drive);
        search.searching = understood.searching;
        search.only_search = understood.only_search;
        search.ticket = if start.is_some() { tickets } else { 0 };
        search.counted = start
            .as_ref()
            .map(|(tree, generation)| (Arc::downgrade(tree), *generation));
        let was = search.totals.is_some();
        if start.is_none() {
            search.totals = None;
            search.told.clear();
            search.counts.pending = None;
        }
        was
    })
    .unwrap_or(false);
    match start {
        Some((tree, _)) => count(drive, tree, understood.filter),
        None if was_filtering => explore::set_filter(window, drive, None),
        None => {}
    }
    show(window);
    // The verbs follow: a delete waits while a count runs (rule 3); the hidden items are shown with them.
    crate::context_menu::refresh(window);
}

/// Counts what passes `filter` in `tree` on a worker, for the poll to hand to Explore: now when no count of `drive`
/// runs, else when it ends (`poll`).
fn count(drive: &str, tree: SharedTree, filter: diskdome_core::Filter) {
    with(|filters| {
        let sender = filters.sender.clone();
        let search = filters.search_mut(drive);
        let wanted = Count {
            tree,
            filter,
            ticket: search.ticket,
        };
        if let Some(now) = search.counts.want(wanted) {
            let worker = spawn(drive, now, sender);
            filters.workers.push((drive.into(), worker));
        }
    });
    TIMER.with(|timer| {
        if !timer.running() {
            timer.start(TimerMode::Repeated, POLL, poll);
        }
    });
}

/// Runs `count` of `drive` on a worker, which sends what passes to the poll.
fn spawn(drive: &str, count: Count, sender: Sender<Done>) -> JoinHandle<()> {
    let drive = SharedString::from(drive);
    std::thread::spawn(move || {
        let Count {
            tree,
            filter,
            ticket,
        } = count;
        let done = {
            let tree_read = read(&tree);
            let mut totals = FilteredTotals::default();
            totals.compute(&tree_read, &filter);
            let stats = totals.stats(&tree_read);
            Done {
                ticket,
                drive,
                rows: Arc::new(RowFilter::new(&tree_read, Arc::new(totals))),
                stats,
            }
        };
        if sender.send(done).is_err() {
            eprintln!("filters: counted for a window that has closed");
        }
    })
}

/// Every `POLL` while a worker runs: a drive's count that ended starts the one waiting for it, the counts still wanted
/// go to Explore and the screen; the timer stops with the last worker.
fn poll() {
    let Some((window, done)) = with(|filters| {
        // Read before the channel: a worker that ended after the read has sent its count by then.
        let mut ended = Vec::new();
        filters.workers.retain(|(drive, worker)| {
            let finished = worker.is_finished();
            if finished {
                ended.push(drive.clone());
            }
            !finished
        });
        let done: Vec<Done> = filters.receiver.try_iter().collect();
        for drive in ended {
            let sender = filters.sender.clone();
            // The searches, not `found_mut`: the workers are borrowed beside them.
            let Some(search) = filters
                .searches
                .iter_mut()
                .find(|search| search.drive == drive)
            else {
                continue;
            };
            match search.counts.ended() {
                Some(next) => {
                    let worker = spawn(&drive, next, sender);
                    filters.workers.push((drive, worker));
                }
                None if search.ticket != 0 && !done.iter().any(|d| d.ticket == search.ticket) => {
                    eprintln!("filters: a count ended without its totals");
                    search.ticket = 0;
                }
                None => {}
            }
        }
        if filters.workers.is_empty() {
            TIMER.with(Timer::stop);
        }
        (filters.window.clone(), done)
    }) else {
        return;
    };
    let Some(window) = window.upgrade() else {
        return;
    };
    for done in done {
        let wanted = with(|filters| {
            let search = filters.found_mut(&done.drive)?;
            if search.ticket != done.ticket {
                return None;
            }
            search.ticket = 0;
            search.totals = Some(done.rows.totals.clone());
            Some(search.searching)
        })
        .flatten();
        let Some(search) = wanted else {
            continue;
        };
        let filtered = Filtered {
            rows: done.rows,
            stats: done.stats,
            search,
        };
        explore::set_filter(&window, &done.drive, Some(filtered));
        show(&window);
        // The verbs follow the count's end (a delete waited for it, rule 3), the hidden items with them.
        crate::context_menu::refresh(&window);
    }
}

/// Puts the shown search's text in the field. Only where Rust changes it (a tab shown, Back, a chip made or put back, a
/// recent search or a saved filter chosen, «Clear filters»), never from [`show`]: while the user types the field is the
/// text's source, and a count ending then would put back what was deleted.
fn write_field(window: &MainWindow) {
    let text = with(|filters| Some(filters.search(&filters.shown)?.text.clone())).flatten();
    window
        .global::<FiltersApi>()
        .set_text(text.unwrap_or_default().into());
}

/// The tab shown's search on screen: the field's options and chips, its problem, the chips of the bar, the counts. Not
/// its text ([`write_field`]).
fn show(window: &MainWindow) {
    let api = window.global::<FiltersApi>();
    let texts = window.global::<FiltersTexts>();
    let state = with(|filters| {
        let drive = filters.shown.clone();
        let search = filters.search(&drive)?;
        Some((
            drive,
            search.chips.clone(),
            (search.match_case, search.regex),
            search.totals.clone(),
            search.ticket != 0,
            understand(search),
        ))
    })
    .flatten();
    let Some((drive, chips, (match_case, regex), totals, busy, understood)) = state else {
        api.set_chips(ModelRc::default());
        api.set_bar_chips(ModelRc::default());
        api.set_problem(FilterProblem::None);
        api.set_busy(false);
        api.set_filtering(false);
        api.set_searching(false);
        api.set_only_search(false);
        crate::filter_panel::show(window, &[]);
        return;
    };
    crate::filter_panel::show(window, &chips);
    api.set_match_case(match_case);
    api.set_regex(regex);
    api.set_chips(model(chips.iter().map(|chip| SearchFieldChip {
        text: chip.as_str().into(),
        ..SearchFieldChip::default()
    })));
    api.set_bar_chips(model(chips.iter().map(|chip| ChipGroupItem {
        text: bar_label(&texts, chip),
        tooltip: chip.as_str().into(),
        ..ChipGroupItem::default()
    })));
    let (problem, word, hint) =
        understood
            .problem
            .unwrap_or((FilterProblem::None, String::new(), String::new()));
    api.set_problem(problem);
    api.set_problem_word(word.into());
    api.set_problem_hint(hint.into());
    api.set_busy(busy);
    api.set_searching(understood.searching);
    api.set_only_search(understood.only_search);
    api.set_searched(understood.searched.into());
    api.set_drive(drive.clone());
    api.set_filtering(totals.is_some());
    let figures = totals.and_then(|totals| {
        explore::with_scan(&drive, |tree, _| {
            let tree = read(tree);
            let root = tree.root as usize;
            let passed = totals.passed.get(root).copied().unwrap_or_default();
            (
                passed,
                u64::from(tree.files_inside(tree.root).unwrap_or(0)),
                tree.size.get(root).copied().unwrap_or(0),
            )
        })
    });
    let (passed, all_files, all_size) = figures.unwrap_or_default();
    api.set_passed_files(dome_ui::to_int(passed.files as usize));
    api.set_passed_files_text(whole_count_text(u64::from(passed.files)).into());
    api.set_passed_size_text(size_text(passed.size as f64).into());
    api.set_all_files_text(whole_count_text(all_files).into());
    api.set_all_size_text(size_text(all_size as f64).into());
}

/// A chip as the filter bar names it: «Size: >1GB», «Without: Windows».
pub(crate) fn bar_label(texts: &FiltersTexts<'_>, chip: &str) -> SharedString {
    let (without, body) = match chip.strip_prefix(WITHOUT) {
        Some(body) => (true, body),
        None => (false, chip),
    };
    let Some((name, value)) = body.split_once(KEY_END) else {
        return chip.into();
    };
    let Some(key) = filter_key(name) else {
        return chip.into();
    };
    texts.invoke_chip(key_name(key), without, value.into())
}

fn key_name(key: FilterKey) -> FilterKeyName {
    match key {
        FilterKey::Ext => FilterKeyName::Ext,
        FilterKey::Type => FilterKeyName::Type,
        FilterKey::Size => FilterKeyName::Size,
        FilterKey::Modified => FilterKeyName::Modified,
        FilterKey::Age => FilterKeyName::Age,
        FilterKey::Attr => FilterKeyName::Attr,
        FilterKey::Owner => FilterKeyName::Owner,
        FilterKey::Path => FilterKeyName::Path,
    }
}

/// The list under the field for its text now (§ 6.6, Suggestions): the keys, then the drive's values with their files.
fn suggestions(window: &MainWindow, drive: &str) {
    let api = window.global::<FiltersApi>();
    let text = api.get_text().to_string();
    let suggested = explore::with_scan(drive, |_, stats| suggest(&text, text.len(), stats, &[]))
        .unwrap_or_default();
    let texts = window.global::<FiltersTexts>();
    let entries: Vec<MenuEntry> = suggested
        .iter()
        .map(|suggestion| MenuEntry {
            id: suggestion.text.as_str().into(),
            label: suggestion.text.as_str().into(),
            hint: hint(&texts, suggestion.kind),
            ..MenuEntry::default()
        })
        .collect();
    with(|filters| filters.search_mut(drive).suggested = suggested);
    api.set_suggestions(model(entries.into_iter()));
}

/// What a suggestion's row says after it: a key's example, a value's files on the drive.
fn hint(texts: &FiltersTexts<'_>, kind: SuggestionKind) -> SharedString {
    let files = |totals: diskdome_core::Totals| {
        texts.invoke_files(
            i32::try_from(totals.files).unwrap_or(i32::MAX),
            whole_count_text(totals.files).into(),
            size_text(totals.size as f64).into(),
        )
    };
    match kind {
        SuggestionKind::Key { example, .. } => example.into(),
        SuggestionKind::Extension(totals) | SuggestionKind::Category { totals, .. } => {
            files(totals)
        }
        SuggestionKind::Attribute(_) | SuggestionKind::Owner | SuggestionKind::Common => {
            SharedString::new()
        }
    }
}

/// Suggestion `index` chosen: a key goes in the text and waits for its value; a value makes its filter whole, a chip.
fn choose(window: &MainWindow, index: i32) {
    let Some(drive) = shown_drive() else {
        return;
    };
    let api = window.global::<FiltersApi>();
    let text = api.get_text().to_string();
    let Some(suggestion) = with(|filters| {
        let search = filters.search_mut(&drive);
        usize::try_from(index)
            .ok()
            .and_then(|at| search.suggested.get(at).cloned())
    })
    .flatten() else {
        return;
    };
    let Some(before) = text.get(..suggestion.replace.start) else {
        return;
    };
    let after = text.get(suggestion.replace.end..).unwrap_or_default();
    let written = format!("{before}{}{after}", suggestion.text);
    let key = matches!(suggestion.kind, SuggestionKind::Key { .. });
    match chip_of(&written).filter(|_| !key) {
        Some((rest, chip)) => {
            with(|filters| filters.search_mut(&drive).text = rest);
            add_chip(window, &drive, chip);
            write_field(window);
        }
        None => {
            with(|filters| filters.search_mut(&drive).text.clone_from(&written));
            api.set_text(written.into());
            suggestions(window, &drive);
        }
    }
}

/// `written` joins the recent searches, newest first, once, at most [`RECENT`].
fn remember(window: &MainWindow, written: &str) {
    if written.trim().is_empty() {
        return;
    }
    settings::update(window, |settings| {
        settings::push_recent(&mut settings.recent_searches, written, RECENT, |a, b| {
            a == b
        });
    });
    show_recent(window);
}

/// The recent searches the field lists, as the settings keep them.
fn show_recent(window: &MainWindow) {
    let recent = settings::current(window).recent_searches;
    window.global::<FiltersApi>().set_recent(model(
        recent.iter().map(|item| SharedString::from(item.as_str())),
    ));
}

pub(crate) fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items.collect::<Vec<T>>())))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{LISTED, Slot, chip_of, complete, listed, split, untold};

    /// One count runs per drive; what is typed meanwhile waits, the latest replacing the one before it, and starts when
    /// the running one ends: five keystrokes count the first and the last.
    #[test]
    fn one_count_runs_at_a_time_and_the_latest_one_waits() {
        let mut slot = Slot::default();
        assert_eq!(slot.want(1), Some(1), "none runs: it starts");
        assert_eq!(slot.want(2), None);
        assert_eq!(slot.want(3), None, "3 replaces 2");
        assert_eq!(slot.ended(), Some(3));
        assert_eq!(slot.want(4), None, "3 runs");
        assert_eq!(slot.ended(), Some(4));
        assert_eq!(slot.ended(), None);
        assert_eq!(slot.want(5), Some(5), "nothing runs any more");
    }

    /// § 6.1: the hidden badge's tooltip names the first `LISTED` items, then says how many more.
    #[test]
    fn the_hidden_tooltip_names_the_first_items_then_how_many_more() {
        let names = |count: usize| (0..count).map(|at| at.to_string()).collect::<Vec<_>>();
        let more = |left: usize| format!("and {left} more");
        assert_eq!(
            listed(names(LISTED).into_iter(), more),
            names(LISTED).join("\n"),
            "all of them, nothing more"
        );
        let mut expected = names(LISTED);
        expected.push("and 2 more".to_owned());
        assert_eq!(
            listed(names(LISTED + 2).into_iter(), more),
            expected.join("\n")
        );
    }

    /// § 6.1: the notice tells only about the entries it has not told about yet.
    #[test]
    fn the_notice_tells_only_the_entries_not_told_yet() {
        assert_eq!(untold(&[1, 5, 9], &[9, 2, 5, 7]), [2, 7]);
    }

    /// A Ctrl+A hidden whole: telling the new entries apart stays far from quadratic.
    #[test]
    fn telling_the_new_hidden_entries_apart_is_fast() {
        /// A selection of a large folder.
        const SELECTED: u32 = 100_000;
        /// Sorted, it takes milliseconds; one search of the whole list per entry, minutes.
        const LIMIT: Duration = Duration::from_secs(1);
        let told: Vec<u32> = (0..SELECTED).collect();
        let hidden: Vec<u32> = (0..SELECTED).rev().collect();
        let start = Instant::now();
        assert!(untold(&told, &hidden).is_empty());
        let took = start.elapsed();
        assert!(took < LIMIT, "{took:?}");
    }

    /// § 6.6: Space or Enter after a complete filter makes it a chip; the name stays in the text.
    #[test]
    fn the_last_complete_filter_becomes_a_chip() {
        assert_eq!(
            chip_of("vacanze size:>1GB"),
            Some(("vacanze".to_owned(), "size:>1GB".to_owned()))
        );
        assert_eq!(chip_of("vacanze"), None, "a name is no filter");
        assert_eq!(chip_of("sise:>1GB"), None, "an unknown key stays text");
        assert_eq!(chip_of("size:big"), None, "a wrong value stays text");
    }

    /// A written search (Back, a drill-down, a recent one) comes back as its chips and its text.
    #[test]
    fn a_written_search_splits_into_chips_and_text() {
        let (chips, text) = split("ext:mp4 vacanze -path:\"Program Files\" 2025");
        assert_eq!(chips, ["ext:mp4", "-path:\"Program Files\""]);
        assert_eq!(text, "vacanze 2025");
        assert!(complete("-attr:system"));
        assert!(!complete(""));
    }
}
