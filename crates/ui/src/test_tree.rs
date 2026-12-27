//! Small scanned trees for the tests and the Kit (`CLAUDE.md` › Implementation rules: test helpers have one home):
//! entries pushed as a scanner pushes them, then `Tree::finish`, through the core's public API. The unit tests
//! (`explore_tree`), the Kit's fake drive (`kit_treemap`) and the off-screen tests (`tests/support/tree.rs`) build
//! theirs with it.

use diskdome_core::{Entry, Tree, flag};

/// The cluster of these trees, for their size on disk.
pub const CLUSTER: u32 = 4096;

/// A tree with nothing in it yet.
pub fn empty() -> Tree {
    Tree {
        cluster_size: CLUSTER,
        ..Tree::default()
    }
}

/// Adds `name` under `parent`, `size` bytes in whole clusters, a folder when `dir`; returns its index.
pub fn add(tree: &mut Tree, name: &str, parent: u32, size: u64, dir: bool) -> u32 {
    let name_off = tree.names.push(name.as_bytes());
    tree.push(Entry {
        name_off,
        name_len: u16::try_from(name.len()).unwrap_or(u16::MAX),
        parent,
        size,
        alloc: u32::try_from(size.div_ceil(u64::from(CLUSTER))).unwrap_or(u32::MAX),
        flags: flag::PRESENT | if dir { flag::DIR } else { 0 },
        ..Entry::default()
    })
}
