//! The side panel's list of file types (`crates/ui/ui/file-types-panel.slint`): the totals of `diskdome_core::stats` as
//! the rows of the Table, by extension or by category with the categories opening onto their extensions, the highlight
//! a click puts on one of them, the columns (their order here, laid out by `dome_ui::table_columns` in the table's
//! room), and the wiring of `FileTypesApi`. The list is built once from the `Stats` it is given (a new scan builds a
//! new one, another drive's tab attaches its own again): every row's texts and colours then, the rows when the mode or
//! an open category changes, and a highlight only marks the rows whose selection changes.

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_core::stats::{Extension, ExtensionRow, Stats, Totals};
use diskdome_core::{AGES, FileCategory};
use diskdome_treemap::Shade;
use dome_ui::table_columns::{Column, TableColumns};
use slint::{
    Color, ComponentHandle, Global, Model, ModelNotify, ModelRc, ModelTracker, SharedString,
    VecModel, Weak,
};

use crate::generated::{
    AgeBucket, Data, DataShade, FileCategory as UiCategory, FileTypesApi, FileTypesColumn,
    FileTypesFilter, FileTypesMode, FileTypesTarget, FileTypesTexts, InkTone, TableCell,
    TableColumn, TableEntryKind, TableRow, TableRowState, TableTreeAction,
};
use crate::table_cells::{cell, count_text, percent_text, size_cell, size_text};

/// The panel's columns in order: the header and every row's cells are built from this one list
/// (`crates/ui/ui/file-types-panel.slint`).
const COLUMNS: [FileTypesColumn; 4] = [
    FileTypesColumn::Name,
    FileTypesColumn::Size,
    FileTypesColumn::Share,
    FileTypesColumn::Files,
];
/// The column that takes the room the others leave.
const STRETCH: FileTypesColumn = FileTypesColumn::Name;

const CATEGORIES: usize = FileCategory::ALL.len();
/// What a row of an extension inside a category is indented by: one level.
const CHILD_DEPTH: i32 = 1;
/// A shade of the data colour for each of the three largest extensions of a category, in this order (`docs/slint.md` ›
/// Colour); the others take the base. The map's `Shade::ALL` in Slint's enum: a shade's place here is its column in the
/// map's `Palette`.
pub const SHADES: [DataShade; diskdome_treemap::SHADES] = {
    let mut shades = [DataShade::Base; diskdome_treemap::SHADES];
    let mut column = 0;
    while column < shades.len() {
        shades[column] = ui_shade(Shade::ALL[column]);
        column += 1;
    }
    shades
};

/// Slint's enum for a shade of the map.
const fn ui_shade(shade: Shade) -> DataShade {
    match shade {
        Shade::Base => DataShade::Base,
        Shade::Lighter => DataShade::Lighter,
        Shade::Darker => DataShade::Darker,
    }
}

/// A shade's place in `SHADES`: its column in the map's `Palette`.
pub fn shade_slot(shade: DataShade) -> usize {
    SHADES.iter().position(|&s| s == shade).unwrap_or(0)
}

/// Every extension of `stats` by size, largest first (equal sizes keep `stats`' order), each with its shade: the one
/// source of the side panel's swatches and of the map's rectangles (§ 2.1 «the exact shade»).
pub fn shaded_extensions(stats: &Stats) -> Vec<(ExtensionRow, DataShade)> {
    let mut rows = stats.extensions.clone();
    rows.sort_by_key(|row| std::cmp::Reverse(row.totals.size));
    let mut taken = [0usize; CATEGORIES];
    rows.into_iter()
        .map(|row| {
            let rank = &mut taken[row.category as usize];
            let shade = SHADES.get(*rank).copied().unwrap_or(SHADES[0]);
            *rank += 1;
            (row, shade)
        })
        .collect()
}

/// Slint's enum for a category.
pub fn ui_category(category: FileCategory) -> UiCategory {
    match category {
        FileCategory::Video => UiCategory::Video,
        FileCategory::Image => UiCategory::Image,
        FileCategory::Audio => UiCategory::Audio,
        FileCategory::Document => UiCategory::Document,
        FileCategory::Game => UiCategory::Game,
        FileCategory::App => UiCategory::App,
        FileCategory::Data => UiCategory::Data,
        FileCategory::Code => UiCategory::Code,
        FileCategory::Build => UiCategory::Build,
        FileCategory::Archive => UiCategory::Archive,
        FileCategory::System => UiCategory::System,
        FileCategory::Other => UiCategory::Other,
    }
}

/// What the panel puts in the map and in the table of files: one extension (in its category: `sys` is a program or
/// the system's), a whole category, or, with the map coloured by age, one age bucket (`diskdome_core::age_bucket`, the
/// newest 0; § 4.5 «File ages»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Highlight {
    Extension(Extension, FileCategory),
    Category(FileCategory),
    Age(usize),
}

impl Highlight {
    /// Whether a file with this extension, in this category and age bucket (none with no date: «File ages» leaves it
    /// out, so no age covers it), is one of the highlighted.
    pub fn covers(self, extension: &Extension, category: FileCategory, age: Option<usize>) -> bool {
        match self {
            Highlight::Extension(wanted, of) => wanted == *extension && of == category,
            Highlight::Category(wanted) => wanted == category,
            Highlight::Age(wanted) => age == Some(wanted),
        }
    }
}

/// Slint's enum for an age bucket, the newest 0; past the last, the oldest.
pub fn ui_age(bucket: usize) -> AgeBucket {
    match bucket {
        0 => AgeBucket::D7,
        1 => AgeBucket::M1,
        2 => AgeBucket::M6,
        3 => AgeBucket::Y1,
        4 => AgeBucket::Y3,
        _ => AgeBucket::Older,
    }
}

/// The id `dome_ui::table_columns` knows a column by.
fn column_id(column: FileTypesColumn) -> &'static str {
    match column {
        FileTypesColumn::Name => "name",
        FileTypesColumn::Size => "size",
        FileTypesColumn::Share => "share",
        FileTypesColumn::Files => "files",
    }
}

/// What only the interface knows: the data colours, the translated words and what each column is.
pub trait Look {
    fn colour(&self, category: FileCategory, shade: DataShade) -> Color;
    fn category_name(&self, category: FileCategory) -> String;
    fn no_extension(&self) -> String;
    fn column(&self, column: FileTypesColumn) -> TableColumn;
    /// The colour of age bucket `bucket`, the newest 0 (`Data.age`, § 4.5 «Colours: Age»).
    fn age(&self, bucket: usize) -> Color;
    /// A category whose names are drawn in the ink that reads on age bucket `bucket` (`Data.on-age`): the map's names
    /// take their ink from a category.
    fn age_ink(&self, bucket: usize) -> FileCategory;
    /// The name of age bucket `bucket` («7 days» … «Older»), its row in the «File ages» list (§ 4.5).
    fn age_name(&self, bucket: usize) -> String;
}

/// One extension, the shade of its swatch, and what its row shows, built once.
struct Item {
    row: ExtensionRow,
    /// The row's name as the list shows it: «.mp4», «(no extension)».
    name: SharedString,
    swatch: Color,
    cells: ModelRc<TableCell>,
}

/// A category that holds files, and what its row shows, built once.
struct Group {
    category: FileCategory,
    totals: Totals,
    /// The row's name as the list shows it: «Video».
    name: SharedString,
    swatch: Color,
    cells: ModelRc<TableCell>,
}

/// An age bucket, and what its row shows (§ 4.5 «File ages»).
struct Bucket {
    swatch: Color,
    cells: ModelRc<TableCell>,
}

/// A row of the list: an extension (by its place in `FileTypes::extensions`), a category (by its place in
/// `FileTypes::categories`) or an age bucket (the newest 0).
#[derive(Clone, Copy)]
enum Line {
    Extension(usize),
    Category(usize),
    Age(usize),
}

struct State {
    mode: FileTypesMode,
    expanded: [bool; CATEGORIES],
    highlight: Option<Highlight>,
    /// With the map coloured by age, the six buckets: they take the list's place, whatever the mode.
    ages: Option<Vec<Bucket>>,
    lines: Vec<Line>,
    /// The table's rows for `lines`, built when the lines change; a highlight changes only their `selected`.
    rows: Vec<TableRow>,
}

/// The list, as the model of the Table.
/// What the panel is told when the list turns to the ages or back.
type OnAges = Box<dyn Fn(bool)>;

pub struct FileTypes {
    /// Every extension, largest first.
    extensions: Vec<Item>,
    /// The categories that hold files, largest first.
    categories: Vec<Group>,
    /// Per category (by `as usize`), its extensions' places in `extensions`, largest first.
    members: [Vec<usize>; CATEGORIES],
    total_size: u64,
    look: Box<dyn Look>,
    state: RefCell<State>,
    notify: ModelNotify,
    /// Tells the panel showing the list that it lists the ages or no longer does (`attach`).
    ages_shown: RefCell<Option<OnAges>>,
}

impl FileTypes {
    /// The list of `stats`, every row's texts and colours asked of `look` once, here.
    // shortcut: the names are translated once, when the list is built; a language switch at run time (none exists yet)
    // would need a new list.
    pub fn new(stats: &Stats, look: Box<dyn Look>) -> Rc<Self> {
        let total_size = stats.categories.iter().map(|totals| totals.size).sum();
        // By size, the column the list shows (and the map's measure).
        let mut members: [Vec<usize>; CATEGORIES] = Default::default();
        let extensions = shaded_extensions(stats)
            .into_iter()
            .enumerate()
            .map(|(at, (row, shade))| {
                members[row.category as usize].push(at);
                let name = if row.extension.is_empty() {
                    look.no_extension()
                } else {
                    format!(".{}", row.extension.as_str())
                };
                Item {
                    swatch: look.colour(row.category, shade),
                    cells: cells(&name, row.totals, total_size),
                    name: SharedString::from(name),
                    row,
                }
            })
            .collect();
        let mut categories: Vec<Group> = FileCategory::ALL
            .iter()
            .map(|&category| (category, stats.category(category)))
            .filter(|(_, totals)| totals.files > 0)
            .map(|(category, totals)| {
                let name = look.category_name(category);
                Group {
                    category,
                    totals,
                    swatch: look.colour(category, DataShade::Base),
                    cells: cells(&name, totals, total_size),
                    name: SharedString::from(name),
                }
            })
            .collect();
        categories.sort_by_key(|group| std::cmp::Reverse(group.totals.size));
        let types = Rc::new(Self {
            extensions,
            categories,
            members,
            total_size,
            look,
            state: RefCell::new(State {
                mode: FileTypesMode::Extensions,
                expanded: [false; CATEGORIES],
                highlight: None,
                ages: None,
                lines: Vec::new(),
                rows: Vec::new(),
            }),
            notify: ModelNotify::default(),
            ages_shown: RefCell::new(None),
        });
        types.rebuild();
        types
    }

    /// With `ages` (the map coloured by age, § 4.5), lists the six age buckets with their totals instead of the file
    /// types; with none, the file types again. A highlight of the other list goes: true when one went, for the map to
    /// drop it too.
    pub fn set_ages(&self, ages: Option<&[Totals; AGES]>) -> bool {
        let cleared = {
            let mut state = self.state.borrow_mut();
            if state.ages.is_some() == ages.is_some() {
                return false;
            }
            state.ages = ages.map(|ages| {
                let total = ages.iter().map(|totals| totals.size).sum();
                ages.iter()
                    .enumerate()
                    .map(|(bucket, &totals)| Bucket {
                        swatch: self.look.age(bucket),
                        cells: cells(&self.look.age_name(bucket), totals, total),
                    })
                    .collect()
            });
            state.highlight.take().is_some()
        };
        self.rebuild();
        if let Some(shown) = self.ages_shown.borrow().as_ref() {
            shown(ages.is_some());
        }
        cleared
    }

    /// Whether the list shows the age buckets.
    pub fn lists_ages(&self) -> bool {
        self.state.borrow().ages.is_some()
    }

    /// What tells the panel showing the list that it lists the ages or no longer does.
    fn when_ages_shown(&self, shown: impl Fn(bool) + 'static) {
        *self.ages_shown.borrow_mut() = Some(Box::new(shown));
    }

    pub fn extension_count(&self) -> usize {
        self.extensions.len()
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn highlight(&self) -> Option<Highlight> {
        self.state.borrow().highlight
    }

    pub fn mode(&self) -> FileTypesMode {
        self.state.borrow().mode
    }

    /// Groups the rows by extension or by category.
    pub fn set_mode(&self, mode: FileTypesMode) {
        self.state.borrow_mut().mode = mode;
        self.rebuild();
    }

    /// Opens or closes the category at `row`; an extension row has nothing to open.
    pub fn tree_requested(&self, row: usize, action: TableTreeAction) {
        let line = self.state.borrow().lines.get(row).copied();
        if let Some(Line::Category(at)) = line {
            let open = match action {
                TableTreeAction::Expand | TableTreeAction::ExpandAll => true,
                TableTreeAction::Collapse => false,
            };
            self.state.borrow_mut().expanded[self.categories[at].category as usize] = open;
            self.rebuild();
        }
    }

    /// What the row at `row` stands for.
    pub fn target(&self, row: usize) -> Option<Highlight> {
        let line = self.state.borrow().lines.get(row).copied()?;
        Some(self.target_of(line))
    }

    /// The filter the row at `row` asks for (§ 6.6), with the name its chip shows.
    pub fn filter(&self, row: usize) -> Option<FileTypesFilter> {
        let line = self.state.borrow().lines.get(row).copied()?;
        Some(match line {
            Line::Extension(at) => FileTypesFilter {
                target: FileTypesTarget::Extension,
                name: self.extensions[at].name.clone(),
            },
            Line::Category(at) => FileTypesFilter {
                target: FileTypesTarget::Category,
                name: self.categories[at].name.clone(),
            },
            // An age has no filter of its own (§ 6.6 lists none).
            Line::Age(_) => return None,
        })
    }

    /// Puts the highlight on the row at `row` and returns it.
    pub fn select(&self, row: usize) -> Option<Highlight> {
        let target = self.target(row)?;
        self.highlight_rows(Some(target));
        Some(target)
    }

    /// Takes the highlight away; whether there was one.
    pub fn clear(&self) -> bool {
        let had = self.highlight().is_some();
        self.highlight_rows(None);
        had
    }

    /// Keeps `highlight` and marks its row selected: only the rows whose `selected` changes are told to the table.
    pub(crate) fn highlight_rows(&self, highlight: Option<Highlight>) {
        let mut state = self.state.borrow_mut();
        state.highlight = highlight;
        let mut changed = Vec::new();
        for at in 0..state.rows.len() {
            let selected = highlight == Some(self.target_of(state.lines[at]));
            if state.rows[at].selected != selected {
                state.rows[at].selected = selected;
                changed.push(at);
            }
        }
        // The table reads the rows again as it hears of them: the state is no longer borrowed.
        drop(state);
        for at in changed {
            self.notify.row_changed(at);
        }
    }

    /// The rows in view for the mode and the categories that are open, and the table told to read them again.
    fn rebuild(&self) {
        let mut state = self.state.borrow_mut();
        let ages = state.ages.as_ref().map(Vec::len);
        state.lines = match ages {
            Some(count) => (0..count).map(Line::Age).collect(),
            None => match state.mode {
                FileTypesMode::Extensions => {
                    (0..self.extensions.len()).map(Line::Extension).collect()
                }
                FileTypesMode::Categories => {
                    let mut lines = Vec::new();
                    for (at, group) in self.categories.iter().enumerate() {
                        lines.push(Line::Category(at));
                        if state.expanded[group.category as usize] {
                            lines.extend(
                                self.members[group.category as usize]
                                    .iter()
                                    .map(|&i| Line::Extension(i)),
                            );
                        }
                    }
                    lines
                }
            },
        };
        let mut parent = -1;
        let rows = state
            .lines
            .iter()
            .enumerate()
            .map(|(at, &line)| {
                if let Line::Category(_) = line {
                    parent = i32::try_from(at).unwrap_or(-1);
                }
                self.row(&state, line, parent)
            })
            .collect();
        state.rows = rows;
        drop(state);
        self.notify.reset();
    }

    /// The columns as the table draws them in `room`, the stretch one taking what the others leave, and their width
    /// together.
    pub fn columns(&self, room: f32) -> (Vec<TableColumn>, f32) {
        let facts = COLUMNS.map(|column| self.look.column(column));
        let layout = TableColumns::new(
            COLUMNS
                .iter()
                .zip(&facts)
                .map(|(&column, fact)| {
                    let id = column_id(column);
                    if column == STRETCH {
                        Column::elastic(id, fact.width, fact.min_width, true)
                    } else {
                        Column::new(id, fact.width, true).with_min(fact.min_width)
                    }
                })
                .collect(),
        );
        let columns = layout
            .displayed(room)
            .into_iter()
            .zip(facts)
            .map(|((_, width), fact)| TableColumn { width, ..fact })
            .collect();
        (columns, layout.total_width(room))
    }

    /// The table's row for `line`, from what `new` built: an extension hangs from `parent` in the Categories mode.
    fn row(&self, state: &State, line: Line, parent: i32) -> TableRow {
        let nested = state.mode == FileTypesMode::Categories;
        let (cells, swatch, depth, parent, expandable, expanded) = match line {
            Line::Extension(i) => {
                let item = &self.extensions[i];
                let (depth, parent) = if nested {
                    (CHILD_DEPTH, parent)
                } else {
                    (0, -1)
                };
                (item.cells.clone(), item.swatch, depth, parent, false, false)
            }
            Line::Category(i) => {
                let group = &self.categories[i];
                let open = state.expanded[group.category as usize];
                (group.cells.clone(), group.swatch, 0, -1, true, open)
            }
            Line::Age(i) => {
                let bucket = state.ages.as_ref().and_then(|ages| ages.get(i));
                (
                    bucket.map_or_else(ModelRc::default, |bucket| bucket.cells.clone()),
                    bucket.map_or_else(Color::default, |bucket| bucket.swatch),
                    0,
                    -1,
                    false,
                    false,
                )
            }
        };
        TableRow {
            cells,
            selected: state.highlight == Some(self.target_of(line)),
            depth,
            parent,
            expandable,
            expanded,
            kind: TableEntryKind::Swatch,
            swatch,
            state: TableRowState::Normal,
            progress: 0.0,
            after: SharedString::default(),
            badges: ModelRc::default(),
        }
    }

    fn target_of(&self, line: Line) -> Highlight {
        match line {
            Line::Extension(at) => {
                let row = &self.extensions[at].row;
                Highlight::Extension(row.extension, row.category)
            }
            Line::Category(at) => Highlight::Category(self.categories[at].category),
            Line::Age(bucket) => Highlight::Age(bucket),
        }
    }
}

/// A row's cells, one per column of `COLUMNS`; the share is of `total_size`.
fn cells(name: &str, totals: Totals, total_size: u64) -> ModelRc<TableCell> {
    let cells: Vec<TableCell> = COLUMNS
        .iter()
        .map(|column| match column {
            FileTypesColumn::Name => cell(name.to_owned(), InkTone::Normal),
            FileTypesColumn::Size => size_cell(totals.size, InkTone::Normal),
            FileTypesColumn::Share => cell(percent_text(totals.size, total_size), InkTone::Normal),
            FileTypesColumn::Files => cell(count_text(totals.files), InkTone::Normal),
        })
        .collect();
    ModelRc::new(VecModel::from(cells))
}

impl Model for FileTypes {
    type Data = TableRow;

    fn row_count(&self) -> usize {
        self.state.borrow().rows.len()
    }

    fn row_data(&self, row: usize) -> Option<TableRow> {
        self.state.borrow().rows.get(row).cloned()
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// The look of a window: its data colours and its translated words, asked of its globals. The Kit's map draws with
/// it too (`kit_treemap`), so its rectangles take the swatches' colours.
pub(crate) struct WindowLook<C: ComponentHandle>(pub(crate) Weak<C>);

impl<C> Look for WindowLook<C>
where
    C: ComponentHandle + 'static,
    for<'a> Data<'a>: Global<'a, C>,
    for<'a> FileTypesTexts<'a>: Global<'a, C>,
{
    fn colour(&self, category: FileCategory, shade: DataShade) -> Color {
        self.0.upgrade().map_or_else(Color::default, |window| {
            window
                .global::<Data>()
                .invoke_colour(ui_category(category), shade)
        })
    }

    fn category_name(&self, category: FileCategory) -> String {
        self.0.upgrade().map_or_else(String::new, |window| {
            window
                .global::<FileTypesTexts>()
                .invoke_category(ui_category(category))
                .to_string()
        })
    }

    fn no_extension(&self) -> String {
        self.0.upgrade().map_or_else(String::new, |window| {
            window
                .global::<FileTypesTexts>()
                .get_no_extension()
                .to_string()
        })
    }

    fn column(&self, column: FileTypesColumn) -> TableColumn {
        self.0
            .upgrade()
            .map_or_else(TableColumn::default, |window| {
                window.global::<FileTypesTexts>().invoke_column(column)
            })
    }

    fn age(&self, bucket: usize) -> Color {
        self.0.upgrade().map_or_else(Color::default, |window| {
            window.global::<Data>().invoke_age(ui_age(bucket))
        })
    }

    fn age_ink(&self, bucket: usize) -> FileCategory {
        // shortcut: the Treemap's names take their ink from a category, so an age's ink goes through one with the same
        // `on-data` (Video's dark, Other's light); a `Data.on-age` tone on the Treemap's labels would drop the detour.
        self.0.upgrade().map_or(FileCategory::Other, |window| {
            let data = window.global::<Data>();
            if data.invoke_on_age(ui_age(bucket)) == data.invoke_on_data(UiCategory::Video) {
                FileCategory::Video
            } else {
                FileCategory::Other
            }
        })
    }

    fn age_name(&self, bucket: usize) -> String {
        self.0.upgrade().map_or_else(String::new, |window| {
            window
                .global::<FileTypesTexts>()
                .invoke_age(ui_age(bucket))
                .to_string()
        })
    }
}

/// Gives the panel of `window` the columns laid out in `room`.
fn show_columns<C>(window: &C, types: &FileTypes, room: f32)
where
    C: ComponentHandle,
    for<'a> FileTypesApi<'a>: Global<'a, C>,
{
    let (columns, width) = types.columns(room);
    let api = window.global::<FileTypesApi>();
    api.set_columns(ModelRc::new(VecModel::from(columns)));
    api.set_columns_width(width);
}

/// Wires the panel of `window` to a list built from `stats` ([`list`], then [`attach`]).
pub fn install<C>(
    window: &C,
    stats: &Stats,
    on_highlight: impl Fn(Option<Highlight>) + 'static,
    on_filter: impl Fn(Highlight, FileTypesFilter) + 'static,
) -> Rc<FileTypes>
where
    C: ComponentHandle + 'static,
    for<'a> FileTypesApi<'a>: Global<'a, C>,
    for<'a> FileTypesTexts<'a>: Global<'a, C>,
    for<'a> Data<'a>: Global<'a, C>,
{
    let types = list(window, stats);
    attach(window, types.clone(), on_highlight, on_filter);
    types
}

/// The list of `stats` in `window`'s look, grouped as the panel's mode says now: a new scan keeps the mode the user
/// chose, and starts with nothing highlighted.
pub fn list<C>(window: &C, stats: &Stats) -> Rc<FileTypes>
where
    C: ComponentHandle + 'static,
    for<'a> FileTypesApi<'a>: Global<'a, C>,
    for<'a> FileTypesTexts<'a>: Global<'a, C>,
    for<'a> Data<'a>: Global<'a, C>,
{
    let types = FileTypes::new(stats, Box::new(WindowLook(window.as_weak())));
    types.set_mode(window.global::<FileTypesApi>().get_mode());
    types
}

/// Wires the panel of `window` to `types`, a new list or one shown before (another drive's, § 2.1): the rows, the
/// panel's mode and highlight as the list has them, the footer's figures, a click that highlights (`on_highlight` hears
/// it, `None` when the highlight goes) and a double click or Enter that asks for a filter (`on_filter`: what it stands
/// for, and the filter its chip shows).
pub fn attach<C>(
    window: &C,
    types: Rc<FileTypes>,
    on_highlight: impl Fn(Option<Highlight>) + 'static,
    on_filter: impl Fn(Highlight, FileTypesFilter) + 'static,
) where
    C: ComponentHandle + 'static,
    for<'a> FileTypesApi<'a>: Global<'a, C>,
{
    let api = window.global::<FileTypesApi>();
    api.set_rows(ModelRc::from(types.clone()));
    api.set_mode(types.mode());
    api.set_ages(types.lists_ages());
    api.set_highlighted(types.highlight().is_some());
    api.set_extension_count(crate::to_int(types.extension_count()));
    api.set_total_size(SharedString::from(size_text(types.total_size() as f64)));
    // The list turned to the ages or back (the map's colours, § 4.5): the header, the highlight it dropped and the
    // first column's title follow.
    let (t, weak) = (Rc::downgrade(&types), window.as_weak());
    types.when_ages_shown(move |ages| {
        if let (Some(window), Some(t)) = (weak.upgrade(), t.upgrade()) {
            let api = window.global::<FileTypesApi>();
            api.set_ages(ages);
            api.set_highlighted(t.highlight().is_some());
            show_columns(&window, &t, api.get_room());
        }
    });

    let weak = window.as_weak();
    let show: Rc<dyn Fn(Option<Highlight>)> = Rc::new(move |highlight| {
        if let Some(window) = weak.upgrade() {
            window
                .global::<FileTypesApi>()
                .set_highlighted(highlight.is_some());
        }
        on_highlight(highlight);
    });

    let (t, weak) = (types.clone(), window.as_weak());
    api.on_mode_selected(move |mode| {
        t.set_mode(mode);
        // The first column's title follows the mode.
        if let Some(window) = weak.upgrade() {
            let room = window.global::<FileTypesApi>().get_room();
            show_columns(&window, &t, room);
        }
    });
    let (t, weak) = (types.clone(), window.as_weak());
    api.on_room_reported(move |room| {
        if let Some(window) = weak.upgrade() {
            show_columns(&window, &t, room);
        }
    });
    let (t, s) = (types.clone(), show.clone());
    api.on_select(move |row| {
        if let Some(highlight) = usize::try_from(row).ok().and_then(|row| t.select(row)) {
            s(Some(highlight));
        }
    });
    let (t, s) = (types.clone(), show);
    api.on_clear_requested(move || {
        if t.clear() {
            s(None);
        }
    });
    let t = types.clone();
    api.on_activated(move |row| {
        let row = usize::try_from(row).ok();
        if let (Some(target), Some(filter)) = (
            row.and_then(|row| t.target(row)),
            row.and_then(|row| t.filter(row)),
        ) {
            on_filter(target, filter);
        }
    });
    let t = types.clone();
    api.on_tree_requested(move |row, action| {
        if let Ok(row) = usize::try_from(row) {
            t.tree_requested(row, action);
        }
    });
    // The room the panel kept from an earlier list; the first one comes once `wired` is set, so this goes last.
    show_columns(window, &types, api.get_room());
    api.set_wired(true);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Colours are the category's index in red and the shade's in green; words are the category's own name. The
    /// map's tests (`kit_treemap`) draw with the same colours.
    pub(crate) struct Stub;

    impl Look for Stub {
        fn colour(&self, category: FileCategory, shade: DataShade) -> Color {
            Color::from_rgb_u8(category as u8, shade_slot(shade) as u8, 0)
        }

        fn category_name(&self, category: FileCategory) -> String {
            category.name().to_owned()
        }

        fn no_extension(&self) -> String {
            "none".to_owned()
        }

        /// Every column 60 wide and titled by its id; the stretch one keeps at least 40.
        fn column(&self, column: FileTypesColumn) -> TableColumn {
            TableColumn {
                title: SharedString::from(column_id(column)),
                width: 60.0,
                min_width: if column == STRETCH { 40.0 } else { 0.0 },
                ..TableColumn::default()
            }
        }

        /// The bucket's index in blue.
        fn age(&self, bucket: usize) -> Color {
            Color::from_rgb_u8(0, 0, u8::try_from(bucket).unwrap_or(u8::MAX))
        }

        fn age_name(&self, bucket: usize) -> String {
            format!("age {bucket}")
        }

        fn age_ink(&self, _bucket: usize) -> FileCategory {
            FileCategory::Other
        }
    }

    /// `Stub`, counting how often a row's colour or words are asked for.
    struct Counting(Rc<std::cell::Cell<usize>>);

    impl Counting {
        fn count(&self) {
            self.0.set(self.0.get() + 1);
        }
    }

    impl Look for Counting {
        fn colour(&self, category: FileCategory, shade: DataShade) -> Color {
            self.count();
            Stub.colour(category, shade)
        }

        fn category_name(&self, category: FileCategory) -> String {
            self.count();
            Stub.category_name(category)
        }

        fn no_extension(&self) -> String {
            self.count();
            Stub.no_extension()
        }

        fn column(&self, column: FileTypesColumn) -> TableColumn {
            Stub.column(column)
        }

        fn age(&self, bucket: usize) -> Color {
            Stub.age(bucket)
        }

        fn age_ink(&self, bucket: usize) -> FileCategory {
            Stub.age_ink(bucket)
        }

        fn age_name(&self, bucket: usize) -> String {
            self.count();
            Stub.age_name(bucket)
        }
    }

    fn row(extension: &str, category: FileCategory, files: u64, size: u64) -> ExtensionRow {
        ExtensionRow {
            extension: Extension::of(&format!("x.{extension}")),
            category,
            totals: Totals {
                files,
                size,
                alloc: size,
            },
        }
    }

    /// Four videos (the third and fourth smaller than the three shades), one document, one file with no extension.
    fn stats() -> Stats {
        let extensions = vec![
            row("mp4", FileCategory::Video, 2, 800),
            row("txt", FileCategory::Document, 1, 150),
            row("mkv", FileCategory::Video, 1, 100),
            row("avi", FileCategory::Video, 1, 60),
            row("wmv", FileCategory::Video, 1, 40),
            row("", FileCategory::Other, 1, 10),
        ];
        let mut categories = [Totals::default(); CATEGORIES];
        for row in &extensions {
            let totals = &mut categories[row.category as usize];
            totals.files += row.totals.files;
            totals.size += row.totals.size;
        }
        Stats {
            extensions,
            categories,
        }
    }

    fn types() -> Rc<FileTypes> {
        FileTypes::new(&stats(), Box::new(Stub))
    }

    fn texts(types: &FileTypes) -> Vec<String> {
        (0..types.row_count())
            .map(|at| {
                types
                    .row_data(at)
                    .expect("a row")
                    .cells
                    .row_data(0)
                    .expect("a name")
                    .text
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn extensions_are_listed_largest_first_with_their_figures() {
        let types = types();
        assert_eq!(
            texts(&types),
            [".mp4", ".txt", ".mkv", ".avi", ".wmv", "none"]
        );
        let mp4 = types.row_data(0).expect("a row");
        let cells: Vec<_> = mp4
            .cells
            .iter()
            .map(|c| (c.text.to_string(), c.unit.to_string()))
            .collect();
        assert_eq!(
            cells,
            [
                (".mp4".to_owned(), String::new()),
                ("800".to_owned(), "B".to_owned()),
                ("69.0%".to_owned(), String::new()),
                ("2".to_owned(), String::new()),
            ]
        );
        assert_eq!((types.extension_count(), types.total_size()), (6, 1160));
    }

    #[test]
    fn the_three_largest_of_a_category_take_its_three_shades() {
        let types = types();
        let red_green = |at: usize| {
            let swatch = types.row_data(at).expect("a row").swatch;
            (swatch.red(), swatch.green())
        };
        let video = FileCategory::Video as u8;
        assert_eq!(red_green(0), (video, 0), "mp4: base");
        assert_eq!(red_green(2), (video, 1), "mkv: lighter");
        assert_eq!(red_green(3), (video, 2), "avi: darker");
        assert_eq!(red_green(4), (video, 0), "wmv: the fourth takes the base");
        assert_eq!(red_green(1), (FileCategory::Document as u8, 0), "txt: base");
    }

    #[test]
    fn categories_open_onto_their_extensions() {
        let types = types();
        types.set_mode(FileTypesMode::Categories);
        assert_eq!(texts(&types), ["video", "document", "other"]);
        let video = types.row_data(0).expect("a row");
        assert!(video.expandable && !video.expanded);
        assert_eq!(
            (video.swatch.red(), video.swatch.green()),
            (FileCategory::Video as u8, 0),
            "a category row carries its base colour"
        );
        assert_eq!(
            video.cells.row_data(1).expect("a size").text,
            "0.98",
            "1000 bytes"
        );

        types.tree_requested(0, TableTreeAction::Expand);
        assert_eq!(
            texts(&types),
            ["video", ".mp4", ".mkv", ".avi", ".wmv", "document", "other"]
        );
        let mkv = types.row_data(2).expect("a row");
        assert_eq!(
            (mkv.depth, mkv.parent),
            (1, 0),
            "an extension hangs from its category"
        );
        assert!(types.row_data(0).expect("a row").expanded);

        types.tree_requested(0, TableTreeAction::Collapse);
        assert_eq!(texts(&types), ["video", "document", "other"]);
        types.tree_requested(1, TableTreeAction::ExpandAll);
        assert_eq!(texts(&types)[2], ".txt");
    }

    #[test]
    fn a_click_highlights_one_row_and_clearing_takes_it_away() {
        let types = types();
        assert_eq!(
            types.select(2),
            Some(Highlight::Extension(
                Extension::of("x.mkv"),
                FileCategory::Video
            ))
        );
        let selected: Vec<bool> = (0..6)
            .map(|at| types.row_data(at).expect("a row").selected)
            .collect();
        assert_eq!(selected, [false, false, true, false, false, false]);
        assert!(types.clear());
        assert!(!types.clear(), "nothing left to clear");
        assert!(types.row_data(2).is_some_and(|row| !row.selected));

        types.set_mode(FileTypesMode::Categories);
        assert_eq!(
            types.select(0),
            Some(Highlight::Category(FileCategory::Video))
        );
        assert!(types.row_data(0).is_some_and(|row| row.selected));
        assert_eq!(
            types.select(99),
            None,
            "a row that does not exist highlights nothing"
        );
        assert_eq!(
            types.highlight(),
            Some(Highlight::Category(FileCategory::Video))
        );
    }

    #[test]
    fn a_mode_switch_keeps_the_highlight_and_selects_its_row_where_visible() {
        let types = types();
        let mkv = types.select(2);

        types.set_mode(FileTypesMode::Categories);
        types.tree_requested(0, TableTreeAction::Expand);
        assert_eq!(types.highlight(), mkv, "kept in the Categories mode");
        assert_eq!(texts(&types)[2], ".mkv");
        let selected: Vec<bool> = (0..types.row_count())
            .map(|at| types.row_data(at).expect("a row").selected)
            .collect();
        assert_eq!(selected, [false, false, true, false, false, false, false]);

        // A category has no row among the extensions, and is still highlighted there.
        let video = types.select(0);
        types.set_mode(FileTypesMode::Extensions);
        assert_eq!(types.highlight(), video, "kept in the Extensions mode");
        assert!((0..types.row_count()).all(|at| !types.row_data(at).expect("a row").selected));
    }

    #[test]
    fn rows_are_built_once_and_a_highlight_changes_only_their_selection() {
        let asked = Rc::new(std::cell::Cell::new(0));
        let types = FileTypes::new(&stats(), Box::new(Counting(asked.clone())));
        let built = asked.get();
        let cells = types.row_data(0).expect("a row").cells;
        for at in 0..types.row_count() {
            types.row_data(at);
        }
        types.select(2);
        types.set_mode(FileTypesMode::Categories);
        types.tree_requested(0, TableTreeAction::Expand);
        types.set_mode(FileTypesMode::Extensions);
        assert_eq!(
            asked.get(),
            built,
            "reading, highlighting or regrouping the rows asks the interface nothing again"
        );
        assert!(
            types.row_data(0).expect("a row").cells == cells,
            "a row keeps its cells' model"
        );
    }

    #[test]
    fn the_name_takes_the_room_the_other_columns_leave_down_to_its_minimum() {
        let types = types();
        let laid = |room: f32| {
            let (columns, total) = types.columns(room);
            let columns: Vec<(String, f32)> = columns
                .iter()
                .map(|column| (column.title.to_string(), column.width))
                .collect();
            (columns, total)
        };
        let column = |title: &str, width: f32| (title.to_owned(), width);
        assert_eq!(
            laid(300.0),
            (
                vec![
                    column("name", 120.0),
                    column("size", 60.0),
                    column("share", 60.0),
                    column("files", 60.0)
                ],
                300.0
            )
        );
        assert_eq!(laid(100.0).0[0], column("name", 40.0), "its minimum");
        assert_eq!(laid(100.0).1, 220.0, "wider than the room: it scrolls");
    }

    #[test]
    fn every_category_maps_to_slint_s_of_the_same_name() {
        for category in FileCategory::ALL {
            assert_eq!(
                format!("{:?}", ui_category(category)).to_lowercase(),
                category.name()
            );
        }
    }

    /// § 4.5 «File ages»: with the map coloured by age the list is the six buckets, newest first, with their totals and
    /// the age ramp's swatches; a file type's highlight goes, a bucket can be highlighted, and the file types come back.
    #[test]
    fn the_map_by_age_turns_the_list_into_six_age_buckets() {
        let types = types();
        types.select(0);
        let mut ages = [Totals::default(); AGES];
        ages[0] = Totals {
            files: 2,
            size: 300,
            alloc: 300,
        };
        ages[5] = Totals {
            files: 1,
            size: 100,
            alloc: 100,
        };
        assert!(
            types.set_ages(Some(&ages)),
            "the extension's highlight went"
        );
        assert_eq!(
            texts(&types),
            ["age 0", "age 1", "age 2", "age 3", "age 4", "age 5"]
        );
        let newest = types.row_data(0).expect("a row");
        assert_eq!(newest.swatch.blue(), 0, "the ramp's first colour");
        assert_eq!(
            newest.cells.row_data(2).expect("a share").text,
            "75.0%",
            "300 of 400 bytes"
        );
        assert_eq!(types.select(5), Some(Highlight::Age(5)));
        assert!(types.filter(5).is_none(), "an age is no filter");
        assert!(types.set_ages(None), "the age's highlight went");
        assert_eq!(texts(&types)[0], ".mp4");
    }

    #[test]
    fn a_highlight_covers_the_files_of_its_extension_in_its_category_or_the_whole_category() {
        let mp4 = Extension::of("a.mp4");
        let sys = Extension::of("pagefile.sys");
        let by_extension = Highlight::Extension(sys, FileCategory::System);
        assert!(by_extension.covers(&sys, FileCategory::System, Some(0)));
        assert!(
            !by_extension.covers(&sys, FileCategory::App, Some(0)),
            "another .sys is a program"
        );
        assert!(!by_extension.covers(&mp4, FileCategory::System, Some(0)));
        let by_category = Highlight::Category(FileCategory::Video);
        assert!(by_category.covers(&mp4, FileCategory::Video, Some(0)));
        assert!(!by_category.covers(&mp4, FileCategory::Audio, Some(0)));
        let by_age = Highlight::Age(4);
        assert!(
            by_age.covers(&mp4, FileCategory::Video, Some(4)),
            "a file of that age"
        );
        assert!(
            !by_age.covers(&mp4, FileCategory::Video, Some(5)),
            "an older one"
        );
        assert!(
            !by_age.covers(&mp4, FileCategory::Video, None),
            "no date, no age"
        );
        assert!(
            by_category.covers(&mp4, FileCategory::Video, None),
            "a type covers it"
        );
    }
}
