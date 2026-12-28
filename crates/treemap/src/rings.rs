//! Rings, the map as a sunburst (`docs/screens.md` § 4.5 «Rings»): the zoom root in the centre, then one ring per
//! folder level, four rings, the angle the size. A second layout beside [`crate::Layout`], drawn by the CPU.
//!
//! Angles are turns (0 to 1) clockwise from 12 o'clock, the largest child first. A ring is laid out from the previous
//! one in its order, so each ring's arcs are sorted by angle and a pixel finds its arc by its radius (the ring) and a
//! binary search on its angle. Hover and selection are drawn into the buffer: Slint outlines rectangles, not arcs.

use std::cmp::Reverse;
use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSliceMut};

use crate::colouring::Fill;
use crate::geom::Rect;
use crate::names::{Label, LabelMetrics, Tier};
use crate::render::{DataColours, Dim, Rgb, Theme, WHITE, channels, mix, pack, rgba};
use crate::source::MapSource;

/// Folder levels around the centre (§ 4.5 «Rings»); the Layers draw the same levels as rows.
pub const RINGS: usize = 4;
/// Arcs under 0.35° are not drawn: they stay inside their parent's span.
const MIN_TURNS: f64 = 0.35 / 360.0;
/// Names go on level-1 arcs of at least 16° and level-2 arcs of at least 14°; deeper arcs get none.
const NAMED_TURNS: [f32; 2] = [16.0 / 360.0, 14.0 / 360.0];
/// An arc this close to a whole turn has no angular edge to outline.
const WHOLE_TURN: f32 = 0.999_99;
/// Level 4 is the lighter shade this far toward white.
const LEVEL_4_LIGHT: f32 = 0.18;
/// The palette's shade columns (`Palette`'s order, `crates/ui/src/file_types.rs` `SHADES`: base, lighter, darker).
const BASE: u8 = 0;
const LIGHTER: u8 = 1;
const DARKER: u8 = 2;
/// Rows per band drawn in parallel.
const BAND: usize = 16;
/// The selection's outline is twice the hover's, with a halo as wide as the hover's (§ 4.4).
const SELECTED_WIDTH: f32 = 2.0;

/// The colour of an arc, or a layer, of `level` (1 to [`RINGS`]). By category the depth is shown by lightness: level 1
/// the darker shade, 2 the base, 3 the lighter, 4 the lighter 18 % toward white (§ 4.5 «Rings»). By age every level
/// takes its bucket's colour: the ramp's lightness already says the age.
pub(crate) fn level_colour(data: &DataColours, level: u8, category: u8, mtime: u32) -> Rgb {
    match data {
        DataColours::Category(_) => match level {
            1 => data.of(category, DARKER, mtime),
            2 => data.of(category, BASE, mtime),
            3 => data.of(category, LIGHTER, mtime),
            _ => mix(data.of(category, LIGHTER, mtime), WHITE, LEVEL_4_LIGHT),
        },
        DataColours::Age { .. } => data.of(category, BASE, mtime),
    }
}

/// Lays the children of `parent` over `start..end`, largest first, each its share of the parent's size, calling
/// `place(child, start, end)`; stops at the first child under `min` (the rest are smaller). Only `span / min` children
/// can reach `min`, so only those are sorted. `kids` is a reusable buffer.
pub(crate) fn lay_span<S: MapSource>(
    source: &S,
    parent: u32,
    (start, end): (f64, f64),
    min: f64,
    kids: &mut Vec<(u64, u32)>,
    mut place: impl FnMut(u32, f64, f64),
) {
    let total = source.size(parent);
    if total == 0 {
        return;
    }
    kids.clear();
    kids.extend(
        source
            .children(parent)
            .iter()
            .map(|&child| (source.size(child), child))
            .filter(|&(size, _)| size > 0),
    );
    let cap = ((end - start) / min) as usize + 1;
    if kids.len() > cap {
        kids.select_nth_unstable_by_key(cap, |kid| Reverse(kid.0));
        kids.truncate(cap);
    }
    kids.sort_unstable_by_key(|kid| Reverse(kid.0));
    let per_byte = (end - start) / total as f64;
    let mut at = start;
    for &(size, child) in kids.iter() {
        let span = size as f64 * per_byte;
        if span < min {
            break;
        }
        place(child, at, at + span);
        at += span;
    }
}

/// One arc: an entry at a level, over a span of turns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingArc {
    pub entry: u32,
    /// 1 for the zoom root's children, up to [`RINGS`].
    pub level: u8,
    /// Where the arc starts and ends, in turns clockwise from 12 o'clock.
    pub start: f32,
    pub end: f32,
    category: u8,
    mtime: u32,
    chars: u32,
}

/// The rings of one zoom root: its arcs, ring by ring, and where they are drawn.
#[derive(Debug, Default)]
pub struct RingsLayout {
    width: i32,
    height: i32,
    /// The centre, in pixels of the buffer.
    centre: (f32, f32),
    /// The centre disc's radius, and each ring's thickness: the map's smaller side shared by the disc and four rings.
    ring: f32,
    /// The lines between arcs and the hover's outline: 1 logical pixel.
    line: f32,
    metrics: LabelMetrics,
    arcs: Vec<RingArc>,
    /// Level `l`'s arcs are `arcs[levels[l - 1]..levels[l]]`.
    levels: [usize; RINGS + 1],
}

impl RingsLayout {
    /// Lays `root` (the zoom root) out over `width` × `height` pixels of the buffer, at the screen's `scale` (physical
    /// pixels per logical one, as [`LabelMetrics::scale`]).
    pub fn new<S: MapSource>(source: &S, root: u32, width: u32, height: u32, scale: f32) -> Self {
        let width = i32::try_from(width).unwrap_or(i32::MAX);
        let height = i32::try_from(height).unwrap_or(i32::MAX);
        let mut arcs = Vec::new();
        let mut levels = [0; RINGS + 1];
        let mut kids = Vec::new();
        let arc = |entry: u32, level: usize, start: f64, end: f64| RingArc {
            entry,
            level: level as u8,
            start: start as f32,
            end: end as f32,
            category: source.category(entry),
            mtime: source.mtime(entry),
            chars: source.name_chars(entry),
        };
        lay_span(source, root, (0.0, 1.0), MIN_TURNS, &mut kids, |e, s, t| {
            arcs.push(arc(e, 1, s, t));
        });
        levels[1] = arcs.len();
        for level in 2..=RINGS {
            for k in levels[level - 2]..levels[level - 1] {
                let parent = arcs[k];
                if source.is_dir(parent.entry) {
                    let span = (f64::from(parent.start), f64::from(parent.end));
                    lay_span(
                        source,
                        parent.entry,
                        span,
                        MIN_TURNS,
                        &mut kids,
                        |e, s, t| {
                            arcs.push(arc(e, level, s, t));
                        },
                    );
                }
            }
            levels[level] = arcs.len();
        }
        Self {
            width,
            height,
            centre: (width as f32 / 2.0, height as f32 / 2.0),
            ring: width.min(height) as f32 / 2.0 / (RINGS + 1) as f32,
            line: scale.round().max(1.0),
            metrics: LabelMetrics::at_scale(scale),
            arcs,
            levels,
        }
    }

    /// Every arc, ring by ring from the centre, each ring by angle.
    pub fn arcs(&self) -> &[RingArc] {
        &self.arcs
    }

    /// The square inside the centre disc, where the interface writes the zoom root's name and size (§ 4.5).
    pub fn centre(&self) -> Rect {
        let half = self.ring * FRAC_1_SQRT_2;
        let (cx, cy) = self.centre;
        Rect::new(
            (cx - half).ceil() as i32,
            (cy - half).ceil() as i32,
            (cx + half).floor() as i32,
            (cy + half).floor() as i32,
        )
    }

    /// The square the outer ring fits in, centred in the buffer: the rest of the buffer is left to the interface (the
    /// legend in the bands at the sides of a wide map).
    pub fn disc(&self) -> Rect {
        let side = self.width.min(self.height);
        let (x0, y0) = ((self.width - side) / 2, (self.height - side) / 2);
        Rect::new(x0, y0, x0 + side, y0 + side)
    }

    /// The colour arc `k` (its place in [`RingsLayout::arcs`]) is painted in by `fill`, as a pixel ([`rgba`]): a
    /// legend's swatch takes it.
    pub fn colour(&self, k: usize, fill: Fill) -> u32 {
        self.arcs.get(k).map_or(0, |a| {
            pack(level_colour(
                &DataColours::new(fill),
                a.level,
                a.category,
                a.mtime,
            ))
        })
    }

    /// The entry of the arc under pixel (`x`, `y`) of the buffer; none in the centre, outside the rings, or where
    /// no arc is drawn.
    pub fn hit(&self, x: i32, y: i32) -> Option<u32> {
        let (d, t) = self.polar(x as f32 + 0.5, y as f32 + 0.5);
        self.arc_at(d, t).map(|k| self.arcs[k].entry)
    }

    /// The distance from the centre and the angle in turns of the point (`x`, `y`).
    fn polar(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.centre.0, y - self.centre.1);
        let t = dx.atan2(-dy) / TAU;
        (dx.hypot(dy), if t < 0.0 { t + 1.0 } else { t })
    }

    /// The index of the arc at distance `d` from the centre and angle `t`.
    fn arc_at(&self, d: f32, t: f32) -> Option<usize> {
        let level = (d / self.ring) as usize;
        if level == 0 || level > RINGS {
            return None;
        }
        let from = self.levels[level - 1];
        let ring = &self.arcs[from..self.levels[level]];
        let k = ring.partition_point(|a| a.end <= t);
        ring.get(k).filter(|a| a.start <= t).map(|_| from + k)
    }

    /// Draws the rings into `pixels`, `width` per row, at least `height` rows: `bg` in the centre and around, every arc
    /// painted as `fill` says with a 1 px `surface` line before it and inside it, every arc a `dim` does not keep (its
    /// `keep` in the order of [`RingsLayout::arcs`]) blended toward `bg` as the map's rectangles are, then every
    /// `selected` entry's 2 px `ink` outline with a 1 px `bg` halo and the `hover`'s 1 px `ink` outline (§ 4.4). A
    /// buffer too small draws nothing.
    pub fn render(
        &self,
        pixels: &mut [u32],
        theme: &Theme,
        fill: Fill,
        dim: Option<&Dim>,
        hover: Option<u32>,
        selected: &[u32],
    ) {
        let width = self.width.max(0) as usize;
        let height = self.height.max(0) as usize;
        if width == 0 || height == 0 || pixels.len() < width * height {
            return;
        }
        let data = DataColours::new(fill);
        let ground = channels(theme.bg);
        // The dim per arc, not per pixel: it costs nothing more to draw.
        let colours: Vec<u32> = self
            .arcs
            .iter()
            .enumerate()
            .map(|(k, a)| {
                let colour = level_colour(&data, a.level, a.category, a.mtime);
                pack(dim.map_or(colour, |dim| dim.over(k, ground, colour)))
            })
            .collect();
        let (bg, surface, ink) = (rgba(theme.bg), rgba(theme.surface), rgba(theme.ink));
        pixels[..width * height]
            .par_chunks_mut(width * BAND)
            .enumerate()
            .for_each(|(b, chunk)| {
                for (row, line) in chunk.chunks_mut(width).enumerate() {
                    let y = (b * BAND + row) as f32 + 0.5;
                    for (x, px) in line.iter_mut().enumerate() {
                        *px = self.paint_at(x as f32 + 0.5, y, &colours, bg, surface);
                    }
                }
            });
        // Halos first, so one selected arc's halo never covers its neighbour's outline.
        for &entry in selected {
            self.edge(pixels, entry, (0.0, self.line), bg);
        }
        for &entry in selected {
            self.edge(pixels, entry, (-SELECTED_WIDTH * self.line, 0.0), ink);
        }
        if let Some(entry) = hover {
            self.edge(pixels, entry, (-self.line, 0.0), ink);
        }
    }

    fn paint_at(&self, x: f32, y: f32, colours: &[u32], bg: u32, surface: u32) -> u32 {
        let (d, t) = self.polar(x, y);
        let Some(k) = self.arc_at(d, t) else {
            return bg;
        };
        let a = &self.arcs[k];
        let inside = d - self.ring * f32::from(a.level);
        let along = (t - a.start) * TAU * d;
        if inside < self.line || along < self.line {
            surface
        } else {
            colours[k]
        }
    }

    /// Paints `colour` on every pixel whose signed distance to `entry`'s arc lies in `from < s <= to` (negative inside).
    fn edge(&self, pixels: &mut [u32], entry: u32, (from, to): (f32, f32), colour: u32) {
        let Some(a) = self.arcs.iter().find(|a| a.entry == entry) else {
            return;
        };
        let r0 = self.ring * f32::from(a.level);
        let r1 = r0 + self.ring;
        let b = self.bounds(a, r0, r1, to.max(0.0));
        let width = self.width as usize;
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let (d, t) = self.polar(x as f32 + 0.5, y as f32 + 0.5);
                let s = sector_distance(d, t, a, r0, r1);
                if from < s && s <= to {
                    pixels[y as usize * width + x as usize] = colour;
                }
            }
        }
    }

    /// The pixels around arc `a` between radii `r0` and `r1`, `pad` wider on every side, inside the buffer: its
    /// corners and the outer edge's points at 12, 3, 6 and 9 o'clock within its span bound it.
    fn bounds(&self, a: &RingArc, r0: f32, r1: f32, pad: f32) -> Rect {
        let (cx, cy) = self.centre;
        let at = |r: f32, t: f32| (cx + r * (TAU * t).sin(), cy - r * (TAU * t).cos());
        let quarters = [0.0, 0.25, 0.5, 0.75, 1.0]
            .into_iter()
            .filter(|q| (a.start..=a.end).contains(q))
            .map(|q| at(r1, q));
        let (x0, y0, x1, y1) = [
            at(r0, a.start),
            at(r0, a.end),
            at(r1, a.start),
            at(r1, a.end),
        ]
        .into_iter()
        .chain(quarters)
        .fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |(x0, y0, x1, y1), (x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        );
        Rect::new(
            ((x0 - pad).floor() as i32 - 1).max(0),
            ((y0 - pad).floor() as i32 - 1).max(0),
            ((x1 + pad).ceil() as i32 + 1).min(self.width),
            ((y1 + pad).ceil() as i32 + 1).min(self.height),
        )
    }

    /// The names (§ 4.5 «Rings»): on level-1 arcs of at least 16° and level-2 arcs of at least 14°, `map-name`
    /// ([`Tier::Name`]), in a box centred on the middle of the arc, as wide as the arc's chord there and at most a
    /// ring, when it has the tier's room. A label's `item` is its arc's index in [`RingsLayout::arcs`].
    pub fn labels(&self) -> Vec<Label> {
        let tier = Tier::Name;
        let height = self.metrics.whole(tier.text_height() + 2 * tier.padding());
        let room = height.min(self.ring as i32);
        let (cx, cy) = self.centre;
        self.arcs
            .iter()
            .enumerate()
            .filter_map(|(k, a)| {
                let least = *NAMED_TURNS.get(usize::from(a.level) - 1)?;
                let span = a.end - a.start;
                let mid = self.ring * (f32::from(a.level) + 0.5);
                let chord = 2.0 * mid * (PI * span.min(0.5)).sin();
                let width = chord.min(self.ring) as i32;
                if span < least || !tier.has_room(&self.metrics, width, room, a.chars, 0.0) {
                    return None;
                }
                let t = TAU * (a.start + a.end) / 2.0;
                let x0 = (cx + mid * t.sin() - width as f32 / 2.0).round() as i32;
                let y0 = (cy - mid * t.cos() - height as f32 / 2.0).round() as i32;
                Some(Label {
                    rect: tier.text_rect(&self.metrics, Rect::new(x0, y0, x0 + width, y0 + height)),
                    item: k as u32,
                    entry: a.entry,
                    tier,
                })
            })
            .collect()
    }
}

/// The signed distance in pixels from the point at distance `d` from the centre and angle `t` (turns) to arc `a`
/// between radii `r0` and `r1`: negative inside, to its nearest edge.
fn sector_distance(d: f32, t: f32, a: &RingArc, r0: f32, r1: f32) -> f32 {
    let radial = (r0 - d).max(d - r1);
    let span = a.end - a.start;
    let into = (t - a.start).rem_euclid(1.0);
    let turns = if span >= WHOLE_TURN {
        f32::NEG_INFINITY
    } else if into <= span {
        -into.min(span - into)
    } else {
        (into - span).min(1.0 - into)
    };
    let angular = turns * TAU * d;
    if radial <= 0.0 && angular <= 0.0 {
        radial.max(angular)
    } else {
        radial.max(0.0).hypot(angular.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::{RINGS, RingsLayout};
    use crate::colouring::Fill;
    use crate::render::{Dim, Palette, Theme, channels, mix, pack, rgba};
    use crate::source::SimpleTree;

    const THEME: Theme = Theme {
        bg: 0x0f1113,
        ink: 0xe8eaec,
        surface: 0x161719,
        line: 0x282a2d,
    };
    /// Category 3's base, lighter and darker shades.
    const SHADED: [u32; 3] = [0x5a86ce, 0x6f9ce5, 0x4671b7];
    const SIDE: u32 = 400;

    /// The root holds folder D (3/4: file d1 2/3 of it, file d2 the rest) and file F (1/4), all of category 3. At
    /// 400 × 400 the rings are 40 px thick: D spans 0–0.75 turns at level 1, d1 0–0.5 and d2 0.5–0.75 at level 2.
    fn sample() -> (SimpleTree, [u32; 4]) {
        let mut t = SimpleTree::new();
        let d = t.add_dir(SimpleTree::ROOT, 6);
        let d1 = t.add_file(d, 400, 3, 6);
        let d2 = t.add_file(d, 200, 3, 6);
        let f = t.add_file(SimpleTree::ROOT, 200, 3, 6);
        t.finish();
        (t, [d, d1, d2, f])
    }

    /// The pixel at distance `r` from the centre and angle `turns`.
    fn at(r: f32, turns: f32) -> (i32, i32) {
        let c = SIDE as f32 / 2.0;
        let a = std::f32::consts::TAU * turns;
        ((c + r * a.sin()) as i32, (c - r * a.cos()) as i32)
    }

    #[test]
    fn every_ring_shares_its_parents_angle_by_size() {
        let mut t = SimpleTree::new();
        for d in 0..5u64 {
            let dir = t.add_dir(SimpleTree::ROOT, 4);
            for s in 0..4u64 {
                let sub = t.add_dir(dir, 4);
                for f in 0..6u64 {
                    t.add_file(sub, 1000 + (d * 37 + s * 11 + f * 101) % 900, 2, 4);
                }
            }
        }
        t.finish();
        let rings = RingsLayout::new(&t, SimpleTree::ROOT, SIDE, SIDE, 1.0);
        let arcs = rings.arcs();
        let level = |l: u8| arcs.iter().filter(move |a| a.level == l);
        let turns: f32 = level(1).map(|a| a.end - a.start).sum();
        assert!((turns - 1.0).abs() < 1e-4, "level 1 covers {turns} turns");
        for parent in level(1).chain(level(2)) {
            let kids: Vec<_> = arcs
                .iter()
                .filter(|a| a.level == parent.level + 1 && a.start >= parent.start - 1e-6)
                .filter(|a| a.end <= parent.end + 1e-6)
                .collect();
            let span: f32 = kids.iter().map(|a| a.end - a.start).sum();
            assert!(
                (span - (parent.end - parent.start)).abs() < 1e-4,
                "{parent:?}"
            );
            // Laid end to end, largest first.
            for pair in kids.windows(2) {
                assert!((pair[0].end - pair[1].start).abs() < 1e-5);
                assert!(pair[0].end - pair[0].start >= pair[1].end - pair[1].start - 1e-6);
            }
        }
        assert!(arcs.iter().all(|a| (1..=RINGS as u8).contains(&a.level)));
    }

    /// An arc under 0.35° is not drawn, nor anything inside it.
    #[test]
    fn arcs_under_a_third_of_a_degree_are_left_out() {
        let mut t = SimpleTree::new();
        let big = t.add_file(SimpleTree::ROOT, 1_000_000, 1, 4);
        let small = t.add_dir(SimpleTree::ROOT, 4);
        // 900 bytes of 1 001 900: 0.32°; the 1 000 below: 0.36°.
        t.add_file(small, 900, 1, 4);
        let visible = t.add_file(SimpleTree::ROOT, 1_000, 1, 4);
        t.finish();
        let rings = RingsLayout::new(&t, SimpleTree::ROOT, SIDE, SIDE, 1.0);
        let entries: Vec<u32> = rings.arcs().iter().map(|a| a.entry).collect();
        assert_eq!(
            entries,
            [big, visible],
            "0.36° is drawn, 0.32° and its file are not"
        );
    }

    /// Names on level-1 arcs of 16° and more and level-2 arcs of 14° and more; none below, none deeper.
    #[test]
    fn names_go_on_level_1_arcs_from_16_degrees_and_level_2_from_14() {
        let mut t = SimpleTree::new();
        // Sizes in thousandths of a degree.
        let a = t.add_dir(SimpleTree::ROOT, 8);
        let a15 = t.add_file(a, 15_000, 1, 8);
        let a13 = t.add_file(a, 13_000, 1, 8);
        let a_rest = t.add_file(a, 152_000, 1, 8);
        let f20 = t.add_file(SimpleTree::ROOT, 20_000, 1, 8);
        let f15 = t.add_file(SimpleTree::ROOT, 15_000, 1, 8);
        let rest = t.add_file(SimpleTree::ROOT, 145_000, 1, 8);
        t.finish();
        // 200 px rings: every one of those arcs has the room, only the angle decides.
        let rings = RingsLayout::new(&t, SimpleTree::ROOT, 2000, 2000, 1.0);
        let mut named: Vec<u32> = rings.labels().iter().map(|l| l.entry).collect();
        named.sort_unstable();
        let mut want = vec![a, rest, f20, a_rest, a15];
        want.sort_unstable();
        assert_eq!(named, want);
        assert!(!named.contains(&f15), "15° on level 1");
        assert!(!named.contains(&a13), "13° on level 2");
        for label in rings.labels() {
            let arc = rings.arcs()[label.item as usize];
            assert_eq!(arc.entry, label.entry);
        }
    }

    #[test]
    fn a_pixel_hits_the_arc_under_it() {
        let (t, [d, d1, d2, f]) = sample();
        let rings = RingsLayout::new(&t, SimpleTree::ROOT, SIDE, SIDE, 1.0);
        let hit = |(x, y): (i32, i32)| rings.hit(x, y);
        assert_eq!(hit(at(60.0, 0.375)), Some(d), "level 1, 135°");
        assert_eq!(hit(at(60.0, 0.8)), Some(f), "level 1, 288°");
        assert_eq!(hit(at(100.0, 0.25)), Some(d1), "level 2, 90°");
        assert_eq!(hit(at(100.0, 0.6)), Some(d2), "level 2, 216°");
        assert_eq!(hit(at(100.0, 0.8)), None, "F is a file: nothing outside it");
        assert_eq!(hit(at(10.0, 0.3)), None, "the centre");
        assert_eq!(hit((0, 0)), None, "outside the rings");
    }

    /// Level 1 takes the darker shade, level 2 the base, the selection's outline is drawn into the buffer in `ink` and
    /// leaves the arc's middle alone.
    #[test]
    fn rings_are_drawn_by_level_with_the_selection_outlined() {
        let (t, [_, _, _, f]) = sample();
        let rings = RingsLayout::new(&t, SimpleTree::ROOT, SIDE, SIDE, 1.0);
        let mut palette = Palette::flat([0x808080; 12]);
        palette.0[3] = SHADED;
        let mut pixels = vec![0u32; (SIDE * SIDE) as usize];
        rings.render(
            &mut pixels,
            &THEME,
            Fill::Category(&palette),
            None,
            None,
            &[f],
        );
        let pixel = |(x, y): (i32, i32)| pixels[y as usize * SIDE as usize + x as usize];
        assert_eq!(
            pixel(at(60.0, 0.375)),
            rgba(SHADED[2]),
            "D, level 1: darker"
        );
        assert_eq!(
            rings.colour(0, Fill::Category(&palette)),
            rgba(SHADED[2]),
            "D's colour, for a legend's swatch"
        );
        assert_eq!(pixel(at(100.0, 0.25)), rgba(SHADED[0]), "d1, level 2: base");
        assert_eq!(
            pixel(at(60.0, 0.875)),
            rgba(SHADED[2]),
            "F's middle keeps its colour"
        );
        // F's outer edge is at 80 px: the pixel whose centre sits 1.5 px inside it is in the 2 px outline.
        assert_eq!(pixel((144, 144)), rgba(THEME.ink), "F's outline");
        assert_eq!(pixel((0, 0)), rgba(THEME.bg));
    }

    /// A highlight or a search (§ 4.4) blends every arc it leaves out toward `bg` as the map's rectangles.
    #[test]
    fn a_dim_blends_the_arcs_it_leaves_out_toward_bg() {
        let (t, [_, _, _, f]) = sample();
        let rings = RingsLayout::new(&t, SimpleTree::ROOT, SIDE, SIDE, 1.0);
        let mut palette = Palette::flat([0x808080; 12]);
        palette.0[3] = SHADED;
        let keep: Vec<bool> = rings.arcs().iter().map(|a| a.entry == f).collect();
        let dim = Dim {
            keep: &keep,
            opacity: 0.3,
        };
        let mut pixels = vec![0u32; (SIDE * SIDE) as usize];
        rings.render(
            &mut pixels,
            &THEME,
            Fill::Category(&palette),
            Some(&dim),
            None,
            &[],
        );
        let pixel = |(x, y): (i32, i32)| pixels[y as usize * SIDE as usize + x as usize];
        assert_eq!(
            pixel(at(60.0, 0.375)),
            pack(mix(channels(THEME.bg), channels(SHADED[2]), 0.3)),
            "D, left out"
        );
        assert_eq!(pixel(at(60.0, 0.875)), rgba(SHADED[2]), "F, kept");
    }

    /// In a map wider than tall the rings fill the square in its middle and leave the bands at the sides.
    #[test]
    fn the_disc_is_the_square_in_the_middle_of_the_map() {
        let (t, _) = sample();
        let wide = RingsLayout::new(&t, SimpleTree::ROOT, 600, 400, 1.0);
        assert_eq!(wide.disc(), crate::Rect::new(100, 0, 500, 400));
        let tall = RingsLayout::new(&t, SimpleTree::ROOT, 400, 600, 1.0);
        assert_eq!(tall.disc(), crate::Rect::new(0, 100, 400, 500));
    }
}
