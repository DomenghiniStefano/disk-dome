//! Search and written filters (`docs/screens.md` § 6.6, § 6.1, § 2.1; `ui/screens/filters-api.slint`): each tab's
//! search field, its chips and text, understood by the engine's parser (`diskdome_core::parse_search`) on the
//! interface's thread, then counted on a worker (`FilteredTotals`, the folders that stay, the file types), never on the
//! interface's thread: each recompute has a ticket and a stale one is dropped. What comes back goes to Explore
//! (`explore::set_filter`: the rows, the side panel, the map's dim; the File list follows the dim), and to the filter
//! bar, the status bar, the empty states and the selection's hidden badge. A complete filter becomes a chip on Space or
//! Enter; an error says what is wrong and blocks nothing. The recent searches are kept in the settings.
//!
//! Gives the later parts [`set`], [`clear`], [`totals`] and [`hidden_selected`] (rule 3: the selected items a filter
//! hides are left out of actions, App 13).
//!
//! Not done here: the Filters panel (Ctrl+Shift+F, «Save…», its own card); `owner:` filters nothing until the scan
//! keeps the drive's owners by name.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use diskdome_core::stats::Stats;
use diskdome_core::{
    FilterErrorKind, FilterKey, FilteredTotals, MatchMode, NameQuery, NameQueryErrorKind,
    SharedTree, Suggestion, SuggestionKind, filter_key, parse_search, search_words, suggest,
};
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
const WITHOUT: char = '-';
/// Ends a filter's key.
const KEY_END: char = ':';
/// Between the words of the field and of a written search.
const SPACE: &str = " ";
/// Between the hidden items of the badge's tooltip, one a line.
const LINE: &str = "\n";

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
    /// The selected entries the notice already told about (§ 6.1: it says it once).
    told: Vec<u32>,
    /// The suggestions in the list, as `suggest` gave them.
    suggested: Vec<Suggestion>,
    /// The tree and its generation the last count read: another one is counted again.
    counted: Option<(SharedTree, u64)>,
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
    workers: Vec<JoinHandle<()>>,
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

/// `drive`'s search written as one line (`ext:mp4 vacanze`); empty without one. Back keeps it (`crate::navigation`).
pub fn written(drive: &str) -> String {
    with(|filters| filters.search(drive).map(Search::written))
        .flatten()
        .unwrap_or_default()
}

/// Puts `written` in `drive`'s search field, its complete filters as chips, and applies it (a drill-down, Back, a
/// recent search).
pub fn set(window: &MainWindow, drive: &str, written: &str) {
    let (chips, text) = split(written);
    with(|filters| {
        let search = filters.search_mut(drive);
        search.chips = chips;
        search.text = text;
    });
    apply(window, drive);
}

/// «Clear filters» on `drive`: every filter goes, the name searched stays (§ 6.6).
pub fn clear(window: &MainWindow, drive: &str) {
    with(|filters| {
        let search = filters.search_mut(drive);
        search.chips.clear();
        search.text = parse_search(&search.text, now()).text;
    });
    apply(window, drive);
}

/// What passes `drive`'s filters and search, once counted; none while nothing filters.
pub fn totals(drive: &str) -> Option<Arc<FilteredTotals>> {
    with(|filters| filters.search(drive)?.totals.clone()).flatten()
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
}

/// Explore shows a new tree of `drive` (a scan, an edit): what applies is counted again on it.
pub fn scan_shown(window: &MainWindow, drive: &str) {
    let Some(now_shown) = tree_of(drive) else {
        return;
    };
    let stale = with(|filters| {
        filters.search(drive).is_some_and(|search| {
            understand(search).filtering
                && !search.counted.as_ref().is_some_and(|(tree, generation)| {
                    Arc::ptr_eq(tree, &now_shown.0) && *generation == now_shown.1
                })
        })
    });
    if stale == Some(true) {
        apply(window, drive);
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
    let names: Vec<String> = hidden
        .iter()
        .map(|&entry| {
            join.invoke_pair(
                tree.name(entry).into(),
                size_text(tree.size[entry as usize] as f64).into(),
            )
            .to_string()
        })
        .collect();
    api.set_hidden_names(names.join(LINE).into());
    let (fresh, only_search) = with(|filters| {
        let search = filters.search_mut(&drive);
        let fresh: Vec<u32> = hidden
            .iter()
            .copied()
            .filter(|entry| !search.told.contains(entry))
            .collect();
        search.told.clone_from(&hidden);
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

/// Wires the search field and the filters of `window` (`FiltersApi`), Ctrl+F (after `commands::install`, which clears
/// the handlers), the side panel's double click (a file type's chip), and the recent searches from the settings.
pub fn install(window: &MainWindow) {
    FILTERS.set(Some(Filters::new(window.as_weak())));
    let api = window.global::<FiltersApi>();
    api.set_recent(strings(&settings::current(window).recent_searches));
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
            let Some(drive) = with(|filters| filters.shown.clone()).filter(|d| !d.is_empty())
            else {
                return;
            };
            act(&window, &drive);
        }
    }
    let typed = on_shown(window, |window, drive| suggestions(window, drive));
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
        let Some(drive) = with(|filters| filters.shown.clone()).filter(|d| !d.is_empty()) else {
            return false;
        };
        let Some((rest, chip)) = chip_of(&text) else {
            return false;
        };
        with(|filters| filters.search_mut(&drive).text = rest);
        add_chip(&window, &drive, chip);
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
            with(|filters| filters.shown.clone()).filter(|d| !d.is_empty()),
            usize::try_from(index).ok().and_then(|at| recent.get(at)),
        ) else {
            return;
        };
        // The field searches right after (`search-requested`): only the chips and the text are put in place here.
        let (chips, text) = split(written);
        with(|filters| {
            let search = filters.search_mut(&drive);
            search.chips = chips;
            search.text = text;
        });
        show(&window);
    });
    let weak = window.as_weak();
    api.on_recent_removed(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        settings::update(&window, |settings| {
            remove_at(&mut settings.recent_searches, index);
        });
        let recent = settings::current(&window).recent_searches;
        window.global::<FiltersApi>().set_recent(strings(&recent));
    });
    let left = on_shown(window, |window, drive| {
        if let Some(written) = with(|filters| filters.search(drive).map(Search::written)).flatten()
        {
            remember(window, &written);
        }
    });
    api.on_search_left(move || left());
    let cleared = on_shown(window, clear);
    api.on_filters_cleared(move || cleared());
}

/// Takes element `index` out of `list`, if it has one there.
fn remove_at<T>(list: &mut Vec<T>, index: i32) -> Option<T> {
    let at = usize::try_from(index).ok().filter(|&at| at < list.len())?;
    Some(list.remove(at))
}

/// Changes the chips of the search shown with `edit`, then applies it.
fn edit_chips(window: &MainWindow, edit: impl FnOnce(&mut Search)) {
    let Some(drive) = with(|filters| filters.shown.clone()).filter(|d| !d.is_empty()) else {
        return;
    };
    with(|filters| edit(filters.search_mut(&drive)));
    apply(window, &drive);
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
        Highlight::Extension(extension, _) => Some(format!("ext{KEY_END}{}", extension.as_str())),
        Highlight::Category(category) => Some(format!("type{KEY_END}{}", category.name())),
        Highlight::Age(_) => None,
    }
}

/// Whether `word` is one complete written filter, with nothing wrong in it.
fn complete(word: &str) -> bool {
    let parsed = parse_search(word, now());
    !word.is_empty() && parsed.errors.is_empty() && parsed.text.is_empty()
}

/// Space or Enter after `text`: its last word as a chip when it is a complete filter, and the text before it.
fn chip_of(text: &str) -> Option<(String, String)> {
    let &(at, word) = search_words(text).last()?;
    complete(word).then(|| (text[..at].trim_end().to_owned(), word.to_owned()))
}

/// A written search split into its complete filters (the chips) and the rest (the text).
fn split(written: &str) -> (Vec<String>, String) {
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

/// Now, as `parse_search` counts ages back from it.
fn now() -> u32 {
    u32::try_from(crate::scan_time::now()).unwrap_or(u32::MAX)
}

/// What `search` asks for: the filter with its name search, whether a name is searched and alone, and the first problem
/// with its words.
fn understand(search: &Search) -> Understood {
    let written = search.written();
    let parsed = parse_search(&written, now());
    let mut filter = parsed.filter;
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
        match NameQuery::new(&parsed.text, mode, search.match_case) {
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
        search.counted.clone_from(&start);
        let was = search.totals.is_some();
        if start.is_none() {
            search.totals = None;
            search.told.clear();
        }
        was
    })
    .unwrap_or(false);
    let stopped = start.is_none();
    match start {
        Some((tree, _)) => count(drive, tree, understood.filter),
        None if was_filtering => explore::set_filter(window, drive, None),
        None => {}
    }
    show(window);
    if stopped {
        show_hidden(window);
    }
}

/// Counts what passes `filter` in `tree` on a worker, for the poll to hand to Explore.
fn count(drive: &str, tree: SharedTree, filter: diskdome_core::Filter) {
    let Some((ticket, sender)) = with(|filters| {
        let ticket = filters.search(drive).map_or(0, |search| search.ticket);
        (ticket, filters.sender.clone())
    }) else {
        return;
    };
    let drive = SharedString::from(drive);
    let worker = std::thread::spawn(move || {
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
    });
    with(|filters| filters.workers.push(worker));
    TIMER.with(|timer| {
        if !timer.running() {
            timer.start(TimerMode::Repeated, POLL, poll);
        }
    });
}

/// Every `POLL` while a worker runs: the counts still wanted go to Explore and the screen; the timer stops with the
/// last worker.
fn poll() {
    let Some((window, done)) = with(|filters| {
        // Read before the channel: a worker that ended after the read has sent its count by then.
        filters.workers.retain(|worker| !worker.is_finished());
        let idle = filters.workers.is_empty();
        let done: Vec<Done> = filters.receiver.try_iter().collect();
        if idle {
            for search in &mut filters.searches {
                if search.ticket != 0 && !done.iter().any(|d| d.ticket == search.ticket) {
                    eprintln!("filters: a count ended without its totals");
                    search.ticket = 0;
                }
            }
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
            let search = filters.search_mut(&done.drive);
            let wanted = search.ticket == done.ticket;
            if wanted {
                search.ticket = 0;
                search.totals = Some(done.rows.totals.clone());
            }
            wanted.then_some(search.searching)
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
        show_hidden(&window);
    }
}

/// The tab shown's search on screen: the field, its problem, the chips of the field and of the bar, the counts.
fn show(window: &MainWindow) {
    let api = window.global::<FiltersApi>();
    let texts = window.global::<FiltersTexts>();
    let state = with(|filters| {
        let drive = filters.shown.clone();
        let search = filters.search(&drive)?;
        Some((
            drive,
            search.chips.clone(),
            search.text.clone(),
            (search.match_case, search.regex),
            search.totals.clone(),
            search.ticket != 0,
            understand(search),
        ))
    })
    .flatten();
    let Some((drive, chips, text, (match_case, regex), totals, busy, understood)) = state else {
        api.set_text(SharedString::new());
        api.set_chips(ModelRc::default());
        api.set_bar_chips(ModelRc::default());
        api.set_problem(FilterProblem::None);
        api.set_busy(false);
        api.set_filtering(false);
        api.set_searching(false);
        api.set_only_search(false);
        return;
    };
    if api.get_text() != text.as_str() {
        api.set_text(text.into());
    }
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
fn bar_label(texts: &FiltersTexts<'_>, chip: &str) -> SharedString {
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
    let Some(drive) = with(|filters| filters.shown.clone()).filter(|d| !d.is_empty()) else {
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
        let recent = &mut settings.recent_searches;
        recent.retain(|kept| kept != written);
        recent.insert(0, written.to_owned());
        recent.truncate(RECENT);
    });
    let recent = settings::current(window).recent_searches;
    window.global::<FiltersApi>().set_recent(strings(&recent));
}

fn strings(list: &[String]) -> ModelRc<SharedString> {
    model(list.iter().map(|item| SharedString::from(item.as_str())))
}

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items.collect::<Vec<T>>())))
}

#[cfg(test)]
mod tests {
    use super::{chip_of, complete, split};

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
