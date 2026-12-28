//! Filters (`docs/screens.md` § 6.6 Search and filters): which files pass, and what the folders pass down to what they
//! hold. Size, dates, type and owner are the file's; hidden, system, compressed and path also hold for a folder's whole
//! content, so the folders alone are walked from the root down ([`Inherited::compute`]) to give each what it and its
//! parents say, and the per-file predicate ([`Filter::passes`]) reads its folder's without walking up or allocating.
//! The name search (§ 6.6, Search) is passed down too: a folder whose name matches shows with its whole content.

use std::ops::RangeInclusive;

use crate::derived::ExtensionIds;
use crate::parallel::in_chunks;
use crate::{Extension, FileCategory, NONE, NameQuery, Tree, attr, flag};

/// The attributes the Filters panel and `attr:` ask about, each `All · Only · Without` (§ 6.6, Attributes; the last
/// four are the Statistics' drill-downs, § 4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    Hidden,
    System,
    /// OneDrive online only: the content is downloaded when read.
    Online,
    /// A reparse point: symbolic links, junctions, app aliases (the Statistics' «Links», § 4.6).
    Link,
    /// Compressed by NTFS.
    Compressed,
    ReadOnly,
    /// Encrypted by EFS.
    Encrypted,
    Temporary,
    Sparse,
}

impl Attribute {
    pub const ALL: [Attribute; 9] = [
        Attribute::Hidden,
        Attribute::System,
        Attribute::Online,
        Attribute::Link,
        Attribute::Compressed,
        Attribute::ReadOnly,
        Attribute::Encrypted,
        Attribute::Temporary,
        Attribute::Sparse,
    ];

    /// Whether an entry with these inherited bits and own attributes has it.
    fn held(self, bits: u8, attrs: u16) -> bool {
        match self {
            Attribute::Hidden => bits & HIDDEN != 0,
            Attribute::System => bits & SYSTEM != 0,
            Attribute::Compressed => bits & COMPRESSED != 0,
            Attribute::Online => attrs & attr::RECALL_ON_DATA_ACCESS != 0,
            Attribute::Link => attrs & attr::REPARSE_POINT != 0,
            Attribute::ReadOnly => attrs & attr::READONLY != 0,
            Attribute::Encrypted => attrs & attr::ENCRYPTED != 0,
            Attribute::Temporary => attrs & attr::TEMPORARY != 0,
            Attribute::Sparse => attrs & attr::SPARSE != 0,
        }
    }
}

/// One attribute's choice in the Filters panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttrState {
    #[default]
    All,
    Only,
    Without,
}

impl AttrState {
    fn allows(self, held: bool) -> bool {
        match self {
            AttrState::All => true,
            AttrState::Only => held,
            AttrState::Without => !held,
        }
    }
}

/// What the files must be to pass. Across fields all must hold; within one, one value is enough (§ 6.6, Rules).
/// The default lets every file through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    /// The Type group: a file passes with one of these categories or one of these extensions; both empty: any type.
    pub categories: Vec<FileCategory>,
    pub extensions: Vec<Extension>,
    /// Logical size in bytes, both ends included.
    pub size: RangeInclusive<u64>,
    /// Last modification (`Tree::mtime`, Unix seconds), both ends included.
    pub modified: RangeInclusive<u32>,
    /// Indexed by `Attribute as usize`.
    pub attributes: [AttrState; Attribute::ALL.len()],
    /// The owners a file must have (one is enough), as the drive's owners are numbered (`Tree::owner`); empty: any owner.
    /// A file whose owner the scan does not know (a walk) passes none.
    pub owners: Vec<u16>,
    /// The folders a file must be inside (one is enough), each a folder name or a piece of path (`Users\stefa`, `\` or
    /// `/` between names, case ignored); empty: anywhere.
    pub inside: Vec<String>,
    /// The folders whose whole content is left out, written as `inside`.
    pub excluded: Vec<String>,
    /// The name search: a file passes when its name or a folder's above it matches; none: any name.
    pub name: Option<NameQuery>,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            categories: Vec::new(),
            extensions: Vec::new(),
            size: 0..=u64::MAX,
            modified: 0..=u32::MAX,
            attributes: [AttrState::All; Attribute::ALL.len()],
            owners: Vec::new(),
            inside: Vec::new(),
            excluded: Vec::new(),
            name: None,
        }
    }
}

// The bits of `Inherited::bits`: the entry or one of its folders is so.
const INSIDE: u8 = 1 << 0;
const EXCLUDED: u8 = 1 << 1;
const HIDDEN: u8 = 1 << 2;
const SYSTEM: u8 = 1 << 3;
const COMPRESSED: u8 = 1 << 4;
/// Its name matches the search, or a folder's above it does; every folder has it without a search.
const NAMED: u8 = 1 << 5;
/// The entry's own: a linked folder (a file's byte is 0).
const FOLDER: u8 = 1 << 6;

/// What every folder gets from itself and its parents under a filter (hidden, system, compressed, inside an included
/// folder, inside an excluded one, named by the search). Caller-owned and reused between filter changes: once its
/// array has the tree's length, a recompute allocates nothing.
#[derive(Debug, Default)]
pub struct Inherited {
    /// Indexed by entry; a linked folder's byte says what it gets, every other entry's is 0.
    bits: Vec<u8>,
}

impl Inherited {
    /// Two passes over the folders, after [`Tree::finish`]: what each says by itself in index order, where its name and
    /// attributes are read in order, split between the cores; then from the root down. The drive's own folder is not an
    /// item: NTFS marks it hidden and system, and that passes nothing down; its name matches no search.
    pub fn compute(&mut self, tree: &Tree, filter: &Filter) {
        self.bits.resize(tree.len(), 0);
        in_chunks(&mut self.bits, |start, chunk| {
            // A clone per chunk: each gets its own name search, whose engine keeps one cache per clone and makes the
            // threads that share one wait for it.
            let filter = filter.clone();
            let linked_folder = flag::LINKED | flag::DIR;
            for (i, bits) in (start..).zip(chunk) {
                // Every byte written: an edit may have turned a folder's slot into a file's.
                if tree.flags[i] & linked_folder != linked_folder {
                    *bits = 0;
                    continue;
                }
                let node = i as u32;
                *bits = FOLDER | own_bits(tree.attrs[i]);
                if filter.inside.iter().any(|p| names_folder(tree, node, p)) {
                    *bits |= INSIDE;
                }
                if filter.excluded.iter().any(|p| names_folder(tree, node, p)) {
                    *bits |= EXCLUDED;
                }
                if filter
                    .name
                    .as_ref()
                    .is_some_and(|q| q.matches_bytes(own_name(tree, i)))
                {
                    *bits |= NAMED;
                }
            }
        });
        let Some((&root, below)) = tree.folder_order().split_first() else {
            return;
        };
        let inside = if filter.inside.is_empty() { INSIDE } else { 0 };
        let named = if filter.name.is_none() { NAMED } else { 0 };
        self.bits[root as usize] = FOLDER | inside | named;
        for &node in below {
            let i = node as usize;
            self.bits[i] |= self.bits[tree.parent[i] as usize];
        }
    }

    /// What linked file `i` gets from its folders and its own attributes.
    fn of_file(&self, tree: &Tree, i: usize) -> u8 {
        self.bits[tree.parent[i] as usize] | own_bits(tree.attrs[i])
    }

    /// Whether linked entry `i` has `attribute` as a filter reads it (hidden, system and compressed from its folders
    /// too): the Statistics count what their drill-down shows (`docs/screens.md` § 4.6).
    pub(crate) fn holds(&self, tree: &Tree, i: usize, attribute: Attribute) -> bool {
        attribute.held(self.of_file(tree, i), tree.attrs[i])
    }

    /// Whether entry `i` is not a folder kept only on the way to what matches the search: a file, or a folder named by
    /// it or inside one so named (every folder without a search).
    pub(crate) fn named(&self, i: usize) -> bool {
        self.bits
            .get(i)
            .is_some_and(|&bits| bits & FOLDER == 0 || bits & NAMED != 0)
    }
}

pub(crate) fn own_name(tree: &Tree, i: usize) -> &[u8] {
    tree.names.get(tree.name_off[i], tree.name_len[i])
}

/// The attributes an entry passes down to what it holds.
fn own_bits(attrs: u16) -> u8 {
    let mut bits = 0;
    if attrs & attr::HIDDEN != 0 {
        bits |= HIDDEN;
    }
    if attrs & attr::SYSTEM != 0 {
        bits |= SYSTEM;
    }
    if attrs & attr::COMPRESSED != 0 {
        bits |= COMPRESSED;
    }
    bits
}

/// Whether folder `i` is the one `pattern` names: its last names are the pattern's, case ignored.
fn names_folder(tree: &Tree, i: u32, pattern: &str) -> bool {
    let mut node = i;
    let mut matched = false;
    for part in pattern.rsplit(['\\', '/']).filter(|part| !part.is_empty()) {
        if node == tree.root || node == NONE {
            return false;
        }
        if !same_name(own_name(tree, node as usize), part) {
            return false;
        }
        node = tree.parent[node as usize];
        matched = true;
    }
    matched
}

/// Windows ignores case in names. Two ASCII names compare as bytes (the same answer, and most names are ASCII); any
/// other is lower-cased char by char, so nothing allocates. A name that is not UTF-8, which a scanner never writes,
/// matches nothing.
fn same_name(name: &[u8], part: &str) -> bool {
    if name.is_ascii() && part.is_ascii() {
        return name.eq_ignore_ascii_case(part.as_bytes());
    }
    std::str::from_utf8(name).is_ok_and(|name| {
        name.chars()
            .flat_map(char::to_lowercase)
            .eq(part.chars().flat_map(char::to_lowercase))
    })
}

impl Filter {
    /// Whether file `i` passes, with `inherited` computed for this tree and this filter. Folders and entries not
    /// linked to the root never pass: a folder stays when a file inside passes (the filtered totals).
    pub fn passes(&self, tree: &Tree, i: u32, inherited: &Inherited) -> bool {
        self.file_passes(tree, i as usize, inherited, tree.extension_ids())
    }

    /// As [`Filter::passes`], with the tree's extension numbers at hand: the recompute's loop over every file.
    pub(crate) fn file_passes(
        &self,
        tree: &Tree,
        i: usize,
        inherited: &Inherited,
        numbers: &ExtensionIds,
    ) -> bool {
        let flags = tree.flags[i];
        if flags & flag::LINKED == 0 || flags & flag::DIR != 0 {
            return false;
        }
        // The file's own fields first: they are read in order, its folder's bits out of it.
        let own = self.size.contains(&tree.size[i])
            && self.modified.contains(&tree.mtime[i])
            && (self.owners.is_empty()
                || tree
                    .owner(i as u32)
                    .is_some_and(|owner| self.owners.contains(&owner)))
            && self.type_holds(tree, i, numbers);
        if !own {
            return false;
        }
        let bits = inherited.of_file(tree, i);
        let attrs = tree.attrs[i];
        bits & INSIDE != 0
            && bits & EXCLUDED == 0
            && Attribute::ALL
                .iter()
                .all(|&a| self.attributes[a as usize].allows(a.held(bits, attrs)))
            // The name last: the one test that reads more than a few bytes.
            && (bits & NAMED != 0
                || self
                    .name
                    .as_ref()
                    .is_some_and(|q| q.matches_bytes(own_name(tree, i))))
    }

    fn type_holds(&self, tree: &Tree, i: usize, numbers: &ExtensionIds) -> bool {
        if self.categories.is_empty() && self.extensions.is_empty() {
            return true;
        }
        let (extension, category) = numbers.of(tree, i);
        self.categories.contains(&category) || self.extensions.contains(&extension)
    }
}

#[cfg(test)]
mod tests {
    use super::{AttrState, Attribute, Filter, Inherited};
    use crate::side::Keyed;
    use crate::testing::add;
    use crate::{Extension, FileCategory, MatchMode, NameQuery, Tree, attr};

    /// The files of `tree` that pass `filter`, by name.
    fn passing(tree: &Tree, filter: &Filter) -> Vec<String> {
        let mut inherited = Inherited::default();
        inherited.compute(tree, filter);
        (0..tree.len() as u32)
            .filter(|&i| filter.passes(tree, i, &inherited))
            .map(|i| tree.name(i).to_owned())
            .collect()
    }

    /// `C:` with `Users\stefa\Downloads\{a.mp4,b.txt}`, `Windows\{notepad.exe}`, `pagefile.sys`, an orphan, and the
    /// root hidden and system as NTFS has it.
    fn drive() -> Tree {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        t.attrs[root as usize] = attr::HIDDEN | attr::SYSTEM;
        let users = add(&mut t, "Users", root, 0, true);
        let stefa = add(&mut t, "stefa", users, 0, true);
        let downloads = add(&mut t, "Downloads", stefa, 0, true);
        add(&mut t, "a.mp4", downloads, 1000, false);
        add(&mut t, "b.txt", downloads, 10, false);
        let windows = add(&mut t, "Windows", root, 0, true);
        add(&mut t, "notepad.exe", windows, 200, false);
        add(&mut t, "pagefile.sys", root, 5000, false);
        add(&mut t, "orphan.mp4", 99, 1, false);
        t.finish(root);
        t
    }

    fn index(t: &Tree, name: &str) -> usize {
        (0..t.len() as u32)
            .find(|&i| t.name(i) == name)
            .map_or(usize::MAX, |i| i as usize)
    }

    #[test]
    fn the_default_lets_every_linked_file_through() {
        assert_eq!(
            passing(&drive(), &Filter::default()),
            ["a.mp4", "b.txt", "notepad.exe", "pagefile.sys"],
            "no folder, no orphan; the root's hidden and system attributes pass nothing down"
        );
    }

    #[test]
    fn size_and_date_include_both_ends() {
        let mut t = drive();
        let at = index(&t, "a.mp4");
        t.mtime[at] = 100;
        let at = index(&t, "b.txt");
        t.mtime[at] = 200;
        let by_size = Filter {
            size: 200..=1000,
            ..Filter::default()
        };
        assert_eq!(passing(&t, &by_size), ["a.mp4", "notepad.exe"]);
        let by_date = Filter {
            modified: 100..=150,
            ..Filter::default()
        };
        assert_eq!(passing(&t, &by_date), ["a.mp4"]);
    }

    #[test]
    fn one_category_or_one_extension_is_enough() {
        let t = drive();
        let filter = Filter {
            categories: vec![FileCategory::Video],
            extensions: vec![Extension::of("x.TXT")],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &filter), ["a.mp4", "b.txt"]);
        let system = Filter {
            categories: vec![FileCategory::System],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &system), ["pagefile.sys"], "the name wins");
    }

    #[test]
    fn owners_are_the_drives_owners() {
        let mut t = drive();
        let at = index(&t, "b.txt");
        // Descriptor 7 is owned by the drive's owner 2; the other files' descriptors have no owner known.
        t.security[at] = 7;
        t.side.owners = Keyed::from_unsorted(vec![(7, 2)]);
        let filter = Filter {
            owners: vec![2, 9],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &filter), ["b.txt"]);
        let other = Filter {
            owners: vec![7],
            ..Filter::default()
        };
        assert!(passing(&t, &other).is_empty(), "an owner, not a descriptor");
    }

    #[test]
    fn a_hidden_folder_hides_what_it_holds() {
        let mut t = drive();
        let at = index(&t, "Downloads");
        t.attrs[at] = attr::HIDDEN;
        let mut only = Filter::default();
        only.attributes[Attribute::Hidden as usize] = AttrState::Only;
        assert_eq!(passing(&t, &only), ["a.mp4", "b.txt"]);
        let mut without = Filter::default();
        without.attributes[Attribute::Hidden as usize] = AttrState::Without;
        assert_eq!(passing(&t, &without), ["notepad.exe", "pagefile.sys"]);
    }

    #[test]
    fn system_and_compressed_pass_down_too() {
        let mut t = drive();
        let at = index(&t, "Windows");
        t.attrs[at] = attr::SYSTEM;
        let at = index(&t, "stefa");
        t.attrs[at] = attr::COMPRESSED;
        let mut filter = Filter::default();
        filter.attributes[Attribute::System as usize] = AttrState::Without;
        filter.attributes[Attribute::Compressed as usize] = AttrState::Only;
        assert_eq!(passing(&t, &filter), ["a.mp4", "b.txt"]);
    }

    #[test]
    fn online_and_link_are_the_files_own() {
        let mut t = drive();
        let at = index(&t, "Downloads");
        t.attrs[at] = attr::RECALL_ON_DATA_ACCESS | attr::REPARSE_POINT;
        let at = index(&t, "b.txt");
        t.attrs[at] = attr::RECALL_ON_DATA_ACCESS;
        let at = index(&t, "notepad.exe");
        t.attrs[at] = attr::REPARSE_POINT;
        let mut online = Filter::default();
        online.attributes[Attribute::Online as usize] = AttrState::Only;
        assert_eq!(passing(&t, &online), ["b.txt"]);
        let mut link = Filter::default();
        link.attributes[Attribute::Link as usize] = AttrState::Only;
        assert_eq!(passing(&t, &link), ["notepad.exe"]);
    }

    #[test]
    fn read_only_encrypted_temporary_and_sparse_are_the_files_own() {
        let mut t = drive();
        let at = index(&t, "Downloads");
        t.attrs[at] = attr::READONLY | attr::ENCRYPTED | attr::TEMPORARY | attr::SPARSE;
        let cases = [
            (Attribute::ReadOnly, attr::READONLY, "a.mp4"),
            (Attribute::Encrypted, attr::ENCRYPTED, "b.txt"),
            (Attribute::Temporary, attr::TEMPORARY, "notepad.exe"),
            (Attribute::Sparse, attr::SPARSE, "pagefile.sys"),
        ];
        for (_, bit, file) in cases {
            let at = index(&t, file);
            t.attrs[at] = bit;
        }
        for (attribute, _, file) in cases {
            let mut only = Filter::default();
            only.attributes[attribute as usize] = AttrState::Only;
            assert_eq!(passing(&t, &only), [file], "{attribute:?}");
        }
    }

    fn named(text: &str) -> Filter {
        Filter {
            name: Some(NameQuery::new(text, MatchMode::Words, false).expect("words")),
            ..Filter::default()
        }
    }

    #[test]
    fn the_name_search_keeps_the_files_whose_name_matches() {
        let t = drive();
        assert_eq!(passing(&t, &named("*.MP4")), ["a.mp4"], "no orphan");
        assert_eq!(passing(&t, &named("PAD")), ["notepad.exe"]);
        assert!(passing(&t, &named("zzz")).is_empty());
    }

    #[test]
    fn a_folder_whose_name_matches_shows_with_its_whole_content() {
        let mut t = drive();
        assert_eq!(
            passing(&t, &named("STEF")),
            ["a.mp4", "b.txt"],
            "the files below stefa, at every level"
        );
        let both = Filter {
            size: 100..=u64::MAX,
            ..named("downloads")
        };
        assert_eq!(
            passing(&t, &both),
            ["a.mp4"],
            "the other filters still hold"
        );
        let root = t.root as usize;
        let name = t.names.push("C:".as_bytes());
        t.name_off[root] = name;
        t.name_len[root] = 2;
        assert!(
            passing(&t, &named("c")).is_empty(),
            "the drive's own folder is no match"
        );
    }

    #[test]
    fn inside_takes_a_folder_name_or_a_piece_of_path() {
        let t = drive();
        let by_name = Filter {
            inside: vec!["downloads".to_owned()],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &by_name), ["a.mp4", "b.txt"], "case ignored");
        let by_path = Filter {
            inside: vec![r"Users\stefa".to_owned(), "Nowhere".to_owned()],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &by_path), ["a.mp4", "b.txt"], "one is enough");
        let wrong_parent = Filter {
            inside: vec!["Windows/Downloads".to_owned()],
            ..Filter::default()
        };
        assert!(passing(&t, &wrong_parent).is_empty());
        let a_file = Filter {
            inside: vec!["a.mp4".to_owned()],
            ..Filter::default()
        };
        assert!(passing(&t, &a_file).is_empty(), "a file is no folder");
    }

    #[test]
    fn an_excluded_folder_leaves_out_its_whole_content() {
        let mut t = drive();
        let windows = index(&t, "Windows");
        let name = t.names.push("WINDOWS".as_bytes());
        t.name_off[windows] = name;
        let filter = Filter {
            excluded: vec!["windows".to_owned(), "stefa".to_owned()],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &filter), ["pagefile.sys"]);
    }

    #[test]
    fn names_compare_without_case_beyond_ascii() {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let city = add(&mut t, "CITTÀ", root, 0, true);
        add(&mut t, "f.txt", city, 1, false);
        t.finish(root);
        let filter = Filter {
            inside: vec!["città".to_owned()],
            ..Filter::default()
        };
        assert_eq!(passing(&t, &filter), ["f.txt"]);
    }
}
