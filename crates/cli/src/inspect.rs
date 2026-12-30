//! `diskdome-cli inspect --dump FILE --path "C:\some\folder"`: a folder of an `$MFT` dump with its
//! largest children and the raw attributes of their records. For finding why a total differs from
//! WizTree's.

use diskdome_core::paths::same_name;
use diskdome_core::{Tree, flag};
use diskdome_scan_ntfs::dump::DumpSource;
use diskdome_scan_ntfs::record::{attribute_name, describe};

use crate::export::SEP;

/// The entry at `path` (`\`-separated, drive letter optional), file or folder, its names compared as Windows does.
fn find(tree: &Tree, path: &str) -> Option<u32> {
    let mut node = tree.root;
    let rest = path.split_once(':').map_or(path, |(_, r)| r);
    for part in rest.split(SEP).filter(|p| !p.is_empty()) {
        node = tree
            .children(node)
            .iter()
            .copied()
            .find(|&c| same_name(tree.name(c), part))?;
    }
    Some(node)
}

pub fn run(
    tree: &Tree,
    dump: &DumpSource,
    records: u64,
    path: &str,
    top: usize,
) -> Result<(), String> {
    let node = find(tree, path).ok_or_else(|| format!("not found: {path}"))?;
    println!(
        "{path}: size {}, allocated {}, {} children",
        tree.size[node as usize],
        tree.alloc_bytes(node),
        tree.children(node).len()
    );
    let mut kids: Vec<u32> = tree.children(node).to_vec();
    kids.sort_by_key(|&c| std::cmp::Reverse(tree.size[c as usize]));
    for &c in kids.iter().take(top) {
        let i = c as usize;
        let mut marks = String::new();
        if tree.flags[i] & flag::DIR != 0 {
            marks.push_str(" dir");
        }
        if tree.flags[i] & flag::EXTRA_LINK != 0 {
            marks.push_str(" extra-link");
        }
        println!(
            "  {:<48} size {:>14} alloc {:>14}  record {c}{marks}",
            tree.name(c),
            tree.size[i],
            tree.alloc_bytes(c)
        );
        if u64::from(c) < records
            && tree.flags[i] & flag::DIR == 0
            && let Some(rec) = dump.record(u64::from(c))
        {
            for a in describe(&rec) {
                println!(
                    "      {:#05x} {:<22} {:<18} {} flags {:#06x} vcn {} size {} alloc {} compressed {}",
                    a.kind,
                    attribute_name(a.kind),
                    if a.name.is_empty() {
                        "\"\"".to_string()
                    } else {
                        a.name.clone()
                    },
                    if a.non_resident {
                        "non-resident"
                    } else {
                        "resident"
                    },
                    a.flags,
                    a.first_vcn,
                    a.size,
                    a.alloc,
                    a.compressed
                );
            }
        }
    }
    Ok(())
}
