//! The entry names stored in UTF-8 pages (`docs/architecture.md`, data model).

/// Every name, UTF-8, back to back in pages, addressed by one global byte offset. A name never spans
/// two pages. A scanner hands over the buffer each of its workers filled as one page, so the names
/// are never copied into a single buffer (which would hold them twice for a moment).
#[derive(Debug, Default)]
pub struct Names {
    pages: Vec<Vec<u8>>,
    /// Global offset of each page's first byte.
    starts: Vec<u32>,
    len: u32,
    /// The last page came whole from [`Names::push_page`]: the next [`Names::push`] opens a page of its own, so a
    /// rename never grows (and copies) a scanner's page of hundreds of megabytes.
    sealed: bool,
}

impl Names {
    /// Adds a page and returns the global offset of its first byte.
    pub fn push_page(&mut self, mut page: Vec<u8>) -> u32 {
        let base = self.len;
        if !page.is_empty() {
            page.shrink_to_fit();
            self.len = self
                .len
                .saturating_add(u32::try_from(page.len()).unwrap_or(u32::MAX));
            self.starts.push(base);
            self.pages.push(page);
            self.sealed = true;
        }
        base
    }

    /// Appends one name to the last page, or to a new one after a page from [`Names::push_page`], and returns its
    /// offset.
    pub fn push(&mut self, name: &[u8]) -> u32 {
        let off = self.len;
        if self.pages.is_empty() || self.sealed {
            self.starts.push(off);
            self.pages.push(Vec::new());
            self.sealed = false;
        }
        if let Some(last) = self.pages.last_mut() {
            last.extend_from_slice(name);
            self.len = self
                .len
                .saturating_add(u32::try_from(name.len()).unwrap_or(u32::MAX));
        }
        off
    }

    /// The `len` bytes at global offset `off` (empty if out of range).
    pub fn get(&self, off: u32, len: u16) -> &[u8] {
        let page = self.starts.partition_point(|&s| s <= off);
        let Some(index) = page.checked_sub(1) else {
            return &[];
        };
        let start = (off - self.starts[index]) as usize;
        self.pages[index]
            .get(start..start + len as usize)
            .unwrap_or(&[])
    }

    /// Total bytes of names.
    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Bytes held, pages and their index included.
    pub fn heap_bytes(&self) -> usize {
        self.pages.iter().map(Vec::capacity).sum::<usize>()
            + self.pages.capacity() * size_of::<Vec<u8>>()
            + self.starts.capacity() * 4
    }

    /// Every byte in order, whatever the pages.
    pub fn bytes(&self) -> impl Iterator<Item = u8> + '_ {
        self.pages.iter().flatten().copied()
    }
}

/// Two `Names` are equal when they hold the same bytes, however they are paged.
impl PartialEq for Names {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.bytes().eq(other.bytes())
    }
}

impl Eq for Names {}

#[cfg(test)]
mod tests {
    use super::Names;

    #[test]
    fn names_are_found_across_pages() {
        let mut a = Names::default();
        assert_eq!(a.push_page(b"alphabeta".to_vec()), 0);
        assert_eq!(a.push_page(Vec::new()), 9, "an empty page takes no offset");
        assert_eq!(a.push_page(b"gamma".to_vec()), 9);
        assert_eq!(a.get(5, 4), b"beta");
        assert_eq!(a.get(9, 5), b"gamma");
        assert_eq!(a.get(12, 9), b"", "a name never spans two pages");
        let mut b = Names::default();
        b.push(b"alphabetagamma");
        assert_eq!(a, b, "equal bytes, different pages");
    }

    #[test]
    fn a_name_pushed_after_a_whole_page_leaves_that_page_alone() {
        let mut names = Names::default();
        names.push_page(b"scanned".to_vec());
        let before = names.pages[0].capacity();
        let off = names.push(b"renamed");
        assert_eq!(names.pages[0].capacity(), before, "the page is not grown");
        assert_eq!(names.get(off, 7), b"renamed");
        let next = names.push(b"again");
        assert_eq!(names.pages.len(), 2, "later names share the new page");
        assert_eq!(names.get(next, 5), b"again");
    }
}
