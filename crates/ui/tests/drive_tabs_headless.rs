//! The DriveTabs off screen (`crates/ui/ui/components/drive-tabs.slint`), on the test window `KitDriveTabsHarness`: the
//! current tab takes `bg` and a 2 px `accent` mark under its content, `tab-pad-x` in from either side, the others the
//! bar's ground and no mark, a hovered one `state-hover`; a drive's usage bar turns `ink-faint` while its live updates
//! are paused, and stays while it is scanned again, not in its first scan; a click,
//! ← → Home End (going round) choose; the current tab's tooltip shows at once from the keyboard and Esc puts it away;
//! the bar is one Tab stop; Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PgDn / PgUp work from the window's content; Ctrl+W, Ctrl+F4,
//! the `x` and a middle click ask to close a folder or network tab and never a drive's or Start; Ctrl+Shift+T asks to
//! reopen and Ctrl+T opens the «+» menu; a narrow bar shows the «⋯» menu and slides to keep the current tab whole; a
//! screen reader hears a tab list of named, selectable tabs described by their tooltips, and a folder's `x` as a
//! «Close …» button.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{
    Drive, DriveKind, DriveScanState, KitDriveTabsHarness, TabPlace, TabSize, Theme,
};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The harness's title bar: at y = `space-32`, `titlebar` (32) tall (§ 2.1).
const INSET: f32 = 32.0;
const BAR: f32 = 32.0;
/// A point in a tab under its rounded top corners (`radius-button`, 4) and above its text.
const GROUND_DX: f32 = 6.0;
const GROUND_Y: f32 = INSET + 5.0;
/// A tab's middle line, where its usage bar is.
const MIDDLE_Y: f32 = INSET + BAR / 2.0;
/// The current tab's mark: `tab-indicator` (2) tall, in the tab's bottom rows; this is the upper one.
const MARK_Y: f32 = INSET + BAR - 2.0;
/// How far a translucent fill's pixel may be from its computed blend, per channel (the renderer rounds).
const BLEND_TOLERANCE: u8 = 2;
/// A tab's end: `tab-pad-x` (10), or `space-4` (4) before a closable tab's 16 px `x` (`chip-remove`).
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
/// Past `Motion.fast` (90 ms), the hover's fade.
const AFTER_FADE: Duration = Duration::from_millis(150);
/// Past a menu's rise.
const OPENED: Duration = Duration::from_millis(300);

/// `DISKDOME_KIT_SHOTS=<folder>` saves the bar, for a look.
fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = std::path::PathBuf::from(folder).join(format!("drive-tabs-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
}

/// A translucent `colour` laid over an opaque `ground`, as the renderer blends it.
fn over(colour: slint::Color, ground: slint::Color) -> [u8; 4] {
    let alpha = u32::from(colour.alpha());
    let mix = |top: u8, under: u8| {
        u8::try_from((u32::from(top) * alpha + u32::from(under) * (255 - alpha)) / 255)
            .unwrap_or(u8::MAX)
    };
    [
        mix(colour.red(), ground.red()),
        mix(colour.green(), ground.green()),
        mix(colour.blue(), ground.blue()),
        255,
    ]
}

/// Whether two pixels are the same colour, give or take the renderer's rounding of a blend.
fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter()
        .zip(want.iter())
        .all(|(got, want)| got.abs_diff(*want) <= BLEND_TOLERANCE)
}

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

/// One test: the headless platform is installed once per thread.
#[test]
fn drive_tabs_choose_close_and_overflow() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDriveTabsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    drives::install(&harness);
    harness.set_tabs(ModelRc::new(VecModel::from(tabs())));
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let theme = harness.global::<Theme>();
    let ground = |headless: &Headless, x: f32| headless.pixel(x as usize, GROUND_Y as usize);

    // What a screen reader hears: a tab list of six tabs, each named as This PC names it (Start: «Start»), the current
    // one selected, its tooltip as its description; a folder's `x` a button «Close …».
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
    let tab = |label: &str| -> ElementHandle {
        let found: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(&harness, label)
            .filter(|element| element.accessible_role() == Some(AccessibleRole::Tab))
            .collect();
        assert_eq!(found.len(), 1, "one tab «{label}»");
        found[0].clone()
    };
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
        ElementHandle::find_by_accessible_label(&harness, "Close emu-dome")
            .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
            .count(),
        1,
        "the folder's `x` is a button «Close emu-dome»"
    );

    // C: is current: it takes `bg`; Start, before it, keeps the bar's ground.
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

    // The current tab's mark: 2 px of `accent` in its bottom rows, `tab-pad-x` in from either side.
    let accent = rgba(theme.get_accent());
    let c_end = c_x + harness.get_current_width();
    let at = |headless: &Headless, x: f32, y: f32| headless.pixel(x as usize, y as usize);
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

    // A folder tab closes: its `x` sits `space-4` from the edge, and its mark still ends `tab-pad-x` before it, under
    // the `x`, as far in as it starts.
    harness.set_current_index(4);
    settle(&mut headless);
    // Past the fill's fade to `bg`.
    headless.wait(AFTER_FADE);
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
    harness.set_current_index(1);
    settle(&mut headless);

    // A hovered tab takes `state-hover` over the bar's ground, and no mark: only the current tab has one. On `frame`
    // the veil is within a step of the old `control-pressed`, so this check cannot tell them apart; the shared veil is
    // proved by the tests whose grounds can (`bars`, `action_progress`, `view_switch`, `choice`).
    headless.hover(GROUND_DX, MIDDLE_Y);
    headless.wait(AFTER_FADE);
    let hovered = over(theme.get_state_hover(), theme.get_frame());
    for (got, what) in [
        (ground(&headless, GROUND_DX), "hover"),
        (at(&headless, PAD_X, MARK_Y), "no mark on hover"),
    ] {
        assert!(near(got, hovered), "{what}: {got:?} against {hovered:?}");
    }

    // C:'s bar: its first half `bar-fill`; D:'s, paused, `ink-faint`.
    let bar_start = |x: f32, width: f32| x + width - PAD_X - USAGE_W;
    let c_bar = bar_start(c_x, harness.get_current_width());
    assert_eq!(
        headless.pixel((c_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_bar_fill())
    );

    // E: is in its first scan: no usage bar. Scanned before, the bar stays while it is scanned again.
    harness.set_current_index(3);
    settle(&mut headless);
    let filled = (harness.get_current_x() as usize
        ..(harness.get_current_x() + harness.get_current_width()) as usize)
        .filter(|&x| headless.pixel(x, MIDDLE_Y as usize) == rgba(theme.get_bar_fill()))
        .count();
    assert_eq!(filled, 0, "no bar during a first scan");
    let model = harness.get_tabs();
    let e = model.row_data(2).expect("E:'s tab");
    model.set_row_data(
        2,
        Drive {
            has_scan: true,
            used: 50.0,
            ..e.clone()
        },
    );
    settle(&mut headless);
    let e_bar = bar_start(harness.get_current_x(), harness.get_current_width());
    assert_eq!(
        headless.pixel((e_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_bar_fill()),
        "scanned again, its bar stays"
    );
    model.set_row_data(2, e);
    harness.set_current_index(1);
    settle(&mut headless);

    // A click chooses Start and gives the bar the focus.
    headless.click(GROUND_DX, MIDDLE_Y);
    settle(&mut headless);
    assert_eq!(harness.get_current_index(), 0);
    assert_eq!(harness.get_said(), "selected 0");
    assert!(harness.get_tabs_focused());

    // Start never closes: Ctrl+W and a middle click on it ask nothing.
    headless.press_text_with(Key::Control, "w");
    headless.middle_click(GROUND_DX, MIDDLE_Y);
    assert_eq!(harness.get_said(), "selected 0", "Start never closes");

    // ← → Home End, going round.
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
    settle(&mut headless);
    let d_bar = bar_start(harness.get_current_x(), harness.get_current_width());
    assert_eq!(
        headless.pixel((d_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_ink_faint()),
        "live updates paused: the bar is faint"
    );

    // The keyboard's ring is drawn inside the tab: its bottom edge is above the toolbar under the bar, which would
    // cover a ring drawn outside.
    let focus = rgba(theme.get_focus());
    let ring_bottom = (INSET + BAR - 1.0) as usize;
    let tab = harness.get_current_x() as usize
        ..(harness.get_current_x() + harness.get_current_width()) as usize;
    assert!(
        tab.clone()
            .filter(|&x| headless.pixel(x, ring_bottom) == focus)
            .count()
            > tab.len() / 2,
        "the focus ring's bottom edge shows"
    );

    // From the keyboard the current tab says its tooltip at once; Esc puts it away.
    assert_eq!(
        harness.get_tooltip_index(),
        2,
        "the tooltip shows on keyboard focus"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(harness.get_tooltip_index(), -1, "Esc puts it away");

    // One Tab stop: Tab leaves the tabs for the «+», whose ↓ opens its menu.
    headless.press_key(Key::Tab);
    headless.press_key(Key::DownArrow);
    headless.wait(OPENED);
    assert!(
        harness.get_picker_open(),
        "one Tab leaves the tabs for the «+»"
    );
    headless.press_key(Key::Escape);
    headless.wait(OPENED);

    // The window's keys, from its content.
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

    // Ctrl+W on a drive's tab asks nothing; on the folder's it asks to close it, as Ctrl+F4 does.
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

    // Ctrl+Shift+T asks to reopen; Ctrl+T opens the «+» menu, Esc closes it.
    headless.chord(&[Key::Control, Key::Shift], "T");
    assert_eq!(harness.get_said(), "reopen");
    headless.press_text_with(Key::Control, "t");
    headless.wait(OPENED);
    assert!(harness.get_picker_open(), "Ctrl+T opens the «+» menu");
    headless.press_key(Key::Escape);
    headless.wait(OPENED);
    assert!(!harness.get_picker_open());

    // The pointer: the network path's `x`, then a middle click on the folder's tab; a drive's tab ignores both.
    settle(&mut headless);
    let close_x = harness.get_current_x() + harness.get_current_width() - CLOSE_PAD - CLOSE / 2.0;
    headless.click(close_x, MIDDLE_Y);
    assert_eq!(
        harness.get_said(),
        "close 5",
        "the `x` asks to close its tab"
    );
    harness.set_current_index(4);
    settle(&mut headless);
    headless.middle_click(harness.get_current_x() + PAD_X + 4.0, MIDDLE_Y);
    assert_eq!(harness.get_said(), "close 4", "a middle click closes a tab");
    headless.click(c_x + PAD_X, MIDDLE_Y);
    headless.middle_click(c_x + PAD_X, MIDDLE_Y);
    assert_eq!(
        harness.get_said(),
        "selected 1",
        "a drive's tab does not close"
    );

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
    settle(&mut headless);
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

    // Narrow: the tabs that do not fit leave the bar whole for the «⋯», the current one always shown.
    harness.set_bar_width(NARROW);
    settle(&mut headless);
    assert!(
        harness.get_overflowing(),
        "the tabs do not fit: the «⋯» menu shows"
    );
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::PageUp);
    headless.press_key_with(Key::Control, Key::PageUp);
    settle(&mut headless);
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
    save_shot(&headless, "narrow");
}
