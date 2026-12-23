//! The Table's columns for the Kit (`docs/design-system.md` § 5.10): `dome_ui::table_columns` keeps their order, widths and
//! visibility; this turns them into the `TableColumn`s the table draws and the Columns… menu's entries, and applies what
//! the table reports (a resize, a drag, a menu tick). The Kit's titles are its own English, like its other texts.
//! Moves into the app with the first screen that shows a table.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use dome_ui::table_columns::{Column, TableColumns};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::generated::{
    KitTableData, KitTableHarness, KitWindow, MenuEntry, MenuEntryKind, TableCell, TableColumn,
    TableColumnKind,
};

/// The ids the columns are known by, in `dome_ui::table_columns`, the Columns… menu and the rows' cells.
pub const COLUMN_NAME: &str = "name";
pub const COLUMN_SIZE: &str = "size";
pub const COLUMN_FILES: &str = "files";
pub const COLUMN_MODIFIED: &str = "modified";
pub const COLUMN_ATTRIBUTES: &str = "attributes";
pub const COLUMN_SHARE: &str = "share";

/// The Name's minimum in the File list (§ 5.10: 160; the Tree's is 200): the elastic column keeps at least this.
const NAME_MIN: f32 = 160.0;
/// A count's minimum (§ 5.10: counts 48), narrower than a number's.
const COUNT_MIN: f32 = 48.0;
/// The Name's default width in the File list (§ 5.10: 300).
const NAME_WIDTH: f32 = 300.0;
const SIZE_WIDTH: f32 = 100.0;
const COUNT_WIDTH: f32 = 80.0;
const DATE_WIDTH: f32 = 128.0;
const ATTRIBUTES_WIDTH: f32 = 76.0;
const SHARE_WIDTH: f32 = 120.0;

/// What a column shows: its title and what it holds, which decides the rest (`TableColumnKind`).
#[derive(Clone, Copy, Debug)]
pub struct ColumnSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: TableColumnKind,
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
pub struct ColumnsState(Rc<Shared>);

struct Shared {
    state: RefCell<State>,
    /// Told when the shown columns or their order change: the rows' models, whose cells follow that order.
    order_listeners: RefCell<Vec<OrderListener>>,
}

/// What `ColumnsState::on_order_changed` keeps.
type OrderListener = Box<dyn Fn(&ColumnsState)>;

struct State {
    model: TableColumns,
    specs: Vec<ColumnSpec>,
    room: f32,
}

/// The Kit's table (the section): one column of every kind, with the stretch Name. The widths are the app's: Name
/// elastic from 160, Files a count (48), the others at their kind's minimum.
pub fn section_columns() -> ColumnsState {
    ColumnsState::new(
        TableColumns::new(
            vec![
                Column::new(COLUMN_NAME, NAME_WIDTH, true).with_min(NAME_MIN),
                Column::new(COLUMN_SIZE, SIZE_WIDTH, true),
                Column::new(COLUMN_FILES, COUNT_WIDTH, true).with_min(COUNT_MIN),
                Column::new(COLUMN_MODIFIED, DATE_WIDTH, true),
                Column::new(COLUMN_ATTRIBUTES, ATTRIBUTES_WIDTH, true),
                Column::new(COLUMN_SHARE, SHARE_WIDTH, true),
            ],
            vec![COLUMN_NAME],
        ),
        vec![
            spec(COLUMN_NAME, "Name", TableColumnKind::Text),
            spec(COLUMN_SIZE, "Size", TableColumnKind::Size),
            spec(COLUMN_FILES, "Files", TableColumnKind::Number),
            spec(COLUMN_MODIFIED, "Modified", TableColumnKind::Date),
            spec(COLUMN_ATTRIBUTES, "Attributes", TableColumnKind::Flags),
            spec(COLUMN_SHARE, "% of the folder", TableColumnKind::Percent),
        ],
    )
}

/// The test window's columns: Name and Size as the table test needs them, and Files, which lies partly out of the
/// test window's width so the sideways scroll has something to scroll to (`tests/table_*_headless.rs`).
pub fn harness_columns() -> ColumnsState {
    ColumnsState::new(
        TableColumns::new(
            vec![
                Column::new(COLUMN_NAME, NAME_WIDTH, true).with_min(NAME_MIN),
                Column::new(COLUMN_SIZE, SIZE_WIDTH, true),
                Column::new(COLUMN_FILES, COUNT_WIDTH, true).with_min(COUNT_MIN),
            ],
            vec![COLUMN_NAME],
        ),
        vec![
            spec(COLUMN_NAME, "Name", TableColumnKind::Text),
            spec(COLUMN_SIZE, "Size", TableColumnKind::Size),
            spec(COLUMN_FILES, "Files", TableColumnKind::Number),
        ],
    )
}

fn spec(id: &'static str, title: &'static str, kind: TableColumnKind) -> ColumnSpec {
    ColumnSpec { id, title, kind }
}

impl ColumnsState {
    fn new(model: TableColumns, specs: Vec<ColumnSpec>) -> Self {
        Self(Rc::new(Shared {
            state: RefCell::new(State {
                model,
                specs,
                room: 0.0,
            }),
            order_listeners: RefCell::new(Vec::new()),
        }))
    }

    fn state(&self) -> Ref<'_, State> {
        self.0.state.borrow()
    }

    fn state_mut(&self) -> RefMut<'_, State> {
        self.0.state.borrow_mut()
    }

    /// Calls `listener` with these columns each time the shown columns or their order change, after the change: a
    /// rows' model gives the table its rows again, their cells in the new order. Handed the columns rather than holding
    /// a clone, so a listener never keeps its own columns alive.
    pub fn on_order_changed(&self, listener: impl Fn(&ColumnsState) + 'static) {
        self.0.order_listeners.borrow_mut().push(Box::new(listener));
    }

    /// Tells the listeners; called with the state no longer borrowed, since they read it.
    fn order_changed(&self) {
        for listener in self.0.order_listeners.borrow().iter() {
            listener(self);
        }
    }

    /// A row's cells in the order the table draws them (§ 5.10): one per shown column, `cell` giving the cell of a
    /// column by its id. Every Kit model builds its rows through this.
    pub fn cells(&self, cell: impl FnMut(&'static str) -> TableCell) -> ModelRc<TableCell> {
        let cells = self.state().model.shown_cells(cell);
        ModelRc::new(VecModel::from(cells))
    }

    /// The room the columns have, as the table reports it (`room-changed`).
    pub fn set_room(&self, room: f32) {
        self.state_mut().room = room;
    }

    /// The shown columns, drawn at the room they have.
    pub fn columns(&self) -> ModelRc<TableColumn> {
        let state = self.state();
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
                        kind: spec.kind,
                        min_width: state
                            .model
                            .column(id)
                            .map_or(0.0, |column| column.min_width),
                    })
            })
            .collect();
        ModelRc::new(VecModel::from(columns))
    }

    /// The width the shown columns take together, for the sideways scroll.
    pub fn columns_width(&self) -> f32 {
        let state = self.state();
        state.model.total_width(state.room)
    }

    /// The Columns… menu: a section title, one checkable item per column (Name disabled, «always shown»), a separator,
    /// then the two actions.
    pub fn menu(&self) -> ModelRc<MenuEntry> {
        let state = self.state();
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
        let state = self.state();
        state
            .model
            .displayed(state.room)
            .get(position)
            .map(|(id, _)| *id)
    }

    /// The visible position of the column `id`, -1 while it is hidden: what the table's `sort-column` takes.
    pub fn position_of(&self, id: &str) -> i32 {
        self.state()
            .model
            .visible()
            .position(|column| column.id == id)
            .and_then(|position| i32::try_from(position).ok())
            .unwrap_or(-1)
    }

    /// The table asked for a width: the column at `visible` is `width` wide, never under its minimum.
    pub fn resize(&self, visible: i32, width: f32) {
        if let Some(id) = self.id_at(visible) {
            self.state_mut().model.set_width(id, width);
        }
    }

    /// The table moved a column from `from` to `to` (both visible positions, `to` the place after the move).
    pub fn move_column(&self, from: i32, to: i32) {
        if let (Some(id), Ok(to)) = (self.id_at(from), usize::try_from(to)) {
            self.state_mut().model.move_to(id, to);
            self.order_changed();
        }
    }

    /// Where a drag with its column's centre at `x` (content coordinates) would land.
    pub fn drop_slot(&self, x: f32) -> i32 {
        let state = self.state();
        i32::try_from(state.model.drop_slot(x, state.room)).unwrap_or(-1)
    }

    /// The Columns… menu ticked the column `id`.
    pub fn toggle(&self, id: &str) {
        self.state_mut().model.toggle(id);
        self.order_changed();
    }

    /// «Restore the default columns».
    pub fn restore(&self) {
        self.state_mut().model.restore();
        self.order_changed();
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
