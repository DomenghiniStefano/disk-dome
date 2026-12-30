//! The type-ahead's rule over any list (§ 6.19): the menus' items ([`crate::menu::typeahead`]), the closed Select's
//! ([`crate::select::typeahead`]) and a table's rows (`TableNav.typeahead`, `crates/dome-ui/src/table.rs`, a group of
//! them in `table_typeahead.rs`). Names are compared folded ([`crate::fold`]).

use crate::fold::{fold, folded_starts_with};

/// The next candidate whose label starts with what was typed, ignoring case and accents, going round from `from`.
/// More letters narrow the search and keep the current candidate while it still matches; one letter typed again
/// («s», «s») moves to the next one starting with it. -1 if none matches. The `count` candidates come in increasing
/// order, the `k`-th being index `at(k)`, named `label(index)`. Over millions of rows the search costs only the names
/// it reads: the place to start from is found by halving, and a name is compared as it is folded, with no copy.
pub fn typeahead_over(
    count: usize,
    at: impl Fn(usize) -> i32,
    from: i32,
    typed: &str,
    label: impl Fn(i32) -> Option<String>,
) -> i32 {
    let Some((search, starts_after)) = search_of(typed) else {
        return -1;
    };
    let start = first_where(count, |k| {
        if starts_after {
            at(k) > from
        } else {
            at(k) >= from
        }
    });
    let start = if start == count { 0 } else { start };
    (0..count)
        .cycle()
        .skip(start)
        .take(count)
        .map(&at)
        .find(|&index| label(index).is_some_and(|name| folded_starts_with(&name, &search)))
        .unwrap_or(-1)
}

/// What the letters typed look for, folded ([`fold`]), and whether the search starts after the current item rather
/// than on it; `None` for nothing typed. One letter repeated looks for that letter, the next item on each press.
pub(crate) fn search_of(typed: &str) -> Option<(String, bool)> {
    let typed = fold(typed);
    let mut letters = typed.chars();
    let first = letters.next()?;
    let repeated = letters.clone().next().is_some() && letters.all(|c| c == first);
    let search: String = if repeated {
        first.to_string()
    } else {
        typed.clone()
    };
    // A new search, or one letter repeated, starts after the current item; a longer search starts on it.
    let starts_after = repeated || typed.chars().count() == 1;
    Some((search, starts_after))
}

/// The first of `0..count` for which `after` holds, `count` for none; `after` holds from some point on (the candidates
/// come in increasing order), so the answer is found by halving.
fn first_where(count: usize, after: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if after(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::first_where;

    /// The start of the search, found by halving: the first candidate past the point.
    #[test]
    fn the_first_candidate_past_a_point_is_found_by_halving() {
        let candidates = [2, 5, 5, 9];
        let past = |from: i32| first_where(candidates.len(), |k| candidates[k] > from);
        assert_eq!(past(-1), 0);
        assert_eq!(past(5), 3);
        assert_eq!(past(9), 4, "none: the count");
        assert_eq!(first_where(0, |_| true), 0);
    }
}
