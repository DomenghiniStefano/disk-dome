//! Small scanned trees for the tests and the Kit (`CLAUDE.md` › Implementation rules: test helpers have one home):
//! entries pushed as a scanner pushes them, then `Tree::finish`, through the core's public API. The unit tests
//! (`explore_tree`, `file_list`), the Kit's fake drive (`kit_treemap`) and the off-screen tests
//! (`tests/support/tree.rs`) build theirs with it.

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

/// A drive for the measurements on about 14 million entries (`explore_tree`, `file_list`): `top` folders of `sub`
/// folders of `files` files each, `file<n>.dat`, their sizes spread by primes.
pub fn wide_drive(top: u64, sub: u64, files: u64) -> Tree {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    for t in 0..top {
        let folder = add(&mut tree, &format!("top{t}"), root, 0, true);
        for s in 0..sub {
            let inner = add(&mut tree, &format!("sub{s}"), folder, 0, true);
            for file in 0..files {
                let size = (t * 7919 + s * 31 + file * 104_729) % 1_000_003;
                add(&mut tree, &format!("file{file}.dat"), inner, size, false);
            }
        }
    }
    tree.finish(root);
    tree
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
