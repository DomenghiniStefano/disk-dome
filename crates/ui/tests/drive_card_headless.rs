//! The DriveCard off screen (`docs/design-system.md` § 5.23, § 6.16), on its test window `KitDriveCardHarness`: 240
//! wide whatever its label; «Scan» before a scan, «Open» while it scans and once scanned, «Try again» after a problem,
//! each asking the screen for the right thing; the recommended card's action is `primary`, the others `secondary`; the
//! usage bar warns above 90 % full.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{
    Drive, DriveKind, DriveProblem, DriveScanState, KitDriveCardHarness, Theme,
};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use slint::ComponentHandle;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The card at x = y = `space-32`, 240 wide (§ 5.23); inside it `card-pad` (10); its action a `control` (28) button.
const INSET: f32 = 32.0;
const CARD_W: f32 = 240.0;
const PAD: f32 = 10.0;
const BUTTON: f32 = 28.0;
/// Past `Motion.fast` (90 ms), a button's fill fade.
const AFTER_FADE: Duration = Duration::from_millis(150);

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

    // Not scanned: «Scan», the recommended one in `primary`.
    assert_eq!(harness.get_action_text(), "Scan");
    assert_eq!(
        button_fill(&headless, &harness),
        rgba(theme.get_accent()),
        "the recommended card's action is primary"
    );
    headless.click(INSET + CARD_W / 2.0, button_y(&harness));
    assert_eq!(
        (harness.get_asked().as_str(), harness.get_asks()),
        ("scan", 1)
    );

    // Scanning and scanned: «Open», which shows the drive's tab; a card that is not recommended is `secondary`.
    harness.set_primary(false);
    harness.set_drive(c_drive(DriveScanState::Scanning));
    headless.frame();
    assert_eq!(
        harness.get_action_text(),
        "Open",
        "while it scans, its tab shows the progress"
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
    let warning = rgba(theme.get_warning());
    let bar_x = (INSET + PAD + 3.0) as usize;
    assert!(
        (INSET as usize..(INSET + harness.get_card_height()) as usize)
            .any(|y| headless.pixel(bar_x, y) == warning),
        "a drive over 90 % full warns"
    );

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
