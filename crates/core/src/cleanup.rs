//! Clean-up's groups (`docs/screens.md` § 6.8 groups 1–3, § 4.5 «You can free», § 4.9 the «rebuildable» badge):
//! rebuildable folders, the user's temporary files and Downloads not modified for over a year, found on a worker from
//! the tree as it is. Rule 3: what is listed here is what DiskDome offers to delete, so every kind is guarded and a
//! doubt leaves an item out; nothing here deletes anything.

use crate::filter_parse::DAY;
use crate::protected::{below, chain, find, names_of, same_name, starts_with};
use crate::views::Scope;
use crate::{FilteredTotals, NONE, Totals, Tree, attr, flag};

/// Temporary files modified more recently than this are left out (§ 6.8: «modified in the last 24 hours»).
pub const TEMP_MIN_AGE: u32 = DAY;
/// Downloads are listed only when nothing in them changed for longer than this (§ 6.8: «over a year»).
pub const DOWNLOAD_MIN_AGE: u32 = 365 * DAY;

/// Folders whose content belongs to Windows or to installed programs: nothing inside them is rebuildable, and no user
/// place lies in one.
const SYSTEM_FOLDERS: [&str; 4] = [
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
];
/// Programs keep their own `node_modules` here (Electron apps, pnpm's global packages): never a project's.
const APP_DATA: &str = "AppData";
/// A lockfile beside `package.json`: the folder is a project whose `node_modules` an install rebuilds as it was.
const LOCKFILES: [&str; 6] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
    "bun.lockb",
];
/// The package managers' download caches, each as its names from the folder upwards: the next build or install
/// downloads what it needs again.
const CACHES: [&[&str]; 7] = [
    &["npm-cache", "Local", "AppData"],
    &["npm-cache", "Roaming", "AppData"],
    &["store", "pnpm", "Local", "AppData"],
    &[".pnpm-store"],
    &["registry", ".cargo"],
    &["git", ".cargo"],
    &["caches", ".gradle"],
];

/// The user's folders Clean-up looks in, as seen from one scan: built once per scanned drive or folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserPlaces {
    /// `%TEMP%`'s names below the scanned root; `None` when it is not in the scan or was refused.
    temp: Option<Vec<String>>,
    /// As `temp`, for the Downloads folder.
    downloads: Option<Vec<String>>,
}

impl UserPlaces {
    /// The user's `temp` and `downloads` folders (whole paths) for a scan of `scanned`. `personal` are the user's other
    /// folders (the profile, Desktop, Documents…), whose content is neither temporary nor downloaded. A place is refused
    /// (rule 3, a wrong one would offer the user's files) when it is a drive's or a share's root, lies in a system folder,
    /// is or holds a personal folder, or nests with the other place; Temp also when it is not named `Temp` or `Tmp`.
    pub fn new(
        scanned: &str,
        temp: Option<&str>,
        downloads: Option<&str>,
        personal: &[String],
    ) -> Self {
        let safe = |path: &str| {
            let names = names_of(path);
            let shallowest = if path.starts_with(r"\\") && !path.starts_with(r"\\?\") {
                3
            } else {
                2
            };
            names.len() >= shallowest
                && !names.iter().any(|n| is_system_folder(n))
                && !personal.iter().any(|p| starts_with(&names_of(p), &names))
        };
        let temp = temp.filter(|&t| {
            safe(t)
                && names_of(t)
                    .last()
                    .is_some_and(|n| same_name(n, "Temp") || same_name(n, "Tmp"))
        });
        let downloads = downloads.filter(|&d| {
            safe(d)
                && temp.is_none_or(|t| {
                    let (t, d) = (names_of(t), names_of(d));
                    !starts_with(&t, &d) && !starts_with(&d, &t)
                })
        });
        Self {
            temp: temp.and_then(|t| below(scanned, t)),
            downloads: downloads.and_then(|d| below(scanned, d)),
        }
    }
}

/// Clean-up's three groups below a root, each list sorted by size, the largest first. No item is in two groups, nor
/// inside another item of a group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupGroups {
    /// The topmost rebuildable folders ([`is_rebuildable`]), outside the other two groups' items.
    pub rebuildable: Vec<u32>,
    /// What `%TEMP%` holds, each item with nothing in it modified in the last [`TEMP_MIN_AGE`].
    pub temp: Vec<u32>,
    /// What Downloads holds, each item with nothing in it modified for over [`DOWNLOAD_MIN_AGE`].
    pub old_downloads: Vec<u32>,
    /// Per group, in that order: `files` counts its items (the header's «24 items»), `size` and `alloc` their bytes
    /// under the filter.
    pub totals: [Totals; 3],
}

/// Whether folder `i` is rebuildable (§ 4.9 badge, § 6.8 group 1), each kind with its guard:
/// - `node_modules` with `package.json` and a lockfile beside it, in no `AppData` folder: `npm install` (or yarn,
///   pnpm, bun) rebuilds it from the lockfile;
/// - `target` with `Cargo.toml` beside it and Cargo's `CACHEDIR.TAG` inside, in no `AppData` folder: `cargo build`
///   rebuilds it;
/// - the npm, pnpm, Cargo and Gradle download caches at their usual places ([`CACHES`]): downloaded again when needed.
///
/// Never a link, the scan's root, or anything inside Windows' or the programs' folders ([`SYSTEM_FOLDERS`]).
pub fn is_rebuildable(tree: &Tree, i: u32) -> bool {
    let name = tree.name(i);
    let project = same_name(name, "node_modules") || same_name(name, "target");
    // The cheap test first: a scan asks this of every folder.
    if i == tree.root
        || !tree.is_dir(i)
        || tree.attrs[i as usize] & attr::REPARSE_POINT != 0
        || !(project || CACHES.iter().any(|c| same_name(name, c[0])))
    {
        return false;
    }
    let names = full_names(tree, i);
    let above = &names[..names.len() - 1];
    if above.iter().any(|n| is_system_folder(n)) {
        return false;
    }
    if project {
        let parent = tree.parent[i as usize];
        let beside = |file: &str| has_file(tree, parent, file);
        let guarded = if same_name(name, "node_modules") {
            beside("package.json") && LOCKFILES.iter().any(|l| beside(l))
        } else {
            beside("Cargo.toml") && has_file(tree, i, "CACHEDIR.TAG")
        };
        return guarded && !above.iter().any(|n| same_name(n, APP_DATA));
    }
    CACHES.iter().any(|cache| {
        cache.len() <= names.len()
            && names
                .iter()
                .rev()
                .zip(cache.iter())
                .all(|(n, c)| same_name(n, c))
    })
}

/// Clean-up's groups below `root` (the drive's root or a zoom root), under `filtered` when a filter is in force; `now`
/// in Unix seconds.
pub fn groups(
    tree: &Tree,
    root: u32,
    places: &UserPlaces,
    now: u32,
    filtered: Option<&FilteredTotals>,
) -> CleanupGroups {
    let scope = Scope::new(tree, root, filtered);
    let temp = old_items(&scope, places.temp.as_deref(), now, TEMP_MIN_AGE);
    let old_downloads = old_items(&scope, places.downloads.as_deref(), now, DOWNLOAD_MIN_AGE);
    let mut taken: Vec<u32> = temp.iter().chain(&old_downloads).copied().collect();
    taken.sort_unstable();
    let rebuildable = topmost_rebuildable(&scope, &taken);
    let mut groups = CleanupGroups {
        rebuildable,
        temp,
        old_downloads,
        totals: [Totals::default(); 3],
    };
    let lists = [
        &mut groups.rebuildable,
        &mut groups.temp,
        &mut groups.old_downloads,
    ];
    for (list, totals) in lists.into_iter().zip(&mut groups.totals) {
        list.sort_by_key(|&i| (std::cmp::Reverse(bytes(tree, filtered, i).0), i));
        for &i in list.iter() {
            let (size, alloc) = bytes(tree, filtered, i);
            totals.add(size, alloc);
        }
    }
    groups
}

/// What Clean-up's header and Overview's «You can free» say (§ 6.8, § 4.5): the bytes on disk of the three groups
/// plus `verified_copies`, the bytes of the identical copies verified by comparing their content and not already in a
/// group (the copies' card knows which those are).
pub fn can_free_total(groups: &CleanupGroups, verified_copies: u64) -> u64 {
    groups.totals.iter().map(|t| t.alloc).sum::<u64>() + verified_copies
}

/// Logical and on-disk bytes of entry `i` under the filter.
fn bytes(tree: &Tree, filtered: Option<&FilteredTotals>, i: u32) -> (u64, u64) {
    match filtered.and_then(|f| f.passed.get(i as usize)) {
        Some(p) => (p.size, u64::from(p.alloc) * u64::from(tree.cluster_size)),
        None if filtered.is_some() => (0, 0),
        None => (tree.size[i as usize], tree.alloc_bytes(i)),
    }
}

/// The items directly in the folder at `place` that pass the filter, hold space, and have nothing in them modified for
/// longer than `min_age` before `now`.
fn old_items(scope: &Scope, place: Option<&[String]>, now: u32, min_age: u32) -> Vec<u32> {
    let tree = scope.tree;
    let Some(folder) = place.and_then(|names| find(tree, names)) else {
        return Vec::new();
    };
    if !scope.holds(folder) {
        return Vec::new();
    }
    // Links and online-only files free nothing here.
    let no_space = attr::REPARSE_POINT | attr::OFFLINE | attr::RECALL_ON_DATA_ACCESS;
    tree.children(folder)
        .iter()
        .copied()
        .filter(|&i| {
            scope.passes(i as usize)
                && tree.attrs[i as usize] & no_space == 0
                && newest(tree, i).is_some_and(|t| now.saturating_sub(t) > min_age)
        })
        .collect()
}

/// The last modification of entry `i` or anything inside it; `None` when one of them has no date, which could hide a
/// recent change.
fn newest(tree: &Tree, i: u32) -> Option<u32> {
    let mut newest = 0;
    let mut stack = vec![i];
    while let Some(e) = stack.pop() {
        let time = tree.mtime[e as usize];
        if time == 0 {
            return None;
        }
        newest = newest.max(time);
        if tree.is_dir(e) {
            stack.extend_from_slice(tree.children(e));
        }
    }
    Some(newest)
}

/// The rebuildable folders that pass the filter, each inside no other one and in none of the `taken` items (sorted).
fn topmost_rebuildable(scope: &Scope, taken: &[u32]) -> Vec<u32> {
    let tree = scope.tree;
    let mut found: Vec<u32> = scope
        .in_parts(|part| {
            let mut found = Vec::new();
            part.entries(|i| {
                if tree.flags[i] & flag::DIR != 0 && is_rebuildable(tree, i as u32) {
                    found.push(i as u32);
                }
            });
            found
        })
        .concat();
    found.sort_unstable();
    found
        .iter()
        .copied()
        .filter(|&i| !within(tree, tree.parent[i as usize], &found) && !within(tree, i, taken))
        .collect()
}

/// Whether `from` or a folder above it is in `set` (sorted).
fn within(tree: &Tree, from: u32, set: &[u32]) -> bool {
    let mut node = from;
    for _ in 0..tree.len() {
        if node == NONE {
            return false;
        }
        if set.binary_search(&node).is_ok() {
            return true;
        }
        if node == tree.root {
            return false;
        }
        node = tree.parent[node as usize];
    }
    false
}

/// The names from the top of the scanned path down to entry `i`: the root's own path first, which a folder scan names
/// in full (`C:\Users\me\AppData\Local`), so a guard sees the folders above the scan too.
fn full_names(tree: &Tree, i: u32) -> Vec<&str> {
    let mut names = names_of(tree.name(tree.root));
    names.extend(chain(tree, i).iter().map(|&e| tree.name(e)));
    names
}

fn is_system_folder(name: &str) -> bool {
    SYSTEM_FOLDERS.iter().any(|s| same_name(name, s))
}

/// Whether folder `folder` holds a file named `name`.
fn has_file(tree: &Tree, folder: u32, name: &str) -> bool {
    tree.children(folder)
        .iter()
        .any(|&c| !tree.is_dir(c) && same_name(tree.name(c), name))
}

#[cfg(test)]
mod tests {
    use super::{
        CleanupGroups, DOWNLOAD_MIN_AGE, TEMP_MIN_AGE, UserPlaces, can_free_total, groups,
        is_rebuildable,
    };
    use crate::filter_parse::DAY;
    use crate::testing::add;
    use crate::{Filter, FilteredTotals, Tree};
    const HOUR: u32 = DAY / 24;

    /// Now, in Unix seconds: 2026-12-28.
    const NOW: u32 = 1_798_416_000;

    /// A tree under construction with every entry dated `NOW` minus a day unless set otherwise.
    struct Drive {
        tree: Tree,
        root: u32,
    }

    impl Drive {
        fn new() -> Self {
            let mut tree = Tree {
                cluster_size: 1,
                ..Tree::default()
            };
            let root = add(&mut tree, ".", 0, 0, true);
            tree.mtime[root as usize] = NOW - DAY;
            Self { tree, root }
        }

        fn dir(&mut self, parent: u32, name: &str) -> u32 {
            let i = add(&mut self.tree, name, parent, 0, true);
            self.tree.mtime[i as usize] = NOW - DAY;
            i
        }

        fn file(&mut self, parent: u32, name: &str, size: u64) -> u32 {
            let i = add(&mut self.tree, name, parent, size, false);
            self.tree.mtime[i as usize] = NOW - DAY;
            i
        }

        /// The folders at `path` below the root, made as needed; returns the last.
        fn path(&mut self, path: &str) -> u32 {
            path.split('\\').fold(self.root, |parent, name| {
                let existing = self
                    .tree
                    .children(parent)
                    .iter()
                    .copied()
                    .find(|&c| self.tree.name(c) == name);
                existing.unwrap_or_else(|| self.dir(parent, name))
            })
        }

        fn age(&mut self, i: u32, seconds: u32) {
            self.tree.mtime[i as usize] = NOW - seconds;
        }

        fn finish(mut self) -> Tree {
            self.tree.finish(self.root);
            self.tree
        }
    }

    /// A project at `at` with `package.json`, the lockfile `lock` (none when empty) and `node_modules\x.js` (100 bytes);
    /// returns its `node_modules`.
    fn web_project(d: &mut Drive, at: &str, lock: &str) -> u32 {
        let project = d.path(at);
        d.file(project, "package.json", 1);
        if !lock.is_empty() {
            d.file(project, lock, 1);
        }
        let modules = d.dir(project, "node_modules");
        d.file(modules, "x.js", 100);
        modules
    }

    /// A Cargo project at `at`, with `Cargo.toml` when `manifest`, and `target\CACHEDIR.TAG` when `tag`.
    fn rust_project(d: &mut Drive, at: &str, manifest: bool, tag: bool) -> u32 {
        let project = d.path(at);
        if manifest {
            d.file(project, "Cargo.toml", 1);
        }
        let target = d.dir(project, "target");
        if tag {
            d.file(target, "CACHEDIR.TAG", 1);
        }
        d.file(target, "app.exe", 200);
        target
    }

    fn places(temp: Option<&str>, downloads: Option<&str>) -> UserPlaces {
        UserPlaces::new(
            r"C:\",
            temp,
            downloads,
            &[r"C:\Users\me".into(), r"C:\Users\me\Desktop".into()],
        )
    }

    fn me() -> UserPlaces {
        places(
            Some(r"C:\Users\me\AppData\Local\Temp\"),
            Some(r"C:\Users\me\Downloads"),
        )
    }

    #[test]
    fn target_without_cargo_toml_beside_it_is_not_rebuildable() {
        let mut d = Drive::new();
        let cargo = rust_project(&mut d, r"Code\rust", true, true);
        let maven = rust_project(&mut d, r"Code\java", false, true);
        let untagged = rust_project(&mut d, r"Code\old", true, false);
        let t = d.finish();
        assert!(is_rebuildable(&t, cargo));
        assert!(!is_rebuildable(&t, maven), "no Cargo.toml beside it");
        assert!(!is_rebuildable(&t, untagged), "no CACHEDIR.TAG inside it");
    }

    #[test]
    fn node_modules_needs_its_package_and_lockfile_outside_programs() {
        let mut d = Drive::new();
        let npm = web_project(&mut d, r"Code\web", "package-lock.json");
        let pnpm = web_project(&mut d, r"Code\other", "PNPM-LOCK.YAML");
        let unlocked = web_project(&mut d, r"Code\loose", "");
        let electron = web_project(
            &mut d,
            r"Users\me\AppData\Local\Programs\Editor\resources\app",
            "package-lock.json",
        );
        let installed = web_project(&mut d, r"Program Files\Tool", "package-lock.json");
        let t = d.finish();
        assert!(is_rebuildable(&t, npm));
        assert!(
            is_rebuildable(&t, pnpm),
            "names compare whatever their case"
        );
        assert!(!is_rebuildable(&t, unlocked), "no lockfile");
        assert!(!is_rebuildable(&t, electron), "a program's own, in AppData");
        assert!(!is_rebuildable(&t, installed), "inside Program Files");
    }

    #[test]
    fn caches_are_rebuildable_only_at_their_places() {
        let mut d = Drive::new();
        let npm = d.path(r"Users\me\AppData\Local\npm-cache");
        let cargo = d.path(r"Users\me\.cargo\registry");
        let cargo_bin = d.path(r"Users\me\.cargo\bin");
        let gradle = d.path(r"Users\me\.gradle\caches");
        let stray = d.path(r"Users\me\Documents\npm-cache");
        let t = d.finish();
        assert!(is_rebuildable(&t, npm));
        assert!(is_rebuildable(&t, cargo));
        assert!(is_rebuildable(&t, gradle));
        assert!(!is_rebuildable(&t, cargo_bin), "installed programs");
        assert!(!is_rebuildable(&t, stray), "not where npm keeps it");
    }

    #[test]
    fn a_folder_scan_sees_the_folders_above_it() {
        let mut d = Drive::new();
        let off = d.tree.names.push(r"C:\Users\me\AppData\Local".as_bytes());
        d.tree.name_off[d.root as usize] = off;
        d.tree.name_len[d.root as usize] = r"C:\Users\me\AppData\Local".len() as u16;
        let global = web_project(&mut d, r"pnpm\global\5", "pnpm-lock.yaml");
        let npm = d.path("npm-cache");
        let t = d.finish();
        assert!(!is_rebuildable(&t, global), "pnpm's global packages");
        assert!(
            is_rebuildable(&t, npm),
            "the cache, named from the scan's path"
        );
    }

    #[test]
    fn downloads_are_old_after_a_year_by_mtime() {
        let mut d = Drive::new();
        let downloads = d.path(r"Users\me\Downloads");
        let old = d.file(downloads, "setup.exe", 10);
        d.age(old, DOWNLOAD_MIN_AGE + DAY);
        let recent = d.file(downloads, "photo.jpg", 10);
        d.age(recent, DOWNLOAD_MIN_AGE - DAY);
        let undated = d.file(downloads, "mystery.bin", 10);
        d.age(undated, NOW);
        let folder = d.dir(downloads, "album");
        d.age(folder, DOWNLOAD_MIN_AGE + DAY);
        let inside = d.file(folder, "song.mp3", 10);
        d.age(inside, DAY);
        let t = d.finish();
        let g = groups(&t, t.root, &me(), NOW, None);
        assert_eq!(
            g.old_downloads,
            [old],
            "recent, undated and a folder with a recent file stay out"
        );
    }

    // § 6.8: «modified in the last 24 hours», counted in hours so a wrong constant fails.
    #[test]
    fn temp_files_of_the_last_day_are_left_out() {
        let mut d = Drive::new();
        let temp = d.path(r"Users\me\AppData\Local\Temp");
        let old = d.file(temp, "a.tmp", 5);
        d.age(old, 25 * HOUR);
        let fresh = d.file(temp, "b.tmp", 5);
        d.age(fresh, 23 * HOUR);
        let t = d.finish();
        let g = groups(&t, t.root, &me(), NOW, None);
        assert_eq!(g.temp, [old]);
    }

    #[test]
    fn no_item_is_listed_twice_and_the_total_counts_each_once() {
        let mut d = Drive::new();
        let modules = web_project(&mut d, r"Code\web", "yarn.lock");
        // A package's own node_modules inside the project's: listed with it, not again.
        let nested = d.dir(modules, "pkg");
        d.file(nested, "package.json", 1);
        d.file(nested, "yarn.lock", 1);
        d.dir(nested, "node_modules");
        // An old download holding a project: listed as the download only.
        let downloads = d.path(r"Users\me\Downloads");
        let zip = d.dir(downloads, "project");
        let package = d.file(zip, "package.json", 1);
        let lock = d.file(zip, "package-lock.json", 1);
        let zipped = d.dir(zip, "node_modules");
        let lib = d.file(zipped, "lib.js", 50);
        for i in [zip, package, lock, zipped, lib] {
            d.age(i, DOWNLOAD_MIN_AGE + DAY);
        }
        let t = d.finish();
        let g = groups(&t, t.root, &me(), NOW, None);
        assert_eq!(g.rebuildable, [modules]);
        assert_eq!(g.old_downloads, [zip]);
        assert_eq!(g.totals[0].files, 1);
        assert_eq!(g.totals[0].alloc, 102, "x.js and the package's two files");
        assert_eq!(g.totals[2].alloc, 52);
        assert_eq!(can_free_total(&g, 1000), 102 + 52 + 1000);
    }

    #[test]
    fn a_filter_counts_only_what_passes() {
        let mut d = Drive::new();
        let small = web_project(&mut d, r"Code\small", "yarn.lock");
        let big = web_project(&mut d, r"Code\big", "yarn.lock");
        d.file(big, "huge.bin", 10_000);
        let t = d.finish();
        let mut filtered = FilteredTotals::default();
        filtered.compute(
            &t,
            &Filter {
                size: 1_000..=u64::MAX,
                ..Filter::default()
            },
        );
        let g = groups(&t, t.root, &me(), NOW, Some(&filtered));
        assert_eq!(g.rebuildable, [big], "{small} holds nothing that passes");
        assert_eq!(g.totals[0].size, 10_000);
    }

    #[test]
    fn rows_are_sorted_by_size() {
        let mut d = Drive::new();
        let small = web_project(&mut d, r"Code\small", "yarn.lock");
        let big = web_project(&mut d, r"Code\big", "yarn.lock");
        d.file(big, "more.js", 500);
        let t = d.finish();
        assert_eq!(
            groups(&t, t.root, &me(), NOW, None).rebuildable,
            [big, small]
        );
    }

    #[test]
    fn a_place_that_could_hold_the_users_files_is_refused() {
        let mut d = Drive::new();
        let desktop = d.path(r"Users\me\Desktop");
        let old = d.file(desktop, "notes.txt", 10);
        d.age(old, DOWNLOAD_MIN_AGE + DAY);
        let top = d.file(d.root, "old.txt", 10);
        d.age(top, DOWNLOAD_MIN_AGE + DAY);
        let t = d.finish();
        let empty = CleanupGroups::default();
        for refused in [
            places(None, Some(r"C:\Users\me\Desktop")),
            places(None, Some(r"C:\Users\me")),
            places(None, Some(r"C:\")),
            places(Some(r"C:\"), None),
            places(Some(r"C:\Users\me\Desktop"), None),
            places(Some(r"C:\Windows\Temp"), None),
        ] {
            assert_eq!(
                groups(&t, t.root, &refused, NOW, None),
                empty,
                "{refused:?}"
            );
        }
    }
}
