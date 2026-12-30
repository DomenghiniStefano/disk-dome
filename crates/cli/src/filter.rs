//! `diskdome-cli filter`: times a filter recompute on a scanned tree (`docs/screens.md` § 6.6; card #55 proposes at
//! most 150 ms on the reference drive's 13.8 million entries): the inherited exclusions, the filtered folder totals
//! and the statistics of what passes. The words that are no filter are the name search, read as the search field reads
//! them with both toggles off (words and wildcards, case ignored).

use std::time::{Duration, Instant};

use diskdome_core::{Case, FilteredTotals, MatchMode, NameQuery, Tree, parse_search};

use super::{best_after_first, ms, now_u32, print_memory};

/// Touches every part of the recompute: a type, a size, an attribute folders pass down and an excluded folder.
pub const DEFAULT: &str = "type:video,image,document size:>1MB -attr:system -path:Windows";
/// The first round also allocates the arrays; the others show a filter change.
const ROUNDS: usize = 5;

pub fn run(tree: &Tree, entries: u32, text: &str) -> Result<(), String> {
    let mut parsed = parse_search(text, now_u32(), diskdome_platform::clock::offset_at);
    if !parsed.errors.is_empty() {
        return Err(format!("filter {text:?}: {:?}", parsed.errors));
    }
    if !parsed.text.is_empty() {
        let name = NameQuery::new(&parsed.text, MatchMode::Words, Case::Ignore)
            .map_err(|e| format!("name {:?}: {e:?}", parsed.text))?;
        parsed.filter.name = Some(name);
    }
    let mut totals = FilteredTotals::default();
    let mut rounds = Vec::with_capacity(ROUNDS);
    let mut statistics = Duration::MAX;
    for _ in 0..ROUNDS {
        let start = Instant::now();
        totals.compute(tree, &parsed.filter);
        rounds.push(start.elapsed());
        let start = Instant::now();
        let stats = totals.stats(tree);
        statistics = statistics.min(start.elapsed());
        std::hint::black_box(stats);
    }
    let root = tree.root as usize;
    println!(
        "filter {text:?} on {entries} entries: {} files pass, {:.3} GB",
        totals.passed[root].files,
        totals.passed[root].size as f64 / 1e9
    );
    println!(
        "recompute: first {:.0} ms (allocates the arrays), then best {:.0} ms of {}; statistics {:.0} ms",
        ms(rounds[0]),
        ms(best_after_first(&rounds)),
        ROUNDS - 1,
        ms(statistics)
    );
    print_memory("memory after the filter");
    Ok(())
}
