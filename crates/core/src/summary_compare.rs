//! What changed between two summaries (`docs/screens.md` § 4.8 «Comparing with a saved scan»): per folder, per
//! extension and per category, what grew and what shrank, the largest change first. A pure function: what Compare,
//! History and `diskdome-cli summary-compare` show is worded elsewhere.
//!
//! Folders match by path. shortcut: no MFT file reference is kept yet, so a moved or renamed folder shows as one
//! shrunk and one grown; the summaries gain the reference with the Compare card, when the app reads the `$MFT`.

use std::collections::HashMap;
use std::hash::Hash;

use crate::category::FileCategory;
use crate::{Extension, Summary, Totals};

/// One thing's totals in the older and the newer summary; `None` where that summary does not list it (it did not
/// exist, or held too little to be kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change<K> {
    pub key: K,
    pub before: Option<Totals>,
    pub after: Option<Totals>,
}

impl<K> Change<K> {
    /// Size on disk gained, bytes; negative when it shrank. A side not listed counts as nothing.
    pub fn alloc_change(&self) -> i64 {
        let alloc =
            |side: Option<Totals>| side.map_or(0, |t| i64::try_from(t.alloc).unwrap_or(i64::MAX));
        alloc(self.after).saturating_sub(alloc(self.before))
    }
}

/// Everything that changed between two summaries; what stayed the same is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// Folders by their path below the root, the platform's separator between the names; the root itself is the
    /// summaries' first folder.
    pub folders: Vec<Change<String>>,
    pub extensions: Vec<Change<(Extension, FileCategory)>>,
    pub categories: Vec<Change<FileCategory>>,
}

/// What changed from `before` to `after`, each list the largest change on disk first (ties in the order the
/// summaries list them).
pub fn compare(before: &Summary, after: &Summary) -> Comparison {
    let folders = |summary: &Summary| {
        let paths = summary.paths(std::path::MAIN_SEPARATOR);
        paths
            .into_iter()
            .zip(summary.folders.iter().map(|folder| folder.totals))
            .skip(1)
            .collect::<Vec<_>>()
    };
    let extensions = |summary: &Summary| {
        summary
            .stats
            .extensions
            .iter()
            .map(|row| ((row.extension, row.category), row.totals))
            .collect::<Vec<_>>()
    };
    let categories = |summary: &Summary| {
        FileCategory::ALL
            .into_iter()
            .zip(summary.stats.categories)
            .collect::<Vec<_>>()
    };
    Comparison {
        folders: changes(folders(before), folders(after)),
        extensions: changes(extensions(before), extensions(after)),
        categories: changes(categories(before), categories(after)),
    }
}

/// The keys of `before` and `after` matched, the unchanged ones dropped, the largest change first.
fn changes<K: Eq + Hash + Clone>(
    before: Vec<(K, Totals)>,
    after: Vec<(K, Totals)>,
) -> Vec<Change<K>> {
    let mut out: Vec<Change<K>> = Vec::with_capacity(before.len().max(after.len()));
    let mut at: HashMap<K, usize> = HashMap::with_capacity(out.capacity());
    for (key, totals) in before {
        at.insert(key.clone(), out.len());
        out.push(Change {
            key,
            before: Some(totals),
            after: None,
        });
    }
    for (key, totals) in after {
        match at.get(&key) {
            Some(&i) => out[i].after = Some(totals),
            None => out.push(Change {
                key,
                before: None,
                after: Some(totals),
            }),
        }
    }
    out.retain(|change| change.before != change.after);
    // Stable: equal changes keep the summaries' order, so the result never depends on the hash map.
    out.sort_by_key(|change| std::cmp::Reverse(change.alloc_change().unsigned_abs()));
    out
}

#[cfg(test)]
mod tests {
    use super::compare;
    use crate::category::FileCategory;
    use crate::summary::tests::{CLUSTER, empty, summary_of};
    use crate::testing::add;
    use crate::{Summary, Tree};

    /// C: with Games (`games` bytes), Photos (`photos` bytes, left out when 0) and Temp (100 bytes in a .tmp file).
    fn drive(games: u64, photos: u64) -> Summary {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let folder = |tree: &mut Tree, name: &str, file: &str, size: u64| {
            let at = add(tree, name, root, 0, true);
            add(tree, file, at, size, false);
        };
        folder(&mut tree, "Games", "game.pak", games);
        if photos > 0 {
            folder(&mut tree, "Photos", "a.jpg", photos);
        }
        folder(&mut tree, "Temp", "x.tmp", 100);
        tree.finish(root);
        summary_of(&tree)
    }

    #[test]
    fn folders_that_grew_or_shrank_come_largest_change_first() {
        let before = drive(5_000, 2_000);
        let after = drive(5_500, 500);
        let changes = compare(&before, &after);
        let rows: Vec<(&str, i64)> = changes
            .folders
            .iter()
            .map(|change| (change.key.as_str(), change.alloc_change()))
            .collect();
        let cluster = i64::from(CLUSTER);
        assert_eq!(
            rows,
            [("Photos", -1_500 * cluster), ("Games", 500 * cluster)],
            "the larger change first, whichever way; Temp did not change"
        );
    }

    #[test]
    fn a_folder_in_one_summary_only_has_no_other_side() {
        let changes = compare(&drive(5_000, 0), &drive(5_000, 2_000));
        let photos = &changes.folders[0];
        assert_eq!(photos.key, "Photos");
        assert_eq!(photos.before, None);
        assert_eq!(photos.after.map(|t| t.files), Some(1));
    }

    #[test]
    fn extensions_and_categories_say_what_changed() {
        let changes = compare(&drive(5_000, 2_000), &drive(5_000, 0));
        let extensions: Vec<&str> = changes
            .extensions
            .iter()
            .map(|change| change.key.0.as_str())
            .collect();
        assert_eq!(extensions, ["jpg"]);
        assert_eq!(changes.extensions[0].after, None);
        let categories: Vec<FileCategory> =
            changes.categories.iter().map(|change| change.key).collect();
        assert_eq!(
            categories,
            [FileCategory::Image],
            "the category row is kept, its files gone"
        );
        assert_eq!(changes.categories[0].after.map(|t| t.files), Some(0));
    }
}
