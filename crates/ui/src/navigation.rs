//! Sections and Back / Forward (`ui/screens/nav-api.slint`, `docs/screens.md` § 6.11, § 6.2): which section each
//! scanned tab shows, and each tab's history, up to `HISTORY_STEPS` places left by a section chosen or a drill-down: the
//! section, where Explore was (its selection, cursor and zoom, `explore::place`) and the tab's search and filters
//! (`filters::written`, § 6.6: the written search with match case and regex), put back by Back (Alt+←, the toolbar's
//! first button) and Forward (Alt+→). A scan read to its end opens its tab on Overview, a folder's on Explore; a stopped
//! walk shows what it read in Explore; either way the tab's history goes with the last scan's tree. A tab reopened
//! (Ctrl+Shift+T) shows again, once scanned, the section it closed on. The state lives on
//! the interface's thread, one per thread (each test runs its own), as Explore's.
//!
//! Not kept yet: the table's scroll position (Back puts the cursor back, not the scroll).

use std::cell::RefCell;

use slint::{ComponentHandle, Model, SharedString};

use crate::explore::{self, ExplorePlace};
use crate::filters;
use crate::generated::{Drive, DrivesApi, MainWindow, NavApi, NoticeData, NoticeWhat, Section};
use crate::table_cells::{size_text, whole_count_text};

/// How many places Back keeps per tab (§ 6.11).
pub const HISTORY_STEPS: usize = 30;

/// A drill-down (§ 6.11): a number, row, bar or dot outside Explore opens `section` (Explore) with its filter, its
/// selection or its zoom already set; Back returns to where it came from.
#[derive(Debug, Clone)]
pub struct Drill {
    pub section: Section,
    /// The filter in its written form (§ 6.6), put in the tab's search field.
    pub filter: Option<String>,
    /// The entry to select, with the cursor on it.
    pub select: Option<u32>,
    /// The folder to zoom the map into.
    pub zoom: Option<u32>,
}

impl Drill {
    /// Explore, the filters as they are, `select` selected.
    pub fn explore(select: Option<u32>) -> Self {
        Self {
            section: Section::Explore,
            filter: None,
            select,
            zoom: None,
        }
    }
}

/// How a scan ended, for [`scan_ended`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanEnd {
    /// A walk stopped by the user: what it read shows in Explore.
    pub stopped: bool,
    /// What the scan counted.
    pub files: u64,
    pub folders: u64,
}

/// A place Back or Forward goes to.
struct Place {
    section: Section,
    explore: Option<ExplorePlace>,
    /// The tab's search and filters, written, with the field's options (`filters::written`).
    filter: filters::Written,
}

/// The places behind and ahead of the one shown, the nearest last. Back holds at most `HISTORY_STEPS`: a visit drops
/// the oldest past it, and Back and Forward only move places between the two.
struct History<P> {
    back: Vec<P>,
    forward: Vec<P>,
}

impl<P> Default for History<P> {
    fn default() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

impl<P> History<P> {
    /// A new place reached from `left`: Back returns to `left`, and what Forward held goes, as in a browser.
    fn visit(&mut self, left: P) {
        self.back.push(left);
        let over = self.back.len().saturating_sub(HISTORY_STEPS);
        self.back.drain(..over);
        self.forward.clear();
    }

    /// The place before, leaving `here` to Forward.
    fn back(&mut self, here: P) -> Option<P> {
        let to = self.back.pop()?;
        self.forward.push(here);
        Some(to)
    }

    /// The place after, leaving `here` to Back.
    fn forward(&mut self, here: P) -> Option<P> {
        let to = self.forward.pop()?;
        self.back.push(here);
        Some(to)
    }
}

/// One tab's section and history, by its drive's name.
struct Tab {
    drive: SharedString,
    section: Section,
    history: History<Place>,
    /// The section a tab reopened (Ctrl+Shift+T, § 6.2) shows once its scan ends: the one it showed when it closed.
    reopened: Option<Section>,
}

#[derive(Default)]
struct Navigation {
    tabs: Vec<Tab>,
    /// The drive whose scan the window shows; empty when it shows none.
    shown: SharedString,
}

impl Navigation {
    /// `drive`'s tab, made on Overview the first time (§ 6.11: Overview after a scan).
    fn tab_mut(&mut self, drive: &str) -> &mut Tab {
        if let Some(at) = self.tabs.iter().position(|tab| tab.drive == drive) {
            return &mut self.tabs[at];
        }
        self.tabs.push(Tab {
            drive: drive.into(),
            section: Section::Overview,
            history: History::default(),
            reopened: None,
        });
        let last = self.tabs.len() - 1;
        &mut self.tabs[last]
    }

    fn shown_tab(&self) -> Option<&Tab> {
        self.tabs
            .iter()
            .find(|tab| !self.shown.is_empty() && tab.drive == self.shown)
    }

    fn shown_tab_mut(&mut self) -> Option<&mut Tab> {
        if self.shown.is_empty() {
            return None;
        }
        let shown = self.shown.clone();
        Some(self.tab_mut(&shown))
    }
}

thread_local! {
    static NAVIGATION: RefCell<Navigation> = RefCell::default();
}

/// Where the tab is now: its section, Explore's place and its filters.
fn here(tab: &Tab) -> Place {
    Place {
        section: tab.section,
        explore: explore::place(&tab.drive),
        filter: filters::written(&tab.drive),
    }
}

/// Wires the window's sections and Back / Forward (`NavApi`), with no tab known yet.
pub fn install(window: &MainWindow) {
    NAVIGATION.set(Navigation::default());
    let api = window.global::<NavApi>();
    let weak = window.as_weak();
    api.on_go(move |section| {
        if let Some(window) = weak.upgrade() {
            go(&window, section);
        }
    });
    let weak = window.as_weak();
    api.on_back(move || {
        if let Some(window) = weak.upgrade() {
            step(&window, false);
        }
    });
    let weak = window.as_weak();
    api.on_forward(move || {
        if let Some(window) = weak.upgrade() {
            step(&window, true);
        }
    });
    let weak = window.as_weak();
    api.on_tab_shown(move |drive| {
        if let Some(window) = weak.upgrade() {
            NAVIGATION.with_borrow_mut(|navigation| navigation.shown = drive.clone());
            show(&window);
            filters::tab_shown(&window, &drive);
        }
    });
}

/// Shows `section` on the current tab, a step of its history; nothing when it shows it already or has no scan.
pub fn go(window: &MainWindow, section: Section) {
    let moved = NAVIGATION.with_borrow_mut(|navigation| {
        let Some(tab) = navigation.shown_tab_mut() else {
            return false;
        };
        if tab.section == section {
            return false;
        }
        let left = here(tab);
        tab.history.visit(left);
        tab.section = section;
        true
    });
    if moved {
        show(window);
    }
}

/// A drill-down on the current tab (§ 6.11): a step of its history, then `drill`'s section with its filter, selection
/// and zoom set in Explore.
pub fn drill(window: &MainWindow, drill: Drill) {
    let drive = NAVIGATION.with_borrow_mut(|navigation| {
        let tab = navigation.shown_tab_mut()?;
        let left = here(tab);
        tab.history.visit(left);
        tab.section = drill.section;
        Some(tab.drive.clone())
    });
    let Some(drive) = drive else {
        return;
    };
    if let Some(filter) = &drill.filter {
        let written = filters::Written {
            text: filter.clone(),
            ..filters::written(&drive)
        };
        filters::set(window, &drive, &written);
    }
    if let Some(mut place) = explore::place(&drive) {
        if let Some(zoom) = drill.zoom {
            place.zoom = zoom;
        }
        if let Some(entry) = drill.select {
            place.selected = vec![entry];
            place.cursor = Some(entry);
        }
        explore::restore(window, &drive, &place);
    }
    show(window);
}

/// Explore with `chip` added to the tab's filters (§ 6.6 «Where filters come from»), once: a drill-down, so Back returns
/// with the filters of before (§ 6.11). The Timeline's bars and Statistics' rows drill so.
pub(crate) fn drill_with_chip(window: &MainWindow, chip: &str) {
    let Some(drive) = shown_drive(window) else {
        return;
    };
    let before = filters::written(&drive.name).text;
    let text = if before.split(' ').any(|word| word == chip) {
        before
    } else {
        format!("{before} {chip}").trim().to_owned()
    };
    drill(
        window,
        Drill {
            filter: Some(text),
            ..Drill::explore(None)
        },
    );
}

/// Back (`forward` false) or Forward on the current tab: its section, Explore's place and its filters as they were.
fn step(window: &MainWindow, forward: bool) {
    let went = NAVIGATION.with_borrow_mut(|navigation| {
        let tab = navigation.shown_tab_mut()?;
        let left = here(tab);
        let to = if forward {
            tab.history.forward(left)
        } else {
            tab.history.back(left)
        }?;
        tab.section = to.section;
        Some((tab.drive.clone(), to))
    });
    let Some((drive, to)) = went else {
        return;
    };
    if to.filter != filters::written(&drive) {
        filters::set(window, &drive, &to.filter);
    }
    if let Some(place) = &to.explore {
        explore::restore(window, &drive, place);
    }
    show(window);
}

/// A scan of `drive` ended with a tree (`crate::scan`): its tab opens on Overview after a drive's whole scan, on
/// Explore after a folder's or a stopped walk (§ 6.11), and its history starts again, since it named the last scan's
/// entries. A scan read to its end says so in a notice.
pub fn scan_ended(window: &MainWindow, drive: &str, end: ScanEnd) {
    // A network path is read as a folder (§ 6.17).
    let folder = drive_row(window, drive).is_some_and(|row| crate::drives::opened_path(&row));
    let section = if end.stopped || folder {
        Section::Explore
    } else {
        Section::Overview
    };
    NAVIGATION.with_borrow_mut(|navigation| {
        let tab = navigation.tab_mut(drive);
        let reopened = tab.reopened.take().filter(|_| !end.stopped);
        tab.section = reopened.unwrap_or(section);
        tab.history = History::default();
    });
    show(window);
    if !end.stopped {
        crate::notices::show(window, done_notice(drive, end));
    }
}

/// `drive`'s tab just closed: the section to reopen it on, the one its reopened scan still waited for, else the one it
/// shows if it `had_scan`. Nothing waits for a scan any more: another tab of that name opens as any other.
pub(crate) fn closed(drive: &str, had_scan: bool) -> Option<Section> {
    NAVIGATION.with_borrow_mut(|navigation| {
        let tab = navigation.tabs.iter_mut().find(|tab| tab.drive == drive)?;
        tab.reopened
            .take()
            .or_else(|| had_scan.then_some(tab.section))
    })
}

/// `drive`'s scan failed: a reopened tab's section waits no more.
pub(crate) fn scan_failed(drive: &str) {
    NAVIGATION.with_borrow_mut(|navigation| {
        if let Some(tab) = navigation.tabs.iter_mut().find(|tab| tab.drive == drive) {
            tab.reopened = None;
        }
    });
}

/// `drive`'s tab reopened (Ctrl+Shift+T, § 6.2): once its next scan read to its end, it shows `section`, as when it
/// closed.
pub(crate) fn reopen_on(drive: &str, section: Section) {
    NAVIGATION.with_borrow_mut(|navigation| navigation.tab_mut(drive).reopened = Some(section));
}

/// «Analysis of C: complete · 3,789,066 files in 270,761 folders» (§ 6.11).
fn done_notice(drive: &str, end: ScanEnd) -> NoticeData {
    NoticeData {
        what: NoticeWhat::ScanDone,
        drive: drive.into(),
        count: i32::try_from(end.files).unwrap_or(i32::MAX),
        count_text: whole_count_text(end.files).into(),
        second_count: i32::try_from(end.folders).unwrap_or(i32::MAX),
        second_count_text: whole_count_text(end.folders).into(),
        ..NoticeData::default()
    }
}

/// The row of the drive whose scan the window shows; none on Start, before a scan or during a drive's first one.
pub fn shown_drive(window: &MainWindow) -> Option<Drive> {
    let shown = NAVIGATION.with_borrow(|navigation| navigation.shown.clone());
    if shown.is_empty() {
        return None;
    }
    drive_row(window, &shown)
}

/// `drive`'s row among the tabs.
pub(crate) fn drive_row(window: &MainWindow, drive: &str) -> Option<Drive> {
    window
        .global::<DrivesApi>()
        .get_tabs()
        .iter()
        .find(|row| row.name == drive)
}

/// The shown tab's section, whether Back and Forward can go, and its drive's summary; with no scan shown, nothing to go
/// back to. The counted sections count when shown (`counting::refresh_shown`).
fn show(window: &MainWindow) {
    let (drive, section, back, forward) = NAVIGATION.with_borrow(|navigation| {
        navigation.shown_tab().map_or_else(
            || (SharedString::new(), Section::Overview, false, false),
            |tab| {
                (
                    tab.drive.clone(),
                    tab.section,
                    !tab.history.back.is_empty(),
                    !tab.history.forward.is_empty(),
                )
            },
        )
    });
    let api = window.global::<NavApi>();
    api.set_section(section);
    api.set_can_back(back);
    api.set_can_forward(forward);
    let (used, free) = drive_row(window, &drive)
        .filter(|row| row.total > 0.0)
        .map_or_else(Default::default, |row| {
            (
                row.used_text,
                SharedString::from(size_text(f64::from((row.total - row.used).max(0.0)))),
            )
        });
    api.set_used_text(used);
    api.set_free_text(free);
    crate::counting::refresh_shown(window);
}

#[cfg(test)]
mod tests {
    use super::{HISTORY_STEPS, History};

    #[test]
    fn back_and_forward_walk_the_places_left() {
        let mut history = History::default();
        history.visit(1);
        history.visit(2);
        assert_eq!(history.back(3), Some(2), "Back from 3 is 2");
        assert_eq!(history.back(2), Some(1));
        assert_eq!(history.back(1), None, "nothing before the first place");
        assert_eq!(history.forward(1), Some(2), "Forward from 1 is 2");
        assert_eq!(history.forward(2), Some(3));
        assert_eq!(history.forward(3), None, "nothing after the last place");
    }

    #[test]
    fn a_new_place_drops_what_forward_held() {
        let mut history = History::default();
        history.visit(1);
        assert_eq!(history.back(2), Some(1));
        history.visit(1);
        assert_eq!(history.forward(4), None, "2 is gone");
        assert_eq!(history.back(4), Some(1));
    }

    /// § 6.11: 30 steps per tab, the oldest dropped first.
    #[test]
    fn back_keeps_the_last_30_places() {
        let mut history = History::default();
        let steps = u32::try_from(HISTORY_STEPS).expect("a small count");
        for place in 0..steps + 5 {
            history.visit(place);
        }
        let mut went = Vec::new();
        let mut here = steps + 5;
        while let Some(to) = history.back(here) {
            went.push(to);
            here = to;
        }
        assert_eq!(went.len(), HISTORY_STEPS);
        assert_eq!(went.last(), Some(&5), "the 5 oldest dropped");
    }
}
