//! Layers, the map as an icicle (`docs/screens.md` § 4.7 «Layers»): the zoom root as a 22 px bar across the top, then
//! one row per folder level, the levels of the Rings, each item as wide as its size, in the Rings' colours. Drawn by
//! the CPU; hover and selection are rectangles, so Slint outlines them as on the map ([`LayersLayout::outline`]).

use crate::colouring::Fill;
use crate::geom::Rect;
use crate::names::{Label, LabelMetrics, Tier};
use crate::render::{DataColours, Dim, HEADER_MIX, Theme, channels, mix, pack, rgba};
use crate::rings::{RINGS, lay_span, level_colour};
use crate::source::MapSource;

/// The zoom root's bar, logical pixels (§ 4.7).
const ROOT_BAR: f32 = 22.0;
/// An item narrower than this many pixels is left inside its parent's span, as the map merges what is under 2 px.
const MIN_WIDTH: f64 = 2.0;

/// One item: the zoom root's bar (level 0) or an entry at a level, 1 to [`RINGS`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerItem {
    pub rect: Rect,
    pub entry: u32,
    pub level: u8,
    /// Its span across the map before it is snapped to pixels: its children divide it.
    span: (f64, f64),
    category: u8,
    mtime: u32,
    chars: u32,
}

/// The layers of one zoom root.
#[derive(Debug, Default)]
pub struct LayersLayout {
    width: i32,
    height: i32,
    /// The lines between items: 1 logical pixel.
    line: i32,
    metrics: LabelMetrics,
    /// The root's bar, then every level's items from left to right.
    items: Vec<LayerItem>,
    /// Level `l`'s items are `items[levels[l]..levels[l + 1]]`; level 0 is the root's bar.
    levels: [usize; RINGS + 2],
}

impl LayersLayout {
    /// Lays `root` (the zoom root) out over `width` × `height` pixels of the buffer, at the screen's `scale` (physical
    /// pixels per logical one, as [`LabelMetrics::scale`]).
    pub fn new<S: MapSource>(source: &S, root: u32, width: u32, height: u32, scale: f32) -> Self {
        let width = i32::try_from(width).unwrap_or(i32::MAX);
        let height = i32::try_from(height).unwrap_or(i32::MAX);
        let bar = ((ROOT_BAR * scale).round() as i32).min(height);
        let row = f64::from(height - bar) / RINGS as f64;
        let item = |entry: u32, level: usize, (x0, x1): (f64, f64)| {
            let (y0, y1) = if level == 0 {
                (0, bar)
            } else {
                let top = |l: usize| bar + ((l - 1) as f64 * row).round() as i32;
                (top(level), top(level + 1))
            };
            LayerItem {
                rect: Rect::new(x0.round() as i32, y0, x1.round() as i32, y1),
                entry,
                level: level as u8,
                span: (x0, x1),
                category: source.category(entry),
                mtime: source.mtime(entry),
                chars: source.name_chars(entry),
            }
        };
        let mut items = vec![item(root, 0, (0.0, f64::from(width)))];
        let mut levels = [0; RINGS + 2];
        levels[1] = items.len();
        let mut kids = Vec::new();
        for level in 1..=RINGS {
            for k in levels[level - 1]..levels[level] {
                let parent = items[k];
                if source.is_dir(parent.entry) {
                    lay_span(
                        source,
                        parent.entry,
                        parent.span,
                        MIN_WIDTH,
                        &mut kids,
                        |e, x0, x1| {
                            items.push(item(e, level, (x0, x1)));
                        },
                    );
                }
            }
            levels[level + 1] = items.len();
        }
        Self {
            width,
            height,
            line: scale.round().max(1.0) as i32,
            metrics: LabelMetrics::at_scale(scale),
            items,
            levels,
        }
    }

    /// The root's bar, then every level's items from left to right.
    pub fn items(&self) -> &[LayerItem] {
        &self.items
    }

    /// The entry of the item under pixel (`x`, `y`) of the buffer: the zoom root on its bar; none where no item is.
    pub fn hit(&self, x: i32, y: i32) -> Option<u32> {
        let level = (0..=RINGS).find(|&l| {
            self.items[self.levels[l]..self.levels[l + 1]]
                .first()
                .is_some_and(|i| i.rect.y0 <= y && y < i.rect.y1)
        })?;
        let row = &self.items[self.levels[level]..self.levels[level + 1]];
        let k = row.partition_point(|i| i.rect.x1 <= x);
        row.get(k)
            .filter(|i| i.rect.x0 <= x && y < i.rect.y1)
            .map(|i| i.entry)
    }

    /// Where Slint outlines `entry` for the hover and the selection (§ 4.4), as on the map.
    pub fn outline(&self, entry: u32) -> Option<Rect> {
        self.items.iter().find(|i| i.entry == entry).map(|i| i.rect)
    }

    /// Draws the layers into `pixels`, `width` per row, at least `height` rows: `bg` where no item is, the root's bar
    /// as a «Folders» header (`bg` 6 % toward `ink`), every item painted as `fill` says, each with a 1 px `surface` line
    /// on its right and bottom edges; every item a `dim` does not keep (its `keep` in the order of
    /// [`LayersLayout::items`]) blended toward `bg` as the map's rectangles are, the root's bar never. A buffer too small
    /// draws nothing.
    pub fn render(&self, pixels: &mut [u32], theme: &Theme, fill: Fill, dim: Option<&Dim>) {
        let width = self.width.max(0) as usize;
        let height = self.height.max(0) as usize;
        if width == 0 || height == 0 || pixels.len() < width * height {
            return;
        }
        let data = DataColours::new(fill);
        let ground = channels(theme.bg);
        let header = pack(mix(ground, channels(theme.ink), HEADER_MIX));
        let surface = rgba(theme.surface);
        pixels[..width * height].fill(rgba(theme.bg));
        for (k, item) in self.items.iter().enumerate() {
            let colour = if item.level == 0 {
                header
            } else {
                let colour = level_colour(&data, item.level, item.category, item.mtime);
                pack(dim.map_or(colour, |dim| dim.over(k, ground, colour)))
            };
            let r = item.rect;
            let (x0, x1) = (r.x0.max(0) as usize, r.x1.min(self.width) as usize);
            let edge = (r.x1 - self.line).max(r.x0).clamp(0, self.width) as usize;
            for y in r.y0.max(0)..r.y1.min(self.height) {
                let row = &mut pixels[y as usize * width..][..width];
                if y >= r.y1 - self.line {
                    row[x0..x1].fill(surface);
                } else {
                    row[x0..edge].fill(colour);
                    row[edge..x1].fill(surface);
                }
            }
        }
    }

    /// The names (§ 4.7): `map-name` ([`Tier::Name`]) at the top left of every item, the root's bar too, that has the
    /// tier's room. A label's `item` is its index in [`LayersLayout::items`].
    pub fn labels(&self) -> Vec<Label> {
        let tier = Tier::Name;
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| {
                let (w, h) = (i.rect.width(), i.rect.height());
                tier.has_room(&self.metrics, w, h, i.chars, 0.0)
            })
            .map(|(k, i)| Label {
                rect: tier.text_rect(&self.metrics, i.rect),
                item: k as u32,
                entry: i.entry,
                tier,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::LayersLayout;
    use crate::colouring::Fill;
    use crate::render::{Dim, HEADER_MIX, Palette, Theme, channels, mix, pack, rgba};
    use crate::rings::RINGS;
    use crate::source::SimpleTree;

    const THEME: Theme = Theme {
        bg: 0x0f1113,
        ink: 0xe8eaec,
        surface: 0x161719,
        line: 0x282a2d,
    };
    /// Category 3's base, lighter and darker shades.
    const SHADED: [u32; 3] = [0x5a86ce, 0x6f9ce5, 0x4671b7];
    /// 22 px of root bar and four 100 px rows.
    const SIZE: (u32, u32) = (600, 422);

    /// The root holds folder D (3/4: file d1 2/3 of it, file d2 the rest) and file F (1/4), all of category 3.
    fn sample() -> (SimpleTree, [u32; 4]) {
        let mut t = SimpleTree::new();
        let d = t.add_dir(SimpleTree::ROOT, 6);
        let d1 = t.add_file(d, 400, 3, 6);
        let d2 = t.add_file(d, 200, 3, 6);
        let f = t.add_file(SimpleTree::ROOT, 200, 3, 6);
        t.finish();
        (t, [d, d1, d2, f])
    }

    /// The root's bar is 22 logical pixels, the rows share the rest, each item is its share of its parent's width.
    #[test]
    fn rows_stack_under_the_root_bar_and_widths_follow_sizes() {
        let (t, [d, d1, d2, f]) = sample();
        let layers = LayersLayout::new(&t, SimpleTree::ROOT, SIZE.0, SIZE.1, 1.0);
        let rect = |entry: u32| layers.outline(entry).expect("drawn");
        assert_eq!(rect(SimpleTree::ROOT), crate::Rect::new(0, 0, 600, 22));
        assert_eq!(rect(d), crate::Rect::new(0, 22, 450, 122));
        assert_eq!(rect(f), crate::Rect::new(450, 22, 600, 122));
        assert_eq!(rect(d1), crate::Rect::new(0, 122, 300, 222));
        assert_eq!(rect(d2), crate::Rect::new(300, 122, 450, 222));
        assert!(layers.items().iter().all(|i| usize::from(i.level) <= RINGS));
        let at_150 = LayersLayout::new(&t, SimpleTree::ROOT, SIZE.0, SIZE.1, 1.5);
        assert_eq!(
            at_150.outline(SimpleTree::ROOT).map(|r| r.height()),
            Some(33)
        );
    }

    #[test]
    fn items_under_2_px_are_left_out() {
        let mut t = SimpleTree::new();
        let big = t.add_file(SimpleTree::ROOT, 1_000_000, 1, 4);
        // At 600 px: 1.8 px and 2.4 px.
        t.add_file(SimpleTree::ROOT, 3_000, 1, 4);
        let wide = t.add_file(SimpleTree::ROOT, 4_000, 1, 4);
        t.finish();
        let layers = LayersLayout::new(&t, SimpleTree::ROOT, SIZE.0, SIZE.1, 1.0);
        let entries: Vec<u32> = layers.items().iter().map(|i| i.entry).collect();
        assert_eq!(entries, [SimpleTree::ROOT, big, wide]);
    }

    #[test]
    fn a_pixel_hits_the_item_under_it() {
        let (t, [d, d1, d2, f]) = sample();
        let layers = LayersLayout::new(&t, SimpleTree::ROOT, SIZE.0, SIZE.1, 1.0);
        assert_eq!(layers.hit(10, 5), Some(SimpleTree::ROOT), "the root's bar");
        assert_eq!(layers.hit(449, 60), Some(d));
        assert_eq!(layers.hit(450, 60), Some(f));
        assert_eq!(layers.hit(100, 150), Some(d1));
        assert_eq!(layers.hit(400, 150), Some(d2));
        assert_eq!(layers.hit(500, 150), None, "F is a file: nothing under it");
        assert_eq!(layers.hit(100, 300), None, "no third level");
    }

    /// The root's bar as a «Folders» header, level 1 in the darker shade, level 2 in the base, a `surface` line on the
    /// right and bottom edges, `bg` where nothing is; names where an item has the room.
    #[test]
    fn layers_are_drawn_in_the_rings_colours() {
        let (t, [d, _, _, f]) = sample();
        let layers = LayersLayout::new(&t, SimpleTree::ROOT, SIZE.0, SIZE.1, 1.0);
        let mut palette = Palette::flat([0x808080; 12]);
        palette.0[3] = SHADED;
        let mut pixels = vec![0u32; (SIZE.0 * SIZE.1) as usize];
        layers.render(&mut pixels, &THEME, Fill::Category(&palette), None);
        let pixel = |x: usize, y: usize| pixels[y * SIZE.0 as usize + x];
        let header = pack(mix(channels(THEME.bg), channels(THEME.ink), HEADER_MIX));
        assert_eq!(pixel(10, 5), header, "root bar");
        assert_eq!(pixel(10, 60), rgba(SHADED[2]), "D, level 1: darker");
        assert_eq!(pixel(10, 150), rgba(SHADED[0]), "d1, level 2: base");
        assert_eq!(pixel(449, 60), rgba(THEME.surface), "D's right edge");
        assert_eq!(pixel(10, 121), rgba(THEME.surface), "D's bottom edge");
        assert_eq!(pixel(500, 150), rgba(THEME.bg), "nothing under F");
        let named: Vec<u32> = layers.labels().iter().map(|l| l.entry).collect();
        assert!(named.contains(&d) && named.contains(&f) && named.contains(&SimpleTree::ROOT));
    }

    /// A highlight or a search (§ 4.4) blends every item it leaves out toward `bg` as the map's rectangles; the root's
    /// bar is the header, never dimmed.
    #[test]
    fn a_dim_blends_the_items_it_leaves_out_toward_bg() {
        let (t, [_, _, _, f]) = sample();
        let layers = LayersLayout::new(&t, SimpleTree::ROOT, SIZE.0, SIZE.1, 1.0);
        let mut palette = Palette::flat([0x808080; 12]);
        palette.0[3] = SHADED;
        let keep: Vec<bool> = layers.items().iter().map(|i| i.entry == f).collect();
        let dim = Dim {
            keep: &keep,
            opacity: 0.3,
        };
        let mut pixels = vec![0u32; (SIZE.0 * SIZE.1) as usize];
        layers.render(&mut pixels, &THEME, Fill::Category(&palette), Some(&dim));
        let pixel = |x: usize, y: usize| pixels[y * SIZE.0 as usize + x];
        let ground = channels(THEME.bg);
        assert_eq!(
            pixel(10, 5),
            pack(mix(ground, channels(THEME.ink), HEADER_MIX)),
            "root bar"
        );
        assert_eq!(
            pixel(10, 60),
            pack(mix(ground, channels(SHADED[2]), 0.3)),
            "D, left out"
        );
        assert_eq!(pixel(500, 60), rgba(SHADED[2]), "F, kept");
    }
}
