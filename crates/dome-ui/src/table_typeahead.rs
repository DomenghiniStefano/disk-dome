//! The table's type-ahead over millions of rows (§ 6.2, `TableNav.typeahead`): without it a letter reads every row's
//! name through `row_data`, and a letter no name starts with reads all of them. [`NameIndex`] groups the rows by the
//! first letter of their name, in row order, so a letter reads only the names that start with it and one that no name
//! starts with reads none; it takes 4 bytes a row. An app hands its rows to the table as [`IndexedRows`], with a
//! function that reads a row's name without building the row; `table_nav!` finds them there
//! ([`IndexedRows::of`]). The rule is the menus' ([`crate::menu::typeahead_over`]). Measured on 14 million rows:
//! `crates/ui/tests/table_typeahead_time_headless.rs`.

use slint::{Model, ModelRc, ModelTracker};

use crate::menu::{first_folded, typeahead_over};

/// A group for each ASCII first letter, then one for every other first letter and for an empty name.
const ASCII: usize = 128;
const OTHER: u8 = 128;
const GROUPS: usize = ASCII + 1;

/// The group of a name by its first letter, folded as a search compares it.
fn group_of(first: Option<char>) -> u8 {
    first
        .and_then(|c| u8::try_from(c).ok())
        .filter(u8::is_ascii)
        .unwrap_or(OTHER)
}

/// The rows grouped by the first letter of their name, each group in row order.
pub struct NameIndex {
    /// Where each group starts in `rows`, and where the last ends.
    starts: Vec<usize>,
    rows: Vec<u32>,
}

impl NameIndex {
    /// The index of `count` rows, `first(row)` being the first letter of a row's name, folded
    /// ([`crate::menu::first_folded`]).
    pub fn new(count: usize, first: impl Fn(usize) -> Option<char>) -> Self {
        let groups: Vec<u8> = (0..count).map(|row| group_of(first(row))).collect();
        let mut starts = vec![0; GROUPS + 1];
        for &group in &groups {
            starts[usize::from(group) + 1] += 1;
        }
        for group in 0..GROUPS {
            starts[group + 1] += starts[group];
        }
        let mut next = starts.clone();
        let mut rows = vec![0; count];
        for (row, &group) in groups.iter().enumerate() {
            let slot = &mut next[usize::from(group)];
            rows[*slot] = u32::try_from(row).unwrap_or(u32::MAX);
            *slot += 1;
        }
        Self { starts, rows }
    }

    /// The row whose name starts with `typed`, going round from `from`, as the menus' type-ahead; -1 for none. Only the
    /// rows of the typed letter's group are read, through `name(row)`.
    pub fn typeahead(&self, from: i32, typed: &str, name: impl Fn(usize) -> Option<String>) -> i32 {
        let group = usize::from(group_of(first_folded(typed)));
        let rows = &self.rows[self.starts[group]..self.starts[group + 1]];
        typeahead_over(
            rows.len(),
            |k| {
                rows.get(k)
                    .map_or(-1, |&row| i32::try_from(row).unwrap_or(-1))
            },
            from,
            typed,
            |row| usize::try_from(row).ok().and_then(&name),
        )
    }
}

/// Rows handed to a table with their names' index: the table's type-ahead searches through it
/// (`table_nav!`). The rows are shown as they are; when their order or their names change, the app hands the table new
/// `IndexedRows`. Until it does, rows inserted or removed under it make the search read every name, so none is missed.
pub struct IndexedRows<T> {
    rows: ModelRc<T>,
    index: NameIndex,
    name: Box<dyn Fn(usize) -> Option<String>>,
}

impl<T: 'static> IndexedRows<T> {
    /// `rows`, and `name(row)`, a row's name read without building the row.
    pub fn new(rows: ModelRc<T>, name: impl Fn(usize) -> Option<String> + 'static) -> Self {
        let index = NameIndex::new(rows.row_count(), |row| {
            name(row).and_then(|text| first_folded(&text))
        });
        Self {
            rows,
            index,
            name: Box::new(name),
        }
    }

    /// The indexed rows a table was given, if they are.
    pub fn of(rows: &ModelRc<T>) -> Option<&Self> {
        rows.as_any().downcast_ref::<Self>()
    }

    /// [`NameIndex::typeahead`] over these rows; over every row, read one by one, once rows were inserted or removed
    /// since the index was built (it would miss them).
    pub fn typeahead(&self, from: i32, typed: &str) -> i32 {
        let count = self.rows.row_count();
        if self.index.rows.len() != count {
            return typeahead_over(
                count,
                |row| i32::try_from(row).unwrap_or(-1),
                from,
                typed,
                |row| usize::try_from(row).ok().and_then(&self.name),
            );
        }
        self.index.typeahead(from, typed, &self.name)
    }
}

impl<T: 'static> Model for IndexedRows<T> {
    type Data = T;

    fn row_count(&self) -> usize {
        self.rows.row_count()
    }

    fn row_data(&self, row: usize) -> Option<T> {
        self.rows.row_data(row)
    }

    fn set_row_data(&self, row: usize, data: T) {
        self.rows.set_row_data(row, data);
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        self.rows.model_tracker()
    }

    fn as_any(&self) -> &dyn core::any::Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use slint::{Model, ModelRc, VecModel};

    use super::{IndexedRows, NameIndex};
    use crate::menu::first_folded;

    const NAMES: [&str; 6] = ["beta", "Alpha", "bravo", "élan", "", "Ébène"];

    fn index() -> NameIndex {
        NameIndex::new(NAMES.len(), |row| first_folded(NAMES[row]))
    }

    fn name(row: usize) -> Option<String> {
        NAMES.get(row).map(|name| (*name).to_owned())
    }

    /// The menus' rule, over the group of the letter typed.
    #[test]
    fn a_letter_finds_the_next_row_starting_with_it() {
        let index = index();
        assert_eq!(index.typeahead(-1, "b", name), 0);
        assert_eq!(index.typeahead(0, "b", name), 2, "after the current row");
        assert_eq!(index.typeahead(2, "b", name), 0, "going round");
        assert_eq!(index.typeahead(-1, "a", name), 1, "case does not matter");
    }

    /// The letters past the first narrow the search inside its group.
    #[test]
    fn more_letters_narrow_the_search() {
        assert_eq!(index().typeahead(0, "br", name), 2);
    }

    /// An accented first letter falls in its plain letter's group, as the search folds it.
    #[test]
    fn an_accented_first_letter_is_found_folded() {
        let index = index();
        assert_eq!(index.typeahead(-1, "e", name), 3);
        assert_eq!(index.typeahead(3, "e", name), 5);
    }

    /// A letter no name starts with reads no name.
    #[test]
    fn a_letter_no_name_starts_with_reads_none() {
        let read = |_: usize| -> Option<String> { panic!("no name is read") };
        assert_eq!(index().typeahead(-1, "x", read), -1);
    }

    /// `table_nav!` finds the index behind the table's rows.
    #[test]
    fn indexed_rows_are_found_behind_the_tables_model() {
        let rows: ModelRc<i32> = ModelRc::from(Rc::new(VecModel::from(vec![1, 2, 3])));
        let indexed = ModelRc::from(Rc::new(IndexedRows::new(rows, name)));
        assert_eq!(
            IndexedRows::of(&indexed).map(|rows| rows.typeahead(-1, "b")),
            Some(0)
        );
        let plain: ModelRc<i32> = ModelRc::from(Rc::new(VecModel::from(vec![1])));
        assert!(IndexedRows::of(&plain).is_none());
    }

    /// A row the app inserted after handing the rows over is found, though the index was built without it.
    #[test]
    fn a_row_inserted_since_the_index_was_built_is_found() {
        let names = Rc::new(VecModel::from(vec![
            String::from("alpha"),
            String::from("beta"),
        ]));
        let read = names.clone();
        let indexed = IndexedRows::new(ModelRc::from(names.clone()), move |row| read.row_data(row));
        names.push(String::from("zulu"));
        assert_eq!(indexed.typeahead(-1, "z"), 2);
    }
}
