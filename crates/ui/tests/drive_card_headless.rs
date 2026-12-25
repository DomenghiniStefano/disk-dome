//! The DriveCard off screen (`crates/ui/ui/components/drive-card.slint`, `docs/screens.md` § 6.16), on its test window
//! `KitDriveCardHarness`: 240 wide whatever its label; «Scan» before a scan, «Open» while it scans and once scanned,
//! «Try again» after a problem, each asking the screen for the right thing; the recommended card's action is `primary`,
//! the others `secondary`, filling the width; how it is read and its space line, «Scanning · 42.0%» while it scans, a
//! problem's reason wrapping in place of the numbers; the usage bar warns above 90 % full; a cut label is said in its
//! tooltip; in a row the headings and the actions stay in line; a screen reader hears a group and a usage bar.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{
    Drive, DriveKind, DriveProblem, DriveScanState, KitDriveCardHarness, Theme,
};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The card at x = y = `space-32`, 240 wide; inside it `card-pad` (10); its action a `control` (28) button.
const INSET: f32 = 32.0;
const CARD_W: f32 = 240.0;
const PAD: f32 = 10.0;
const BUTTON: f32 = 28.0;
/// Past `Motion.fast` (90 ms), a button's fill fade.
const AFTER_FADE: Duration = Duration::from_millis(150);
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);
/// The header's first line: the `hero` icon's row, a point inside the label's room at the card's inner right end.
const HEADER_MID: f32 = 9.0;
const LABEL_END: f32 = 10.0;

fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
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

/// The elements a screen reader finds named `label` with `role`.
fn named(harness: &KitDriveCardHarness, label: &str, role: AccessibleRole) -> Vec<ElementHandle> {
    ElementHandle::find_by_accessible_label(harness, label)
        .filter(|element| element.accessible_role() == Some(role))
        .collect()
}

/// How many pixels of the window are `raised`: a tooltip's bubble adds some.
fn raised_pixels(headless: &Headless, raised: [u8; 4]) -> usize {
    let (width, height) = headless.size();
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| headless.pixel(x, y) == raised)
        .count()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn drive_card_says_its_action_for_every_state() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDriveCardHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is; the selection belongs to this test's thread.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    drives::install(&harness);
    harness.set_drive(c_drive(DriveScanState::NotScanned));
    harness.set_primary(true);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let theme = harness.global::<Theme>();
    let button_y =
        |harness: &KitDriveCardHarness| INSET + harness.get_card_height() - PAD - BUTTON / 2.0;
    let button_fill = |headless: &Headless, harness: &KitDriveCardHarness| {
        headless.pixel((INSET + PAD + 3.0) as usize, button_y(harness) as usize)
    };

    assert_eq!(harness.get_card_width(), CARD_W, "a drive card is 240 wide");

    // A screen reader hears a group named «label (letter)», how it is read, its space line and the usage bar.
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

    // Not scanned: «Scan», the recommended one in `primary`.
    assert_eq!(harness.get_action_text(), "Scan");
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

    // Scanning and scanned: «Open», which shows the drive's tab; a card that is not recommended is `secondary`.
    harness.set_primary(false);
    harness.set_drive(Drive {
        progress: 0.42,
        progress_text: "42.0%".into(),
        ..c_drive(DriveScanState::Scanning)
    });
    headless.frame();
    assert_eq!(
        harness.get_action_text(),
        "Open",
        "while it scans, its tab shows the progress"
    );
    assert_eq!(
        named(&harness, "Scanning · 42.0%", AccessibleRole::Text).len(),
        1,
        "while it scans, how far in place of the space line"
    );
    harness.set_drive(c_drive(DriveScanState::Scanned));
    // Away from the button, past its fill's fade (`Motion.fast`).
    headless.hover(0.0, 0.0);
    headless.wait(AFTER_FADE);
    assert_eq!(harness.get_action_text(), "Open");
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

    // A problem: its reason in place of the numbers, and «Try again» asks for a scan.
    let plain_height = harness.get_card_height();
    harness.set_drive(Drive {
        problem: DriveProblem::Locked,
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(harness.get_action_text(), "Try again");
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
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    assert_eq!(
        (harness.get_asked().as_str(), harness.get_asks()),
        ("scan", 3)
    );

    // Over 90 % full the bar warns; a label of any length leaves the card 240 wide.
    harness.set_drive(Drive {
        used: 931.0,
        label: "Archivio fotografico di famiglia e backup dei telefoni".into(),
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(
        harness.get_card_width(),
        CARD_W,
        "a long label is cut, the card keeps its width"
    );
    // The long label is cut and said whole in its tooltip.
    let raised = rgba(theme.get_raised());
    headless.hover(0.0, 0.0);
    headless.wait(AFTER_DELAY);
    let calm = raised_pixels(&headless, raised);
    headless.hover(INSET + CARD_W - PAD - LABEL_END, INSET + PAD + HEADER_MID);
    headless.frame();
    headless.wait(AFTER_DELAY);
    assert!(
        raised_pixels(&headless, raised) > calm,
        "a cut label is said whole in its tooltip"
    );
    headless.hover(0.0, 0.0);
    headless.wait(AFTER_DELAY);
    let warning = rgba(theme.get_warning());
    let bar_x = (INSET + PAD + 3.0) as usize;
    assert!(
        (INSET as usize..(INSET + harness.get_card_height()) as usize)
            .any(|y| headless.pixel(bar_x, y) == warning),
        "a drive over 90 % full warns"
    );

    // Read folder by folder.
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

    // In a row beside a taller card (a problem's reason), the room past its content goes above the action: the usage
    // bars and the actions of the row stay in line.
    harness.set_drive(c_drive(DriveScanState::NotScanned));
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
    harness.set_twin_shown(false);
    headless.frame();

    // In Italian: its words, and the longer reason of a problem wraps inside the same 240.
    slint::select_bundled_translation("it").expect("Italian is bundled");
    harness.set_drive(Drive {
        problem: DriveProblem::Locked,
        ..c_drive(DriveScanState::NotScanned)
    });
    headless.frame();
    assert_eq!(harness.get_action_text(), "Riprova");
    assert_eq!(harness.get_card_width(), CARD_W);
    harness.set_drive(c_drive(DriveScanState::NotScanned));
    headless.frame();
    assert_eq!(harness.get_action_text(), "Analizza");
    slint::select_bundled_translation("en").expect("English is the source");
}
