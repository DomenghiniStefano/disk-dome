//! Drives the Kit window off screen (Slint's software renderer, no window opened): the components with the
//! keyboard and the pointer, through the Kit's own theme and density switches (two SegmentedControls), the
//! review board's count, and what a screen reader is told of Tabs, the Breadcrumb, the Chip, the Dialog and the Card
//! (their component files; here because the harness has no debug info).
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the whole Kit as BMP pieces, dark / normal and light / compact, for a look.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::generated::{
    InputMode, KitIssueStatus, KitReview, KitSearch, KitWindow, Size, Theme, ThemeMode,
};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, only};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::kit::on_kit_thread;

const WIDTH: u32 = 1280;
/// The window's height until the Kit is built: each shot then takes the page in pieces (`shoot_the_page`).
const HEIGHT: u32 = 800;

/// The theme switch's «Dark» segment, in the Kit's top bar (logical pixels).
const DARK_SEGMENT: (f32, f32) = (125.0, 18.0);

/// The title of the Kit's first section (`ui/kit/kit-text.slint`), which «scroll|toggle» does not match.
const FIRST_SECTION: &str = "Text and digits · 12–13 px (test 7)";

/// A secondary button of the Kit's Button section (`ui/kit/kit-button-section.slint`), named once in the Kit.
const SECONDARY_BUTTON: &str = "Move everything to the Recycle Bin";
/// Inside a button, in its left padding and clear of its rounded corners: where only its fill is drawn.
const FILL_INSET: f32 = 3.0;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "kit";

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
    let filter = named(kit, "Tipo: Video", AccessibleRole::Button);
    assert!(
        !filter.is_empty()
            && filter
                .iter()
                .all(|chip| chip.accessible_checkable() != Some(true)),
        "a filter chip is a button named by its text, not checkable"
    );
    assert!(
        named(kit, "On", AccessibleRole::Button)
            .iter()
            .any(|chip| chip.accessible_checkable() == Some(true)
                && chip.accessible_checked() == Some(true)),
        "a toggle chip is checkable, and checked when on"
    );
    assert!(
        !named(kit, "Remove filter", AccessibleRole::Button).is_empty(),
        "the `x` is a button named `remove-label`"
    );

    // Dialog: a group named by its title, described by its description.
    assert!(
        !named(kit, "Open 12 items?", AccessibleRole::Groupbox).is_empty(),
        "a dialog is a group named by its title"
    );
    assert!(
        named(kit, "Open 12 items?", AccessibleRole::Groupbox)
            .iter()
            .any(|dialog| {
                dialog.accessible_description().as_deref()
                    == Some("Each one opens with its program: there may be 12 windows.")
            }),
        "described by its description"
    );

    // Card: a group named by its title; an icon-only action named by its tooltip.
    assert!(
        !named(kit, "Largest files", AccessibleRole::Groupbox).is_empty(),
        "a card is a group named by its title"
    );
    assert!(
        !named(kit, "Open Windows' tool", AccessibleRole::Button).is_empty(),
        "an icon-only action is named by its tooltip"
    );
}

#[test]
fn kit_switches_work_by_keyboard_and_pointer() {
    on_kit_thread(kit_run);
}

/// The fill of the one button named `label`, read in its left padding, the page first scrolled to put the button at
/// its top.
fn fill_of(headless: &mut Headless, kit: &KitWindow, label: &str) -> [u8; 4] {
    let top = kit.global::<Size>().get_toolbar();
    let y = only(kit, label, AccessibleRole::Button)
        .absolute_position()
        .y;
    kit.set_page_y(kit.get_page_y() - (y - top));
    headless.frame();
    let button = only(kit, label, AccessibleRole::Button);
    let (at, size) = (button.absolute_position(), button.size());
    headless.pixel(
        (at.x + FILL_INSET) as usize,
        (at.y + size.height / 2.0) as usize,
    )
}

/// The tallest window a piece of a shot takes. Slint's software renderer works in `i16` (at most 32767 px), and the
/// section crossing the window's bottom edge adds its own height to its place there: a window as tall as the whole Kit
/// (33079 px, measured) overflows it, so the page is shot in pieces of this height.
const SHOT_PIECE: u32 = 10_000;

/// Saves the Kit's whole page as `<name>-0`, `<name>-1`… : the window as tall as the top bar and the page, at most
/// `SHOT_PIECE`, and the page scrolled down one window at a time, the last piece ending at the page's end (it overlaps
/// the one before). Every section is in a shot whatever the page grows to (it is shorter in compact). The page is left
/// at its top.
fn shoot_the_page(headless: &mut Headless, kit: &KitWindow, name: &str) {
    let window = (kit.get_full_height().ceil() as u32).min(SHOT_PIECE);
    headless.resize(WIDTH, window);
    // The same size as before draws nothing new into the new buffer.
    headless.request_redraw();
    headless.frame();
    // The page under the top bar, and how much of it a window shows.
    let top = kit.global::<Size>().get_toolbar();
    let page = kit.get_full_height() - top;
    let view = window as f32 - top;
    let mut offset = 0.0_f32;
    let mut piece = 0;
    loop {
        kit.set_page_y(-offset.min((page - view).max(0.0)));
        headless.request_redraw();
        headless.frame();
        headless.save_shot(SHOTS, &format!("{name}-{piece}"));
        offset += view;
        if offset >= page {
            break;
        }
        piece += 1;
    }
    kit.set_page_y(0.0);
    headless.frame();
}

fn kit_run() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    kit.show().expect("the Kit shows off screen");
    // The review board's count in the top bar comes from Rust (Slint cannot count over an array): each number is the
    // issues of its status, whatever the board holds.
    let review = kit.global::<KitReview>();
    let issues = review.get_issues();
    let with =
        |status: KitIssueStatus| issues.iter().filter(|issue| issue.status == status).count();
    assert_eq!(
        review.get_open_count() as usize,
        with(KitIssueStatus::Open),
        "the open count"
    );
    assert_eq!(
        review.get_proposed_count() as usize,
        with(KitIssueStatus::Proposed),
        "the proposed count"
    );
    // The accessibility checks read samples all over the page, and Slint leaves out of the tree what a clip hides
    // (`ItemRc::is_visible`): they run with the window as tall as the whole page, never drawn at that height (the
    // renderer works in `i16`, `SHOT_PIECE`).
    headless.resize(WIDTH, kit.get_full_height().ceil() as u32);
    check_what_tabs_tell(&kit);
    check_what_the_dialog_family_tells(&kit);
    shoot_the_page(&mut headless, &kit, "dark-normal");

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
    // The fills glide to the new theme as to a hover (`Motion.fast`), the chosen segments too: the shot waits for
    // them, or it shows the moment of the switch, the light ink on the dark fills.
    headless.wait(PAST_BASE);
    assert_eq!(
        fill_of(&mut headless, &kit, SECONDARY_BUTTON),
        rgba(kit.global::<Theme>().get_control()),
        "a secondary button's fill has reached the light theme"
    );
    shoot_the_page(&mut headless, &kit, "light-compact");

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

    // The search keeps only the sections whose title matches; Rust answers the match. The first section, shown
    // before, is hidden by a query it does not match.
    assert!(
        !named(&kit, FIRST_SECTION, AccessibleRole::Text).is_empty(),
        "the first section shows before the search"
    );
    let search = kit.global::<KitSearch>();
    search.set_query("scroll|toggle".into());
    search.set_regex(true);
    headless.frame();
    // The fills glide back to the dark theme the click chose, as they glided to the light one: the shot waits for them.
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "search");
    assert!(
        named(&kit, FIRST_SECTION, AccessibleRole::Text).is_empty(),
        "a section whose title does not match is hidden"
    );
    assert!(search.invoke_matches(
        "ScrollBar · states".into(),
        "scroll|toggle".into(),
        false,
        true
    ));
    assert!(!search.invoke_valid("([a-z".into(), true));
}
