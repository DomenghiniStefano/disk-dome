//! What the map is drawn from: a tree of sizes with a category per entry.
//!
//! [`MapSource`] is the only thing the layout and the name placement read, so the benchmark and
//! the tests use a [`SimpleTree`] while the app reads the scanned [`diskdome_core::Tree`] through
//! a [`CoreSource`], without copying it.

use diskdome_core::Tree;

use crate::{CATEGORIES, SHADES};

/// A tree the map can be drawn from.
pub trait MapSource {
    /// Size of an entry; a folder's is the total of everything below it.
    fn size(&self, i: u32) -> u64;
    fn is_dir(&self, i: u32) -> bool;
    fn children(&self, i: u32) -> &[u32];
    /// A file's category, or a folder's largest category (by bytes below it), below
    /// [`CATEGORIES`]: the index into the [`crate::Palette`].
    fn category(&self, i: u32) -> u8;
    /// A file's shade within its category, below [`crate::SHADES`]: the second index into the [`crate::Palette`]; a
    /// folder's is 0 (it takes its largest category's base).
    fn shade(&self, i: u32) -> u8;
    /// Length of the entry's name in characters, for the width of its label.
    fn name_chars(&self, i: u32) -> u32;
    /// The entry's last modification, Unix seconds (`Tree::mtime`): a file's, or a folder's own, which its piece,
    /// its remainder and its ring take in «Colours: Age» (§ 4.5). 0 for a source without dates, the default: every
    /// entry is then in the oldest bucket.
    fn mtime(&self, _i: u32) -> u32 {
        0
    }
}

/// A self-contained tree for benchmarks and tests: entries are added parent first, then
/// [`SimpleTree::finish`] links the children and sums the folder sizes and categories.
#[derive(Debug, Default, Clone)]
pub struct SimpleTree {
    parent: Vec<u32>,
    size: Vec<u64>,
    dir: Vec<bool>,
    category: Vec<u8>,
    shade: Vec<u8>,
    name_chars: Vec<u16>,
    mtime: Vec<u32>,
    child_start: Vec<u32>,
    children: Vec<u32>,
}

impl SimpleTree {
    /// The root folder is entry 0.
    pub const ROOT: u32 = 0;

    /// A tree holding only its root folder.
    pub fn new() -> Self {
        let mut tree = Self::default();
        tree.push(Self::ROOT, 0, true, 0, 4);
        tree
    }

    pub fn len(&self) -> usize {
        self.size.len()
    }

    pub fn is_empty(&self) -> bool {
        self.size.is_empty()
    }

    fn push(&mut self, parent: u32, size: u64, dir: bool, category: u8, name_chars: u16) -> u32 {
        let index = u32::try_from(self.size.len()).unwrap_or(u32::MAX);
        self.parent.push(parent);
        self.size.push(size);
        self.dir.push(dir);
        self.category.push(category.min(CATEGORIES as u8 - 1));
        self.shade.push(0);
        self.name_chars.push(name_chars);
        self.mtime.push(0);
        index
    }

    /// Adds a folder under `parent` (an entry added before) and returns its index.
    pub fn add_dir(&mut self, parent: u32, name_chars: u16) -> u32 {
        self.push(parent, 0, true, 0, name_chars)
    }

    /// Adds a file under `parent` (a folder added before) and returns its index.
    pub fn add_file(&mut self, parent: u32, size: u64, category: u8, name_chars: u16) -> u32 {
        self.push(parent, size, false, category, name_chars)
    }

    /// Gives the file `entry` its shade within its category (below [`crate::SHADES`]); a file added has the base, 0.
    pub fn set_shade(&mut self, entry: u32, shade: u8) {
        if let Some(slot) = self.shade.get_mut(entry as usize) {
            *slot = shade.min(SHADES as u8 - 1);
        }
    }

    /// Gives `entry` its last modification, Unix seconds; an entry added has 0.
    pub fn set_mtime(&mut self, entry: u32, mtime: u32) {
        if let Some(slot) = self.mtime.get_mut(entry as usize) {
            *slot = mtime;
        }
    }

    /// Links the children (largest first is not required: the layout sorts) and sums every
    /// folder's size and largest category.
    pub fn finish(&mut self) {
        let n = self.size.len();
        // Children in CSR form, counted then placed.
        let mut count = vec![0u32; n + 1];
        for i in 1..n {
            count[self.parent[i] as usize + 1] += 1;
        }
        for i in 0..n {
            count[i + 1] += count[i];
        }
        let mut cursor = count.clone();
        self.children = vec![0; n.saturating_sub(1)];
        for i in 1..n {
            let p = self.parent[i] as usize;
            self.children[cursor[p] as usize] = i as u32;
            cursor[p] += 1;
        }
        self.child_start = count;

        // Parents precede children, so one backward pass sums sizes and category bytes.
        let mut bytes = vec![[0u64; CATEGORIES]; n];
        for i in (0..n).rev() {
            if self.dir[i] {
                self.category[i] = largest(&bytes[i]);
            } else {
                bytes[i][self.category[i] as usize] += self.size[i];
            }
            if i > 0 {
                let p = self.parent[i] as usize;
                self.size[p] += self.size[i];
                let own = bytes[i];
                for (total, add) in bytes[p].iter_mut().zip(own) {
                    *total += add;
                }
            }
        }
    }
}

/// The index of the largest total (the first one on a tie).
fn largest(bytes: &[u64; CATEGORIES]) -> u8 {
    let mut best = 0;
    for (k, &b) in bytes.iter().enumerate() {
        if b > bytes[best] {
            best = k;
        }
    }
    best as u8
}

impl MapSource for SimpleTree {
    fn size(&self, i: u32) -> u64 {
        self.size[i as usize]
    }

    fn is_dir(&self, i: u32) -> bool {
        self.dir[i as usize]
    }

    fn children(&self, i: u32) -> &[u32] {
        let i = i as usize;
        match (self.child_start.get(i), self.child_start.get(i + 1)) {
            (Some(&start), Some(&end)) => &self.children[start as usize..end as usize],
            (Some(_), None) | (None, Some(_)) | (None, None) => &[],
        }
    }

    fn category(&self, i: u32) -> u8 {
        self.category[i as usize]
    }

    fn shade(&self, i: u32) -> u8 {
        self.shade[i as usize]
    }

    fn name_chars(&self, i: u32) -> u32 {
        u32::from(self.name_chars[i as usize])
    }

    fn mtime(&self, i: u32) -> u32 {
        self.mtime[i as usize]
    }
}

/// The scanned tree seen by the map: sizes and children read in place; one byte per entry holds
/// the category (files) or the largest category (folders), one more a file's shade, computed once
/// by [`CoreSource::new`].
pub struct CoreSource<'a> {
    tree: &'a Tree,
    category: Vec<u8>,
    shade: Vec<u8>,
}

impl<'a> CoreSource<'a> {
    /// `file_colour` gives a file's category (below [`CATEGORIES`]) and its shade within it (below
    /// [`SHADES`]: the side panel's, `docs/slint.md` › Colour). One depth-first pass from the root
    /// sums the folders' largest categories.
    pub fn new(tree: &'a Tree, file_colour: impl Fn(&Tree, u32) -> (u8, u8)) -> Self {
        let mut category = vec![0u8; tree.len()];
        let mut shade = vec![0u8; tree.len()];
        if tree.is_empty() {
            return Self {
                tree,
                category,
                shade,
            };
        }
        // Explicit stack: real trees can be deeper than the main thread's stack allows.
        struct Frame {
            entry: u32,
            next: usize,
            bytes: [u64; CATEGORIES],
        }
        let mut stack = vec![Frame {
            entry: tree.root,
            next: 0,
            bytes: [0; CATEGORIES],
        }];
        while let Some(top) = stack.last_mut() {
            let kids = tree.children(top.entry);
            if let Some(&child) = kids.get(top.next) {
                top.next += 1;
                if tree.is_dir(child) {
                    stack.push(Frame {
                        entry: child,
                        next: 0,
                        bytes: [0; CATEGORIES],
                    });
                } else {
                    let (c, s) = file_colour(tree, child);
                    let c = c.min(CATEGORIES as u8 - 1);
                    category[child as usize] = c;
                    shade[child as usize] = s.min(SHADES as u8 - 1);
                    top.bytes[c as usize] += tree.size[child as usize];
                }
            } else {
                let done_entry = top.entry;
                let done = top.bytes;
                category[done_entry as usize] = largest(&done);
                stack.pop();
                if let Some(parent) = stack.last_mut() {
                    for (total, add) in parent.bytes.iter_mut().zip(done) {
                        *total += add;
                    }
                }
            }
        }
        Self {
            tree,
            category,
            shade,
        }
    }

    pub fn root(&self) -> u32 {
        self.tree.root
    }
}

impl MapSource for CoreSource<'_> {
    fn size(&self, i: u32) -> u64 {
        self.tree.size[i as usize]
    }

    fn is_dir(&self, i: u32) -> bool {
        self.tree.is_dir(i)
    }

    fn children(&self, i: u32) -> &[u32] {
        self.tree.children(i)
    }

    fn category(&self, i: u32) -> u8 {
        self.category[i as usize]
    }

    fn shade(&self, i: u32) -> u8 {
        self.shade[i as usize]
    }

    fn name_chars(&self, i: u32) -> u32 {
        u32::try_from(self.tree.name(i).chars().count()).unwrap_or(u32::MAX)
    }

    fn mtime(&self, i: u32) -> u32 {
        self.tree.mtime[i as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::{CoreSource, MapSource, SimpleTree};
    use diskdome_core::{Entry, Tree, flag};

    /// An unnamed entry under `parent`.
    fn entry(parent: u32, size: u64, flags: u8) -> Entry {
        Entry {
            parent,
            size,
            flags,
            ..Entry::default()
        }
    }

    #[test]
    fn simple_tree_sums_sizes_and_largest_category() {
        let mut t = SimpleTree::new();
        let a = t.add_dir(SimpleTree::ROOT, 1);
        t.add_file(a, 10, 3, 1);
        t.add_file(a, 30, 5, 1);
        t.add_file(SimpleTree::ROOT, 15, 3, 1);
        t.finish();
        assert_eq!(t.size(SimpleTree::ROOT), 55);
        assert_eq!(t.size(a), 40);
        assert_eq!(t.category(a), 5);
        // Root: category 3 has 25 bytes, category 5 has 30.
        assert_eq!(t.category(SimpleTree::ROOT), 5);
        assert_eq!(t.children(SimpleTree::ROOT).len(), 2);
    }

    #[test]
    fn core_source_reads_the_scanned_tree() {
        let mut tree = Tree::with_slots(0);
        let present = flag::PRESENT;
        let root = tree.push(entry(0, 0, present | flag::DIR));
        let dir = tree.push(entry(root, 0, present | flag::DIR));
        let big = tree.push(entry(dir, 100, present));
        let small = tree.push(entry(root, 40, present));
        tree.finish(root);
        let source = CoreSource::new(&tree, |t, i| {
            if t.size[i as usize] > 50 {
                (7, 2)
            } else {
                (2, 0)
            }
        });
        assert_eq!(source.size(root), 140);
        assert_eq!(source.category(dir), 7);
        assert_eq!(source.category(root), 7);
        assert_eq!(
            (source.shade(big), source.shade(small), source.shade(dir)),
            (2, 0, 0),
            "a file keeps the shade it was given, a folder takes the base"
        );
    }

    #[test]
    fn a_file_keeps_the_shade_it_is_given_and_starts_at_the_base() {
        let mut t = SimpleTree::new();
        let shaded = t.add_file(SimpleTree::ROOT, 10, 3, 1);
        let plain = t.add_file(SimpleTree::ROOT, 20, 3, 1);
        t.set_shade(shaded, 1);
        t.finish();
        assert_eq!((t.shade(shaded), t.shade(plain)), (1, 0));
    }
}
