//! The map's pointer and keys (`docs/screens.md` § 6.1): the hit-test on the layout, the selection with its anchor, the
//! keyboard cursor and the items' outlines.

use diskdome_treemap::{Direction, MapRect, MapSource, Rect, RectKind, RingArc, Shape, neighbour};

use super::{MapView, rect};
use crate::generated::TreemapRect;

/// What a click, Space or an arrow does to the selection (§ 6.1), from the keys held with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    /// No key: only the item.
    Replace,
    /// Ctrl: adds or removes the item; an arrow moves only the cursor.
    Toggle,
    /// Shift: from the anchor to the item.
    Extend,
    /// Ctrl+Shift: adds the range from the anchor to the item.
    ExtendAdd,
}

impl SelectMode {
    /// The mode of a gesture made with Ctrl (`control`) and Shift (`shift`) held or not.
    pub fn of(control: bool, shift: bool) -> Self {
        match (control, shift) {
            (false, false) => Self::Replace,
            (true, false) => Self::Toggle,
            (false, true) => Self::Extend,
            (true, true) => Self::ExtendAdd,
        }
    }
}

impl MapView {
    /// What is under the pixel: the rectangle drawn last (on top) that covers it, a folder's frame being only a
    /// backdrop (the free-space block included, which is hovered only); in the Rings the arc or its legend's row, in
    /// the Layers the item, each as a rectangle of the layout would say it (no outline for an arc: the Rings draw
    /// theirs into the buffer).
    pub fn hit(&self, x: i32, y: i32) -> Option<MapRect> {
        match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .rev()
                .find(|r| {
                    r.kind != RectKind::Frame
                        && (r.rect.x0..r.rect.x1).contains(&x)
                        && (r.rect.y0..r.rect.y1).contains(&y)
                })
                .copied(),
            Shape::Rings => self
                .legend
                .iter()
                .find(|row| {
                    (row.row.x0..row.row.x1).contains(&x) && (row.row.y0..row.row.y1).contains(&y)
                })
                .map(|row| row.entry)
                .or_else(|| self.rings.hit(x, y))
                .map(|entry| self.item(entry, Rect::new(0, 0, 0, 0))),
            // The zoom root's bar is the Layers' header, not an item: selected, it would hand the whole zoom root (the
            // drive's root, «C:\») to the file actions.
            Shape::Layers => self
                .layers
                .hit(x, y)
                .filter(|&entry| entry != self.root())
                .map(|entry| {
                    let outline = self.layers.outline(entry).unwrap_or(Rect::new(0, 0, 0, 0));
                    self.item(entry, outline)
                }),
        }
    }

    /// The item under the pixel that can be selected and zoomed into: what `hit` finds, but the free space.
    pub fn item_at(&self, x: i32, y: i32) -> Option<MapRect> {
        self.hit(x, y).filter(|hit| hit.kind != RectKind::Free)
    }

    /// An arc or a layer as a rectangle of the layout: `entry` drawn at `outline`.
    fn item(&self, entry: u32, outline: Rect) -> MapRect {
        let drive = self.drive.read();
        MapRect {
            rect: outline,
            entry,
            category: drive.category(entry),
            shade: 0,
            mtime: drive.mtime(entry),
            depth: 0,
            kind: if drive.is_dir(entry) {
                RectKind::Piece
            } else {
                RectKind::File
            },
        }
    }

    /// The free-space block (§ 4.4 «Free space»), where it is drawn.
    pub fn free_rect(&self) -> Option<Rect> {
        if self.options.shape != Shape::Rectangles {
            return None;
        }
        self.layout
            .rects()
            .iter()
            .find(|r| r.kind == RectKind::Free)
            .map(|r| r.rect)
    }

    /// The Layers' items as rectangles of a layout, for the arrows: the levels under the zoom root's bar, which is no item.
    fn layer_rects(&self) -> Vec<MapRect> {
        self.layers
            .items()
            .iter()
            .filter(|item| item.level > 0)
            .map(|item| MapRect {
                rect: item.rect,
                entry: item.entry,
                category: 0,
                shade: 0,
                mtime: 0,
                depth: item.level,
                kind: RectKind::File,
            })
            .collect()
    }

    /// Every drawn piece of the selected items: the rectangles' and the layers' outlines, which Slint draws; none for
    /// the Rings, which draw theirs into the buffer. The selection is sorted once, so a large one (Ctrl+A in the table)
    /// costs a search per rectangle, not a scan.
    pub fn selected_rects(&self) -> Vec<TreemapRect> {
        let mut selected = self.selected.clone();
        selected.sort_unstable();
        match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .filter(|r| r.kind != RectKind::Frame && selected.binary_search(&r.entry).is_ok())
                .map(|r| rect(r.rect))
                .collect(),
            Shape::Rings => Vec::new(),
            Shape::Layers => self
                .layers
                .items()
                .iter()
                .filter(|item| selected.binary_search(&item.entry).is_ok())
                .map(|item| rect(item.rect))
                .collect(),
        }
    }

    /// § 6.1 on a press: a click selects the item under it, Ctrl+click adds or removes it, a click on nothing (the free
    /// space too) clears. Where § 6.1 is silent, Windows Explorer's rules: Shift+click selects from the anchor to the
    /// item in the map's order, Ctrl+Shift+click adds that range, and a plain press on an item selected with others
    /// keeps them all until the release (`release`), so a drag would take them all.
    pub fn click(&mut self, x: i32, y: i32, mode: SelectMode) {
        self.pressed = None;
        let Some(entry) = self.item_at(x, y).map(|hit| hit.entry) else {
            if mode == SelectMode::Replace {
                self.selected.clear();
                self.anchor = None;
                self.cursor = None;
            }
            return;
        };
        self.cursor = Some(entry);
        if mode == SelectMode::Replace && self.selected.len() > 1 && self.selected.contains(&entry)
        {
            self.pressed = Some(entry);
            self.anchor = Some(entry);
            return;
        }
        self.select(entry, mode);
    }

    /// The selection gestures a click and a key share: alone, only `entry`; Ctrl adds or removes it; Shift selects from
    /// the anchor to it in the map's order, Ctrl+Shift adds that range. Shift keeps the anchor, the others move it.
    fn select(&mut self, entry: u32, mode: SelectMode) {
        match mode {
            SelectMode::Extend | SelectMode::ExtendAdd => {
                let range = self.range(self.anchor.unwrap_or(entry), entry);
                if mode == SelectMode::ExtendAdd {
                    for item in range {
                        if !self.selected.contains(&item) {
                            self.selected.push(item);
                        }
                    }
                } else {
                    self.selected = range;
                }
                return;
            }
            SelectMode::Toggle => match self.selected.iter().position(|&e| e == entry) {
                Some(at) => {
                    self.selected.remove(at);
                }
                None => self.selected.push(entry),
            },
            SelectMode::Replace => self.selected = vec![entry],
        }
        self.anchor = Some(entry);
    }

    /// Space on the cursor (§ 6.1, the table's rule): selects it as a click would, Ctrl+Space adds or removes it,
    /// Shift+Space extends from the anchor. False with no cursor.
    pub fn select_cursor(&mut self, mode: SelectMode) -> bool {
        let Some(entry) = self.cursor else {
            return false;
        };
        self.select(entry, mode);
        true
    }

    /// An arrow (`docs/slint.md` › Accessibility and languages): selects the item next to the cursor that way, the
    /// first drawn when there is no cursor; with Shift, from the anchor to it, as a Shift+click; with Ctrl alone, moves
    /// only the cursor (§ 6.1, the table's rule: the cursor is not the selection). False at the map's edge. In the
    /// Rings, ← → move along the ring, ↑ toward the centre (the arc's folder), ↓ outward (its first arc).
    pub fn step(&mut self, direction: Direction, mode: SelectMode) -> bool {
        let next = match self.options.shape {
            Shape::Rectangles => step_on(self.layout.rects(), self.cursor, direction),
            Shape::Layers => step_on(&self.layer_rects(), self.cursor, direction),
            Shape::Rings => ring_step(self.rings.arcs(), self.cursor, direction),
        };
        let Some(entry) = next else {
            return false;
        };
        self.cursor = Some(entry);
        if mode != SelectMode::Toggle {
            self.select(entry, mode);
        }
        true
    }

    /// The cursor's first drawn piece, for its ring; none when it is not drawn (no cursor, or left in another zoom) or
    /// in the Rings, which outline it in the buffer.
    pub fn cursor_rect(&self) -> Option<TreemapRect> {
        let entry = self.cursor?;
        match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .find(|r| r.entry == entry && r.kind != RectKind::Frame)
                .map(|r| rect(r.rect)),
            Shape::Rings => None,
            Shape::Layers => self.layers.outline(entry).map(rect),
        }
    }

    /// The release of a press: a click on an item selected with others keeps only it; a drag leaves them all.
    pub fn release(&mut self, dragged: bool) {
        if let (Some(entry), false) = (self.pressed.take(), dragged) {
            self.selected = vec![entry];
        }
    }

    /// The items the shape draws, in its order: the rectangles largest first in each folder, the arcs ring by ring, the
    /// layers row by row under the zoom root's bar.
    fn drawn(&self) -> Vec<u32> {
        match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .filter(|r| r.kind != RectKind::Frame && r.kind != RectKind::Free)
                .map(|r| r.entry)
                .collect(),
            Shape::Rings => self.rings.arcs().iter().map(|arc| arc.entry).collect(),
            Shape::Layers => self
                .layers
                .items()
                .iter()
                .filter(|item| item.level > 0)
                .map(|item| item.entry)
                .collect(),
        }
    }

    /// The items from `from` to `to`, both in, in the order the shape draws them; only `to` when `from` is not drawn
    /// (an anchor left in another zoom).
    pub fn range(&self, from: u32, to: u32) -> Vec<u32> {
        let drawn = self.drawn();
        let at = |entry: u32| drawn.iter().position(|&e| e == entry);
        let (Some(start), Some(end)) = (at(from), at(to)) else {
            return vec![to];
        };
        let mut range = Vec::new();
        for &entry in &drawn[start.min(end)..=start.max(end)] {
            if !range.contains(&entry) {
                range.push(entry);
            }
        }
        range
    }

    /// § 6.1: a right click selects the item under it unless it is already selected; returns it.
    pub fn context_menu(&mut self, x: i32, y: i32) -> Option<u32> {
        let hit = self.item_at(x, y)?;
        if !self.selected.contains(&hit.entry) {
            self.selected = vec![hit.entry];
        }
        Some(hit.entry)
    }

    /// A zoom drops the selection's anchor and cursor, and the selection: what it named may no longer be drawn.
    pub(super) fn forget_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }
}

/// The item next to the `cursor` that way among `rects` (the first drawn with no cursor), by `neighbour`; never a
/// folder's frame nor the free space.
fn step_on(rects: &[MapRect], cursor: Option<u32>, direction: Direction) -> Option<u32> {
    let drawn = |r: &MapRect| r.kind != RectKind::Frame && r.kind != RectKind::Free;
    let from = cursor.and_then(|entry| rects.iter().position(|r| r.entry == entry && drawn(r)));
    let to = match from {
        Some(from) => neighbour(rects, from, direction),
        None => rects.iter().position(drawn),
    };
    to.and_then(|to| rects.get(to))
        .filter(|r| drawn(r))
        .map(|r| r.entry)
}

/// The arc next to the `cursor`'s that way (the first with no cursor): ← → the one before or after it on its ring
/// (clockwise is →), ↑ the arc of its folder on the ring inside, ↓ the first arc of its own on the ring outside; none at
/// a ring's end, at the centre or where nothing is.
fn ring_step(arcs: &[RingArc], cursor: Option<u32>, direction: Direction) -> Option<u32> {
    let Some(from) = cursor.and_then(|entry| arcs.iter().position(|arc| arc.entry == entry)) else {
        return arcs.first().map(|arc| arc.entry);
    };
    let arc = arcs[from];
    let on_ring = |other: &&RingArc| other.level == arc.level;
    let found = match direction {
        Direction::Right => arcs.get(from + 1).filter(on_ring),
        Direction::Left => from
            .checked_sub(1)
            .and_then(|before| arcs.get(before))
            .filter(on_ring),
        Direction::Up => arcs.iter().find(|outer| {
            outer.level + 1 == arc.level && outer.start <= arc.start && arc.start < outer.end
        }),
        Direction::Down => arcs.iter().find(|inner| {
            inner.level == arc.level + 1 && arc.start <= inner.start && inner.start < arc.end
        }),
    };
    found.map(|arc| arc.entry)
}

#[cfg(test)]
mod tests {
    use super::SelectMode;

    #[test]
    fn the_keys_held_choose_the_selection_mode() {
        assert_eq!(SelectMode::of(false, false), SelectMode::Replace);
        assert_eq!(SelectMode::of(true, false), SelectMode::Toggle);
        assert_eq!(SelectMode::of(false, true), SelectMode::Extend);
        assert_eq!(SelectMode::of(true, true), SelectMode::ExtendAdd);
    }
}
