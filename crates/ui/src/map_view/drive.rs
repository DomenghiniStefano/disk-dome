//! The scan as the map reads it (`docs/screens.md` § 4.4, § 4.5): [`TreeDrive`], a `Tree` with the colours copied out
//! once and its age buckets, and [`DriveRead`], the same under the read lock as the layouts' `MapSource`.

use std::sync::{Arc, RwLockReadGuard};

use diskdome_core::stats::{Extension, Stats};
use diskdome_core::{DAY, FileCategory, SharedTree, Totals, Tree, category_of};
use diskdome_treemap::{AGES, CoreSource, MapSource};

use crate::explore_tree::read;
use crate::file_types::{shade_slot, shaded_extensions};
use crate::to_int;

/// A scanned tree as the map reads it: sizes, children and names in place, a byte per entry for its colour's category
/// and another for its shade, and the totals of the six age buckets (§ 4.5 «Colours: Age»: the side panel's «File
/// ages»). The colours are copied once out of a `CoreSource`, which borrows the tree and so cannot be kept beside the
/// `SharedTree` (an owning source in `diskdome-treemap` would save the copy); an entry added since (an edit of the
/// model) takes its colour from its name. A clone shares the colours: the Overview's small map draws the same scan
/// (`src/overview.rs`).
#[derive(Clone)]
pub struct TreeDrive {
    tree: SharedTree,
    /// The three largest extensions of each category with their shades: the colour of an entry added since.
    shaded: Arc<[(Extension, FileCategory, u8)]>,
    category: Arc<[u8]>,
    shade: Arc<[u8]>,
    /// When the ages are counted from, Unix seconds: the moment this map was prepared. The map's age colours count
    /// from it too, so a rectangle's colour and the panel's bucket always agree.
    now: u32,
    /// The files of each age bucket, newest first (`diskdome_core::views::dates`).
    ages: [Totals; AGES],
}

impl TreeDrive {
    /// `tree`'s colours: every file in its category, the three largest extensions of each category (`stats`, the side
    /// panel's totals) in their shades (§ 2.1 «the exact shade»); and its age buckets, counted from now.
    pub fn new(tree: SharedTree, stats: &Stats) -> Self {
        let now = crate::scan_time::now_u32();
        Self::at(tree, stats, now)
    }

    /// [`TreeDrive::new`] with the ages counted from `now` (Unix seconds).
    pub fn at(tree: SharedTree, stats: &Stats, now: u32) -> Self {
        let shaded: Vec<(Extension, FileCategory, u8)> = shaded_extensions(stats)
            .into_iter()
            .filter_map(|(row, shade)| {
                let slot = u8::try_from(shade_slot(shade))
                    .ok()
                    .filter(|&slot| slot != 0)?;
                Some((row.extension, row.category, slot))
            })
            .collect();
        let (category, shade, ages) = {
            let tree = read(&tree);
            let source =
                CoreSource::new(&tree, |tree, entry| file_colour(&shaded, tree.name(entry)));
            let entries = 0..u32::try_from(tree.len()).unwrap_or(u32::MAX);
            // Only the ages are read: the day each moment falls on needs no time zone for them.
            let ages = diskdome_core::views::dates(&tree, tree.root, None, now, &|moment| {
                to_int(moment / DAY)
            })
            .ages;
            (
                entries
                    .clone()
                    .map(|entry| source.category(entry))
                    .collect::<Arc<[u8]>>(),
                entries
                    .map(|entry| source.shade(entry))
                    .collect::<Arc<[u8]>>(),
                ages,
            )
        };
        Self {
            tree,
            shaded: shaded.into(),
            category,
            shade,
            now,
            ages,
        }
    }

    /// The tree this map is of, to tell it from another scan's.
    pub fn shared(&self) -> &SharedTree {
        &self.tree
    }

    /// The tree and its colours under the read lock, as the layout and the names read them: never held across another
    /// call of this drive.
    pub fn read(&self) -> DriveRead<'_> {
        DriveRead {
            tree: read(&self.tree),
            drive: self,
        }
    }

    pub fn root(&self) -> u32 {
        self.read().tree.root
    }

    pub fn size(&self, entry: u32) -> u64 {
        self.read().size(entry)
    }

    pub fn name(&self, entry: u32) -> String {
        self.read().name(entry).to_owned()
    }

    /// The folder a zoom on `entry` goes to: itself for a folder, its folder for a file.
    pub fn folder_of(&self, entry: u32) -> u32 {
        self.read().tree.folder_of(entry)
    }

    /// The folders from the root down to `entry`, both in; only `entry` when the walk up never meets the root.
    pub fn trail(&self, entry: u32) -> Vec<u32> {
        self.read().trail(entry)
    }

    /// When the ages are counted from.
    pub fn now(&self) -> u32 {
        self.now
    }

    /// The files of each age bucket, newest first.
    pub fn ages(&self) -> &[Totals; AGES] {
        &self.ages
    }

    /// Whether any file has a last-modified date: «Colours: Age» needs them (§ 4.7: without dates the option is
    /// disabled with its reason).
    pub fn dated(&self) -> bool {
        self.ages.iter().any(|totals| totals.files > 0)
    }
}

/// A [`TreeDrive`] under the read lock.
pub struct DriveRead<'a> {
    tree: RwLockReadGuard<'a, Tree>,
    drive: &'a TreeDrive,
}

impl DriveRead<'_> {
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn name(&self, entry: u32) -> &str {
        if self.tree.contains(entry) {
            self.tree.name(entry)
        } else {
            ""
        }
    }

    pub fn trail(&self, entry: u32) -> Vec<u32> {
        let mut trail = vec![entry];
        let mut at = entry;
        // Bounded by the entries: a broken parent link cannot loop.
        for _ in 0..self.tree.len() {
            if at == self.tree.root {
                trail.reverse();
                return trail;
            }
            at = self.tree.parent_or_root(at);
            trail.push(at);
        }
        vec![entry]
    }

    /// The colour of an entry the scan's copy does not have: one added by an edit of the model.
    fn added_colour(&self, i: u32) -> (u8, u8) {
        file_colour(&self.drive.shaded, self.name(i))
    }
}

/// A file's colour in the map: its category and, for one of its category's three largest extensions, that one's shade.
fn file_colour(shaded: &[(Extension, FileCategory, u8)], name: &str) -> (u8, u8) {
    let category = category_of(name);
    let extension = Extension::of(name);
    let shade = shaded
        .iter()
        .find(|&&(e, c, _)| e == extension && c == category)
        .map_or(0, |&(_, _, shade)| shade);
    (category as u8, shade)
}

impl MapSource for DriveRead<'_> {
    fn size(&self, i: u32) -> u64 {
        self.tree.size.get(i as usize).copied().unwrap_or(0)
    }

    fn is_dir(&self, i: u32) -> bool {
        self.tree.is_dir(i)
    }

    fn children(&self, i: u32) -> &[u32] {
        self.tree.children(i)
    }

    fn category(&self, i: u32) -> u8 {
        self.drive
            .category
            .get(i as usize)
            .copied()
            .unwrap_or_else(|| self.added_colour(i).0)
    }

    fn shade(&self, i: u32) -> u8 {
        self.drive
            .shade
            .get(i as usize)
            .copied()
            .unwrap_or_else(|| self.added_colour(i).1)
    }

    fn name_chars(&self, i: u32) -> u32 {
        u32::try_from(self.tree.name(i).chars().count()).unwrap_or(u32::MAX)
    }

    fn mtime(&self, i: u32) -> u32 {
        self.tree.mtime.get(i as usize).copied().unwrap_or(0)
    }
}
