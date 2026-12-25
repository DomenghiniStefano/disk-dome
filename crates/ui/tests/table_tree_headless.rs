//! The Table's tree, its pending rows, its Name tooltip and its empty state off screen
//! (`crates/dome-ui/ui/components/table/table.slint`), on the test window `KitTableHarness` over a small tree the test
//! builds: → opens a closed folder and then goes to its first child, ← closes an open one and otherwise goes to the
//! parent, Num * opens everything under the cursor's row; a chevron press opens its folder and selects nothing; a row
//! being worked on is not selectable and its ring turns, still with reduced motion; the
//! Name's tooltip is the one the screen gave; an empty table shows its EmptyState; each special entry has its icon.

#![cfg(feature = "kit")]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use diskdome_ui::design_system;
use diskdome_ui::generated::{
    InkTone, KitTableHarness, TableBadge, TableCell, TableEntryKind, TableRow, TableRowState,
    TableTreeAction,
};
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Where the harness puts the table: x = y = `space-32`.
const INSET: f32 = 32.0;
/// `docs/slint.md` › Sizes and density, normal density: rows 22, the header 24; the Name's padding 6 and its indent 16
/// per level (`crates/dome-ui/ui/components/table/table.slint`).
const ROW: f32 = 22.0;
const HEADER: f32 = 24.0;
const CELL_PAD: f32 = 6.0;
/// `crates/dome-ui/ui/components/table/table-name.slint`: the progress ring is 16 px, like the icon (and the chevron's
/// slot) it replaces, 4 px after the chevron's slot (`space-4`); the name starts 6 px after the icon (`label-gap`, icon ↔
/// text).
const RING: f32 = 16.0;
const ICON_GAP: f32 = 4.0;
const NAME_GAP: f32 = 6.0;
/// A quarter of the ring's 1 s turn (`Motion.spin`).
const QUARTER_TURN: Duration = Duration::from_millis(250);

/// A point on the row's name, well inside the Name.
const NAME_X: f32 = INSET + 60.0;
/// The middle of the chevron of a top-level row: its 16 px slot after the Name's padding.
const CHEVRON_X: f32 = INSET + CELL_PAD + 8.0;
/// A point in the Name (300 wide) right of any short name: the row's own ground.
const NAME_GROUND: f32 = 200.0;

/// The middle of the row drawn `slot` rows under the header.
fn row_y(slot: i32) -> f32 {
    INSET + HEADER + slot as f32 * ROW + ROW / 2.0
}

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// One entry of the test tree: its parent by index, whether it is a folder, and whether it is open.
struct Entry {
    name: &'static str,
    parent: Option<usize>,
    folder: bool,
    open: bool,
}

/// The test tree, in the order the screen lists it (a child after its parent, depth first).
struct Tree {
    entries: Vec<Entry>,
}

impl Tree {
    /// Projects / src / main.rs, target / debug, readme.md: the roots are Projects, target and readme.md.
    fn sample() -> Self {
        let entry = |name, parent, folder, open| Entry {
            name,
            parent,
            folder,
            open,
        };
        Self {
            entries: vec![
                entry("Projects", None, true, false),
                entry("src", Some(0), true, false),
                entry("main.rs", Some(1), false, false),
                entry("target", None, true, false),
                entry("debug", Some(3), true, false),
                entry("readme.md", None, false, false),
            ],
        }
    }

    fn shown(&self, index: usize) -> bool {
        match self.entries[index].parent {
            None => true,
            Some(parent) => self.entries[parent].open && self.shown(parent),
        }
    }

    fn depth(&self, index: usize) -> i32 {
        match self.entries[index].parent {
            None => 0,
            Some(parent) => 1 + self.depth(parent),
        }
    }

    fn has_children(&self, index: usize) -> bool {
        self.entries.iter().any(|entry| entry.parent == Some(index))
    }

    /// The entries in view, in order.
    fn visible(&self) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&index| self.shown(index))
            .collect()
    }

    /// The rows as the screen gives them: the visible entries, each with its depth and its parent's row.
    fn rows(&self) -> Vec<TableRow> {
        let visible = self.visible();
        visible
            .iter()
            .map(|&index| {
                let entry = &self.entries[index];
                let parent = entry
                    .parent
                    .and_then(|parent| visible.iter().position(|&shown| shown == parent))
                    .map_or(-1, |row| row as i32);
                TableRow {
                    cells: name_cells(entry.name, ""),
                    selected: false,
                    depth: self.depth(index),
                    parent,
                    expandable: entry.folder && self.has_children(index),
                    expanded: entry.open,
                    kind: kind_of(entry.folder),
                    swatch: Color::default(),
                    state: TableRowState::Normal,
                    progress: 0.0,
                    after: SharedString::default(),
                    badges: ModelRc::new(VecModel::from(Vec::new())),
                }
            })
            .collect()
    }

    /// Does what the tree asks for the row `row` in view.
    fn apply(&mut self, row: usize, action: TableTreeAction) {
        let index = self.visible()[row];
        match action {
            TableTreeAction::Expand => self.entries[index].open = true,
            TableTreeAction::Collapse => self.entries[index].open = false,
            TableTreeAction::ExpandAll => self.open_under(index),
        }
    }

    /// Opens `index` and every folder under it.
    fn open_under(&mut self, index: usize) {
        self.entries[index].open = true;
        let children: Vec<usize> = (0..self.entries.len())
            .filter(|&child| self.entries[child].parent == Some(index))
            .collect();
        for child in children {
            if self.entries[child].folder {
                self.open_under(child);
            }
        }
    }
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
        text: SharedString::from(text),
        tone: InkTone::Normal,
        tooltip: SharedString::from(tooltip),
        unit: SharedString::default(),
        share: 0.0,
        actions: ModelRc::default(),
    };
    ModelRc::new(VecModel::from(vec![name]))
}

/// A flat row, not in a tree, in the given state.
fn flat_row(text: &str, state: TableRowState, progress: f32, tooltip: &str) -> TableRow {
    TableRow {
        cells: name_cells(text, tooltip),
        selected: false,
        depth: 0,
        parent: -1,
        expandable: false,
        expanded: false,
        kind: TableEntryKind::File,
        swatch: Color::default(),
        state,
        progress,
        after: SharedString::default(),
        badges: ModelRc::new(VecModel::from(Vec::new())),
    }
}

/// A harness over `rows`, with its columns, and the lists its callbacks fill: the selections it was asked for, and the
/// tree requests it made (answered by `tree`, when one is given).
struct Window {
    headless: Headless,
    harness: KitTableHarness,
    rows: Rc<VecModel<TableRow>>,
    selected: Rc<RefCell<Vec<i32>>>,
    requested: Rc<RefCell<Vec<(i32, TableTreeAction)>>>,
}

impl Window {
    fn open(rows: Vec<TableRow>, tree: Option<Rc<RefCell<Tree>>>) -> Self {
        let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
        let harness = KitTableHarness::new().expect("the harness compiles");
        design_system::install(&harness);
        let model = Rc::new(VecModel::from(rows));
        harness.set_rows(ModelRc::from(model.clone()));
        let selected = Rc::new(RefCell::new(Vec::new()));
        let selecting = selected.clone();
        harness.on_select(move |row, _gesture| selecting.borrow_mut().push(row));
        let requested = Rc::new(RefCell::new(Vec::new()));
        let asking = requested.clone();
        let answer = model.clone();
        harness.on_tree_requested(move |row, action| {
            asking.borrow_mut().push((row, action));
            if let (Some(tree), Ok(row)) = (&tree, usize::try_from(row)) {
                let mut tree = tree.borrow_mut();
                tree.apply(row, action);
                answer.set_vec(tree.rows());
            }
        });
        wire_harness(&harness, &harness_columns());
        harness.show().expect("the harness shows off screen");
        settle(&mut headless);
        Self {
            headless,
            harness,
            rows: model,
            selected,
            requested,
        }
    }

    fn settle(&mut self) {
        settle(&mut self.headless);
    }
}

#[test]
fn the_tree_opens_closes_and_moves_with_the_keys() {
    let tree = Rc::new(RefCell::new(Tree::sample()));
    let mut window = Window::open(tree.borrow().rows(), Some(tree.clone()));
    assert_eq!(
        window.harness.get_rows().row_count(),
        3,
        "the roots are shown"
    );

    window.headless.click(NAME_X, row_y(0));
    window.settle();
    assert_eq!(
        window.harness.get_cursor_row(),
        0,
        "a click puts the cursor on Projects"
    );

    // → on a closed folder opens it: the screen answers, the cursor stays.
    window.headless.press_key(Key::RightArrow);
    window.settle();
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

    // → on an open folder goes to its first child, the row below.
    window.headless.press_key(Key::RightArrow);
    window.settle();
    assert_eq!(
        window.harness.get_cursor_row(),
        1,
        "→ on an open folder goes to src"
    );

    // ← on a closed folder goes to its parent.
    window.headless.press_key(Key::LeftArrow);
    window.settle();
    assert_eq!(
        window.harness.get_cursor_row(),
        0,
        "← on a closed folder goes to Projects"
    );

    // ← on an open folder closes it: the screen answers, the cursor stays.
    window.headless.press_key(Key::LeftArrow);
    window.settle();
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

    // Num * opens everything under the cursor's row.
    window.headless.type_text("*");
    window.settle();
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

    // ← on a file goes to its parent, src.
    window.headless.press_key(Key::DownArrow);
    window.settle();
    assert_eq!(window.harness.get_cursor_row(), 1, "↓ goes to src");
    window.headless.press_key(Key::DownArrow);
    window.settle();
    assert_eq!(window.harness.get_cursor_row(), 2, "↓ goes to main.rs");
    window.headless.press_key(Key::LeftArrow);
    window.settle();
    assert_eq!(
        window.harness.get_cursor_row(),
        1,
        "← on main.rs goes to its parent, src"
    );
}

#[test]
fn a_chevron_press_opens_its_folder_and_selects_nothing() {
    let tree = Rc::new(RefCell::new(Tree::sample()));
    let mut window = Window::open(tree.borrow().rows(), Some(tree.clone()));

    window.headless.click(CHEVRON_X, row_y(0));
    window.settle();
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

    // A press on the Name selects as before.
    window.headless.click(NAME_X, row_y(0));
    window.settle();
    assert_eq!(
        *window.selected.borrow(),
        [0],
        "a press on the name selects the row"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`: a press on the chevron opens or closes its folder and nothing
/// else, so a double click there opens the folder and closes it again, and opens no item. A double click on the name
/// opens it.
#[test]
fn a_double_click_on_a_chevron_opens_no_item() {
    let tree = Rc::new(RefCell::new(Tree::sample()));
    let mut window = Window::open(tree.borrow().rows(), Some(tree.clone()));

    window.headless.double_click(CHEVRON_X, row_y(0));
    window.settle();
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

    window.headless.double_click(NAME_X, row_y(0));
    window.settle();
    assert_eq!(
        window.harness.get_opened_row(),
        0,
        "a double click on the name opens it"
    );
}

#[test]
fn a_pending_row_is_not_selectable() {
    let rows = vec![
        flat_row("first.bin", TableRowState::Normal, 0.0, ""),
        flat_row("deleting.bin", TableRowState::Pending, 0.4, "Deleting: 40%"),
        flat_row("last.bin", TableRowState::Normal, 0.0, ""),
    ];
    let mut window = Window::open(rows, None);

    window.headless.click(NAME_X, row_y(1));
    window.settle();
    assert!(
        window.selected.borrow().is_empty(),
        "a click on a pending row selects nothing"
    );
    assert_eq!(
        window.harness.get_cursor_row(),
        1,
        "the cursor may still stand on it"
    );

    window.headless.press_key(Key::Space);
    window.settle();
    assert!(
        window.selected.borrow().is_empty(),
        "Space on a pending row selects nothing"
    );

    window.headless.click(NAME_X, row_y(2));
    window.settle();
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
    let name_end = |slot: i32| {
        let middle = row_y(slot);
        let top = (middle - ROW / 2.0) as usize + 1;
        let ground = window
            .headless
            .pixel((INSET + NAME_GROUND) as usize, middle as usize);
        window
            .headless
            .ink_columns(
                INSET as usize..(INSET + NAME_GROUND) as usize,
                top..top + ROW as usize - 2,
                ground,
            )
            .map_or(0, |(_, last)| last)
    };
    let (normal, pending) = (name_end(0), name_end(1));
    assert!(
        normal.abs_diff(pending) <= 1,
        "the pending row's name ends at {pending}, the normal one's at {normal}"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`, `docs/slint.md` › Motion: a pending row's ring turns while it
/// waits, one turn every `Motion.spin`, and stays still with reduced motion: its pixels differ between two frames a
/// quarter turn apart, then do not.
#[test]
fn a_pending_ring_turns_unless_motion_is_reduced() {
    let rows = vec![flat_row("build.bin", TableRowState::Pending, 0.4, "")];
    let mut window = Window::open(rows, None);
    // The ring sits after the Name's padding, the chevron's 16 px slot and the 4 px gap: 16 px square.
    let left = (INSET + CELL_PAD + RING + ICON_GAP) as usize;
    let top = (row_y(0) - RING / 2.0) as usize;
    let ring = |window: &mut Window| {
        window.headless.request_redraw();
        window.headless.frame();
        (top..top + RING as usize)
            .flat_map(|y| (left..left + RING as usize).map(move |x| (x, y)))
            .map(|(x, y)| window.headless.pixel(x, y))
            .collect::<Vec<_>>()
    };
    let changed = |a: &[[u8; 4]], b: &[[u8; 4]]| a.iter().zip(b).filter(|(p, q)| p != q).count();
    let before = ring(&mut window);
    window.headless.wait(QUARTER_TURN);
    let moved = changed(&ring(&mut window), &before);
    assert!(moved > 0, "the ring turns: {moved} pixels changed");

    window.harness.set_reduced(true);
    settle(&mut window.headless);
    let still = ring(&mut window);
    window.headless.wait(QUARTER_TURN);
    let moved = changed(&ring(&mut window), &still);
    assert_eq!(moved, 0, "with reduced motion the ring stays");
}

#[test]
fn the_name_tooltip_is_the_one_the_screen_gave() {
    let rows = vec![
        flat_row("first.bin", TableRowState::Normal, 0.0, ""),
        flat_row("deleting.bin", TableRowState::Pending, 0.4, "Deleting: 40%"),
    ];
    let mut window = Window::open(rows, None);
    assert_eq!(
        window.harness.get_cursor_tooltip(),
        "",
        "no cursor, no tooltip"
    );

    window.headless.click(NAME_X, row_y(1));
    window.settle();
    assert_eq!(
        window.harness.get_cursor_tooltip(),
        "Deleting: 40%",
        "the cursor's Name hands its tooltip to the table"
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
    window.settle();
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
        let top = (row_y(slot as i32) - RING / 2.0) as usize;
        (top..top + RING as usize)
            .flat_map(|y| (left..left + RING as usize).map(move |x| (x, y)))
            .map(|(x, y)| window.headless.pixel(x, y))
            .collect::<Vec<_>>()
    };
    let icons: Vec<_> = (0..kinds.len()).map(icon).collect();
    for (slot, pixels) in icons.iter().enumerate() {
        let ground = window
            .headless
            .pixel((INSET + NAME_GROUND) as usize, row_y(slot as i32) as usize);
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

/// `crates/dome-ui/ui/components/table/table.slint`, special entries: the hard link's badge carries `link-2`, and a
/// folder holding online-only files a 12 px `cloud` a screen reader names.
#[test]
fn the_special_badges_carry_their_icons() {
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
    window.settle();
    let icon_in = |label: &str| {
        ElementHandle::find_by_accessible_label(&window.harness, label)
            .next()
            .unwrap_or_else(|| panic!("the «{label}» badge"))
            .query_descendants()
            .match_type_name("Icon")
            .find_first()
    };
    assert!(
        icon_in("unreadable").is_none(),
        "the unreadable badge is text alone: its folder has the lock"
    );
    let badge_icon = icon_in("hard link").expect("the hard link's badge has an icon");
    assert_eq!(
        badge_icon.size().width,
        ICON_SM,
        "a 12 px icon, as a badge's"
    );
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

#[test]
fn a_swatch_row_draws_a_colour_square_in_place_of_an_icon() {
    let swatch_row = TableRow {
        kind: TableEntryKind::Swatch,
        swatch: Color::from_rgb_u8(SWATCH[0], SWATCH[1], SWATCH[2]),
        ..flat_row(".mp4", TableRowState::Normal, 0.0, "")
    };
    let window = Window::open(
        vec![
            swatch_row,
            flat_row("movie.mp4", TableRowState::Normal, 0.0, ""),
        ],
        None,
    );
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
    // A file row beside it keeps its icon: no square, ink in the 16 px icon slot (as wide as the ring) where the square
    // sits above, then the bare 6 px gap before its name. Without the icon the name would start in the slot.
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
    let ink_start = |slot: i32| {
        let middle = row_y(slot);
        let top = (middle - ROW / 2.0) as usize + 1;
        let ground = window
            .headless
            .pixel((INSET + NAME_GROUND) as usize, middle as usize);
        window
            .headless
            .ink_columns(
                INSET as usize..(INSET + NAME_GROUND) as usize,
                top..top + ROW as usize - 2,
                ground,
            )
            .map_or(0, |(first, _)| first)
    };
    let starts = [ink_start(0), ink_start(1), ink_start(2)];
    assert_eq!(
        [starts[1] - starts[0], starts[2] - starts[1]],
        [INDENT as usize; 2],
        "each level starts {INDENT} px further: {starts:?}"
    );
}

/// `docs/slint.md` › Sizes and density, normal density: a tree level's indent.
const INDENT: f32 = 16.0;
