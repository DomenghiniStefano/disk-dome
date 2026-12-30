//! The table's type-ahead over millions of rows (§ 6.2, `TableNav.typeahead`): without it a letter reads every row's
//! name through `row_data`, and a letter no name starts with reads all of them. [`NameIndex`] sorts the rows by the
//! first [`KEY_BYTES`] bytes of their name, folded as a search compares it, so the rows whose name starts with the
//! letters typed sit side by side and are found by halving: a search reads a few dozen names, however many share its
//! first letter, and one that no name starts with reads none. Rows whose names share those bytes stay in row order, so
//! letters typed past them are searched among those rows alone, in row order. It keeps 4 bytes a row; building it
//! takes 24 bytes a row for a moment. An app hands its rows to the table as [`IndexedRows`], with a function that
//! reads a row's name without building the row; `table_nav!` finds them there ([`IndexedRows::of`]). The rule is the
//! menus' ([`crate::typeahead::typeahead_over`]). Measured on 14 million rows against a 16 ms target:
//! `crates/ui/tests/table_typeahead_time_headless.rs`.

use slint::{Model, ModelRc, ModelTracker};

use crate::fold::folded;
use crate::typeahead::{search_of, typeahead_over};

/// How many bytes of a folded name the index sorts on: a `u64`. Letters typed past them read the names of the rows
/// that share them.
/// shortcut: a search past 8 letters reads every row sharing its first 8 (≈ 30 ns a name, so 16 ms is ≈ 500 000
/// rows); a second sort inside those rows when real names crowd that much.
const KEY_BYTES: usize = 8;
/// The values of one byte: the radix sort's buckets.
const BYTE_VALUES: usize = 256;

/// The first [`KEY_BYTES`] bytes of a text folded as a search compares it (UTF-8, as [`folded`]), zeros past its
/// end, big-endian, so keys order as the texts' starts do. The ASCII start is folded byte by byte, as `folded` would.
fn key_of(text: &str) -> u64 {
    let plain = text
        .bytes()
        .take(KEY_BYTES)
        .take_while(u8::is_ascii)
        .count();
    let (head, rest) = text.split_at(plain);
    let bytes = head
        .bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .chain(folded(rest).flat_map(utf8_bytes));
    let mut key = [0; KEY_BYTES];
    for (slot, byte) in key.iter_mut().zip(bytes) {
        *slot = byte;
    }
    u64::from_be_bytes(key)
}

/// A character's UTF-8 bytes.
fn utf8_bytes(c: char) -> impl Iterator<Item = u8> {
    let mut bytes = [0; 4];
    let len = c.encode_utf8(&mut bytes).len();
    bytes.into_iter().take(len)
}

/// Byte `digit` of a key, the least significant first.
fn byte_at(key: u64, digit: usize) -> usize {
    usize::from(key.to_le_bytes()[digit])
}

/// Where each bucket starts, given how many fall in each.
fn starts_of(tally: &[usize; BYTE_VALUES]) -> [usize; BYTE_VALUES] {
    let mut starts = [0; BYTE_VALUES];
    let mut start = 0;
    for (slot, &count) in starts.iter_mut().zip(tally) {
        *slot = start;
        start += count;
    }
    starts
}

/// The rows in the order of their keys, rows with the same key in row order: a radix sort from the least significant
/// byte, which keeps that order, skipping a byte every key shares. `tally[digit][byte]` counts the keys with `byte` at
/// `digit`.
fn sorted_rows(mut keys: Vec<u64>, tally: &[[usize; BYTE_VALUES]; KEY_BYTES]) -> Vec<u32> {
    let count = keys.len();
    let mut rows: Vec<u32> = (0..count)
        .map(|row| u32::try_from(row).unwrap_or(u32::MAX))
        .collect();
    let (mut spare_keys, mut spare_rows) = (Vec::new(), Vec::new());
    for (digit, counts) in tally.iter().enumerate() {
        if counts.contains(&count) {
            continue;
        }
        spare_keys.resize(count, 0);
        spare_rows.resize(count, 0);
        let mut next = starts_of(counts);
        for (&key, &row) in keys.iter().zip(&rows) {
            let slot = &mut next[byte_at(key, digit)];
            spare_keys[*slot] = key;
            spare_rows[*slot] = row;
            *slot += 1;
        }
        std::mem::swap(&mut keys, &mut spare_keys);
        std::mem::swap(&mut rows, &mut spare_rows);
    }
    rows
}

/// The first of `rows` at `least` or past it, going round to the first of all; -1 for none. The rows come in any
/// order, so one pass keeps both: a few milliseconds over 14 million rows, no name read.
fn next_from(rows: &[u32], least: u32) -> i32 {
    let (mut next, mut first) = (u32::MAX, u32::MAX);
    for &row in rows {
        first = first.min(row);
        next = next.min(if row >= least { row } else { u32::MAX });
    }
    let found = if next == u32::MAX { first } else { next };
    i32::try_from(found).unwrap_or(-1)
}

/// The rows sorted by the start of their folded name ([`key_of`]), rows that share it in row order.
pub struct NameIndex {
    /// Where the rows of each first byte start in `rows`, and where the last ends: a first letter no name starts with
    /// is answered without reading a name.
    starts: Vec<usize>,
    rows: Vec<u32>,
}

impl NameIndex {
    /// The index of `count` rows, `name(row)` being a row's name. Every name is read once.
    pub fn new(count: usize, name: impl Fn(usize) -> Option<String>) -> Self {
        let mut tally = [[0; BYTE_VALUES]; KEY_BYTES];
        let keys: Vec<u64> = (0..count)
            .map(|row| {
                let key = name(row).map_or(0, |text| key_of(&text));
                for (digit, counts) in tally.iter_mut().enumerate() {
                    counts[byte_at(key, digit)] += 1;
                }
                key
            })
            .collect();
        let first_bytes = &tally[KEY_BYTES - 1];
        let starts = starts_of(first_bytes).into_iter().chain([count]).collect();
        Self {
            starts,
            rows: sorted_rows(keys, &tally),
        }
    }

    /// The row whose name starts with `typed`, going round from `from`, as the menus' type-ahead; -1 for none. Only the
    /// names the halving lands on are read, through `name(row)`, and past [`KEY_BYTES`] those of the rows sharing them.
    pub fn typeahead(&self, from: i32, typed: &str, name: impl Fn(usize) -> Option<String>) -> i32 {
        let Some((search, starts_after)) = search_of(typed) else {
            return -1;
        };
        let low = key_of(&search);
        let filled = u32::try_from(search.len().min(KEY_BYTES)).unwrap_or(u32::MAX);
        let high = low | u64::MAX.checked_shr(u8::BITS * filled).unwrap_or(0);
        let first = usize::from(low.to_be_bytes()[0]);
        let group = &self.rows[self.starts[first]..self.starts[first + 1]];
        let key = |row: &u32| {
            usize::try_from(*row)
                .ok()
                .and_then(&name)
                .map_or(0, |text| key_of(&text))
        };
        let begin = group.partition_point(|row| key(row) < low);
        let end = begin + group[begin..].partition_point(|row| key(row) <= high);
        let matching = &group[begin..end];
        if search.len() <= KEY_BYTES {
            let least = (i64::from(from) + i64::from(starts_after)).max(0);
            return next_from(matching, u32::try_from(least).unwrap_or(u32::MAX));
        }
        // Past the key, the rows sharing it are in row order: the menus' search over their names.
        typeahead_over(
            matching.len(),
            |k| {
                matching
                    .get(k)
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
        let index = NameIndex::new(rows.row_count(), &name);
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
    use std::cell::Cell;
    use std::rc::Rc;

    use slint::{Model, ModelRc, VecModel};

    use super::{IndexedRows, NameIndex};

    const NAMES: [&str; 6] = ["beta", "Alpha", "bravo", "élan", "", "Ébène"];

    fn index() -> NameIndex {
        NameIndex::new(NAMES.len(), name)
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

    /// Inside a letter every name starts with, the rows matching the letters typed are found by halving: a search reads
    /// a few names, not every name of that letter (card #238: «fz» read all 14 million).
    #[test]
    fn letters_inside_a_crowded_first_letter_read_few_names() {
        const COUNT: usize = 1000;
        let names: Vec<String> = (0..COUNT).map(|row| format!("file-{row:04}")).collect();
        let read = |row: usize| names.get(row).cloned();
        let index = NameIndex::new(COUNT, read);
        let reads = Cell::new(0);
        let counted = |row: usize| {
            reads.set(reads.get() + 1);
            read(row)
        };
        // Two halvings over the letter's rows.
        let most = 2 * usize::try_from(usize::BITS - COUNT.leading_zeros()).unwrap_or(COUNT);
        assert_eq!(index.typeahead(0, "file-099", counted), 990);
        assert!(
            reads.get() <= most,
            "a far match read {} names",
            reads.get()
        );
        reads.set(0);
        assert_eq!(index.typeahead(0, "fz", counted), -1);
        assert!(reads.get() <= most, "no match read {} names", reads.get());
    }

    /// Past the bytes the index sorts on, the rows sharing them are searched in row order, going round.
    #[test]
    fn letters_past_the_sorted_start_are_searched_in_row_order() {
        let names = ["photo-2026-b", "photo-2026-a", "photo-2026-b"];
        let read = |row: usize| names.get(row).map(|name| (*name).to_owned());
        let index = NameIndex::new(names.len(), read);
        assert_eq!(
            index.typeahead(1, "photo-2026-b", read),
            2,
            "on or after the current row"
        );
        assert_eq!(index.typeahead(2, "photo-2026-a", read), 1, "going round");
        assert_eq!(index.typeahead(0, "photo-2026-c", read), -1);
    }

    /// An accent past the first letters is folded as the search folds it, case too.
    #[test]
    fn an_accent_past_the_first_letters_is_found_folded() {
        let names = ["perchè.txt", "Perché.md"];
        let read = |row: usize| names.get(row).map(|name| (*name).to_owned());
        let index = NameIndex::new(names.len(), read);
        assert_eq!(index.typeahead(-1, "perche", read), 0);
        assert_eq!(index.typeahead(0, "PERCHE.M", read), 1);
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
