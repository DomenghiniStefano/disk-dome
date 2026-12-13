//! The Table's columns for the Kit (`docs/design-system.md` § 5.10): `dome_ui::table_columns` keeps their order, widths and
//! visibility; this turns them into the `TableColumn`s the table draws and the Columns… menu's entries, and applies what
//! the table reports (a resize, a drag, a menu tick). The Kit's titles are its own English, like its other texts.
//! Moves into the app with the first screen that shows a table.

use std::cell::RefCell;
use std::rc::Rc;

use dome_ui::table_columns::{Column, ColumnKind, TableColumns};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::generated::{
    KitTableData, KitTableHarness, KitWindow, MenuEntry, MenuEntryKind, TableColumn,
    TableColumnAlign, TableSortDirection,
};

/// The Name's minimum in the File list (§ 5.10: 160; the Tree's is 200).
pub const FILE_LIST_NAME_MIN: f32 = 160.0;
/// The Name's default width in the File list (§ 5.10: 300).
const NAME_WIDTH: f32 = 300.0;
const SIZE_WIDTH: f32 = 100.0;
const COUNT_WIDTH: f32 = 80.0;
const DATE_WIDTH: f32 = 128.0;
const ATTRIBUTES_WIDTH: f32 = 76.0;

/// What a column shows: its title and side, and the direction its first click sorts.
#[derive(Clone, Copy, Debug)]
pub struct ColumnSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub align: TableColumnAlign,
    pub first_sort: TableSortDirection,
}

/// The Kit's own English for the Columns… menu.
const MENU_TITLE: &str = "Table columns";
const MENU_ALWAYS_SHOWN: &str = "always shown";
const MENU_FIT: &str = "Fit the column widths";
const MENU_RESTORE: &str = "Restore the default columns";
/// The menu's ids for its two actions; a column's id is its own.
const ID_FIT: &str = "fit";
const ID_RESTORE: &str = "restore";

/// The columns of one table as the Kit shows them. Cheap to clone: the clones share the state.
#[derive(Clone)]
pub struct ColumnsState(Rc<RefCell<State>>);

struct State {
    model: TableColumns,
    specs: Vec<ColumnSpec>,
    room: f32,
}

/// The Kit's five-column table (the section), with the stretch Name.
pub fn section_columns() -> ColumnsState {
    ColumnsState::new(
        TableColumns::new(
            vec![
                Column::new("name", ColumnKind::Name, NAME_WIDTH, true),
                Column::new("size", ColumnKind::Number, SIZE_WIDTH, true),
                Column::new("files", ColumnKind::Count, COUNT_WIDTH, true),
                Column::new("modified", ColumnKind::Date, DATE_WIDTH, true),
                Column::new("attributes", ColumnKind::Text, ATTRIBUTES_WIDTH, true),
            ],
            FILE_LIST_NAME_MIN,
            vec!["name"],
        ),
        vec![
            spec(
                "name",
                "Name",
                TableColumnAlign::Start,
                TableSortDirection::Ascending,
            ),
            spec(
                "size",
                "Size",
                TableColumnAlign::End,
                TableSortDirection::Descending,
            ),
            spec(
                "files",
                "Files",
                TableColumnAlign::End,
                TableSortDirection::Descending,
            ),
            spec(
                "modified",
                "Modified",
                TableColumnAlign::End,
                TableSortDirection::Descending,
            ),
            spec(
                "attributes",
                "Attributes",
                TableColumnAlign::Start,
                TableSortDirection::None,
            ),
        ],
    )
}

/// The test window's columns: Name and Size as the table test needs them, and Files, which lies partly out of the
/// test window's width so the sideways scroll has something to scroll to (`tests/table_*_headless.rs`).
pub fn harness_columns() -> ColumnsState {
    ColumnsState::new(
        TableColumns::new(
            vec![
                Column::new("name", ColumnKind::Name, NAME_WIDTH, true),
                Column::new("size", ColumnKind::Number, SIZE_WIDTH, true),
                Column::new("files", ColumnKind::Count, COUNT_WIDTH, true),
            ],
            FILE_LIST_NAME_MIN,
            vec!["name"],
        ),
        vec![
            spec(
                "name",
                "Name",
                TableColumnAlign::Start,
                TableSortDirection::Ascending,
            ),
            spec(
                "size",
                "Size",
                TableColumnAlign::End,
                TableSortDirection::Descending,
            ),
            spec(
                "files",
                "Files",
                TableColumnAlign::End,
                TableSortDirection::Descending,
            ),
        ],
    )
}

fn spec(
    id: &'static str,
    title: &'static str,
    align: TableColumnAlign,
    first_sort: TableSortDirection,
) -> ColumnSpec {
    ColumnSpec {
        id,
        title,
        align,
        first_sort,
    }
}

impl ColumnsState {
    fn new(model: TableColumns, specs: Vec<ColumnSpec>) -> Self {
        Self(Rc::new(RefCell::new(State {
            model,
            specs,
            room: 0.0,
        })))
    }

    /// The room the columns have, as the table reports it (`room-changed`).
    pub fn set_room(&self, room: f32) {
        self.0.borrow_mut().room = room;
    }

    /// The shown columns, drawn at the room they have.
    pub fn columns(&self) -> ModelRc<TableColumn> {
        let state = self.0.borrow();
        let columns: Vec<TableColumn> = state
            .model
            .displayed(state.room)
            .into_iter()
            .filter_map(|(id, width)| {
                state
                    .specs
                    .iter()
                    .find(|spec| spec.id == id)
                    .map(|spec| TableColumn {
                        title: SharedString::from(spec.title),
                        width,
                        align: spec.align,
                        first_sort: spec.first_sort,
                    })
            })
            .collect();
        ModelRc::new(VecModel::from(columns))
    }

    /// The width the shown columns take together, for the sideways scroll.
    pub fn columns_width(&self) -> f32 {
        let state = self.0.borrow();
        state.model.total_width(state.room)
    }

    /// The Columns… menu: a section title, one checkable item per column (Name disabled, «always shown»), a separator,
    /// then the two actions.
    pub fn menu(&self) -> ModelRc<MenuEntry> {
        let state = self.0.borrow();
        let mut entries = vec![MenuEntry {
            kind: MenuEntryKind::Section,
            label: SharedString::from(MENU_TITLE),
            ..Default::default()
        }];
        for (position, column) in state.model.all().iter().enumerate() {
            let title = state
                .specs
                .iter()
                .find(|spec| spec.id == column.id)
                .map_or("", |spec| spec.title);
            let pinned = position == 0;
            entries.push(MenuEntry {
                id: SharedString::from(column.id),
                kind: MenuEntryKind::Checkbox,
                label: SharedString::from(title),
                checked: column.shown,
                disabled: pinned,
                reason: SharedString::from(if pinned { MENU_ALWAYS_SHOWN } else { "" }),
                ..Default::default()
            });
        }
        entries.push(MenuEntry {
            kind: MenuEntryKind::Separator,
            ..Default::default()
        });
        entries.push(MenuEntry {
            id: SharedString::from(ID_FIT),
            label: SharedString::from(MENU_FIT),
            ..Default::default()
        });
        entries.push(MenuEntry {
            id: SharedString::from(ID_RESTORE),
            label: SharedString::from(MENU_RESTORE),
            ..Default::default()
        });
        ModelRc::new(VecModel::from(entries))
    }

    /// The id of the shown column at visible position `visible`, if there is one.
    pub fn id_at(&self, visible: i32) -> Option<&'static str> {
        let position = usize::try_from(visible).ok()?;
        let state = self.0.borrow();
        state
            .model
            .displayed(state.room)
            .get(position)
            .map(|(id, _)| *id)
    }

    /// The table asked for a width: the column at `visible` is `width` wide, never under its minimum.
    pub fn resize(&self, visible: i32, width: f32) {
        if let Some(id) = self.id_at(visible) {
            self.0.borrow_mut().model.set_width(id, width);
        }
    }

    /// The table moved a column from `from` to `to` (both visible positions, `to` the place after the move).
    pub fn move_column(&self, from: i32, to: i32) {
        if let (Some(id), Ok(to)) = (self.id_at(from), usize::try_from(to)) {
            self.0.borrow_mut().model.move_to(id, to);
        }
    }

    /// Where a drag with its column's centre at `x` (content coordinates) would land.
    pub fn drop_slot(&self, x: f32) -> i32 {
        let state = self.0.borrow();
        i32::try_from(state.model.drop_slot(x, state.room)).unwrap_or(-1)
    }

    /// The Columns… menu ticked the column `id`.
    pub fn toggle(&self, id: &str) {
        self.0.borrow_mut().model.toggle(id);
    }

    /// «Restore the default columns».
    pub fn restore(&self) {
        self.0.borrow_mut().model.restore();
    }
}

/// Wires the test window's table (`tests/table_headless.rs`) to `state`: it draws the columns and the menu it gives,
/// and every report of the table goes back into the state, which gives the table what it draws next.
pub fn wire_harness(harness: &KitTableHarness, state: &ColumnsState) {
    state.set_room(harness.get_room());
    refresh_harness(harness, state);
    let weak = harness.as_weak();
    let s = state.clone();
    harness.on_column_resized(move |column, width| {
        s.resize(column, width);
        if let Some(h) = weak.upgrade() {
            refresh_harness(&h, &s);
        }
    });
    let weak = harness.as_weak();
    let s = state.clone();
    harness.on_column_dragged(move |x| {
        if let Some(h) = weak.upgrade() {
            h.set_drop_slot(s.drop_slot(x));
        }
    });
    let weak = harness.as_weak();
    let s = state.clone();
    harness.on_column_moved(move |from, to| {
        s.move_column(from, to);
        if let Some(h) = weak.upgrade() {
            h.set_drop_slot(-1);
            refresh_harness(&h, &s);
        }
    });
    let weak = harness.as_weak();
    let s = state.clone();
    harness.on_column_toggled(move |id| {
        s.toggle(&id);
        if let Some(h) = weak.upgrade() {
            refresh_harness(&h, &s);
        }
    });
    let weak = harness.as_weak();
    let s = state.clone();
    harness.on_columns_restore_requested(move || {
        s.restore();
        if let Some(h) = weak.upgrade() {
            refresh_harness(&h, &s);
        }
    });
    let weak = harness.as_weak();
    let s = state.clone();
    harness.on_room_changed(move |room| {
        s.set_room(room);
        if let Some(h) = weak.upgrade() {
            refresh_harness(&h, &s);
        }
    });
}

fn refresh_harness(harness: &KitTableHarness, state: &ColumnsState) {
    harness.set_columns(state.columns());
    harness.set_columns_width(state.columns_width());
    harness.set_columns_menu(state.menu());
}

/// Wires the Kit section's table to `state` (as `wire_harness` does for the test window). Fit to the content is not
/// built yet: the table's request is said in the section's line.
pub fn wire_section(kit: &KitWindow, state: &ColumnsState) {
    state.set_room(kit.global::<KitTableData>().get_sample_room());
    refresh_section(kit, state);
    let weak = kit.as_weak();
    let s = state.clone();
    kit.global::<KitTableData>()
        .on_column_resized(move |column, width| {
            s.resize(column, width);
            if let Some(kit) = weak.upgrade() {
                refresh_section(&kit, &s);
            }
        });
    let weak = kit.as_weak();
    let s = state.clone();
    kit.global::<KitTableData>().on_column_dragged(move |x| {
        if let Some(kit) = weak.upgrade() {
            kit.global::<KitTableData>().set_drop_slot(s.drop_slot(x));
        }
    });
    let weak = kit.as_weak();
    let s = state.clone();
    kit.global::<KitTableData>()
        .on_column_moved(move |from, to| {
            s.move_column(from, to);
            if let Some(kit) = weak.upgrade() {
                kit.global::<KitTableData>().set_drop_slot(-1);
                refresh_section(&kit, &s);
            }
        });
    let weak = kit.as_weak();
    let s = state.clone();
    kit.global::<KitTableData>().on_column_toggled(move |id| {
        s.toggle(&id);
        if let Some(kit) = weak.upgrade() {
            refresh_section(&kit, &s);
        }
    });
    let weak = kit.as_weak();
    let s = state.clone();
    kit.global::<KitTableData>()
        .on_columns_restore_requested(move || {
            s.restore();
            if let Some(kit) = weak.upgrade() {
                refresh_section(&kit, &s);
            }
        });
    let weak = kit.as_weak();
    let s = state.clone();
    kit.global::<KitTableData>().on_room_changed(move |room| {
        s.set_room(room);
        if let Some(kit) = weak.upgrade() {
            refresh_section(&kit, &s);
        }
    });
    let weak = kit.as_weak();
    kit.global::<KitTableData>()
        .on_column_fit_requested(move |_| say_not_done(&weak));
    let weak = kit.as_weak();
    kit.global::<KitTableData>()
        .on_columns_fit_requested(move || say_not_done(&weak));
}

fn refresh_section(kit: &KitWindow, state: &ColumnsState) {
    let data = kit.global::<KitTableData>();
    data.set_columns(state.columns());
    data.set_columns_width(state.columns_width());
    data.set_columns_menu(state.menu());
}

fn say_not_done(kit: &slint::Weak<KitWindow>) {
    if let Some(kit) = kit.upgrade() {
        kit.global::<KitTableData>()
            .set_said(SharedString::from("Fit to the content is not built yet."));
    }
}
