//! Drives the Kit window off screen (Slint's software renderer, no window opened): the components with the
//! keyboard and the pointer, through the Kit's own theme and density switches (two SegmentedControls), the
//! review board's count, and what a screen reader is told of Tabs, the Breadcrumb, the Chip, the Dialog and the Card
//! (their component files; here because the harness has no debug info).
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the Kit as BMP in dark / normal and light / compact, for a look.

#![cfg(feature = "kit")]

use std::path::PathBuf;

use diskdome_ui::generated::{InputMode, KitReview, KitSearch, KitWindow, Size, Theme, ThemeMode};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 1280;
// Tall enough to show every section of the Kit, tokens included, in one shot, with a little room under the last row
// (a row added to the page may need a taller frame: draw it at 32000 and read the last row that is not ground).
const HEIGHT: u32 = 26800;

/// The theme switch's «Dark» segment, in the Kit's top bar (logical pixels).
const DARK_SEGMENT: (f32, f32) = (125.0, 18.0);

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("kit-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// What a screen reader is told of Tabs, read on the Kit's «disabled tab» row, its only «Sections» bar of four: a
/// tab list with its count; each tab named by its text, with its place, selected when current, its tooltip as its
/// description.
fn check_what_tabs_tell(kit: &KitWindow) {
    // Slint's test API gives several handles for one element folded from its use and the component's root; only the
    // first answers its label and count.
    let lists = ElementQuery::from_root(kit)
        .match_accessible_role(AccessibleRole::TabList)
        .match_accessible_label("Sections")
        .match_predicate(|list| list.accessible_item_count() == Some(4))
        .find_all();
    assert_eq!(lists.len(), 1, "a tab list that says its four tabs");
    let tabs: Vec<ElementHandle> = lists[0]
        .query_descendants()
        .match_accessible_role(AccessibleRole::Tab)
        .find_all()
        .into_iter()
        .filter(|tab| tab.accessible_label().is_some())
        .collect();
    let names: Vec<String> = tabs
        .iter()
        .filter_map(|tab| tab.accessible_label())
        .map(|name| name.to_string())
        .collect();
    assert_eq!(
        names,
        ["Overview", "Explore", "Timeline", "Statistics"],
        "each tab is named by its text"
    );
    let places: Vec<Option<usize>> = tabs.iter().map(|tab| tab.accessible_item_index()).collect();
    assert_eq!(places, [Some(0), Some(1), Some(2), Some(3)], "and placed");
    let selected: Vec<Option<bool>> = tabs
        .iter()
        .map(|tab| tab.accessible_item_selected())
        .collect();
    assert_eq!(
        selected,
        [Some(true), Some(false), Some(false), Some(false)],
        "the current tab is the selected one"
    );
    assert_eq!(
        tabs[2].accessible_description().as_deref(),
        Some("The timeline starts from the second scan"),
        "a tab's tooltip is its description"
    );
}

/// The Kit's elements a screen reader finds named `label` with `role`.
fn kit_named(kit: &KitWindow, label: &str, role: AccessibleRole) -> Vec<ElementHandle> {
    ElementQuery::from_root(kit)
        .match_accessible_role(role)
        .match_accessible_label(label)
        .find_all()
}

/// What a screen reader is told of the Breadcrumb, the Chip, the Dialog and the Card
/// (`crates/dome-ui/ui/components/breadcrumb/breadcrumb.slint`, `crates/dome-ui/ui/components/chip/chip.slint`,
/// `crates/dome-ui/ui/components/dialog/dialog.slint`, `crates/dome-ui/ui/components/card/card.slint`), read on the
/// Kit's samples.
fn check_what_the_dialog_family_tells(kit: &KitWindow) {
    // Breadcrumb: a navigation landmark named «Breadcrumb» (in the PC's language); a segment you can go to is a button
    // named by its text and described by its tooltip («Utenti» on the «states» rows); where you are, the deepest
    // path's last name, is a text and never a button.
    let paths: Vec<ElementHandle> = ElementQuery::from_root(kit)
        .match_accessible_role(AccessibleRole::Navigation)
        .find_all()
        .into_iter()
        .filter(|path| {
            path.accessible_label()
                .is_some_and(|name| name == "Breadcrumb" || name == "Percorso")
        })
        .collect();
    assert!(
        !paths.is_empty(),
        "a navigation landmark named «Breadcrumb»"
    );
    let in_paths = |label: &str, role: AccessibleRole| -> Vec<ElementHandle> {
        paths
            .iter()
            .flat_map(|path| {
                path.query_descendants()
                    .match_accessible_role(role)
                    .match_accessible_label(label)
                    .find_all()
            })
            .collect()
    };
    assert!(
        in_paths("Utenti", AccessibleRole::Button)
            .iter()
            .any(|segment| segment.accessible_description().as_deref() == Some("C:\\Utenti")),
        "a segment is a button named by its text, described by its tooltip"
    );
    let here = "Fotografie delle vacanze in montagna";
    assert!(
        !in_paths(here, AccessibleRole::Text).is_empty()
            && in_paths(here, AccessibleRole::Button).is_empty(),
        "where you are is a text"
    );

    // Chip: a button named by its text, checkable (and checked when on) only as a toggle; its `x` a button named
    // `remove-label`.
    let filter = kit_named(kit, "Tipo: Video", AccessibleRole::Button);
    assert!(
        !filter.is_empty()
            && filter
                .iter()
                .all(|chip| chip.accessible_checkable() != Some(true)),
        "a filter chip is a button named by its text, not checkable"
    );
    assert!(
        kit_named(kit, "On", AccessibleRole::Button)
            .iter()
            .any(|chip| chip.accessible_checkable() == Some(true)
                && chip.accessible_checked() == Some(true)),
        "a toggle chip is checkable, and checked when on"
    );
    assert!(
        !kit_named(kit, "Remove filter", AccessibleRole::Button).is_empty(),
        "the `x` is a button named `remove-label`"
    );

    // Dialog: a group named by its title, described by its description.
    assert!(
        !kit_named(kit, "Open 12 items?", AccessibleRole::Groupbox).is_empty(),
        "a dialog is a group named by its title"
    );
    assert!(
        kit_named(kit, "Open 12 items?", AccessibleRole::Groupbox)
            .iter()
            .any(|dialog| {
                dialog.accessible_description().as_deref()
                    == Some("Each one opens with its program: there may be 12 windows.")
            }),
        "described by its description"
    );

    // Card: a group named by its title; an icon-only action named by its tooltip.
    assert!(
        !kit_named(kit, "Largest files", AccessibleRole::Groupbox).is_empty(),
        "a card is a group named by its title"
    );
    assert!(
        !kit_named(kit, "Open Windows' tool", AccessibleRole::Button).is_empty(),
        "an icon-only action is named by its tooltip"
    );
}

/// One test: the headless platform is installed once per thread.
/// The stack the Kit is built on: the app binary's main stack (`MAIN_STACK` in `crates/ui/build.rs`). A debug build of
/// the whole Kit outgrows a test thread's 2 MB, and building it here on the binary's stack also proves the real
/// window fits in it.
const KIT_STACK: usize = 8 << 20;

#[test]
fn kit_switches_work_by_keyboard_and_pointer() {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(kit_run)
        .expect("the Kit's thread starts")
        .join()
        .expect("the Kit's checks pass");
}

fn kit_run() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    kit.show().expect("the Kit shows off screen");
    // The review board's count in the top bar comes from Rust. The board is empty: its last three issues (danger fills,
    // segment inset, title bar) were closed by the tokens (card 118).
    let review = kit.global::<KitReview>();
    assert_eq!(review.get_open_count(), 0);
    assert_eq!(review.get_proposed_count(), 0);
    headless.frame();
    save_shot(&headless, "dark-normal");
    check_what_tabs_tell(&kit);
    check_what_the_dialog_family_tells(&kit);

    // Tab reaches the theme switch and shows the keyboard focus; the arrow moves the choice.
    headless.press_key(Key::Tab);
    assert!(
        kit.global::<InputMode>().get_keyboard(),
        "Tab turns the focus ring on"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(kit.global::<Theme>().get_mode(), ThemeMode::Light);
    // The arrow goes round the ends (`wrap`, on by default as in Radix,
    // `crates/dome-ui/ui/components/segmented-control/segmented-control.slint`), and back.
    headless.press_key(Key::RightArrow);
    assert_eq!(kit.global::<Theme>().get_mode(), ThemeMode::Dark);
    headless.press_key(Key::LeftArrow);
    assert_eq!(kit.global::<Theme>().get_mode(), ThemeMode::Light);

    // The next stop is the density switch; End chooses its last option.
    headless.press_key(Key::Tab);
    headless.press_key(Key::End);
    assert!(kit.global::<Size>().get_compact());
    headless.frame();
    save_shot(&headless, "light-compact");

    // A click chooses a segment and turns the focus ring off.
    headless.click(DARK_SEGMENT.0, DARK_SEGMENT.1);
    assert_eq!(kit.global::<Theme>().get_mode(), ThemeMode::Dark);
    assert!(
        !kit.global::<InputMode>().get_keyboard(),
        "a pointer press hides the focus ring"
    );

    // Test 7, decision 8: Segoe UI 400 and 700 have tabular digits, so tree columns and their bold totals line
    // up. Windows only: macOS has no Segoe UI.
    #[cfg(windows)]
    {
        assert!(kit.get_regular_tabular(), "Segoe UI 400 has tabular digits");
        assert!(kit.get_strong_tabular(), "Segoe UI 700 has tabular digits");
    }

    // The search keeps only the sections whose title matches; Rust answers the match.
    let search = kit.global::<KitSearch>();
    search.set_query("scroll|toggle".into());
    search.set_regex(true);
    headless.frame();
    save_shot(&headless, "search");
    assert!(search.invoke_matches(
        "ScrollBar · states".into(),
        "scroll|toggle".into(),
        false,
        true
    ));
    assert!(!search.invoke_valid("([a-z".into(), true));
}
