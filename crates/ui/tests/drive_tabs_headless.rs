//! The DriveTabs off screen (`crates/ui/ui/components/drive-tabs.slint`), on the test window `KitDriveTabsHarness`: the
//! current tab takes `bg` and a 2 px `accent` mark under its content, `tab-pad-x` in from either side, which the
//! keyboard's ring, drawn inside the tab, ends above; the others the
//! bar's ground and no mark, a hovered one `state-hover`; a drive's usage bar turns `ink-faint` while its live updates
//! are paused, and stays while it is scanned again, not in its first scan; while the window is inactive the texts
//! are `ink-faint`; a click,
//! ← → Home End (going round) choose; the current tab's tooltip shows at once from the keyboard and Esc puts it away;
//! the bar is one Tab stop; Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PgDn / PgUp work from the window's content; Ctrl+W, Ctrl+F4,
//! the `x` and a middle click ask to close a folder or network tab and never a drive's or Start, nor with Shift;
//! Ctrl+Shift+T asks to reopen and Ctrl+T opens the «+» menu; a narrow bar shows the «⋯» menu and slides to keep the
//! current tab whole; a screen reader hears a tab list of named, selectable tabs described by their tooltips, and a
//! folder's `x` as a «Close …» button. A tab dragged past its neighbours' middles lands after them, those it passes
//! gliding out of its way (at once under reduced motion); a press that hardly moves is a click; Esc puts a dragged tab
//! back; Ctrl+W on a dragged tab closes it and ends the drag; Ctrl+Shift+PgDn / PgUp move the current tab, which a
//! screen reader hears at its new place. Under an open dialog the bar is inert to the pointer, the keys (Ctrl+W too)
//! and a screen reader's press on a tab or an `x`, its «+» and «⋯» said disabled, and it answers again once it closes.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{
    Drive, DriveKind, DriveScanState, KitDriveTabsHarness, TabPlace, TabSize, Theme,
};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{delegated_focus, named, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The harness's title bar: at y = `space-32`, `titlebar` (32) tall (§ 2.1).
const INSET: f32 = 32.0;
const BAR: f32 = 32.0;
/// A point in a tab under its rounded top corners (`radius-tab`, 4) and above its text.
const GROUND_DX: f32 = 6.0;
const GROUND_Y: f32 = INSET + 5.0;
/// Rows of a tab's texts: this far inside its top edge and above its mark.
const TEXT_INSET: f32 = 4.0;
/// A tab's middle line, where its usage bar is.
const MIDDLE_Y: f32 = INSET + BAR / 2.0;
/// The current tab's mark: `tab-indicator` (2) tall, in the tab's bottom rows; this is the upper one.
const MARK_Y: f32 = INSET + BAR - 2.0;
/// A tab's end: `tab-pad-x` (10), or `space-4` (4) before a closable tab's 16 px `x` (`dismiss-sm`).
const PAD_X: f32 = 10.0;
const CLOSE_PAD: f32 = 4.0;
const CLOSE: f32 = 16.0;
/// The usage bar is 24 wide (`space-24`).
const USAGE_W: f32 = 24.0;
/// The «+» and the «⋯» are small square buttons, `control-sm` (24), each `space-2` after what precedes it.
const BUTTON_ROOM: f32 = 24.0 + 2.0;
/// Between two tabs: `space-2`.
const GAP: f32 = 2.0;
/// A narrow bar: the tabs cannot all fit even at their narrowest.
const NARROW: f32 = 300.0;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "drive-tabs";

fn drive(name: &str, label: &str, state: DriveScanState, used: f32) -> Drive {
    Drive {
        kind: DriveKind::Fixed,
        name: name.into(),
        label: label.into(),
        file_system: "NTFS".into(),
        fast: true,
        used,
        total: 100.0,
        used_text: format!("{used} GB").into(),
        total_text: "100 GB".into(),
        state,
        ..Default::default()
    }
}

/// Start (0), C: (1), D: paused (2), E: scanning (3), a folder (4), a network path (5).
fn tabs() -> Vec<Drive> {
    vec![
        drive("C:", "Windows", DriveScanState::Scanned, 50.0),
        drive("D:", "Data", DriveScanState::LivePaused, 50.0),
        Drive {
            kind: DriveKind::Removable,
            progress: 0.42,
            progress_text: "42.0%".into(),
            ..drive("E:", "USB", DriveScanState::Scanning, 10.0)
        },
        Drive {
            kind: DriveKind::Folder,
            path: "D:\\Projects\\emu-dome".into(),
            closable: true,
            used_text: "12.3 GB".into(),
            total_text: "".into(),
            ..drive("emu-dome", "", DriveScanState::Scanned, 0.0)
        },
        Drive {
            kind: DriveKind::Network,
            path: "\\\\nas\\foto".into(),
            closable: true,
            ..drive("foto", "", DriveScanState::NotScanned, 0.0)
        },
    ]
}

/// The test window over `tabs()`, shown; a tab it says moved is moved in its tabs, as a screen does.
fn open() -> (Headless, KitDriveTabsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDriveTabsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    drives::install(&harness);
    harness.set_tabs(ModelRc::new(VecModel::from(tabs())));
    let weak = harness.as_weak();
    harness.on_moved(move |from, to| {
        if let Some(harness) = weak.upgrade() {
            let mut rows = drives::rows(&harness.get_tabs());
            drives::move_tab(&mut rows, from, to);
            harness.set_tabs(ModelRc::new(VecModel::from(rows)));
        }
    });
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The pixel of a tab's ground at column `x`.
fn ground(headless: &Headless, x: f32) -> [u8; 4] {
    headless.pixel(x as usize, GROUND_Y as usize)
}

fn at(headless: &Headless, x: f32, y: f32) -> [u8; 4] {
    headless.pixel(x as usize, y as usize)
}

/// Where the usage bar of a tab at `x`, `width` wide, starts.
fn bar_start(x: f32, width: f32) -> f32 {
    x + width - PAD_X - USAGE_W
}

/// A click on Start (0), which gives the bar the focus.
fn click_start(headless: &mut Headless) {
    headless.click(GROUND_DX, MIDDLE_Y);
    headless.settle();
}

/// The bar focused from the keyboard on D: (2): a click on Start, then → →.
fn arrow_to_d(headless: &mut Headless) {
    click_start(headless);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    headless.settle();
}

/// Each tab is named as This PC names it (Start: «Start»), the current one selected, its tooltip as its description; a
/// folder's `x` is a button «Close …».
#[test]
fn a_screen_reader_hears_a_tab_list_of_named_selectable_tabs() {
    let (_headless, harness) = open();
    // Slint's test API gives several handles for one element folded from its use and the component's root, and only
    // the first answers what it holds: a list that says a count is a real one, counted once.
    let lists: Vec<ElementHandle> = ElementQuery::from_root(&harness)
        .match_accessible_role(AccessibleRole::TabList)
        .find_all()
        .into_iter()
        .filter(|list| list.accessible_item_count().is_some())
        .collect();
    assert_eq!(lists.len(), 1, "exactly one tab list");
    assert_eq!(lists[0].accessible_item_count(), Some(6), "of six tabs");
    let tab = |label: &str| only(&harness, label, AccessibleRole::Tab);
    let c = tab("Windows (C:)");
    assert_eq!(c.accessible_item_selected(), Some(true), "C: is selected");
    assert!(
        c.accessible_description()
            .is_some_and(|said| said.contains("NTFS")),
        "its tooltip is its description"
    );
    assert_eq!(
        tab("Start").accessible_item_selected(),
        Some(false),
        "Start is not"
    );
    assert_eq!(
        named(&harness, "Close emu-dome", AccessibleRole::Button).len(),
        1,
        "the folder's `x` is a button «Close emu-dome»"
    );
}

#[test]
fn the_current_tab_takes_bg_and_the_others_keep_the_bars_ground() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    // C: is current; Start, before it, is not.
    assert_eq!(harness.get_current_index(), 1);
    let c_x = harness.get_current_x();
    assert!(c_x > 0.0, "Start comes first");
    assert_eq!(
        ground(&headless, c_x + GROUND_DX),
        rgba(theme.get_bg()),
        "the current tab joins the toolbar"
    );
    assert_eq!(
        ground(&headless, GROUND_DX),
        rgba(theme.get_frame()),
        "a tab at rest has no fill"
    );
}

#[test]
fn the_current_tabs_mark_is_2px_of_accent_tab_pad_x_in_from_either_side() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    let c_x = harness.get_current_x();
    let accent = rgba(theme.get_accent());
    let c_end = c_x + harness.get_current_width();
    for y in [MARK_Y, MARK_Y + 1.0] {
        assert_eq!(
            at(&headless, c_x + PAD_X, y),
            accent,
            "the mark starts at `tab-pad-x`"
        );
        assert_eq!(
            at(&headless, c_end - PAD_X - 1.0, y),
            accent,
            "the mark ends `tab-pad-x` before the edge"
        );
    }
    assert_eq!(
        at(&headless, c_x + PAD_X - 1.0, MARK_Y),
        rgba(theme.get_bg()),
        "inset by `tab-pad-x`"
    );
    assert_eq!(
        at(&headless, c_end - PAD_X, MARK_Y),
        rgba(theme.get_bg()),
        "inset at the end too"
    );
    assert_eq!(
        at(&headless, c_x + PAD_X, MARK_Y - 1.0),
        rgba(theme.get_bg()),
        "2 px tall"
    );
    assert_eq!(
        at(&headless, PAD_X, MARK_Y),
        rgba(theme.get_frame()),
        "no mark under a tab that is not current"
    );
}

/// A folder tab closes: its `x` sits `space-4` from the edge, and its mark still ends `tab-pad-x` before it, under the
/// `x`, as far in as it starts.
#[test]
fn a_closable_tabs_mark_ends_tab_pad_x_before_the_edge() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let accent = rgba(theme.get_accent());
    harness.set_current_index(4);
    headless.settle();
    // Past the fill's fade to `bg`.
    headless.wait(PAST_FAST);
    let folder_end = harness.get_current_x() + harness.get_current_width();
    assert_eq!(
        at(&headless, folder_end - PAD_X - 1.0, MARK_Y),
        accent,
        "a closable tab's mark ends at `tab-pad-x` too"
    );
    assert_eq!(
        at(&headless, folder_end - PAD_X, MARK_Y),
        rgba(theme.get_bg()),
        "not on to the `x`'s end"
    );
}

/// Only the current tab has a mark. On `frame` the veil is within a step of the old `control-pressed`, so this check
/// cannot tell them apart; the shared veil is proved by the tests whose grounds can (`bars`, `action_progress`,
/// `view_switch`, `choice`).
#[test]
fn a_hovered_tab_takes_state_hover_and_no_mark() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    headless.hover(GROUND_DX, MIDDLE_Y);
    headless.wait(PAST_FAST);
    let hovered = over(rgba(theme.get_state_hover()), rgba(theme.get_frame()));
    for (got, what) in [
        (ground(&headless, GROUND_DX), "hover"),
        (at(&headless, PAD_X, MARK_Y), "no mark on hover"),
    ] {
        assert!(near(got, hovered), "{what}: {got:?} against {hovered:?}");
    }
}

#[test]
fn a_usage_bar_is_bar_fill_and_faint_while_live_updates_are_paused() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    // C:'s bar: its first half `bar-fill`; D:'s, paused, `ink-faint`.
    let c_bar = bar_start(harness.get_current_x(), harness.get_current_width());
    assert_eq!(
        headless.pixel((c_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_bar_fill())
    );
    arrow_to_d(&mut headless);
    let d_bar = bar_start(harness.get_current_x(), harness.get_current_width());
    assert_eq!(
        headless.pixel((d_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_ink_faint()),
        "live updates paused: the bar is faint"
    );
}

/// The current tab's icon, name and label: from its padding to its usage bar, above its mark.
fn current_content(headless: &Headless, harness: &KitDriveTabsHarness) -> Vec<[u8; 4]> {
    let (x, width) = (harness.get_current_x(), harness.get_current_width());
    headless.pixels_in(
        (x + PAD_X) as usize..bar_start(x, width) as usize,
        (INSET + TEXT_INSET) as usize..(INSET + BAR - TEXT_INSET) as usize,
    )
}

/// § 2.1, as Windows 11 dims an inactive window's caption: the current tab's name and icon, `ink` while the window is
/// active, turn `ink-faint` once another window takes over, with nothing else moved. Anti-aliasing only blends the ink
/// toward the tab's fill, so a faint text never reaches `ink`.
#[test]
fn an_inactive_window_draws_the_tabs_texts_in_ink_faint() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let (ink, faint) = (rgba(theme.get_ink()), rgba(theme.get_ink_faint()));
    let (x, width) = (harness.get_current_x(), harness.get_current_width());
    assert!(
        current_content(&headless, &harness)
            .iter()
            .any(|&pixel| near(pixel, ink)),
        "active: the current tab's name is `ink`"
    );
    harness.set_window_active(false);
    headless.settle();
    let dimmed = current_content(&headless, &harness);
    assert!(
        !dimmed.iter().any(|&pixel| near(pixel, ink)),
        "inactive: no pixel of the tab in `ink`"
    );
    assert!(
        dimmed.iter().any(|&pixel| near(pixel, faint)),
        "inactive: its texts are `ink-faint`"
    );
    assert_eq!(
        (harness.get_current_x(), harness.get_current_width()),
        (x, width),
        "only the ink changes"
    );
}

/// E: is in its first scan.
#[test]
fn a_drive_in_its_first_scan_has_no_usage_bar() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    harness.set_current_index(3);
    headless.settle();
    let filled = (harness.get_current_x() as usize
        ..(harness.get_current_x() + harness.get_current_width()) as usize)
        .filter(|&x| headless.pixel(x, MIDDLE_Y as usize) == rgba(theme.get_bar_fill()))
        .count();
    assert_eq!(filled, 0, "no bar during a first scan");
}

/// Scanned before, the bar stays while the drive is scanned again.
#[test]
fn a_drive_scanned_again_keeps_its_usage_bar() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    harness.set_current_index(3);
    headless.settle();
    let model = harness.get_tabs();
    let e = model.row_data(2).expect("E:'s tab");
    model.set_row_data(
        2,
        Drive {
            has_scan: true,
            used: 50.0,
            ..e
        },
    );
    headless.settle();
    let e_bar = bar_start(harness.get_current_x(), harness.get_current_width());
    assert_eq!(
        headless.pixel((e_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_bar_fill()),
        "scanned again, its bar stays"
    );
}

#[test]
fn a_click_chooses_a_tab_and_gives_the_bar_the_focus() {
    let (mut headless, harness) = open();
    click_start(&mut headless);
    assert_eq!(harness.get_current_index(), 0);
    assert_eq!(harness.get_said(), "selected 0");
    assert!(harness.get_tabs_focused());
}

#[test]
fn start_never_closes() {
    let (mut headless, harness) = open();
    click_start(&mut headless);
    headless.press_text_with(Key::Control, "w");
    headless.middle_click(GROUND_DX, MIDDLE_Y);
    assert_eq!(harness.get_said(), "selected 0", "Start never closes");
}

#[test]
fn the_arrows_home_and_end_choose_going_round() {
    let (mut headless, harness) = open();
    click_start(&mut headless);
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_current_index(),
        5,
        "← from the first goes round to the last"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_current_index(),
        0,
        "→ from the last goes round to Start"
    );
    headless.press_key(Key::End);
    assert_eq!(harness.get_current_index(), 5);
    headless.press_key(Key::Home);
    assert_eq!(harness.get_current_index(), 0);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    assert_eq!(harness.get_current_index(), 2);
}

/// Inside the tab: its bottom edge is above the toolbar under the bar, which would cover a ring drawn outside, and
/// right above the current tab's mark.
#[test]
fn the_keyboards_ring_is_drawn_inside_the_tab() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    arrow_to_d(&mut headless);
    let focus = rgba(theme.get_focus());
    let ring_bottom = (MARK_Y - 1.0) as usize;
    let tab = harness.get_current_x() as usize
        ..(harness.get_current_x() + harness.get_current_width()) as usize;
    assert!(
        tab.clone()
            .filter(|&x| headless.pixel(x, ring_bottom) == focus)
            .count()
            > tab.len() / 2,
        "the focus ring's bottom edge shows"
    );
}

/// The bar with the focus still says which drive is current: the ring ends above the mark.
#[test]
fn the_focused_current_tab_keeps_its_mark_under_the_ring() {
    let (mut headless, harness) = open();
    arrow_to_d(&mut headless);
    let middle = harness.get_current_x() + harness.get_current_width() / 2.0;
    assert_eq!(
        headless.pixel(middle as usize, MARK_Y as usize),
        rgba(harness.global::<Theme>().get_accent()),
        "the mark's middle is `accent`"
    );
}

#[test]
fn from_the_keyboard_the_current_tab_says_its_tooltip_at_once_and_esc_puts_it_away() {
    let (mut headless, harness) = open();
    arrow_to_d(&mut headless);
    assert_eq!(
        harness.get_tooltip_index(),
        2,
        "the tooltip shows on keyboard focus"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_tooltip_index(), -1, "Esc puts it away");
}

/// One Tab stop: Tab leaves the tabs for the «+», whose ↓ opens its menu.
#[test]
fn one_tab_leaves_the_tabs_for_the_plus() {
    let (mut headless, harness) = open();
    arrow_to_d(&mut headless);
    // The tooltip the keyboard brought, put away.
    headless.press_key(Key::Escape);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.press_key(Key::DownArrow);
    headless.wait(PAST_BASE);
    assert!(
        harness.get_picker_open(),
        "one Tab leaves the tabs for the «+»"
    );
}

#[test]
fn ctrl_tab_and_ctrl_page_keys_change_tab_from_the_content() {
    let (mut headless, harness) = open();
    arrow_to_d(&mut headless);
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::Tab);
    assert_eq!(harness.get_current_index(), 3, "Ctrl+Tab: the next tab");
    headless.chord(&[Key::Control, Key::Shift], &SharedString::from(Key::Tab));
    assert_eq!(
        harness.get_current_index(),
        2,
        "Ctrl+Shift+Tab: the previous one"
    );
    headless.press_key_with(Key::Control, Key::PageDown);
    headless.press_key_with(Key::Control, Key::PageDown);
    assert_eq!(harness.get_current_index(), 4, "Ctrl+PgDn");
    headless.press_key_with(Key::Control, Key::PageUp);
    assert_eq!(harness.get_current_index(), 3, "Ctrl+PgUp");
}

/// On a drive's tab Ctrl+W asks nothing; on a folder's or a network path's it asks to close it, as Ctrl+F4 does.
#[test]
fn ctrl_w_and_ctrl_f4_ask_to_close_a_folder_or_network_tab() {
    let (mut headless, harness) = open();
    // From the content, on D: (2): Ctrl+Tab goes to E: (3), a drive's tab.
    arrow_to_d(&mut headless);
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::Tab);
    headless.press_text_with(Key::Control, "w");
    assert_eq!(
        harness.get_said(),
        "selected 3",
        "a drive's tab never closes"
    );
    headless.press_key_with(Key::Control, Key::Tab);
    headless.press_text_with(Key::Control, "w");
    assert_eq!(harness.get_said(), "close 4");
    headless.press_key_with(Key::Control, Key::Tab);
    headless.press_key_with(Key::Control, Key::F4);
    assert_eq!(harness.get_said(), "close 5", "Ctrl+F4 closes too");
}

/// With Shift, Ctrl+W and Ctrl+F4 ask nothing even on a folder's tab: Ctrl+Shift+W closes the window in Edge and
/// Windows Terminal, not a tab.
#[test]
fn ctrl_shift_w_and_ctrl_shift_f4_ask_no_close() {
    let (mut headless, harness) = open();
    // From the content, on D: (2): Ctrl+Tab twice goes to the folder's tab (4).
    arrow_to_d(&mut headless);
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::Tab);
    headless.press_key_with(Key::Control, Key::Tab);
    headless.chord(&[Key::Control, Key::Shift], "W");
    headless.chord(&[Key::Control, Key::Shift], &SharedString::from(Key::F4));
    assert_eq!(
        harness.get_said(),
        "selected 4",
        "Shift turns Ctrl+W and Ctrl+F4 into no close"
    );
}

#[test]
fn ctrl_shift_t_asks_to_reopen_and_ctrl_t_opens_the_plus_menu() {
    let (mut headless, harness) = open();
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Shift], "T");
    assert_eq!(harness.get_said(), "reopen");
    headless.press_text_with(Key::Control, "t");
    headless.wait(PAST_BASE);
    assert!(harness.get_picker_open(), "Ctrl+T opens the «+» menu");
    headless.press_key(Key::Escape);
    headless.wait(PAST_BASE);
    assert!(!harness.get_picker_open());
}

#[test]
fn a_tabs_x_asks_to_close_it() {
    let (mut headless, harness) = open();
    // The network path's tab.
    harness.set_current_index(5);
    headless.settle();
    let close_x = harness.get_current_x() + harness.get_current_width() - CLOSE_PAD - CLOSE / 2.0;
    headless.click(close_x, MIDDLE_Y);
    assert_eq!(
        harness.get_said(),
        "close 5",
        "the `x` asks to close its tab"
    );
}

#[test]
fn a_middle_click_closes_a_folders_tab() {
    let (mut headless, harness) = open();
    harness.set_current_index(4);
    headless.settle();
    headless.middle_click(harness.get_current_x() + PAD_X + 4.0, MIDDLE_Y);
    assert_eq!(harness.get_said(), "close 4", "a middle click closes a tab");
}

#[test]
fn a_middle_click_on_a_drives_tab_asks_nothing() {
    let (mut headless, harness) = open();
    let c_x = harness.get_current_x();
    // On the folder's tab, so that the click on C: says it was chosen.
    harness.set_current_index(4);
    headless.settle();
    headless.click(c_x + PAD_X, MIDDLE_Y);
    headless.middle_click(c_x + PAD_X, MIDDLE_Y);
    assert_eq!(
        harness.get_said(),
        "selected 1",
        "a drive's tab does not close"
    );
}

#[test]
fn short_of_room_the_widest_tab_gives_its_label_first() {
    let (mut headless, harness) = open();
    // Short of room by less than the labels: the labels give way whole, the widest tab's first.
    let sizes: Vec<TabSize> = harness.get_sizes().iter().collect();
    let full: f32 =
        sizes.iter().map(|size| size.full).sum::<f32>() + GAP * (sizes.len() - 1) as f32;
    let bare: f32 =
        sizes.iter().map(|size| size.bare).sum::<f32>() + GAP * (sizes.len() - 1) as f32;
    assert!(bare < full, "the drives' labels take room");
    // Room for every tab but the widest one's label: C:, «Windows» (labels are Windows' own).
    let widest = (1..sizes.len())
        .filter(|&at| sizes[at].full > sizes[at].bare)
        .max_by(|&a, &b| sizes[a].full.total_cmp(&sizes[b].full))
        .expect("a tab with a label");
    harness.set_bar_width(full - (sizes[widest].full - sizes[widest].bare) + BUTTON_ROOM);
    headless.settle();
    let places: Vec<TabPlace> = harness.get_fit().places.iter().collect();
    for (at, (place, size)) in places.iter().zip(&sizes).enumerate() {
        assert!(place.shown, "every tab still shows");
        if place.labelled {
            assert_eq!(place.width, size.full, "tab {at}: a label shows whole");
        } else {
            assert!(
                place.width <= size.bare,
                "tab {at}: or its tab is as wide as without it"
            );
        }
    }
    assert!(
        !places[widest].labelled,
        "the widest tab gives its label first"
    );
    assert!(
        (1..sizes.len())
            .filter(|&at| at != widest && sizes[at].full > sizes[at].bare)
            .all(|at| places[at].labelled),
        "the others keep theirs"
    );
}

/// The tabs that do not fit leave the bar whole for the «⋯», the current one always shown.
#[test]
fn a_narrow_bar_shows_the_overflow_menu_and_keeps_the_current_tab_whole() {
    let (mut headless, harness) = open();
    harness.set_bar_width(NARROW);
    headless.settle();
    assert!(
        harness.get_overflowing(),
        "the tabs do not fit: the «⋯» menu shows"
    );
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::PageUp);
    headless.press_key_with(Key::Control, Key::PageUp);
    headless.settle();
    assert_eq!(harness.get_current_index(), 5);
    let strip = harness.get_tabs_width() - 2.0 * BUTTON_ROOM;
    assert!(harness.get_tabs_width() <= NARROW);
    let fit = harness.get_fit();
    let places: Vec<TabPlace> = fit.places.iter().collect();
    assert!(places[5].shown, "the current tab shows");
    assert!(
        places.iter().any(|place| !place.shown),
        "some tabs left the bar"
    );
    assert!(
        fit.end <= strip + 0.5,
        "the tabs end before the «⋯» and the «+»"
    );
    let sizes: Vec<TabSize> = harness.get_sizes().iter().collect();
    let mut next_x = 0.0;
    for (at, place) in places.iter().enumerate().filter(|(_, place)| place.shown) {
        assert_eq!(
            place.x, next_x,
            "each shown tab whole, right after the one before"
        );
        assert!(
            place.width >= sizes[at].least - 0.01,
            "tab {at}: never under its narrowest"
        );
        next_x = place.x + place.width + GAP;
    }
    // No sliver of a tab at the bar's start: Start is whole there.
    assert!(places[0].shown && places[0].x == 0.0);
    headless.save_shot(SHOTS, "narrow");
}

/// The order of the tabs after Start, by name.
const ORDER: [&str; 5] = ["C:", "D:", "E:", "emu-dome", "foto"];

fn names(harness: &KitDriveTabsHarness) -> Vec<String> {
    harness
        .get_tabs()
        .iter()
        .map(|tab| tab.name.to_string())
        .collect()
}

/// The middle of the tab at `index` (a place in the bar), in the window: the bar starts at its left edge.
fn middle(harness: &KitDriveTabsHarness, index: usize) -> f32 {
    let place = harness
        .get_fit()
        .places
        .row_data(index)
        .expect("a tab there");
    place.x + place.width / 2.0
}

/// Pointer moves in a drag, a frame after each.
const DRAG_STEPS: u32 = 12;
/// Past a tab's middle by this much: the dragged tab's middle has crossed it.
const PAST: f32 = 10.0;
/// Under `drag-start` (4): a press that moves this little is a click.
const JITTER: f32 = 2.0;
/// Inside `Motion.fast` (90 ms), the others' glide: two frames this far apart differ while it runs.
const GLIDE_STEP: Duration = Duration::from_millis(20);

/// Dragging C: past the middles of D: and E: lands it after them, still the current tab.
#[test]
fn a_tab_dragged_past_its_neighbours_lands_after_them() {
    let (mut headless, harness) = open();
    assert_eq!(names(&harness), ORDER);
    let from = middle(&harness, 1);
    let to = middle(&harness, 3) + PAST;
    headless.drag((from, MIDDLE_Y), (to, MIDDLE_Y), DRAG_STEPS);
    headless.settle();
    assert_eq!(names(&harness), ["D:", "E:", "C:", "emu-dome", "foto"]);
    assert_eq!(harness.get_said(), "moved 1 3");
    assert_eq!(harness.get_current_index(), 3, "it stays the current tab");
}

/// A press that moves less than `drag-start` is a click: it chooses, and nothing moves.
#[test]
fn a_press_that_hardly_moves_chooses_and_moves_nothing() {
    let (mut headless, harness) = open();
    let at = middle(&harness, 2);
    headless.drag((at, MIDDLE_Y), (at + JITTER, MIDDLE_Y), DRAG_STEPS);
    headless.settle();
    assert_eq!(names(&harness), ORDER);
    assert_eq!(harness.get_said(), "selected 2");
    assert_eq!(harness.get_current_index(), 2);
}

/// Esc in the middle of a drag puts the tab back: its release moves nothing and chooses nothing.
#[test]
fn esc_puts_a_dragged_tab_back() {
    let (mut headless, harness) = open();
    let before = strip_at_rest(&mut headless, &harness);
    let from = middle(&harness, 1);
    let to = middle(&harness, 3) + PAST;
    headless.press(from, MIDDLE_Y);
    headless.frame();
    headless.sweep((from, MIDDLE_Y), (to, MIDDLE_Y), DRAG_STEPS);
    headless.press_key(Key::Escape);
    headless.frame();
    headless.release(to, MIDDLE_Y);
    headless.settle();
    assert_eq!(names(&harness), ORDER, "nothing moved");
    assert_eq!(harness.get_said(), "", "nothing was said");
    assert_eq!(harness.get_current_index(), 1);
    assert_eq!(
        strip_at_rest(&mut headless, &harness),
        before,
        "every tab is back in its place"
    );
}

/// The test window whose tab asked to close goes, as a screen removes it.
fn open_closing() -> (Headless, KitDriveTabsHarness) {
    let (headless, harness) = open();
    let weak = harness.as_weak();
    harness.on_closed(move |index| {
        if let Some(harness) = weak.upgrade() {
            let mut rows = drives::rows(&harness.get_tabs());
            if let Some((_, current)) =
                drives::close_tab(&mut rows, harness.get_current_index(), index)
            {
                harness.set_tabs(ModelRc::new(VecModel::from(rows)));
                harness.set_current_index(current);
            }
        }
    });
    (headless, harness)
}

/// The tab at `from` dragged left past the middle of the one at `past`, closed by Ctrl+W, then let go.
fn close_mid_drag(
    headless: &mut Headless,
    harness: &KitDriveTabsHarness,
    from: usize,
    past: usize,
) {
    let start = middle(harness, from);
    let to = middle(harness, past) - PAST;
    headless.press(start, MIDDLE_Y);
    headless.frame();
    headless.sweep((start, MIDDLE_Y), (to, MIDDLE_Y), DRAG_STEPS);
    headless.press_text_with(Key::Control, "w");
    headless.frame();
    headless.release(to, MIDDLE_Y);
    headless.settle();
}

/// #341: Ctrl+W on the tab being dragged closes it and ends the drag: its release moves no other tab into the place
/// it left, and the next drag moves the tab it presses.
#[test]
fn ctrl_w_mid_drag_closes_the_tab_and_ends_the_drag() {
    let (mut headless, harness) = open_closing();
    // The folder's tab (4) dragged left past D:'s middle, then closed before it is let go.
    close_mid_drag(&mut headless, &harness, 4, 2);
    assert_eq!(names(&harness), ["C:", "D:", "E:", "foto"], "nothing moved");
    assert_eq!(harness.get_said(), "close 4", "nothing else was said");

    let from = middle(&harness, 2);
    let to = middle(&harness, 3) + PAST;
    headless.drag((from, MIDDLE_Y), (to, MIDDLE_Y), DRAG_STEPS);
    headless.settle();
    assert_eq!(names(&harness), ["C:", "E:", "D:", "foto"], "D: dragged");
    assert_eq!(harness.get_said(), "moved 2 3");
    assert_eq!(harness.get_current_index(), 3);
}

/// #341: the last tab closed mid-drag (its press never sees its release): the next click chooses, as any click.
#[test]
fn after_the_last_tab_closed_mid_drag_a_click_chooses() {
    let (mut headless, harness) = open_closing();
    close_mid_drag(&mut headless, &harness, 5, 3);
    assert_eq!(names(&harness), ["C:", "D:", "E:", "emu-dome"]);
    headless.click(middle(&harness, 1), MIDDLE_Y);
    headless.settle();
    assert_eq!(harness.get_said(), "selected 1");
    assert_eq!(harness.get_current_index(), 1);
}

/// The tabs' middle line, the pointer away from the bar and every glide and fade over.
fn strip_at_rest(headless: &mut Headless, harness: &KitDriveTabsHarness) -> Vec<[u8; 4]> {
    headless.hover(GROUND_DX, HEIGHT as f32 - 1.0);
    headless.wait(PAST_FAST);
    strip(headless, harness)
}

/// The tabs' middle line across the window, but E:'s tab (place 3): its progress ring turns with the clock.
fn strip(headless: &Headless, harness: &KitDriveTabsHarness) -> Vec<[u8; 4]> {
    let e = harness.get_fit().places.row_data(3).expect("E:'s tab");
    let turning = e.x as usize..=(e.x + e.width) as usize;
    (0..WIDTH as usize)
        .filter(|x| !turning.contains(x))
        .map(|x| headless.pixel(x, MIDDLE_Y as usize))
        .collect()
}

/// Ctrl+Shift+PgDn and Ctrl+Shift+PgUp move the current tab one place, from the window's content or the bar; a screen
/// reader hears it at its new place.
#[test]
fn ctrl_shift_page_keys_move_the_current_tab() {
    let (mut headless, harness) = open();
    harness.invoke_focus_content();
    headless.chord(
        &[Key::Control, Key::Shift],
        &SharedString::from(Key::PageDown),
    );
    headless.settle();
    assert_eq!(names(&harness), ["D:", "C:", "E:", "emu-dome", "foto"]);
    assert_eq!(harness.get_said(), "moved 1 2");
    assert_eq!(harness.get_current_index(), 2, "it stays the current tab");
    let c: Vec<ElementHandle> = named(&harness, "Windows (C:)", AccessibleRole::Tab);
    assert_eq!(c.len(), 1, "one tab «Windows (C:)»");
    assert_eq!(
        c[0].accessible_item_index(),
        Some(2),
        "heard at its new place"
    );

    headless.click(middle(&harness, 2), MIDDLE_Y);
    headless.chord(
        &[Key::Control, Key::Shift],
        &SharedString::from(Key::PageUp),
    );
    headless.settle();
    assert_eq!(names(&harness), ORDER, "from the bar too");
    assert_eq!(harness.get_current_index(), 1);
    headless.chord(
        &[Key::Control, Key::Shift],
        &SharedString::from(Key::PageUp),
    );
    headless.settle();
    assert_eq!(names(&harness), ORDER, "never before Start");
}

/// The strip's pixels after the dragged tab's middle crosses D:'s, twice `GLIDE_STEP` apart: D: glides out of its way.
fn strip_while_gliding(reduced: bool) -> (Vec<[u8; 4]>, Vec<[u8; 4]>) {
    let (mut headless, harness) = open();
    harness.set_reduced(reduced);
    headless.settle();
    let from = middle(&harness, 1);
    let short = middle(&harness, 2) - PAST;
    headless.press(from, MIDDLE_Y);
    headless.frame();
    headless.sweep((from, MIDDLE_Y), (short, MIDDLE_Y), DRAG_STEPS);
    headless.hover(short + 2.0 * PAST, MIDDLE_Y);
    headless.advance(GLIDE_STEP);
    headless.frame();
    let first = strip(&headless, &harness);
    headless.advance(GLIDE_STEP);
    headless.frame();
    let second = strip(&headless, &harness);
    headless.release(short + 2.0 * PAST, MIDDLE_Y);
    (first, second)
}

/// Mid-drag the tab passed glides to its new place: two frames differ.
#[test]
fn the_tab_passed_glides_out_of_the_way() {
    let (first, second) = strip_while_gliding(false);
    assert_ne!(first, second, "D: is on its way");
}

/// Under reduced motion it is there at once: two frames are the same.
#[test]
fn under_reduced_motion_the_tab_passed_moves_at_once() {
    let (first, second) = strip_while_gliding(true);
    assert_eq!(first, second, "D: is already in its place");
}

/// The test window with its dialog open under the bar.
fn under_a_dialog() -> (Headless, KitDriveTabsHarness) {
    let (mut headless, harness) = open();
    harness.set_dialog_open(true);
    headless.settle();
    (headless, harness)
}

/// Under a dialog the pointer reaches no tab and no «+»: a click on Start chooses nothing, one on the «+» opens no menu.
#[test]
fn under_a_dialog_the_pointer_reaches_no_tab_and_no_plus() {
    let (mut headless, harness) = under_a_dialog();
    click_start(&mut headless);
    let plus_x = harness.get_fit().end + GAP + BUTTON_ROOM / 2.0;
    headless.click(plus_x, MIDDLE_Y);
    headless.wait(PAST_BASE);
    assert_eq!(harness.get_current_index(), 1, "C: stays the current tab");
    assert_eq!(harness.get_said(), "", "the bar said nothing");
    assert!(!harness.get_picker_open(), "the «+» menu stays closed");
}

/// Under a dialog the window's tab keys do nothing, even from a content that kept the focus behind it: Ctrl+Shift+T
/// asks to reopen nothing, Ctrl+Tab chooses nothing.
#[test]
fn under_a_dialog_the_tab_keys_do_nothing() {
    let (mut headless, harness) = under_a_dialog();
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Shift], "T");
    headless.press_key_with(Key::Control, Key::Tab);
    assert_eq!(harness.get_said(), "", "no reopen, no choice");
    assert_eq!(harness.get_current_index(), 1);
}

/// Under a dialog a screen reader's press on Start chooses nothing, and one on the folder's `x` asks no close.
#[test]
fn under_a_dialog_a_screen_readers_press_on_a_tab_or_an_x_does_nothing() {
    let (mut headless, harness) = under_a_dialog();
    only(&harness, "Start", AccessibleRole::Tab).invoke_accessible_default_action();
    headless.settle();
    only(&harness, "Close emu-dome", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_said(), "", "no choice, no close");
    assert_eq!(harness.get_current_index(), 1);
}

/// Under a dialog Ctrl+W asks no close, even on a folder's tab and from a content that kept the focus behind it.
#[test]
fn under_a_dialog_ctrl_w_asks_no_close() {
    let (mut headless, harness) = open();
    harness.set_current_index(4);
    harness.set_dialog_open(true);
    headless.settle();
    let said = harness.get_said();
    harness.invoke_focus_content();
    headless.press_text_with(Key::Control, "w");
    assert_eq!(harness.get_said(), said, "no close asked");
}

/// Under a dialog the «+» and the «⋯» are said disabled to a screen reader, as the pointer and the keys find them.
#[test]
fn under_a_dialog_the_plus_and_the_more_button_are_said_disabled() {
    let (mut headless, harness) = open();
    harness.set_bar_width(NARROW);
    harness.set_dialog_open(true);
    headless.settle();
    let enabled = |label: &str| only(&harness, label, AccessibleRole::Button).accessible_enabled();
    assert_eq!(
        (enabled("Open a drive or folder"), enabled("All tabs")),
        (Some(false), Some(false)),
        "the «+» and the «⋯» are inert under a dialog"
    );
}

/// Once the dialog closes the bar answers again.
#[test]
fn after_the_dialog_closes_a_click_chooses_again() {
    let (mut headless, harness) = under_a_dialog();
    harness.set_dialog_open(false);
    headless.wait(PAST_BASE);
    click_start(&mut headless);
    assert_eq!(harness.get_current_index(), 0);
}

/// A screen reader follows the keys: a click puts it on Start, not the tab list, and → on C: (Narrator says each tab
/// as the arrows reach it).
#[test]
fn a_screen_reader_follows_the_keys_from_tab_to_tab() {
    let (mut headless, harness) = open();
    click_start(&mut headless);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Start"),
        "on the current tab, not the list"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Windows (C:)"),
        "→ takes it to the next tab"
    );
}
