//! The Table's tree, its pending rows, its Name tooltip and its empty state off screen
//! (`crates/dome-ui/ui/components/table/table.slint`), on the test window `KitTableHarness` over a small tree the test
//! builds: → opens a closed folder and then goes to its first child, ← closes an open one and otherwise goes to the
//! parent, Num * opens everything under the cursor's row; a chevron press opens its folder and selects nothing; a row
//! being worked on is not selectable and its ring turns, still with reduced motion; the
//! Name's tooltip is the one the screen gave; an empty table shows its EmptyState; each special entry has its icon.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_ui::generated::{
    InkTone, KitTableHarness, TableBadge, TableCell, TableEntryKind, TableGesture, TableRow,
    TableRowState, TableTreeAction,
};
use diskdome_ui::kit_table;
use diskdome_ui::kit_tree::{FakeTree, TreeEntry};
use diskdome_ui::table_cells::cell;
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, only, press_button};
use dome_ui_headless::waits::{PAST_TOOLTIP_DELAY, PAST_TYPEAHEAD_RESET, QUARTER_SPIN};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{Color, Model, ModelRc, SharedString, VecModel};
use support::table::{HEADER, INSET, ROW, harness, row_y, show};

/// The Name's padding 6 and its indent 16 per level (`crates/dome-ui/ui/components/table/table.slint`).
const CELL_PAD: f32 = 6.0;
/// `crates/dome-ui/ui/components/table/table-name.slint`: the progress ring is 16 px, like the icon (and the chevron's
/// slot) it replaces, 4 px after the chevron's slot (`space-4`); the name starts 6 px after the icon (`label-gap`, icon ↔
/// text).
const RING: f32 = 16.0;
const ICON_GAP: f32 = 4.0;
const NAME_GAP: f32 = 6.0;

/// A point on the row's name, well inside the Name.
const NAME_X: f32 = INSET + 60.0;
/// The middle of the chevron of a top-level row: its 16 px slot after the Name's padding.
const CHEVRON_X: f32 = INSET + CELL_PAD + 8.0;
/// A point in the Name (300 wide) right of any short name: the row's own ground.
const NAME_GROUND: f32 = 200.0;

/// One entry of the test tree: its parent by index, whether it is a folder, and whether it is open.
struct Entry {
    name: &'static str,
    parent: Option<usize>,
    folder: bool,
    open: bool,
}

impl TreeEntry for Entry {
    fn parent(&self) -> Option<usize> {
        self.parent
    }
    fn folder(&self) -> bool {
        self.folder
    }
    fn open(&self) -> bool {
        self.open
    }
    fn set_open(&mut self, open: bool) {
        self.open = open;
    }
}

/// The test tree, walked as the Kit's sample is (`FakeTree`).
type Tree = FakeTree<Entry>;

/// Projects / src / main.rs, target / debug, readme.md, in the order the screen lists them: the roots are Projects,
/// target and readme.md.
fn sample() -> Tree {
    let entry = |name, parent, folder| Entry {
        name,
        parent,
        folder,
        open: false,
    };
    FakeTree {
        entries: vec![
            entry("Projects", None, true),
            entry("src", Some(0), true),
            entry("main.rs", Some(1), false),
            entry("target", None, true),
            entry("debug", Some(3), true),
            entry("readme.md", None, false),
        ],
    }
}

/// The rows as the screen gives them: the visible entries, each with its depth and its parent's row.
fn tree_rows(tree: &Tree) -> Vec<TableRow> {
    tree.rows(|entry| TableRow {
        kind: kind_of(entry.folder),
        ..flat_row(entry.name, TableRowState::Normal, 0.0, "")
    })
}

fn kind_of(folder: bool) -> TableEntryKind {
    if folder {
        TableEntryKind::Folder
    } else {
        TableEntryKind::File
    }
}

/// A row's cells for the Name only: its text and its tooltip.
fn name_cells(text: &str, tooltip: &str) -> ModelRc<TableCell> {
    let name = TableCell {
        tooltip: SharedString::from(tooltip),
        ..cell(text.to_owned(), InkTone::Normal)
    };
    ModelRc::new(VecModel::from(vec![name]))
}

/// A flat row, not in a tree, in the given state.
fn flat_row(text: &str, state: TableRowState, progress: f32, tooltip: &str) -> TableRow {
    TableRow {
        state,
        progress,
        ..kit_table::flat_row(name_cells(text, tooltip), false)
    }
}

/// A harness over `rows`, with its columns, and the lists its callbacks fill: the selections it was asked for, and the
/// tree requests it made (answered by `tree`, when one is given).
struct Window {
    headless: Headless,
    harness: KitTableHarness,
    rows: Rc<VecModel<TableRow>>,
    selected: Rc<RefCell<Vec<i32>>>,
    gestures: Rc<RefCell<Vec<TableGesture>>>,
    requested: Rc<RefCell<Vec<(i32, TableTreeAction)>>>,
}

impl Window {
    fn open(rows: Vec<TableRow>, tree: Option<Rc<RefCell<Tree>>>) -> Self {
        let (mut headless, harness) = harness();
        let model = Rc::new(VecModel::from(rows));
        harness.set_rows(ModelRc::from(model.clone()));
        // Rows a test tree answers for are a tree; a list given without one is flat.
        harness.set_tree(tree.is_some());
        let selected = Rc::new(RefCell::new(Vec::new()));
        let gestures = Rc::new(RefCell::new(Vec::new()));
        let (selecting, gesturing) = (selected.clone(), gestures.clone());
        harness.on_select(move |row, gesture| {
            selecting.borrow_mut().push(row);
            gesturing.borrow_mut().push(gesture);
        });
        let requested = Rc::new(RefCell::new(Vec::new()));
        let asking = requested.clone();
        let answer = model.clone();
        harness.on_tree_requested(move |row, action| {
            asking.borrow_mut().push((row, action));
            if let (Some(tree), Ok(row)) = (&tree, usize::try_from(row)) {
                let mut tree = tree.borrow_mut();
                tree.apply(row, action);
                answer.set_vec(tree_rows(&tree));
            }
        });
        wire_harness(&harness, &harness_columns());
        show(&mut headless, &harness);
        Self {
            headless,
            harness,
            rows: model,
            selected,
            gestures,
            requested,
        }
    }
}

/// The test tree on screen, its requests answered, the cursor put on Projects by a click.
fn on_projects() -> Window {
    let mut window = open_tree();
    assert_eq!(
        window.harness.get_rows().row_count(),
        3,
        "the roots are shown"
    );

    window.headless.click(NAME_X, row_y(0));
    window.headless.settle();
    assert_eq!(
        window.harness.get_cursor_row(),
        0,
        "a click puts the cursor on Projects"
    );
    window
}

/// The test tree with its requests answered, nothing pressed.
fn open_tree() -> Window {
    let tree = Rc::new(RefCell::new(sample()));
    Window::open(tree_rows(&tree.borrow()), Some(tree.clone()))
}

/// The first and last columns of ink in the Name cell of the row at `slot`, before the Name's ground ends.
fn name_ink(window: &Window, slot: usize) -> Option<(usize, usize)> {
    let middle = row_y(slot);
    let top = (middle - ROW / 2.0) as usize + 1;
    let ground = window
        .headless
        .pixel((INSET + NAME_GROUND) as usize, middle as usize);
    window.headless.ink_columns(
        INSET as usize..(INSET + NAME_GROUND) as usize,
        top..top + ROW as usize - 2,
        ground,
    )
}

/// The screen answers; the cursor stays.
#[test]
fn right_arrow_on_a_closed_folder_opens_it() {
    let mut window = on_projects();
    window.headless.key(Key::RightArrow);
    assert_eq!(
        *window.requested.borrow().last().expect("a tree request"),
        (0, TableTreeAction::Expand),
        "→ asks to open the closed folder"
    );
    assert_eq!(
        window.harness.get_rows().row_count(),
        4,
        "src shows under Projects"
    );
    assert_eq!(
        window.harness.get_cursor_row(),
        0,
        "opening keeps the cursor"
    );
}

#[test]
fn right_arrow_on_an_open_folder_goes_to_its_first_child() {
    let mut window = on_projects();
    window.headless.key(Key::RightArrow);
    // The first child is the row below.
    window.headless.key(Key::RightArrow);
    assert_eq!(
        window.harness.get_cursor_row(),
        1,
        "→ on an open folder goes to src"
    );
}

#[test]
fn left_arrow_on_a_closed_folder_goes_to_its_parent() {
    let mut window = on_projects();
    window.headless.key(Key::RightArrow);
    window.headless.key(Key::RightArrow);
    window.headless.key(Key::LeftArrow);
    assert_eq!(
        window.harness.get_cursor_row(),
        0,
        "← on a closed folder goes to Projects"
    );
}

/// The screen answers; the cursor stays.
#[test]
fn left_arrow_on_an_open_folder_closes_it() {
    let mut window = on_projects();
    window.headless.key(Key::RightArrow);
    window.headless.key(Key::LeftArrow);
    assert_eq!(
        *window.requested.borrow().last().expect("a tree request"),
        (0, TableTreeAction::Collapse),
        "← asks to close the open folder"
    );
    assert_eq!(
        window.harness.get_rows().row_count(),
        3,
        "closing hides src again"
    );
}

#[test]
fn num_star_opens_everything_under_the_cursors_row() {
    let mut window = on_projects();
    window.headless.type_text("*");
    window.headless.settle();
    assert_eq!(
        *window.requested.borrow().last().expect("a tree request"),
        (0, TableTreeAction::ExpandAll),
        "* asks to open everything under Projects"
    );
    assert_eq!(
        window.harness.get_rows().row_count(),
        5,
        "src and its file show; target stays closed"
    );
}

#[test]
fn left_arrow_on_a_file_goes_to_its_parent() {
    let mut window = on_projects();
    window.headless.type_text("*");
    window.headless.settle();
    window.headless.key(Key::DownArrow);
    assert_eq!(window.harness.get_cursor_row(), 1, "↓ goes to src");
    window.headless.key(Key::DownArrow);
    assert_eq!(window.harness.get_cursor_row(), 2, "↓ goes to main.rs");
    window.headless.key(Key::LeftArrow);
    assert_eq!(
        window.harness.get_cursor_row(),
        1,
        "← on main.rs goes to its parent, src"
    );
}

/// A click on the chevron of Projects, the row at the top.
fn click_chevron(window: &mut Window) {
    window.headless.click(CHEVRON_X, row_y(0));
    window.headless.settle();
}

#[test]
fn a_chevron_press_opens_its_folder_and_selects_nothing() {
    let mut window = open_tree();
    click_chevron(&mut window);
    assert_eq!(
        *window.requested.borrow(),
        [(0, TableTreeAction::Expand)],
        "the chevron asks to open Projects"
    );
    assert!(
        window.selected.borrow().is_empty(),
        "the chevron selects nothing"
    );
    assert_eq!(
        window.harness.get_rows().row_count(),
        4,
        "src shows under Projects"
    );
}

#[test]
fn a_press_on_the_name_selects_the_row() {
    let mut window = open_tree();
    click_chevron(&mut window);
    window.headless.click(NAME_X, row_y(0));
    window.headless.settle();
    assert_eq!(
        *window.selected.borrow(),
        [0],
        "a press on the name selects the row"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`: a press on the chevron opens or closes its folder and nothing
/// else, so a double click there opens the folder and closes it again, and opens no item.
#[test]
fn a_double_click_on_a_chevron_opens_no_item() {
    let mut window = open_tree();
    window.headless.double_click(CHEVRON_X, row_y(0));
    window.headless.settle();
    assert_eq!(
        *window.requested.borrow(),
        [(0, TableTreeAction::Expand), (0, TableTreeAction::Collapse)],
        "each press on the chevron opens or closes Projects"
    );
    assert_eq!(
        window.harness.get_opened_row(),
        -1,
        "a double click on the chevron opens no item"
    );
}

#[test]
fn a_double_click_on_a_name_opens_its_item() {
    let mut window = open_tree();
    window.headless.double_click(NAME_X, row_y(0));
    window.headless.settle();
    assert_eq!(
        window.harness.get_opened_row(),
        0,
        "a double click on the name opens it"
    );
}

/// Three rows, the middle one being deleted.
fn open_with_a_pending_row() -> Window {
    let rows = vec![
        flat_row("first.bin", TableRowState::Normal, 0.0, ""),
        flat_row("deleting.bin", TableRowState::Pending, 0.4, "Deleting: 40%"),
        flat_row("last.bin", TableRowState::Normal, 0.0, ""),
    ];
    Window::open(rows, None)
}

fn click_name(window: &mut Window, slot: usize) {
    window.headless.click(NAME_X, row_y(slot));
    window.headless.settle();
}

#[test]
fn a_click_on_a_pending_row_selects_nothing() {
    let mut window = open_with_a_pending_row();
    click_name(&mut window, 1);
    assert!(
        window.selected.borrow().is_empty(),
        "a click on a pending row selects nothing"
    );
    assert_eq!(
        window.harness.get_cursor_row(),
        1,
        "the cursor may still stand on it"
    );
}

#[test]
fn space_on_a_pending_row_selects_nothing() {
    let mut window = open_with_a_pending_row();
    click_name(&mut window, 1);
    window.headless.key(Key::Space);
    assert!(
        window.selected.borrow().is_empty(),
        "Space on a pending row selects nothing"
    );
}

#[test]
fn the_rows_beside_a_pending_one_select_as_before() {
    let mut window = open_with_a_pending_row();
    click_name(&mut window, 1);
    window.headless.key(Key::Space);
    click_name(&mut window, 2);
    assert_eq!(
        *window.selected.borrow(),
        [2],
        "the other rows select as before"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`: the ring of a pending row takes the icon's place, with the same
/// gap before the name: the same name ends at the same x in a normal row and in a pending one.
#[test]
fn a_pending_ring_keeps_the_gap_before_the_name() {
    let rows = vec![
        flat_row("build.bin", TableRowState::Normal, 0.0, ""),
        flat_row("build.bin", TableRowState::Pending, 0.4, ""),
    ];
    let window = Window::open(rows, None);
    let name_end = |slot: usize| name_ink(&window, slot).map_or(0, |(_, last)| last);
    let (normal, pending) = (name_end(0), name_end(1));
    assert!(
        normal.abs_diff(pending) <= 1,
        "the pending row's name ends at {pending}, the normal one's at {normal}"
    );
}

/// A window with one pending row, and its ring's pixels.
fn open_with_a_pending_ring() -> Window {
    let rows = vec![flat_row("build.bin", TableRowState::Pending, 0.4, "")];
    Window::open(rows, None)
}

/// The ring sits after the Name's padding, the chevron's 16 px slot and the 4 px gap: 16 px square.
fn ring_pixels(window: &mut Window) -> Vec<[u8; 4]> {
    let left = (INSET + CELL_PAD + RING + ICON_GAP) as usize;
    let top = (row_y(0) - RING / 2.0) as usize;
    window.headless.request_redraw();
    window.headless.frame();
    window
        .headless
        .pixels_in(left..left + RING as usize, top..top + RING as usize)
}

/// How many pixels differ between two looks at the ring.
fn changed(a: &[[u8; 4]], b: &[[u8; 4]]) -> usize {
    a.iter().zip(b).filter(|(p, q)| p != q).count()
}

/// `crates/dome-ui/ui/components/table/table.slint`, `docs/slint.md` › Motion: a pending row's ring turns while it
/// waits, one turn every `Motion.spin`: its pixels differ between two frames a quarter turn apart.
#[test]
fn a_pending_ring_turns() {
    let mut window = open_with_a_pending_ring();
    let before = ring_pixels(&mut window);
    window.headless.wait(QUARTER_SPIN);
    let moved = changed(&ring_pixels(&mut window), &before);
    assert!(moved > 0, "the ring turns: {moved} pixels changed");
}

#[test]
fn a_pending_ring_stays_still_with_reduced_motion() {
    let mut window = open_with_a_pending_ring();
    // Reduced motion is turned on while the ring is part way round.
    window.headless.wait(QUARTER_SPIN);
    window.harness.set_reduced(true);
    window.headless.settle();
    let still = ring_pixels(&mut window);
    window.headless.wait(QUARTER_SPIN);
    let moved = changed(&ring_pixels(&mut window), &still);
    assert_eq!(moved, 0, "with reduced motion the ring stays");
}

#[test]
fn the_name_tooltip_is_the_one_the_screen_gave() {
    let rows = vec![
        flat_row("first.bin", TableRowState::Normal, 0.0, ""),
        flat_row("deleting.bin", TableRowState::Pending, 0.4, "Deleting: 40%"),
    ];
    let mut window = Window::open(rows, None);
    // Read as the bubble drawn, not as the string the table would hand over.
    window.headless.hover(NAME_X, row_y(0));
    window.headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&window.harness).unwrap_or_default(),
        "",
        "a Name with no words of the screen and not cut says nothing"
    );

    window.headless.hover(NAME_X, row_y(1));
    window.headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&window.harness).unwrap_or_default(),
        "Deleting: 40%",
        "the Name shows the tooltip the screen gave"
    );
}

#[test]
fn an_empty_table_shows_its_empty_state() {
    let mut window = Window::open(Vec::new(), None);
    assert!(
        window.harness.get_empty_shown(),
        "no row, the EmptyState shows"
    );

    window
        .rows
        .set_vec(vec![flat_row("only.bin", TableRowState::Normal, 0.0, "")]);
    window.headless.settle();
    assert!(
        !window.harness.get_empty_shown(),
        "a row, the EmptyState is gone"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`, special entries: each kind of row draws its own icon in the icon's
/// slot (a folder, a file, a junction's `folder-symlink`, a file link's `file-symlink`, an online-only file's `cloud`,
/// an unreadable folder's `folder-lock`), every one of them ink and no two alike.
#[test]
fn each_special_entry_draws_its_own_icon() {
    let kinds = [
        TableEntryKind::Folder,
        TableEntryKind::File,
        TableEntryKind::FolderLink,
        TableEntryKind::FileLink,
        TableEntryKind::OnlineFile,
        TableEntryKind::UnreadableFolder,
    ];
    let rows: Vec<TableRow> = kinds
        .iter()
        .map(|&kind| TableRow {
            kind,
            ..flat_row("a", TableRowState::Normal, 0.0, "")
        })
        .collect();
    let window = Window::open(rows, None);
    // The icon's 16 px square: after the Name's padding, the chevron's slot and the gap.
    let left = (INSET + CELL_PAD + RING + ICON_GAP) as usize;
    let icon = |slot: usize| {
        let top = (row_y(slot) - RING / 2.0) as usize;
        window
            .headless
            .pixels_in(left..left + RING as usize, top..top + RING as usize)
    };
    let icons: Vec<_> = (0..kinds.len()).map(icon).collect();
    for (slot, pixels) in icons.iter().enumerate() {
        let ground = window
            .headless
            .pixel((INSET + NAME_GROUND) as usize, row_y(slot) as usize);
        assert!(
            pixels.iter().any(|&p| p != ground),
            "{:?} draws an icon",
            kinds[slot]
        );
        for (other, others) in icons.iter().enumerate().skip(slot + 1) {
            assert_ne!(
                pixels, others,
                "{:?} and {:?} draw the same icon",
                kinds[slot], kinds[other]
            );
        }
    }
}

/// Three rows, each with one special badge.
fn open_with_badges() -> Window {
    let badged = |badge| TableRow {
        badges: ModelRc::new(VecModel::from(vec![badge])),
        ..flat_row("a", TableRowState::Normal, 0.0, "")
    };
    let mut window = Window::open(
        vec![
            badged(TableBadge::HardLink),
            badged(TableBadge::OnlineContent),
            badged(TableBadge::Unreadable),
        ],
        None,
    );
    // The badges' words are found in the source language, whatever this machine's.
    slint::select_bundled_translation("en").expect("English is the source");
    window.headless.settle();
    window
}

/// The icon inside the badge named `label`, if it has one.
fn icon_in(window: &Window, label: &str) -> Option<ElementHandle> {
    ElementHandle::find_by_accessible_label(&window.harness, label)
        .next()
        .unwrap_or_else(|| panic!("the «{label}» badge"))
        .query_descendants()
        .match_type_name("Icon")
        .find_first()
}

/// `crates/dome-ui/ui/components/table/table.slint`, special entries: an unreadable folder's lock is its row's icon.
#[test]
fn the_unreadable_badge_is_text_alone() {
    let window = open_with_badges();
    assert!(
        icon_in(&window, "unreadable").is_none(),
        "the unreadable badge is text alone: its folder has the lock"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`, special entries: the hard link's badge carries `link-2`.
#[test]
fn the_hard_link_badge_carries_a_small_icon() {
    let window = open_with_badges();
    let badge_icon = icon_in(&window, "hard link").expect("the hard link's badge has an icon");
    assert_eq!(
        badge_icon.size().width,
        ICON_SM,
        "a 12 px icon, as a badge's"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`, special entries: a folder holding online-only files carries a
/// 12 px `cloud` a screen reader names.
#[test]
fn a_folder_holding_online_only_files_has_a_named_cloud() {
    let window = open_with_badges();
    let cloud: Vec<_> =
        ElementHandle::find_by_accessible_label(&window.harness, "holds online-only files")
            .collect();
    assert_eq!(
        cloud.len(),
        1,
        "only the folder holding online-only files has the cloud"
    );
    assert_eq!(cloud[0].accessible_role(), Some(AccessibleRole::Image));
    assert_eq!(
        cloud[0].size().width,
        ICON_SM,
        "a 12 px cloud (`crates/dome-ui/ui/components/table/table.slint`)"
    );
}

/// `docs/slint.md` › Icons: `icon-sm`, the icon inside badges.
const ICON_SM: f32 = 12.0;

/// The swatch's colour in the test (a category shade), and the square's side and place in the Name
/// (`crates/ui/ui/file-types-panel.slint`, `crates/dome-ui/ui/components/table/table.slint`): after the Name's padding,
/// the chevron's 16 px slot and the 4 px gap, centred on the row.
const SWATCH: [u8; 3] = [0xe6, 0x8e, 0xbb];
const SWATCH_SIDE: f32 = 10.0;
const SWATCH_LEFT: f32 = INSET + CELL_PAD + 16.0 + 4.0;

/// Whether the pixel at (`x`, `y`) is the swatch's colour.
fn is_swatch(window: &Window, x: f32, y: f32) -> bool {
    let pixel = window.headless.pixel(x as usize, y as usize);
    pixel.iter().zip(SWATCH).all(|(&a, b)| a.abs_diff(b) <= 2)
}

/// A swatch row over a file row.
fn open_with_a_swatch() -> Window {
    let swatch_row = TableRow {
        kind: TableEntryKind::Swatch,
        swatch: Color::from_rgb_u8(SWATCH[0], SWATCH[1], SWATCH[2]),
        ..flat_row(".mp4", TableRowState::Normal, 0.0, "")
    };
    Window::open(
        vec![
            swatch_row,
            flat_row("movie.mp4", TableRowState::Normal, 0.0, ""),
        ],
        None,
    )
}

#[test]
fn a_swatch_row_draws_a_colour_square_in_place_of_an_icon() {
    let window = open_with_a_swatch();
    let (middle, top) = (row_y(0), row_y(0) - SWATCH_SIDE / 2.0);
    let (x0, x1) = (SWATCH_LEFT, SWATCH_LEFT + SWATCH_SIDE);
    assert!(
        is_swatch(&window, x0 + SWATCH_SIDE / 2.0, middle),
        "the square has the row's colour"
    );
    // Its 10 px side: the first and the last pixel in, the next ones out.
    assert!(is_swatch(&window, x0 + 1.0, middle) && is_swatch(&window, x1 - 1.0, middle));
    assert!(!is_swatch(&window, x0 - 2.0, middle) && !is_swatch(&window, x1 + 1.0, middle));
    assert!(is_swatch(&window, x0 + 5.0, top + 1.0) && is_swatch(&window, x0 + 5.0, top + 9.0));
    assert!(!is_swatch(&window, x0 + 5.0, top - 1.0) && !is_swatch(&window, x0 + 5.0, top + 11.0));
}

#[test]
fn a_file_row_beside_a_swatch_keeps_its_icon() {
    let window = open_with_a_swatch();
    let x0 = SWATCH_LEFT;
    // No square, ink in the 16 px icon slot (as wide as the ring) where the square sits above, then the bare 6 px gap
    // before its name. Without the icon the name would start in the slot.
    assert!(!is_swatch(&window, x0 + 5.0, row_y(1)));
    let ground = window
        .headless
        .pixel((INSET + NAME_GROUND) as usize, row_y(1) as usize);
    let icon_rows = (row_y(1) - RING / 2.0) as usize..(row_y(1) + RING / 2.0) as usize;
    let ink = |from: f32, to: f32| {
        window
            .headless
            .ink_columns(from as usize..to as usize, icon_rows.clone(), ground)
    };
    assert!(
        ink(x0, x0 + RING).is_some(),
        "a file row beside it keeps its icon"
    );
    // The whole gap: the name's first glyph ("m") starts on its origin or after it, never before.
    assert_eq!(
        ink(x0 + RING, x0 + RING + NAME_GAP),
        None,
        "the icon's slot, not the name, holds that ink"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`, `TableNameView`: the Name is indented by `indent` (16) for each level
/// of depth: the same file one level deeper starts its ink 16 px further right.
#[test]
fn each_level_indents_the_name() {
    let at_depth = |depth: i32, parent: i32| TableRow {
        depth,
        parent,
        ..flat_row("a.txt", TableRowState::Normal, 0.0, "")
    };
    let window = Window::open(vec![at_depth(0, -1), at_depth(1, 0), at_depth(2, 1)], None);
    let ink_start = |slot: usize| name_ink(&window, slot).map_or(0, |(first, _)| first);
    let starts = [ink_start(0), ink_start(1), ink_start(2)];
    assert_eq!(
        [starts[1] - starts[0], starts[2] - starts[1]],
        [INDENT as usize; 2],
        "each level starts {INDENT} px further: {starts:?}"
    );
}

/// `docs/slint.md` › Sizes and density, normal density: a tree level's indent.
const INDENT: f32 = 16.0;

/// The Name's band of the row at `slot`, as drawn.
fn name_band(window: &Window, slot: usize) -> Vec<[u8; 4]> {
    let top = (row_y(slot) - ROW / 2.0) as usize + 1;
    window.headless.pixels_in(
        INSET as usize..(INSET + NAME_GROUND) as usize,
        top..top + ROW as usize - 2,
    )
}

/// The Name's ground of the row at `slot`.
fn ground_of(window: &Window, slot: usize) -> [u8; 4] {
    window
        .headless
        .pixel((INSET + NAME_GROUND) as usize, row_y(slot) as usize)
}

/// § 6.5: a cut row fades until it is pasted: the same name, drawn otherwise than in a normal row.
#[test]
fn a_cut_row_is_faded_until_pasted() {
    let window = Window::open(
        vec![
            flat_row("build.bin", TableRowState::Normal, 0.0, ""),
            flat_row("build.bin", TableRowState::Cut, 0.0, ""),
        ],
        None,
    );
    assert_ne!(
        name_band(&window, 0),
        name_band(&window, 1),
        "the cut row is faded"
    );
}

/// § 6.1 «Nested items»: an item inside a selected folder has a highlight of its own, lighter than a selected row's.
#[test]
fn an_included_row_has_a_lighter_highlight_than_a_selected_one() {
    let selected = TableRow {
        selected: true,
        ..flat_row("a.bin", TableRowState::Normal, 0.0, "")
    };
    let window = Window::open(
        vec![
            flat_row("a.bin", TableRowState::Normal, 0.0, ""),
            flat_row("a.bin", TableRowState::Included, 0.0, ""),
            selected,
        ],
        None,
    );
    let (normal, included, chosen) = (
        ground_of(&window, 0),
        ground_of(&window, 1),
        ground_of(&window, 2),
    );
    assert_ne!(included, normal, "an included row is highlighted");
    assert_ne!(included, chosen, "not as a selected one");
}

/// Table 1: off, the table takes no click and no key, and it is faded.
#[test]
fn a_disabled_table_takes_no_pointer_no_keys_and_is_faded() {
    let mut window = open_with_a_pending_row();
    let drawn = name_band(&window, 0);
    window.harness.set_table_enabled(false);
    window.headless.settle();
    assert_ne!(name_band(&window, 0), drawn, "faded");
    click_name(&mut window, 0);
    window.headless.key(Key::DownArrow);
    window.headless.click(NAME_X, INSET + HEADER / 2.0);
    window.headless.settle();
    assert!(window.selected.borrow().is_empty(), "no row selected");
    assert_eq!(window.harness.get_cursor_row(), -1, "no cursor");
    assert_eq!(window.harness.get_sorted_column(), -1, "no sort");
}

/// `docs/slint.md` › Accessibility and languages: a row is named by its name, its kind and its other cells, and
/// described by its level and its state; a folder says whether it is open.
#[test]
fn a_row_says_its_name_kind_cells_level_and_state() {
    let users = TableRow {
        kind: TableEntryKind::Folder,
        depth: 1,
        parent: 0,
        state: TableRowState::Included,
        ..kit_table::flat_row(
            ModelRc::new(VecModel::from(vec![
                cell("Users".to_owned(), InkTone::Normal),
                TableCell {
                    unit: SharedString::from("GB"),
                    ..cell("310".to_owned(), InkTone::Normal)
                },
            ])),
            false,
        )
    };
    let projects = TableRow {
        kind: TableEntryKind::Folder,
        expandable: true,
        expanded: true,
        ..flat_row("Projects", TableRowState::Normal, 0.0, "")
    };
    let mut window = Window::open(vec![projects, users], None);
    window.harness.set_tree(true);
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    window.headless.settle();
    let users = only(
        &window.harness,
        "Users, folder, 310 GB",
        AccessibleRole::ListItem,
    );
    assert_eq!(
        users.accessible_description().unwrap_or_default(),
        "level 2, already included"
    );
    let projects = only(
        &window.harness,
        "Projects, folder",
        AccessibleRole::ListItem,
    );
    assert_eq!(
        projects.accessible_expanded(),
        Some(true),
        "an open folder says so"
    );
}

/// The focus stays on the table: it describes the cursor's row whole, so each move of the keys is heard with the row's
/// state (Table 2 of the component QA, round 2); a flat list's row says no level.
#[test]
fn the_table_describes_the_cursor_row() {
    let mut window = open_with_a_pending_row();
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    click_name(&mut window, 0);
    window.headless.key(Key::DownArrow);
    window.headless.settle();
    let table = only(&window.harness, "Test rows", AccessibleRole::Table);
    assert_eq!(
        table.accessible_description().unwrap_or_default(),
        "deleting.bin, file, in progress"
    );
}

/// `docs/slint.md` › Accessibility and languages («…, expanded, level 2»): the cursor's folder says whether it is open,
/// then its level in the tree.
#[test]
fn the_table_says_whether_the_cursors_folder_is_open_and_its_level() {
    let mut window = on_projects();
    slint::select_bundled_translation("en").expect("English is the source");
    window.headless.settle();
    let said = |window: &Window| {
        only(&window.harness, "Test rows", AccessibleRole::Table)
            .accessible_description()
            .unwrap_or_default()
    };
    assert_eq!(said(&window), "Projects, folder, collapsed, level 1");
    window.headless.key(Key::RightArrow);
    window.headless.settle();
    assert_eq!(said(&window), "Projects, folder, expanded, level 1");
}

/// QA round 3: a file at the top of a tree has no parent and opens nothing, and still says its level, as the folders
/// beside it do (whether the rows are a tree is the table's fact, not the row's).
#[test]
fn a_top_level_file_in_a_tree_says_its_level() {
    let mut window = open_tree();
    slint::select_bundled_translation("en").expect("English is the source");
    // The roots: Projects, target, readme.md.
    click_name(&mut window, 2);
    let table = only(&window.harness, "Test rows", AccessibleRole::Table);
    assert_eq!(
        table.accessible_description().unwrap_or_default(),
        "readme.md, file, level 1"
    );
}

/// Table 6 of the component QA, round 2: a row of a flat list (no parent, nothing to open) says no «level 1», only its
/// state.
#[test]
fn a_flat_lists_row_says_no_level() {
    let mut window = open_with_a_pending_row();
    slint::select_bundled_translation("en").expect("English is the source");
    window.headless.settle();
    let described = |label: &str| {
        only(&window.harness, label, AccessibleRole::ListItem)
            .accessible_description()
            .unwrap_or_default()
    };
    assert_eq!(described("deleting.bin, file"), "in progress");
    assert_eq!(described("first.bin, file"), "", "a plain row: nothing");
}

/// Explorer's type-ahead: a letter goes to the next row whose name starts with it and selects it; the same letter
/// again goes on to the next.
#[test]
fn a_letter_goes_to_the_next_row_starting_with_it() {
    let mut window = Window::open(
        vec![
            flat_row("alpha.bin", TableRowState::Normal, 0.0, ""),
            flat_row("beta.bin", TableRowState::Normal, 0.0, ""),
            flat_row("bravo.bin", TableRowState::Normal, 0.0, ""),
        ],
        None,
    );
    click_name(&mut window, 0);
    window.headless.type_text("b");
    window.headless.settle();
    assert_eq!(window.harness.get_cursor_row(), 1, "b: beta.bin");
    window.headless.type_text("b");
    window.headless.settle();
    assert_eq!(window.harness.get_cursor_row(), 2, "b again: bravo.bin");
    assert_eq!(window.selected.borrow().last(), Some(&2), "and selects it");
}

/// Three names that start alike, for the letters typed one after the other.
fn open_alike_names() -> Window {
    let mut window = Window::open(
        vec![
            flat_row("alpha.bin", TableRowState::Normal, 0.0, ""),
            flat_row("my.bin", TableRowState::Normal, 0.0, ""),
            flat_row("my files.bin", TableRowState::Normal, 0.0, ""),
            flat_row("myth.bin", TableRowState::Normal, 0.0, ""),
        ],
        None,
    );
    click_name(&mut window, 0);
    window
}

/// Explorer's type-ahead: letters typed together go to the next name that starts with all of them.
#[test]
fn letters_typed_together_go_to_the_name_starting_with_them() {
    let mut window = open_alike_names();
    window.headless.type_keys("myt");
    assert_eq!(window.harness.get_cursor_row(), 3, "«myt»: myth.bin");
}

/// After `Motion.typeahead-reset` without a letter, the next one starts a new search.
#[test]
fn a_letter_after_the_reset_starts_a_new_search() {
    let mut window = open_alike_names();
    window.headless.type_keys("m");
    assert_eq!(window.harness.get_cursor_row(), 1, "«m»: my.bin");
    window.headless.wait(PAST_TYPEAHEAD_RESET);
    window.headless.type_keys("a");
    assert_eq!(
        window.harness.get_cursor_row(),
        0,
        "«a» alone, not «ma»: alpha.bin"
    );
}

/// A Space while letters are being typed is one of them (a name with a space), not the selection's Space.
#[test]
fn a_space_while_typing_is_part_of_the_name() {
    let mut window = open_alike_names();
    window.headless.type_keys("my f");
    assert_eq!(window.harness.get_cursor_row(), 2, "«my f»: my files.bin");
}

/// A row the file system works on is reached by letters but not selected, as by a click.
#[test]
fn a_pending_row_reached_by_letters_is_not_selected() {
    let mut window = open_with_a_pending_row();
    click_name(&mut window, 0);
    window.headless.type_keys("d");
    assert_eq!(window.harness.get_cursor_row(), 1, "«d»: deleting.bin");
    assert_eq!(
        *window.selected.borrow(),
        [0],
        "the pending row is not selected: only the click asked"
    );
}

/// § 6.1: Ctrl+A selects the items of the cursor's level; in a tree the table asks for that level, which the app
/// answers with the cursor row's siblings (`dome_ui::table::TableSelection::select_level`), not every row.
#[test]
fn ctrl_a_in_a_tree_asks_for_the_cursors_level() {
    let mut window = on_projects();
    window.headless.press_text_with(Key::Control, "a");
    window.headless.settle();
    assert_eq!(
        window.gestures.borrow().last(),
        Some(&TableGesture::Level),
        "Ctrl+A in a tree: the cursor's level"
    );
}

/// § 6.6: the empty table takes the EmptyState's description and action, and says nothing while the rows are coming.
#[test]
fn an_empty_table_takes_an_action_and_hides_while_busy() {
    let mut window = Window::open(Vec::new(), None);
    window
        .harness
        .set_empty_action(SharedString::from("Clear search"));
    window.headless.settle();
    press_button(&mut window.headless, &window.harness, "Clear search");
    assert_eq!(
        window.harness.get_empty_actions(),
        1,
        "the action is the screen's"
    );
    window.harness.set_busy(true);
    window.headless.settle();
    assert!(
        !window.harness.get_empty_shown(),
        "busy: no «No matches» yet"
    );
}

/// § 6.6 «Nothing passes»: «Change the filters · Clear filters», the second action passed to the EmptyState.
#[test]
fn an_empty_tables_second_action_is_the_screens() {
    let mut window = Window::open(Vec::new(), None);
    window
        .harness
        .set_empty_action(SharedString::from("Change the filters"));
    window
        .harness
        .set_empty_second_action(SharedString::from("Clear filters"));
    window.headless.settle();
    press_button(&mut window.headless, &window.harness, "Clear filters");
    assert_eq!(window.harness.get_empty_second_actions(), 1, "the second");
    assert_eq!(window.harness.get_empty_actions(), 0, "not the first");
}

/// A sideways swipe or Shift+wheel moves the columns when they are wider than the table.
#[test]
fn shift_and_the_wheel_move_the_columns_sideways() {
    let mut window = open_with_a_pending_row();
    window.harness.set_table_width(NAME_GROUND + HEADER * 4.0);
    window.headless.settle();
    assert!(
        window.harness.get_scrolls_sideways(),
        "the columns overflow"
    );
    window
        .headless
        .wheel_with(Key::Shift, NAME_X, row_y(0), -HEADER);
    window.headless.settle();
    assert!(window.harness.get_scroll_x() > 0.0, "the columns moved");
}
