//! The Statistics' first pass (`docs/screens.md` § 4.6): the counts of Content, the size bands, Space on disk,
//! Attributes and Links, each core's part merged in index order.

use std::collections::HashSet;

use super::{Attributes, BAND_EDGES, Content, Links, Space, keep_first_largest};
use crate::derived::ExtensionIds;
use crate::views::Scope;
use crate::{Attribute, Extension, Filter, Inherited, Totals, Tree, attr, flag};

/// The attribute bits of OneDrive's cloud files: pinned, unpinned or online only.
const CLOUD: u16 = attr::PINNED | attr::UNPINNED | attr::RECALL_ON_DATA_ACCESS;

/// What the first pass adds up.
pub(super) struct Tally {
    pub(super) content: Content,
    pub(super) bands: [Totals; BAND_EDGES.len() + 1],
    pub(super) space: Space,
    pub(super) attributes: Attributes,
    pub(super) links: Links,
    /// Per row of the extension table, whether a file counted has it.
    seen: Vec<bool>,
    /// The extensions of the files counted beyond the table.
    beyond: HashSet<Extension>,
}

impl Tally {
    fn new(rows: usize) -> Self {
        Tally {
            content: Content::default(),
            bands: [Totals::default(); BAND_EDGES.len() + 1],
            space: Space::default(),
            attributes: Attributes::default(),
            links: Links::default(),
            seen: vec![false; rows],
            beyond: HashSet::new(),
        }
    }

    pub(super) fn count(scope: &Scope) -> Self {
        let tree = scope.tree;
        let numbers = tree.extension_ids();
        // What each folder passes down, as the filters read it: 1 byte per entry, dropped before the names' pass.
        let mut inherited = Inherited::default();
        inherited.compute(tree, &Filter::default());
        let mut t = scope
            .in_parts(|part| Tally::count_part(part, &inherited, numbers))
            .into_iter()
            .reduce(Tally::merge)
            .unwrap_or_else(|| Tally::new(numbers.keys.len()));
        let distinct: HashSet<Extension> = numbers
            .keys
            .iter()
            .zip(&t.seen)
            .filter(|&(_, &seen)| seen)
            .map(|(&(extension, _), _)| extension)
            .chain(t.beyond.iter().copied())
            .filter(|extension| !extension.is_empty())
            .collect();
        t.content.extensions = distinct.len() as u64;
        t
    }

    fn count_part(scope: &Scope, inherited: &Inherited, numbers: &ExtensionIds) -> Self {
        let tree = scope.tree;
        let mut t = Tally::new(numbers.keys.len());
        scope.entries(|i| {
            if inherited.holds(tree, i, Attribute::Link) {
                t.links.reparse_points += 1;
                t.links.cloud += u64::from(tree.attrs[i] & CLOUD != 0);
            }
            if tree.is_dir(i as u32) {
                t.count_folder(scope, i as u32);
            } else {
                t.count_file(tree, i, inherited, numbers);
            }
        });
        t
    }

    fn count_file(&mut self, tree: &Tree, i: usize, inherited: &Inherited, numbers: &ExtensionIds) {
        let size = tree.size[i];
        let alloc = u64::from(tree.alloc[i]) * u64::from(tree.cluster_size);
        let c = &mut self.content;
        c.files += 1;
        c.empty_files += u64::from(size == 0);
        let extension = match self.seen.get_mut(usize::from(numbers.ids[i])) {
            Some(seen) => {
                *seen = true;
                numbers.keys[usize::from(numbers.ids[i])].0
            }
            None => {
                let (extension, _) = numbers.of(tree, i);
                self.beyond.insert(extension);
                extension
            }
        };
        c.without_extension += u64::from(extension.is_empty());
        // A band's `alloc` stays 0: nothing reads it.
        let band = &mut self.bands[BAND_EDGES.partition_point(|&edge| edge <= size)];
        band.files += 1;
        band.size += size;
        let s = &mut self.space;
        s.size += size;
        s.allocated += alloc;
        s.lost_to_rounding += alloc.saturating_sub(size);
        if tree.attrs[i] & attr::COMPRESSED != 0 {
            s.saved_by_compression += size.saturating_sub(alloc);
        }
        if tree.flags[i] & flag::EXTRA_LINK != 0 {
            s.extra_links.add(size, alloc);
        }
        for attribute in Attribute::ALL {
            if inherited.holds(tree, i, attribute) {
                self.attributes.0[attribute as usize].add(size, alloc);
            }
        }
    }

    fn count_folder(&mut self, scope: &Scope, folder: u32) {
        let tree = scope.tree;
        let c = &mut self.content;
        c.folders += 1;
        let children = tree.children(folder);
        c.empty_folders += u64::from(children.is_empty());
        let own = children
            .iter()
            .filter(|&&child| !tree.is_dir(child) && scope.passes(child as usize))
            .count() as u64;
        if own > 0 {
            keep_first_largest(&mut c.most_files, Some((folder, own)));
        }
    }

    /// Adds the numbers of `later`, a part of the scope that comes after this one.
    fn merge(mut self, later: Tally) -> Self {
        let (c, l) = (&mut self.content, later.content);
        c.files += l.files;
        c.folders += l.folders;
        c.empty_files += l.empty_files;
        c.empty_folders += l.empty_folders;
        c.without_extension += l.without_extension;
        keep_first_largest(&mut c.most_files, l.most_files);
        merge_all(&mut self.bands, later.bands);
        let (s, l) = (&mut self.space, later.space);
        s.size += l.size;
        s.allocated += l.allocated;
        s.lost_to_rounding += l.lost_to_rounding;
        s.saved_by_compression += l.saved_by_compression;
        s.extra_links.merge(l.extra_links);
        merge_all(&mut self.attributes.0, later.attributes.0);
        self.links.reparse_points += later.links.reparse_points;
        self.links.cloud += later.links.cloud;
        for (seen, l) in self.seen.iter_mut().zip(later.seen) {
            *seen |= l;
        }
        self.beyond.extend(later.beyond);
        self
    }
}

/// Adds each of `later` to the same slot of `totals`.
fn merge_all<const N: usize>(totals: &mut [Totals; N], later: [Totals; N]) {
    for (totals, later) in totals.iter_mut().zip(later) {
        totals.merge(later);
    }
}
