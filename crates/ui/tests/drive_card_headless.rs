//! The DriveCard off screen (`crates/ui/ui/components/drive-card.slint`, `docs/screens.md` § 6.16), on its test window
//! `KitDriveCardHarness`: 240 wide whatever its label; «Scan» before a scan, «Open» while it scans and once scanned,
//! «Try again» after a problem, each asking the screen for the right thing; the recommended card's action is `primary`,
//! the others `secondary`, filling the width; how it is read and its space line, «Scanning · 42.0%» while it scans, a
//! problem's reason wrapping in place of the numbers; a stopped or paused drive's state in place of them; the icon faint
//! before a scan; the usage bar warns above 90 % full and the space line says «Almost full»; a cut label is said in its
//! tooltip; in a row the headings and the actions stay in line; a screen reader hears a group, a usage bar and an action
//! named with its drive.

#![cfg(feature = "kit")]

use diskdome_ui::generated::{
    Drive, DriveKind, DriveProblem, DriveScanState, KitDriveCardHarness, Theme,
};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use slint::ComponentHandle;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The card at x = y = `space-32`, 240 wide; inside it `card-pad` (10); its action a `control` (28) button.
const INSET: f32 = 32.0;
const CARD_W: f32 = 240.0;
const PAD: f32 = 10.0;
const BUTTON: f32 = 28.0;
/// The header's first line: the `hero` icon's row, a point inside the label's room at the card's inner right end.
const HEADER_MID: f32 = 9.0;
const LABEL_END: f32 = 10.0;
/// The header's icon: `icon-hero` (18) square at the card's padding, within the header's first `HEADER_ROWS` rows.
const ICON: f32 = 18.0;
const HEADER_ROWS: f32 = 24.0;

/// The card's action as a screen reader hears it, its drive in its name: the window's first button is the card's one
/// (a second card, when shown, comes after it).
fn action_text(harness: &KitDriveCardHarness) -> String {
    ElementQuery::from_root(harness)
        .match_descendants()
        .match_accessible_role(AccessibleRole::Button)
        .find_first()
        .and_then(|button| button.accessible_label())
        .unwrap_or_default()
        .to_string()
}

fn c_drive(state: DriveScanState) -> Drive {
    Drive {
        kind: DriveKind::Fixed,
        name: "C:".into(),
        label: "Windows".into(),
        file_system: "NTFS".into(),
        fast: true,
        used: 670.0,
        total: 953.0,
        used_text: "670 GB".into(),
        total_text: "953 GB".into(),
        state,
        ..Default::default()
    }
}

/// C: almost full (over 90 %), under a label longer than the card.
fn long_labelled_full_drive() -> Drive {
    Drive {
        used: 931.0,
        label: "Archivio fotografico di famiglia e backup dei telefoni".into(),
        ..c_drive(DriveScanState::NotScanned)
    }
}

/// The test window over C:, not scanned and recommended, in English.
fn open() -> (Headless, KitDriveCardHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDriveCardHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is; the selection belongs to this test's thread.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    drives::install(&harness);
    harness.set_drive(c_drive(DriveScanState::NotScanned));
    harness.set_recommended(true);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness)
}

/// The middle row of the card's action.
fn button_y(harness: &KitDriveCardHarness) -> f32 {
    INSET + harness.get_card_height() - PAD - BUTTON / 2.0
}

fn button_fill(headless: &Headless, harness: &KitDriveCardHarness) -> [u8; 4] {
    headless.pixel((INSET + PAD + 3.0) as usize, button_y(harness) as usize)
}

/// The brightest pixel of the header's icon box, as a channel sum (the dark theme's `ink-faint` is darker than its
/// `ink-muted`).
fn icon_peak(headless: &Headless) -> u32 {
    let left = (INSET + PAD) as usize;
    let top = (INSET + PAD) as usize;
    headless
        .pixels_in(left..left + ICON as usize, top..top + HEADER_ROWS as usize)
        .iter()
        .map(|pixel| pixel[..3].iter().map(|&c| u32::from(c)).sum())
        .max()
        .unwrap_or(0)
}

/// Earlier actions replayed: «Scan» clicked on the recommended card, then the card secondary and C: scanned.
fn scan_asked_then_scanned(headless: &mut Headless, harness: &KitDriveCardHarness) {
    headless.click(INSET + CARD_W / 2.0, button_y(harness));
    harness.set_recommended(false);
    harness.set_drive(c_drive(DriveScanState::Scanned));
    headless.frame();
}

#[test]
fn a_drive_card_is_240_wide() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_card_width(), CARD_W, "a drive card is 240 wide");
}

#[test]
fn a_screen_reader_hears_a_group_how_it_is_read_its_space_and_its_usage_bar() {
    let (_headless, harness) = open();
    assert_eq!(
        named(&harness, "Windows (C:)", AccessibleRole::Groupbox).len(),
        1,
        "a group named «label (letter)»"
    );
    let bar = named(
        &harness,
        "Windows (C:) used",
        AccessibleRole::ProgressIndicator,
    );
    assert_eq!(bar.len(), 1, "the usage bar is named «… used»");
    assert_eq!(
        bar[0].accessible_value().as_deref(),
        Some("670 GB of 953 GB used"),
        "and says the space line"
    );
    assert_eq!(
        named(&harness, "NTFS · fast scan", AccessibleRole::Text).len(),
        1
    );
    assert_eq!(
        named(&harness, "670 GB of 953 GB used", AccessibleRole::Text).len(),
        1,
        "the space line"
    );
}

#[test]
fn the_recommended_cards_action_is_a_primary_scan_as_wide_as_the_card() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    assert_eq!(action_text(&harness), "Scan C:");
    assert_eq!(
        button_fill(&headless, &harness),
        rgba(theme.get_accent()),
        "the recommended card's action is primary"
    );
    assert_eq!(
        headless.pixel(
            (INSET + CARD_W - PAD - 3.0) as usize,
            button_y(&harness) as usize
        ),
        rgba(theme.get_accent()),
        "the action fills the width"
    );
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    assert_eq!(
        (harness.get_asked().as_str(), harness.get_asks()),
        ("scan", 1)
    );
}

#[test]
fn while_it_scans_the_card_offers_open_and_says_how_far() {
    let (mut headless, harness) = open();
    harness.set_recommended(false);
    harness.set_drive(Drive {
        progress: 0.42,
        progress_text: "42.0%".into(),
        ..c_drive(DriveScanState::Scanning)
    });
    headless.frame();
    assert_eq!(
        action_text(&harness),
        "Open C:",
        "while it scans, its tab shows the progress"
    );
    assert_eq!(
        named(&harness, "Scanning · 42.0%", AccessibleRole::Text).len(),
        1,
        "while it scans, how far in place of the space line"
    );
}

/// Stopped, paused or released, its state's words in place of the space line; its action opens.
#[test]
fn a_stopped_or_paused_card_says_its_state() {
    let (mut headless, harness) = open();
    harness.set_drive(Drive {
        progress: 0.42,
        progress_text: "42%".into(),
        ..c_drive(DriveScanState::Stopped)
    });
    headless.frame();
    assert_eq!(
        named(
            &harness,
            "Scan stopped at 42%: totals are lower than real",
            AccessibleRole::Text
        )
        .len(),
        1,
        "a stopped scan says its totals are lower than real"
    );
    assert_eq!(action_text(&harness), "Open C:");
    harness.set_drive(c_drive(DriveScanState::LivePaused));
    headless.frame();
    assert_eq!(
        named(&harness, "Live updates paused", AccessibleRole::Text).len(),
        1
    );
}

#[test]
fn a_drive_not_scanned_draws_its_icon_faint() {
    let (mut headless, harness) = open();
    let faint = icon_peak(&headless);
    harness.set_drive(c_drive(DriveScanState::Scanned));
    headless.frame();
    assert!(
        icon_peak(&headless) > faint,
        "scanned, the icon is `ink-muted`; before, `ink-faint`"
    );
}

#[test]
fn a_scanned_card_not_recommended_offers_a_secondary_open() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    scan_asked_then_scanned(&mut headless, &harness);
    // Away from the button, past its fill's fade (`Motion.fast`).
    headless.hover(0.0, 0.0);
    headless.wait(PAST_FAST);
    assert_eq!(action_text(&harness), "Open C:");
    assert_eq!(
        button_fill(&headless, &harness),
        rgba(theme.get_control()),
        "the others are secondary"
    );
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    assert_eq!(
        (harness.get_asked().as_str(), harness.get_asks()),
        ("open", 2)
    );
}

#[test]
fn a_problems_reason_replaces_the_numbers_inside_the_card() {
    let (mut headless, harness) = open();
    let plain_height = harness.get_card_height();
    harness.set_drive(Drive {
        problem: DriveProblem::Locked,
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert!(
        harness.get_card_height() >= plain_height,
        "the reason takes at least the numbers' line"
    );
    assert!(
        named(&harness, "670 GB of 953 GB used", AccessibleRole::Text).is_empty(),
        "the reason replaces the numbers"
    );
    let reason = named(
        &harness,
        "Locked by BitLocker. Unlock it in File Explorer and try again.",
        AccessibleRole::Text,
    );
    assert_eq!(reason.len(), 1, "the problem's reason");
    assert!(
        reason[0].size().width <= CARD_W - 2.0 * PAD,
        "the reason stays inside the 240"
    );
    // Windows only: with Segoe UI the reason is wider than the card and wraps; the macOS CI has no Segoe UI and its
    // narrower fallback fits the reason on one line.
    #[cfg(windows)]
    {
        let line = named(&harness, "NTFS · fast scan", AccessibleRole::Text)[0]
            .size()
            .height;
        assert!(
            reason[0].size().height >= 2.0 * line - 1.0,
            "the reason wraps onto a second line inside the 240"
        );
    }
}

#[test]
fn after_a_problem_try_again_asks_for_a_scan() {
    let (mut headless, harness) = open();
    scan_asked_then_scanned(&mut headless, &harness);
    // «Open» clicked too, as the count of asks below includes it.
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    harness.set_drive(Drive {
        problem: DriveProblem::Locked,
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(action_text(&harness), "Try again: C:");
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    assert_eq!(
        (harness.get_asked().as_str(), harness.get_asks()),
        ("scan", 3)
    );
}

#[test]
fn a_long_label_is_cut_and_said_whole_in_its_tooltip() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    harness.set_drive(long_labelled_full_drive());
    headless.frame();
    assert_eq!(
        harness.get_card_width(),
        CARD_W,
        "a long label is cut, the card keeps its width"
    );
    let raised = rgba(theme.get_raised());
    headless.hover(0.0, 0.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    let calm = headless.count_pixels(raised);
    headless.hover(INSET + CARD_W - PAD - LABEL_END, INSET + PAD + HEADER_MID);
    headless.frame();
    headless.wait(PAST_TOOLTIP_DELAY);
    assert!(
        headless.count_pixels(raised) > calm,
        "a cut label is said whole in its tooltip"
    );
}

#[test]
fn a_drive_over_90_percent_full_warns() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    harness.set_drive(long_labelled_full_drive());
    headless.frame();
    let warning = rgba(theme.get_warning());
    let bar_x = (INSET + PAD + 3.0) as usize;
    assert!(
        (INSET as usize..(INSET + harness.get_card_height()) as usize)
            .any(|y| headless.pixel(bar_x, y) == warning),
        "a drive over 90 % full warns"
    );
}

/// Above the bar's `warning-above` (90 %) the space line ends with «Almost full»; below it, the numbers alone.
#[test]
fn a_drive_over_90_percent_full_says_almost_full() {
    let (mut headless, harness) = open();
    assert_eq!(
        named(&harness, "670 GB of 953 GB used", AccessibleRole::Text).len(),
        1,
        "70 % full: the numbers alone"
    );
    harness.set_drive(Drive {
        used: 931.0,
        used_text: "931 GB".into(),
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(
        named(
            &harness,
            "931 GB of 953 GB used · Almost full",
            AccessibleRole::Text
        )
        .len(),
        1,
        "98 % full: the line says so beside the warning bar"
    );
}

#[test]
fn a_drive_read_folder_by_folder_says_so() {
    let (mut headless, harness) = open();
    harness.set_drive(Drive {
        file_system: "exFAT".into(),
        fast: false,
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(
        named(&harness, "exFAT · folder by folder", AccessibleRole::Text).len(),
        1
    );
}

/// Beside a taller card (a problem's reason), the room past a card's content goes above the action: the usage bars and
/// the actions of the row stay in line.
#[test]
fn in_a_row_the_headings_and_the_actions_stay_in_line() {
    let (mut headless, harness) = open();
    let plain_height = harness.get_card_height();
    harness.set_twin_drive(Drive {
        name: "D:".into(),
        label: "Dati".into(),
        problem: DriveProblem::Locked,
        ..c_drive(DriveScanState::NotScanned)
    });
    harness.set_twin_shown(true);
    headless.frame();
    headless.frame();
    assert!(
        harness.get_card_height() > plain_height,
        "the card grows to the row's height"
    );
    let bar_y = |label: &str| {
        named(&harness, label, AccessibleRole::ProgressIndicator)[0]
            .absolute_position()
            .y
    };
    assert_eq!(
        bar_y("Windows (C:) used"),
        bar_y("Dati (D:) used"),
        "the headings stay in line"
    );
    let asks = harness.get_asks();
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    headless.click(
        INSET + CARD_W + harness.get_gap() + CARD_W / 2.0,
        button_y(&harness),
    );
    assert_eq!(
        (harness.get_asks(), harness.get_twin_asks()),
        (asks + 1, 1),
        "the actions stay in line, at the bottom"
    );
}

#[test]
fn in_italian_the_actions_are_italian_and_the_card_stays_240_wide() {
    let (mut headless, harness) = open();
    slint::select_bundled_translation("it").expect("Italian is bundled");
    harness.set_drive(Drive {
        problem: DriveProblem::Locked,
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(action_text(&harness), "Riprova: C:");
    assert_eq!(harness.get_card_width(), CARD_W);
    harness.set_drive(c_drive(DriveScanState::NotScanned));
    headless.frame();
    assert_eq!(action_text(&harness), "Analizza C:");
    slint::select_bundled_translation("en").expect("English is the source");
}
