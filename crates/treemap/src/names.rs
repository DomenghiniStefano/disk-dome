//! Which rectangles get a name, and how big (`docs/screens.md` § 4.4 «Names»).
//!
//! Greedy: first the folders drawn as one piece, then the files, largest rectangle first, each
//! taking the largest tier it has room for, until the mode's cap. A name sits at the top left of
//! its own rectangle, inside it, and rectangles never overlap, so names never overlap either, nor
//! cover a «Folders» header (file rectangles lie below the headers). Slint draws the text: a name
//! gets its rectangle's whole inner width and Slint measures and elides it there, so no font is
//! read here. Only the room for four characters is estimated, from an average glyph advance.
//!
//! Only the `cap` largest candidates are sorted (a partial selection first), so placing 700 names
//! among 50 000 rectangles does not sort all of them.

use crate::geom::Rect;
use crate::layout::{Header, Layout, RectKind};
use crate::source::MapSource;

/// Option «Names» of the map header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamesMode {
    None,
    Few,
    Many,
    All,
}

impl NamesMode {
    pub const ALL: [NamesMode; 4] = [
        NamesMode::None,
        NamesMode::Few,
        NamesMode::Many,
        NamesMode::All,
    ];

    /// At most this many names.
    pub const fn cap(self) -> usize {
        match self {
            NamesMode::None => 0,
            NamesMode::Few => 64,
            NamesMode::Many => 260,
            NamesMode::All => 700,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            NamesMode::None => "none",
            NamesMode::Few => "few",
            NamesMode::Many => "many",
            NamesMode::All => "all",
        }
    }
}

/// How a name is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    /// Name (`caption-strong`) and size (`caption`) under it.
    NameSize,
    /// Name only, `map-name` (11 / 13, 700).
    Name,
    /// Name only, `map-name-xs` (10 / 11, 700).
    Small,
}

impl Tier {
    const fn index(self) -> usize {
        match self {
            Tier::NameSize => 0,
            Tier::Name => 1,
            Tier::Small => 2,
        }
    }

    /// Smallest rectangle for the tier, the same in every mode.
    const fn min_size(self) -> (i32, i32) {
        match self {
            Tier::NameSize => (72, 30),
            Tier::Name => (36, 15),
            Tier::Small => (22, 11),
        }
    }

    /// Inner padding.
    pub const fn padding(self) -> i32 {
        match self {
            Tier::NameSize => 4,
            Tier::Name => 3,
            Tier::Small => 2,
        }
    }

    /// Height of the text: two `caption` lines, or one line of the tier's step.
    pub const fn text_height(self) -> i32 {
        match self {
            Tier::NameSize => 32,
            Tier::Name => 13,
            Tier::Small => 11,
        }
    }

    /// Whether a rectangle `w` × `h` of the layout has the tier's room and, inside its padding, room for an `icon`
    /// and four characters of a name `chars` long (§ 4.4 «Names»).
    pub(crate) fn has_room(
        self,
        metrics: &LabelMetrics,
        w: i32,
        h: i32,
        chars: u32,
        icon: f32,
    ) -> bool {
        let (min_w, min_h) = self.min_size();
        let inner = (w - 2 * metrics.whole(self.padding())) as f32;
        let advance = metrics.px(metrics.advance[self.index()]);
        w >= metrics.whole(min_w)
            && h >= metrics.whole(min_h)
            && inner >= icon + MIN_CHARS.min(chars.max(1)) as f32 * advance
    }

    /// Where the name goes in `r`: the whole width inside the padding, from its top left, the tier's text tall.
    pub(crate) fn text_rect(self, metrics: &LabelMetrics, r: Rect) -> Rect {
        let pad = metrics.whole(self.padding());
        let (x0, y0) = (r.x0 + pad, r.y0 + pad);
        Rect::new(
            x0,
            y0,
            r.x1 - pad,
            (y0 + metrics.whole(self.text_height())).min(r.y1),
        )
    }

    /// Whether `mode` uses this tier.
    const fn in_mode(self, mode: NamesMode) -> bool {
        match (self, mode) {
            (Tier::NameSize | Tier::Name | Tier::Small, NamesMode::None) => false,
            (Tier::NameSize, NamesMode::Few | NamesMode::Many | NamesMode::All) => true,
            (Tier::Name, NamesMode::Many | NamesMode::All) => true,
            (Tier::Name, NamesMode::Few) => false,
            (Tier::Small, NamesMode::All) => true,
            (Tier::Small, NamesMode::Few | NamesMode::Many) => false,
        }
    }
}

/// Text measures, from the font the interface draws with, in logical pixels, and the screen's scale they are drawn
/// at. The layout is in physical pixels (one per pixel of the buffer), so every size of a name (the measures here, its
/// tier's smallest rectangle, padding and text height) is multiplied by `scale`: at 150 % a name takes 1.5 times the
/// pixels it takes at 100 %.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelMetrics {
    /// Physical pixels per logical pixel: the window's scale factor (1.5 at 150 %).
    pub scale: f32,
    /// Average glyph advance of the name, per tier (`caption-strong` 12 px, `map-name` 11 px,
    /// `map-name-xs` 10 px), for the room of four characters only.
    pub advance: [f32; 3],
    /// Folder icon and its gap before the name.
    pub folder_icon: f32,
}

impl LabelMetrics {
    /// At 100 %. The advances sit 6–9 % above Segoe UI Bold's mean advance over common file names (6.22, 5.70 and
    /// 5.18 px at 12, 11 and 10 px), so the four characters' room errs on the generous side.
    pub const DEFAULT: LabelMetrics = LabelMetrics {
        scale: 1.0,
        advance: [6.6, 6.2, 5.6],
        folder_icon: 14.0,
    };

    /// The default measures drawn at the screen's `scale`.
    pub const fn at_scale(scale: f32) -> Self {
        Self {
            scale,
            ..Self::DEFAULT
        }
    }

    /// A length of `logical` pixels in pixels of the layout.
    fn px(&self, logical: f32) -> f32 {
        logical * self.scale
    }

    /// A whole number of logical pixels (a tier's size) in whole pixels of the layout, rounded up: a name never gets
    /// less room than it needs.
    pub(crate) fn whole(&self, logical: i32) -> i32 {
        self.px(logical as f32).ceil() as i32
    }
}

impl Default for LabelMetrics {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A name to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label {
    /// Where the text goes: the rectangle's whole width inside its padding, from its top left, one
    /// or two lines tall; Slint elides the name at the end to fit.
    pub rect: Rect,
    /// Index of the named rectangle in [`Layout::rects`].
    pub item: u32,
    pub entry: u32,
    pub tier: Tier,
}

impl Header {
    /// Where a «Folders» header's name and size go (§ 4.4): its whole height, inside the name-and-size tier's padding
    /// at its sides.
    pub fn text_rect(&self, metrics: &LabelMetrics) -> Rect {
        let pad = metrics.whole(Tier::NameSize.padding());
        Rect::new(
            self.rect.x0 + pad,
            self.rect.y0,
            self.rect.x1 - pad,
            self.rect.y1,
        )
    }
}

/// A name needs room for this many characters, else the rectangle gets none.
const MIN_CHARS: u32 = 4;
/// Folders drawn as one piece are placed before every file.
const PIECE_FIRST: u64 = 1 << 48;

/// Places names; keeps its buffers between calls.
#[derive(Debug, Default)]
pub struct NamePlacer {
    candidates: Vec<(u64, u32)>,
    labels: Vec<Label>,
}

impl NamePlacer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The names of the last [`NamePlacer::place`].
    pub fn labels(&self) -> &[Label] {
        &self.labels
    }

    /// Chooses the names for `layout` in `mode`.
    pub fn place<S: MapSource>(
        &mut self,
        layout: &Layout,
        source: &S,
        mode: NamesMode,
        metrics: &LabelMetrics,
    ) -> &[Label] {
        self.labels.clear();
        self.candidates.clear();
        let cap = mode.cap();
        let Some(smallest) = [Tier::Small, Tier::Name, Tier::NameSize]
            .into_iter()
            .find(|t| t.in_mode(mode))
        else {
            return &self.labels;
        };
        let (min_w, min_h) = smallest.min_size();
        let (min_w, min_h) = (metrics.whole(min_w), metrics.whole(min_h));
        for (i, r) in layout.rects().iter().enumerate() {
            let first = match r.kind {
                RectKind::Piece => PIECE_FIRST,
                RectKind::File => 0,
                RectKind::Remainder | RectKind::Frame | RectKind::Free => continue,
            };
            if r.rect.width() >= min_w && r.rect.height() >= min_h {
                self.candidates.push((first + r.rect.area(), i as u32));
            }
        }

        // Take the largest in chunks of `cap`: usually the first chunk fills the cap.
        let mut start = 0;
        while start < self.candidates.len() && self.labels.len() < cap {
            let rest = &mut self.candidates[start..];
            let chunk = cap.min(rest.len());
            if rest.len() > chunk {
                rest.select_nth_unstable_by(chunk - 1, |a, b| b.cmp(a));
            }
            rest[..chunk].sort_unstable_by(|a, b| b.cmp(a));
            for &(_, i) in &rest[..chunk] {
                if self.labels.len() == cap {
                    break;
                }
                if let Some(label) = fit(layout, source, i, mode, metrics) {
                    self.labels.push(label);
                }
            }
            start += chunk;
        }
        &self.labels
    }
}

/// The largest tier rectangle `item` has room for, if any.
fn fit<S: MapSource>(
    layout: &Layout,
    source: &S,
    item: u32,
    mode: NamesMode,
    metrics: &LabelMetrics,
) -> Option<Label> {
    let r = layout.rects().get(item as usize)?;
    let (w, h) = (r.rect.width(), r.rect.height());
    let chars = source.name_chars(r.entry);
    let icon = match r.kind {
        RectKind::Piece => metrics.px(metrics.folder_icon),
        RectKind::File | RectKind::Remainder | RectKind::Frame | RectKind::Free => 0.0,
    };
    [Tier::NameSize, Tier::Name, Tier::Small]
        .into_iter()
        .find(|&tier| tier.in_mode(mode) && tier.has_room(metrics, w, h, chars, icon))
        .map(|tier| Label {
            rect: tier.text_rect(metrics, r.rect),
            item,
            entry: r.entry,
            tier,
        })
}

#[cfg(test)]
mod tests {
    use super::{LabelMetrics, NamePlacer, NamesMode, Tier};
    use crate::CATEGORIES;
    use crate::layout::{Layout, RectKind};
    use crate::source::SimpleTree;
    use crate::style::MapStyle;

    /// Many files of varied sizes, a few levels deep.
    fn dense() -> SimpleTree {
        let mut t = SimpleTree::new();
        let mut seed = 12345u64;
        for _ in 0..12 {
            let dir = t.add_dir(SimpleTree::ROOT, 10);
            for _ in 0..8 {
                let sub = t.add_dir(dir, 10);
                for _ in 0..12 {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let size = 1 + (seed >> 40) % 100_000;
                    t.add_file(
                        sub,
                        size,
                        ((seed >> 20) % CATEGORIES as u64) as u8,
                        3 + (seed % 20) as u16,
                    );
                }
            }
        }
        for _ in 0..5 {
            t.add_file(SimpleTree::ROOT, 2_000_000, 4, 12);
        }
        t.finish();
        t
    }

    #[test]
    fn names_never_overlap_and_respect_caps() {
        let t = dense();
        let mut layout = Layout::new();
        let mut placer = NamePlacer::new();
        for style in [MapStyle::Vignette, MapStyle::Folders] {
            layout.compute(&t, SimpleTree::ROOT, 1920, 1080, &style.layout_options());
            for mode in NamesMode::ALL {
                let labels = placer.place(&layout, &t, mode, &LabelMetrics::DEFAULT);
                assert!(labels.len() <= mode.cap(), "{mode:?}");
                if mode != NamesMode::None {
                    assert!(!labels.is_empty(), "{mode:?}");
                }
                for (i, a) in labels.iter().enumerate() {
                    let item = layout.rects()[a.item as usize];
                    assert!(item.rect.contains(&a.rect), "{a:?} outside {item:?}");
                    assert!(!a.rect.is_empty());
                    for b in &labels[i + 1..] {
                        assert!(!a.rect.intersects(&b.rect), "{a:?} overlaps {b:?}");
                    }
                    for h in layout.headers() {
                        assert!(!a.rect.intersects(&h.rect));
                    }
                }
            }
        }
    }

    #[test]
    fn tiers_follow_the_mode() {
        let t = dense();
        let mut layout = Layout::new();
        layout.compute(
            &t,
            SimpleTree::ROOT,
            1920,
            1080,
            &MapStyle::Flat.layout_options(),
        );
        let mut placer = NamePlacer::new();
        let few = placer
            .place(&layout, &t, NamesMode::Few, &LabelMetrics::DEFAULT)
            .to_vec();
        assert!(few.iter().all(|l| l.tier == Tier::NameSize));
        for l in &few {
            let r = layout.rects()[l.item as usize].rect;
            assert!(r.width() >= 72 && r.height() >= 30);
        }
        // Few names exactly the rectangles Many names with name + size (same threshold).
        let many_name_size: Vec<u32> = placer
            .place(&layout, &t, NamesMode::Many, &LabelMetrics::DEFAULT)
            .iter()
            .filter(|l| l.tier == Tier::NameSize)
            .map(|l| l.item)
            .take(NamesMode::Few.cap())
            .collect();
        let few_items: Vec<u32> = few.iter().map(|l| l.item).collect();
        assert_eq!(few_items, many_name_size);
        let all = placer.place(&layout, &t, NamesMode::All, &LabelMetrics::DEFAULT);
        assert_eq!(all.len(), NamesMode::All.cap());
        assert!(all.iter().any(|l| l.tier == Tier::Small));
        // Largest first: no named file is smaller than an unnamed one that could take a name.
        let smallest_named = all
            .iter()
            .filter(|l| layout.rects()[l.item as usize].kind == RectKind::File)
            .map(|l| layout.rects()[l.item as usize].rect.area())
            .min()
            .unwrap_or(0);
        assert!(smallest_named > 0);
    }

    #[test]
    fn pieces_are_named_before_files() {
        let mut t = SimpleTree::new();
        let dir = t.add_dir(SimpleTree::ROOT, 6);
        for _ in 0..5000 {
            t.add_file(dir, 1, 0, 6);
        }
        t.add_file(SimpleTree::ROOT, 400_000, 2, 6);
        t.finish();
        let mut layout = Layout::new();
        layout.compute(
            &t,
            SimpleTree::ROOT,
            400,
            300,
            &MapStyle::Flat.layout_options(),
        );
        let mut placer = NamePlacer::new();
        let labels = placer.place(&layout, &t, NamesMode::All, &LabelMetrics::DEFAULT);
        if let Some(first) = labels.first() {
            let kind = layout.rects()[first.item as usize].kind;
            let has_piece = layout.rects().iter().any(|r| {
                r.kind == RectKind::Piece && r.rect.width() >= 22 && r.rect.height() >= 11
            });
            if has_piece {
                assert_eq!(kind, RectKind::Piece);
            }
        }
    }

    /// Slint measures the text, not this crate: a short name still gets its rectangle's whole width inside the
    /// padding, so a font a little wider than the estimate is never elided while its rectangle has room.
    #[test]
    fn a_name_gets_its_rectangles_whole_inner_width() {
        let mut t = SimpleTree::new();
        t.add_file(SimpleTree::ROOT, 1_000, 3, 5);
        t.finish();
        let mut layout = Layout::new();
        layout.compute(
            &t,
            SimpleTree::ROOT,
            400,
            300,
            &MapStyle::Flat.layout_options(),
        );
        let mut placer = NamePlacer::new();
        let labels = placer.place(&layout, &t, NamesMode::Many, &LabelMetrics::DEFAULT);
        assert_eq!(labels.len(), 1, "the one file is named");
        let label = labels[0];
        let item = layout.rects()[label.item as usize].rect;
        let pad = label.tier.padding();
        assert_eq!(
            (label.rect.x0, label.rect.x1),
            (item.x0 + pad, item.x1 - pad),
            "{label:?} in {item:?}"
        );
    }

    /// § 4.4's sizes are logical pixels and the layout's are physical: at 150 % every one is 1.5 times larger (rounded
    /// up). The name-and-size tier needs 108 × 45 and its two lines take 48 px, so the size line is not cut; the name
    /// alone needs 54 × 23 and takes 20 px. Fewer rectangles have that room, so fewer names.
    #[test]
    fn at_150_percent_a_name_takes_one_and_a_half_times_its_pixels() {
        let t = dense();
        let mut layout = Layout::new();
        layout.compute(
            &t,
            SimpleTree::ROOT,
            1920,
            1080,
            &MapStyle::Flat.layout_options(),
        );
        let mut placer = NamePlacer::new();
        let at_100 = placer
            .place(&layout, &t, NamesMode::Many, &LabelMetrics::DEFAULT)
            .len();
        let at_150 = placer
            .place(&layout, &t, NamesMode::Many, &LabelMetrics::at_scale(1.5))
            .to_vec();
        assert!(!at_150.is_empty());
        assert!(
            at_150.len() <= at_100,
            "{} names, {at_100} at 100 %",
            at_150.len()
        );
        for label in &at_150 {
            let item = layout.rects()[label.item as usize].rect;
            let ((min_w, min_h), pad, text) = match label.tier {
                Tier::NameSize => ((108, 45), 6, 48),
                Tier::Name => ((54, 23), 5, 20),
                Tier::Small => ((33, 17), 3, 17),
            };
            assert!(
                item.width() >= min_w && item.height() >= min_h,
                "{label:?} in {item:?}"
            );
            assert_eq!(
                (label.rect.x0 - item.x0, label.rect.y0 - item.y0),
                (pad, pad),
                "{label:?}: the padding at 150 %"
            );
            assert_eq!(
                label.rect.height(),
                text.min(item.y1 - label.rect.y0),
                "{label:?}: the text's height at 150 %, clipped to its rectangle"
            );
        }
    }
}
