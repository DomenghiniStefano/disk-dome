//! The Table's columns (`crates/dome-ui/ui/components/table/table.slint`), for Explore (`src/explore.rs`) and the Kit:
//! `dome_ui::table_columns` keeps their order, widths and visibility; this turns them into the `TableColumn`s the table
//! draws and the Columns… menu's rows, and applies what the table reports (a resize, a drag, a menu tick). Explore's
//! titles and menu words come translated from its screen; the Kit's columns, its menu's words and their wiring (`kit`,
//! below) are the Kit's own English, like its other texts.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use dome_ui::table_columns::{Column, TableColumns};
use slint::{ModelRc, SharedString, VecModel};

use crate::generated::{MenuEntry, MenuEntryKind, TableCell, TableColumn, TableColumnKind};

#[cfg(feature = "kit")]
pub use kit::{
    COLUMN_ATTRIBUTES, COLUMN_FILES, COLUMN_MODIFIED, COLUMN_NAME, COLUMN_SHARE, COLUMN_SIZE,
    harness_columns, section_columns, wire_harness, wire_section,
};

/// What a column shows: its title and what it holds, which decides the rest (`TableColumnKind`).
#[derive(Clone, Debug)]
pub struct ColumnSpec {
    pub id: &'static str,
    pub title: SharedString,
    pub kind: TableColumnKind,
}

/// The columns of one table. Cheap to clone: the clones share the state.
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

impl ColumnsState {
    /// `model`'s columns, each drawn as its spec (found by id) says.
    pub fn new(model: TableColumns, specs: Vec<ColumnSpec>) -> Self {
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

    /// A row's cells in the order the table draws them (`crates/dome-ui/ui/components/table/table.slint`): one per
    /// shown column, `cell` giving the cell of a column by its id. Every table's rows are built through this.
    pub fn cells(&self, cell: impl FnMut(&'static str) -> TableCell) -> ModelRc<TableCell> {
        let cells = self.state().model.shown_cells(cell);
        ModelRc::new(VecModel::from(cells))
    }

    /// The room the columns have, as the table reports it (`room-reported`).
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
                        title: spec.title.clone(),
                        width,
                        kind: spec.kind,
                        min_width: state
                            .model
                            .column(id)
                            .map_or(0.0, |column| column.min_width),
                        inline_actions: 0,
                    })
            })
            .collect();
        ModelRc::new(VecModel::from(columns))
    }

    /// The Columns… menu's column rows (`crates/dome-ui/ui/components/table/table.slint`, `columns-menu`): the section
    /// `title` («Tree columns»), then one checkable item per column in the table's order, hidden ones included; Name,
    /// first, is disabled with `pinned_reason` («always shown»). The table adds its own actions after them.
    pub fn menu(&self, title: SharedString, pinned_reason: SharedString) -> ModelRc<MenuEntry> {
        let state = self.state();
        let mut entries = vec![MenuEntry {
            kind: MenuEntryKind::Section,
            label: title,
            ..Default::default()
        }];
        for (position, column) in state.model.all().iter().enumerate() {
            let label = state
                .specs
                .iter()
                .find(|spec| spec.id == column.id)
                .map_or_else(SharedString::default, |spec| spec.title.clone());
            let pinned = position == 0;
            entries.push(MenuEntry {
                id: SharedString::from(column.id),
                kind: MenuEntryKind::Checkbox,
                label,
                checked: column.shown,
                disabled: pinned,
                reason: if pinned {
                    pinned_reason.clone()
                } else {
                    SharedString::default()
                },
                ..Default::default()
            });
        }
        ModelRc::new(VecModel::from(entries))
    }

    /// The width the shown columns take together, for the sideways scroll.
    pub fn columns_width(&self) -> f32 {
        let state = self.state();
        state.model.total_width(state.room)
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

    /// Every column in display order, shown or not, with the width the user left it at: what the settings keep (§ 4.9).
    pub fn all(&self) -> Vec<Column> {
        self.state().model.all().to_vec()
    }

    /// Puts back the columns as the user left them (§ 4.9): each one `saved` names (id, width, shown) at its width and
    /// shown or hidden, the shown ones after the Name in `saved`'s order. A column it does not name, or an id it does
    /// not know, changes nothing; «Restore» still returns to the table's own defaults.
    pub fn arrange(&self, saved: &[(&str, f32, bool)]) {
        {
            let mut state = self.state_mut();
            let model = &mut state.model;
            for &(id, width, _) in saved {
                model.set_width(id, width);
            }
            // Hidden first, then shown one by one: each lands at the right end of the shown ones, in `saved`'s order.
            for &(id, _, _) in saved {
                if model.column(id).is_some_and(|column| column.shown) {
                    model.toggle(id);
                }
            }
            for &(id, _, shown) in saved {
                if shown && model.column(id).is_some_and(|column| !column.shown) {
                    model.toggle(id);
                }
            }
        }
        self.order_changed();
    }
}

/// The Kit's columns and their wiring to its windows.
#[cfg(feature = "kit")]
mod kit {
    use dome_ui::table_columns::{Column, TableColumns};
    use slint::{ComponentHandle, ModelRc, SharedString};

    use super::{ColumnSpec, ColumnsState};
    use crate::generated::{
        KitColumns, KitTableData, KitTableHarness, KitWindow, MenuEntry, TableColumnKind,
    };

    /// The ids the Kit's columns are known by, in `dome_ui::table_columns`, the Columns… menu and the rows' cells.
    pub const COLUMN_NAME: &str = "name";
    pub const COLUMN_SIZE: &str = "size";
    pub const COLUMN_FILES: &str = "files";
    pub const COLUMN_MODIFIED: &str = "modified";
    pub const COLUMN_ATTRIBUTES: &str = "attributes";
    pub const COLUMN_SHARE: &str = "share";

    /// The Name's minimum in the File list (§ 4.9: 160; the Tree's is 200): the elastic column keeps at least this.
    const NAME_MIN: f32 = 160.0;
    /// A count's minimum (§ 4.9: counts 48), narrower than a number's.
    const COUNT_MIN: f32 = 48.0;
    /// The Name's default width in the File list (§ 4.9: 300).
    const NAME_WIDTH: f32 = 300.0;
    const SIZE_WIDTH: f32 = 100.0;
    const COUNT_WIDTH: f32 = 80.0;
    const DATE_WIDTH: f32 = 128.0;
    const ATTRIBUTES_WIDTH: f32 = 76.0;
    const SHARE_WIDTH: f32 = 120.0;

    /// The Kit's own English for the Columns… menu.
    const MENU_TITLE: &str = "Table columns";
    const MENU_ALWAYS_SHOWN: &str = "always shown";

    /// The Kit's table (the section): one column of every kind, with the stretch Name. The widths are the app's: Name
    /// elastic from 160, Files a count (48), the others at their kind's minimum.
    pub fn section_columns() -> ColumnsState {
        ColumnsState::new(
            TableColumns::new(vec![
                Column::elastic(COLUMN_NAME, NAME_WIDTH, NAME_MIN, true),
                Column::new(COLUMN_SIZE, SIZE_WIDTH, true),
                Column::new(COLUMN_FILES, COUNT_WIDTH, true).with_min(COUNT_MIN),
                Column::new(COLUMN_MODIFIED, DATE_WIDTH, true),
                Column::new(COLUMN_ATTRIBUTES, ATTRIBUTES_WIDTH, true),
                Column::new(COLUMN_SHARE, SHARE_WIDTH, true),
            ]),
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
            TableColumns::new(vec![
                Column::elastic(COLUMN_NAME, NAME_WIDTH, NAME_MIN, true),
                Column::new(COLUMN_SIZE, SIZE_WIDTH, true),
                Column::new(COLUMN_FILES, COUNT_WIDTH, true).with_min(COUNT_MIN),
            ]),
            vec![
                spec(COLUMN_NAME, "Name", TableColumnKind::Text),
                spec(COLUMN_SIZE, "Size", TableColumnKind::Size),
                spec(COLUMN_FILES, "Files", TableColumnKind::Number),
            ],
        )
    }

    fn spec(id: &'static str, title: &'static str, kind: TableColumnKind) -> ColumnSpec {
        ColumnSpec {
            id,
            title: SharedString::from(title),
            kind,
        }
    }

    /// The Columns… menu's column rows, in the Kit's words.
    fn menu(state: &ColumnsState) -> ModelRc<MenuEntry> {
        state.menu(
            SharedString::from(MENU_TITLE),
            SharedString::from(MENU_ALWAYS_SHOWN),
        )
    }

    /// Wires a window's Kit tables (`KitColumns`, `ui/kit/kit-columns.slint`) to `state`: they draw the columns and the
    /// menu it gives, and every report on the columns goes back into the state, which gives the tables what they draw
    /// next. A column fitted to its content comes as a resize. The room is the window's own (`wire_harness`,
    /// `wire_section`).
    fn wire_columns<T>(window: &T, state: &ColumnsState)
    where
        T: ComponentHandle + 'static,
        for<'a> KitColumns<'a>: slint::Global<'a, T>,
    {
        refresh(window, state);
        let columns = window.global::<KitColumns>();
        let (weak, s) = (window.as_weak(), state.clone());
        columns.on_column_resized(move |column, width| {
            s.resize(column, width);
            refresh_weak(&weak, &s);
        });
        let (weak, s) = (window.as_weak(), state.clone());
        columns.on_column_dragged(move |x| {
            if let Some(window) = weak.upgrade() {
                window.global::<KitColumns>().set_drop_slot(s.drop_slot(x));
            }
        });
        let (weak, s) = (window.as_weak(), state.clone());
        columns.on_column_moved(move |from, to| {
            s.move_column(from, to);
            if let Some(window) = weak.upgrade() {
                window.global::<KitColumns>().set_drop_slot(-1);
                refresh(&window, &s);
            }
        });
        let (weak, s) = (window.as_weak(), state.clone());
        columns.on_column_toggled(move |id| {
            s.toggle(&id);
            refresh_weak(&weak, &s);
        });
        let (weak, s) = (window.as_weak(), state.clone());
        columns.on_columns_restore_requested(move || {
            s.restore();
            refresh_weak(&weak, &s);
        });
    }

    /// The room a window's tables report: the columns are laid out again in it.
    fn room_reported<T>(weak: &slint::Weak<T>, state: &ColumnsState, room: f32)
    where
        T: ComponentHandle + 'static,
        for<'a> KitColumns<'a>: slint::Global<'a, T>,
    {
        state.set_room(room);
        refresh_weak(weak, state);
    }

    /// Wires the test window's table (`tests/table_headless.rs`) to `state` ([`wire_columns`]), in the room the table
    /// reports.
    pub fn wire_harness(harness: &KitTableHarness, state: &ColumnsState) {
        state.set_room(harness.get_room());
        wire_columns(harness, state);
        let (weak, s) = (harness.as_weak(), state.clone());
        harness.on_room_reported(move |room| room_reported(&weak, &s, room));
    }

    /// Wires the Kit section's tables to `state` ([`wire_columns`]), in the room the live table reports.
    pub fn wire_section(kit: &KitWindow, state: &ColumnsState) {
        state.set_room(kit.global::<KitTableData>().get_sample_room());
        wire_columns(kit, state);
        let (weak, s) = (kit.as_weak(), state.clone());
        kit.global::<KitTableData>()
            .on_room_reported(move |room| room_reported(&weak, &s, room));
    }

    /// Gives a window's tables the columns, their width together and the Columns… menu.
    fn refresh<T>(window: &T, state: &ColumnsState)
    where
        T: ComponentHandle + 'static,
        for<'a> KitColumns<'a>: slint::Global<'a, T>,
    {
        let columns = window.global::<KitColumns>();
        columns.set_columns(state.columns());
        columns.set_columns_width(state.columns_width());
        columns.set_columns_menu(menu(state));
    }

    /// [`refresh`], while the window is still open.
    fn refresh_weak<T>(weak: &slint::Weak<T>, state: &ColumnsState)
    where
        T: ComponentHandle + 'static,
        for<'a> KitColumns<'a>: slint::Global<'a, T>,
    {
        if let Some(window) = weak.upgrade() {
            refresh(&window, state);
        }
    }
}
