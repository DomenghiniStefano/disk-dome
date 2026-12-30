//! Draws a [`Layout`] into `u32` pixels, every style of `docs/screens.md` § 4.4, coloured by category or by age
//! (§ 4.5 «Colours: Age»).
//!
//! The buffer is cut into bands of rows drawn in parallel (rayon); each band draws only the
//! rectangles that cross it, listed once per frame in reusable buffers (a counting sort by band),
//! in layout order so a frame is drawn before what it holds.
//!
//! Pixels are RGBA8 in memory (byte 0 red … byte 3 alpha), the layout of Slint's `Rgba8Pixel`:
//! as a little-endian `u32`, `0xAABBGGRR`. See [`rgba`].

use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSliceMut};

use crate::colouring::{AGES, Fill, age_bucket};
use crate::geom::Rect;
use crate::layout::{Layout, MapRect, RectKind};
use crate::style::MapStyle;
use crate::{CATEGORIES, SHADES};

/// Rows per band: small enough to spread the work over the cores, large enough that a band holds
/// many rectangles. The rings draw in bands of the same height.
pub(crate) const BAND: usize = 16;

/// The pixel of a `0xRRGGBB` colour, opaque.
pub const fn rgba(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    r | (g << 8) | (b << 16) | (0xff << 24)
}

/// The theme colours the map uses, `0xRRGGBB` (`docs/slint.md` › Colour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Gaps, lines, the ground of folder headers.
    pub bg: u32,
    /// Folder headers are `bg` mixed toward it.
    pub ink: u32,
    /// Free-space block.
    pub surface: u32,
    /// Free-space stripes and edge.
    pub line: u32,
}

/// The colours of the file categories, `0xRRGGBB`, indexed by [`crate::MapSource::category`] then by
/// [`crate::MapSource::shade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette(pub [[u32; SHADES]; CATEGORIES]);

/// A shade of a category: its column in a [`Palette`] row is its place in [`Shade::ALL`], which is also the order the
/// side panel hands the shades to a category's largest extensions (`docs/slint.md` › Colour «Shades per extension»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shade {
    Base,
    Lighter,
    Darker,
}

impl Shade {
    /// Every shade, in its column's order.
    pub const ALL: [Shade; 3] = [Shade::Base, Shade::Lighter, Shade::Darker];

    /// The shade's column in a [`Palette`] row, as [`crate::MapSource::shade`] gives it.
    pub const fn column(self) -> u8 {
        self as u8
    }
}

impl Palette {
    /// Every shade of a category in its one colour `base[category]`: a map that draws no shades.
    pub const fn flat(base: [u32; CATEGORIES]) -> Self {
        let mut rows = [[0; SHADES]; CATEGORIES];
        let mut category = 0;
        while category < CATEGORIES {
            rows[category] = [base[category]; SHADES];
            category += 1;
        }
        Self(rows)
    }
}

/// A highlight or a search on the map (§ 4.4): every rectangle it does not keep is blended toward `bg`. Drawn into the
/// buffer, so the interface lays nothing over the map for it however many rectangles are kept (card 219).
#[derive(Debug, Clone, Copy)]
pub struct Dim<'a> {
    /// One flag per rectangle of the layout, in its order: true keeps the rectangle's colour. A rectangle past the
    /// end is dimmed.
    pub keep: &'a [bool],
    /// What a dimmed rectangle keeps of its colour over `bg`, 0 to 1 (`Opacity.dimmed`).
    pub opacity: f32,
}

impl Dim<'_> {
    fn keeps(&self, item: usize) -> bool {
        self.keep.get(item).copied().unwrap_or(false)
    }

    /// `colour` of item `item` as drawn under the dim: kept, or blended toward `ground` (`bg`) as `fade` blends a
    /// rectangle's pixels. The rings and the layers dim per item, not per pixel.
    pub(crate) fn over(&self, item: usize, ground: Rgb, colour: Rgb) -> Rgb {
        if self.keeps(item) {
            colour
        } else {
            mix(ground, colour, self.opacity)
        }
    }
}

/// The pixel of item `item` in `colour`, blended toward `ground` when a `dim` does not keep it: the rings and the
/// layers dim per item, not per pixel.
pub(crate) fn item_pixel(dim: Option<&Dim>, item: usize, ground: Rgb, colour: Rgb) -> u32 {
    pack(dim.map_or(colour, |dim| dim.over(item, ground, colour)))
}

/// A buffer of `width` × `height` pixels as sizes, when `pixels` holds them all; none for an empty or too small one,
/// which draws nothing.
pub(crate) fn drawable(width: i32, height: i32, pixels: &[u32]) -> Option<(usize, usize)> {
    let width = width.max(0) as usize;
    let height = height.max(0) as usize;
    (width > 0 && height > 0 && pixels.len() >= width * height).then_some((width, height))
}

pub(crate) type Rgb = [f32; 3];

pub(crate) fn channels(rgb: u32) -> Rgb {
    [
        ((rgb >> 16) & 0xff) as f32,
        ((rgb >> 8) & 0xff) as f32,
        (rgb & 0xff) as f32,
    ]
}

/// `a` moved `t` of the way toward `b`.
pub(crate) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline(always)]
pub(crate) fn pack(c: Rgb) -> u32 {
    // Values stay within 0..=255 by construction; `as` saturates anyway.
    let r = (c[0] + 0.5) as u32;
    let g = (c[1] + 0.5) as u32;
    let b = (c[2] + 0.5) as u32;
    r | (g << 8) | (b << 16) | 0xff00_0000
}

/// `c · s + 255 · a`: `s = 1 − k` darkens by `k` toward black; `s = 1 − a` with `a` lightens
/// toward white.
#[inline(always)]
fn shade(c: Rgb, s: f32, a: f32) -> u32 {
    let w = 255.0 * a;
    pack([c[0] * s + w, c[1] * s + w, c[2] * s + w])
}

const BLACK: Rgb = [0.0, 0.0, 0.0];
pub(crate) const WHITE: Rgb = [255.0, 255.0, 255.0];

// Style numbers, from § 4.4.
const VIGNETTE_FULL: f32 = 0.35;
const VIGNETTE_CENTRE_Y: f32 = 0.42;
const VIGNETTE_DARK: f32 = 0.32;
const DIAGONAL_LIGHT: f32 = 0.10;
const DIAGONAL_FULL: f32 = 0.45;
const DIAGONAL_DARK: f32 = 0.22;
const MOSAIC_EDGE: f32 = 0.35;
const STRUCTURE_EDGE: f32 = 0.18;
const RELIEF_EDGE: f32 = 0.38;
const CUSHION_AMBIENT: f32 = 0.40;
const CUSHION_DIFFUSE: f32 = 0.60;
/// Scales the cushion's light so the lit top-left peaks 10 % toward white, the colour § 4.4 gives
/// for names on Cushion; below 1 the colour darkens toward black.
const CUSHION_BRIGHTNESS: f32 = 1.10;
/// Light from the top left and above, as in WinDirStat: (−1, −1, 10), normalised.
const CUSHION_LIGHT: [f32; 3] = [-0.098_532_93, -0.098_532_93, 0.985_329_3];
/// Folder headers: `bg` toward `ink` 6 %, +2.5 % per level.
pub(crate) const HEADER_MIX: f32 = 0.06;
const HEADER_MIX_STEP: f32 = 0.025;
/// Free space: a 1 px stripe every 7 px measured across the 135° stripes (every 10 in `x + y`).
const FREE_STRIPE: i32 = 10;

/// Colours derived once per frame.
struct Paint {
    style: MapStyle,
    bg: u32,
    /// `bg` again, as channels: what a dimmed rectangle is blended toward.
    ground: Rgb,
    data: DataColours,
    headers: [u32; 4],
    surface: u32,
    line: u32,
}

/// A [`Fill`]'s colours as channels, derived once per frame; shared by the rectangles, the rings and the layers.
// One value per frame, on the stack: the variants' sizes cost nothing, a box would cost an allocation.
#[allow(clippy::large_enum_variant)]
pub(crate) enum DataColours {
    Category([[Rgb; SHADES]; CATEGORIES]),
    Age {
        now: u32,
        ramp: [Rgb; AGES],
        undated: Rgb,
    },
}

impl DataColours {
    pub(crate) fn new(fill: Fill) -> Self {
        match fill {
            Fill::Category(palette) => {
                DataColours::Category(palette.0.map(|shades| shades.map(channels)))
            }
            Fill::Age { now, ramp } => DataColours::Age {
                now,
                ramp: ramp.ages.map(channels),
                undated: channels(ramp.undated),
            },
        }
    }

    /// The colour of an entry of `category` in `shade` (its place in the [`Palette`]) last modified at `mtime`; by age,
    /// an entry with no date (`mtime` 0, as core's date views leave it out) in the neutral colour, not the oldest.
    pub(crate) fn of(&self, category: u8, shade: u8, mtime: u32) -> Rgb {
        match self {
            DataColours::Category(rows) => {
                rows[usize::from(category) % CATEGORIES][usize::from(shade) % SHADES]
            }
            DataColours::Age { undated, .. } if mtime == 0 => *undated,
            DataColours::Age { now, ramp, .. } => ramp[age_bucket(mtime, *now)],
        }
    }
}

/// Where a band draws: its pixels and the rows they hold.
struct Band<'a> {
    pixels: &'a mut [u32],
    width: usize,
    y0: i32,
    y1: i32,
}

impl Band<'_> {
    /// The pixels of row `y` (absolute) between `x0` and `x1`.
    #[inline(always)]
    fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let start = (y - self.y0) as usize * self.width;
        &mut self.pixels[start + x0 as usize..start + x1 as usize]
    }

    /// The part of `r` inside the band, if any.
    fn clip(&self, r: &Rect) -> Option<Rect> {
        let x0 = r.x0.max(0);
        let x1 = r.x1.min(self.width as i32);
        let y0 = r.y0.max(self.y0);
        let y1 = r.y1.min(self.y1);
        (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1))
    }
}

/// Draws layouts; keeps its buffers between frames.
#[derive(Debug, Default)]
pub struct Renderer {
    band_start: Vec<u32>,
    band_items: Vec<u32>,
    cursor: Vec<u32>,
}

impl Renderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws `layout` in `style` coloured by category: [`Renderer::render_by`] with [`Fill::Category`].
    pub fn render(
        &mut self,
        layout: &Layout,
        style: MapStyle,
        theme: &Theme,
        palette: &Palette,
        dim: Option<&Dim>,
        pixels: &mut [u32],
    ) {
        self.render_by(layout, style, theme, Fill::Category(palette), dim, pixels);
    }

    /// Draws `layout` in `style` into `pixels`, `layout.width()` per row, at least
    /// `layout.height()` rows (see [`rgba`] for the format), every file painted as `fill` says. With a `dim`, every
    /// rectangle it does not keep is blended toward `bg`. A buffer too small draws nothing.
    pub fn render_by(
        &mut self,
        layout: &Layout,
        style: MapStyle,
        theme: &Theme,
        fill: Fill,
        dim: Option<&Dim>,
        pixels: &mut [u32],
    ) {
        let Some((width, height)) = drawable(layout.width(), layout.height(), pixels) else {
            return;
        };
        self.sort_into_bands(layout, height);

        let bg = channels(theme.bg);
        let ink = channels(theme.ink);
        let mut headers = [0; 4];
        for (level, h) in headers.iter_mut().enumerate() {
            *h = pack(mix(bg, ink, HEADER_MIX + HEADER_MIX_STEP * level as f32));
        }
        let paint = Paint {
            style,
            bg: rgba(theme.bg),
            ground: bg,
            data: DataColours::new(fill),
            headers,
            surface: rgba(theme.surface),
            line: rgba(theme.line),
        };
        let rects = layout.rects();
        let cushion = layout.cushion();
        let band_start = &self.band_start;
        let band_items = &self.band_items;
        let paint = &paint;

        pixels[..width * height]
            .par_chunks_mut(width * BAND)
            .enumerate()
            .for_each(|(b, chunk)| {
                chunk.fill(paint.bg);
                let rows = chunk.len() / width;
                let mut band = Band {
                    pixels: chunk,
                    width,
                    y0: (b * BAND) as i32,
                    y1: (b * BAND + rows) as i32,
                };
                let items = &band_items[band_start[b] as usize..band_start[b + 1] as usize];
                for &i in items {
                    let i = i as usize;
                    draw(&mut band, paint, &rects[i], &cushion[i]);
                    if let Some(dim) = dim.filter(|dim| !dim.keeps(i)) {
                        fade(&mut band, &rects[i].rect, paint.ground, dim.opacity);
                    }
                }
            });
    }

    /// Lists, for every band, the rectangles crossing it, in layout order.
    fn sort_into_bands(&mut self, layout: &Layout, height: usize) {
        let bands = height.div_ceil(BAND);
        self.band_start.clear();
        self.band_start.resize(bands + 1, 0);
        let span = |r: &Rect| {
            let first = r.y0.max(0) as usize / BAND;
            let last = ((r.y1 - 1).max(0) as usize / BAND).min(bands - 1);
            first..=last
        };
        for r in layout.rects() {
            for b in span(&r.rect) {
                self.band_start[b + 1] += 1;
            }
        }
        for b in 0..bands {
            self.band_start[b + 1] += self.band_start[b];
        }
        self.cursor.clear();
        self.cursor.extend_from_slice(&self.band_start[..bands]);
        self.band_items.clear();
        self.band_items.resize(self.band_start[bands] as usize, 0);
        for (i, r) in layout.rects().iter().enumerate() {
            for b in span(&r.rect) {
                self.band_items[self.cursor[b] as usize] = i as u32;
                self.cursor[b] += 1;
            }
        }
    }
}

/// Draws one rectangle, clipped to the band.
fn draw(band: &mut Band, paint: &Paint, item: &MapRect, cushion: &[f32; 4]) {
    let r = item.rect;
    let Some(clip) = band.clip(&r) else {
        return;
    };
    match item.kind {
        RectKind::Frame => {
            let level = usize::from(item.depth.clamp(1, 4)) - 1;
            fill(band, clip, paint.headers[level]);
            return;
        }
        RectKind::Free => {
            free_space(band, &r, clip, paint);
            return;
        }
        RectKind::File | RectKind::Piece | RectKind::Remainder => {}
    }
    let c = paint.data.of(item.category, item.shade, item.mtime);
    let flat = pack(c);
    match paint.style {
        MapStyle::Vignette => vignette(band, &r, clip, c),
        MapStyle::DiagonalLight => diagonal(band, &r, clip, c),
        MapStyle::Mosaic => {
            let e = pack(mix(c, BLACK, MOSAIC_EDGE));
            edges(band, &r, clip, flat, [Some(e), Some(e), Some(e), Some(e)]);
        }
        MapStyle::Structure => {
            let e = pack(mix(c, BLACK, STRUCTURE_EDGE));
            edges(band, &r, clip, flat, [None, None, Some(e), Some(e)]);
        }
        MapStyle::Flat | MapStyle::Folders => {
            edges(
                band,
                &r,
                clip,
                flat,
                [None, None, Some(paint.bg), Some(paint.bg)],
            );
        }
        MapStyle::Cushion => cushion_shade(band, &r, clip, c, cushion),
        MapStyle::Relief => {
            let light = pack(mix(c, WHITE, RELIEF_EDGE));
            let dark = pack(mix(c, BLACK, RELIEF_EDGE));
            edges(
                band,
                &r,
                clip,
                flat,
                [Some(light), Some(light), Some(dark), Some(dark)],
            );
        }
    }
}

/// The channels of a pixel of the buffer (see [`rgba`]).
fn unpack(pixel: u32) -> Rgb {
    [
        (pixel & 0xff) as f32,
        ((pixel >> 8) & 0xff) as f32,
        ((pixel >> 16) & 0xff) as f32,
    ]
}

/// Blends what is drawn of `r` in the band toward `ground`, `opacity` of its colour left: the rectangle as a dim layer
/// of `bg` at `1 − opacity` over it would show it.
fn fade(band: &mut Band, r: &Rect, ground: Rgb, opacity: f32) {
    let Some(clip) = band.clip(r) else {
        return;
    };
    for y in clip.y0..clip.y1 {
        for px in band.row(y, clip.x0, clip.x1) {
            *px = pack(mix(ground, unpack(*px), opacity));
        }
    }
}

fn fill(band: &mut Band, clip: Rect, colour: u32) {
    for y in clip.y0..clip.y1 {
        band.row(y, clip.x0, clip.x1).fill(colour);
    }
}

/// Flat colour with optional 1 px edges `[top, left, right, bottom]`; bottom and right win over
/// top and left at the corners.
fn edges(band: &mut Band, r: &Rect, clip: Rect, colour: u32, edge: [Option<u32>; 4]) {
    let [top, left, right, bottom] = edge;
    let left = left.filter(|_| r.x0 == clip.x0);
    let right = right.filter(|_| r.x1 == clip.x1);
    for y in clip.y0..clip.y1 {
        let row = band.row(y, clip.x0, clip.x1);
        if let (Some(b), true) = (bottom, y == r.y1 - 1) {
            row.fill(b);
            continue;
        }
        match (top, y == r.y0) {
            (Some(t), true) => row.fill(t),
            (Some(_), false) | (None, true) | (None, false) => {
                row.fill(colour);
                if let (Some(l), Some(px)) = (left, row.first_mut()) {
                    *px = l;
                }
            }
        }
        if let (Some(rt), Some(px)) = (right, row.last_mut()) {
            *px = rt;
        }
    }
}

/// Radial gradient: CSS `radial-gradient(farthest-corner at 50% 42%, c 35%, c·0.68 100%)`. The
/// ellipse has the proportions of the closest sides and passes through the farthest corner.
fn vignette(band: &mut Band, r: &Rect, clip: Rect, c: Rgb) {
    let w = r.width() as f32;
    let h = r.height() as f32;
    let cx = r.x0 as f32 + 0.5 * w;
    let cy = r.y0 as f32 + VIGNETTE_CENTRE_Y * h;
    let inv_rx = 2.0 / w;
    let inv_ry = 1.0 / (VIGNETTE_CENTRE_Y * h);
    // Farthest corner (a bottom one) in those units.
    let far_y = (1.0 - VIGNETTE_CENTRE_Y) / VIGNETTE_CENTRE_Y;
    let inv_far = 1.0 / (1.0 + far_y * far_y).sqrt();
    let slope = VIGNETTE_DARK / (1.0 - VIGNETTE_FULL);
    for y in clip.y0..clip.y1 {
        let dy = (y as f32 + 0.5 - cy) * inv_ry;
        let dy2 = dy * dy;
        let row = band.row(y, clip.x0, clip.x1);
        let mut dx = (clip.x0 as f32 + 0.5 - cx) * inv_rx;
        for px in row.iter_mut() {
            let t = (dx * dx + dy2).sqrt() * inv_far;
            let k = ((t - VIGNETTE_FULL) * slope).clamp(0.0, VIGNETTE_DARK);
            *px = shade(c, 1.0 - k, 0.0);
            dx += inv_rx;
        }
    }
}

/// Linear gradient at 135°: `c` 10 % toward white at the top left, `c` at 45 %, 22 % toward black
/// at the bottom right. Along 135° the position is `(dx + dy) / (w + h)`.
fn diagonal(band: &mut Band, r: &Rect, clip: Rect, c: Rgb) {
    let inv = 1.0 / (r.width() + r.height()) as f32;
    let light = DIAGONAL_LIGHT / DIAGONAL_FULL;
    let dark = DIAGONAL_DARK / (1.0 - DIAGONAL_FULL);
    for y in clip.y0..clip.y1 {
        let row = band.row(y, clip.x0, clip.x1);
        let mut p = ((clip.x0 - r.x0) as f32 + (y - r.y0) as f32 + 1.0) * inv;
        for px in row.iter_mut() {
            let a = ((DIAGONAL_FULL - p) * light).max(0.0);
            let k = ((p - DIAGONAL_FULL) * dark).max(0.0);
            *px = shade(c, 1.0 - a - k, a);
            p += inv;
        }
    }
}

/// van Wijk & van de Wetering cushion: intensity `ambient + diffuse · cos(normal, light)`,
/// scaled by [`CUSHION_BRIGHTNESS`]; above 1 the colour goes toward white.
fn cushion_shade(band: &mut Band, r: &Rect, clip: Rect, c: Rgb, n: &[f32; 4]) {
    let [nx0, ny0, dnx, dny] = *n;
    let [lx, ly, lz] = CUSHION_LIGHT;
    for y in clip.y0..clip.y1 {
        let ny = ny0 + dny * (y - r.y0) as f32;
        let ny_light = ny * ly + lz;
        let ny2 = ny * ny + 1.0;
        let row = band.row(y, clip.x0, clip.x1);
        let mut nx = nx0 + dnx * (clip.x0 - r.x0) as f32;
        for px in row.iter_mut() {
            let cos = (nx * lx + ny_light) / (nx * nx + ny2).sqrt();
            let v = (CUSHION_AMBIENT + CUSHION_DIFFUSE * cos.max(0.0)) * CUSHION_BRIGHTNESS;
            let a = (v - 1.0).max(0.0);
            *px = shade(c, v.min(1.0) - a, a);
            nx += dnx;
        }
    }
}

/// `surface` with a 1 px `line` stripe at 135° and a 1 px `line` edge.
fn free_space(band: &mut Band, r: &Rect, clip: Rect, paint: &Paint) {
    for y in clip.y0..clip.y1 {
        let row = band.row(y, clip.x0, clip.x1);
        if y == r.y0 || y == r.y1 - 1 {
            row.fill(paint.line);
            continue;
        }
        for (k, px) in row.iter_mut().enumerate() {
            let x = clip.x0 + k as i32;
            *px = if x == r.x0 || x == r.x1 - 1 || (x + y).rem_euclid(FREE_STRIPE) == 0 {
                paint.line
            } else {
                paint.surface
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use diskdome_core::DAY;

    use super::{Dim, Renderer, rgba};
    use crate::CATEGORIES;
    use crate::colouring::{AgeRamp, Colouring, Fill};
    use crate::layout::Layout;
    use crate::source::SimpleTree;
    use crate::style::MapStyle;
    use crate::testing::{SHADED, THEME, grey_palette, shaded_palette};

    #[test]
    fn pixel_format_is_rgba_in_memory() {
        assert_eq!(rgba(0x112233).to_le_bytes(), [0x11, 0x22, 0x33, 0xff]);
    }

    #[test]
    fn every_style_covers_the_map() {
        let mut t = SimpleTree::new();
        for d in 0..4 {
            let dir = t.add_dir(SimpleTree::ROOT, 5);
            for f in 0..20u64 {
                t.add_file(dir, 100 + f * 13 + d, (f % CATEGORIES as u64) as u8, 5);
            }
        }
        t.finish();
        let palette = grey_palette();
        let mut layout = Layout::new();
        let mut renderer = Renderer::new();
        let mut pixels = vec![0u32; 320 * 200];
        for style in MapStyle::ALL {
            pixels.fill(0);
            layout.compute(&t, SimpleTree::ROOT, 320, 200, &style.layout_options());
            renderer.render(&layout, style, &THEME, &palette, None, &mut pixels);
            assert!(pixels.iter().all(|&p| p >> 24 == 0xff), "{style:?}");
            // Some pixels carry the category colour family (not only the background).
            let bg = rgba(THEME.bg);
            assert!(pixels.iter().filter(|&&p| p != bg).count() > 320 * 200 / 2);
        }
    }

    const SIZE: (u32, u32) = (320, 200);

    /// Two files of category 3 at the root, the larger in the darker shade (2), the smaller in the base; laid out at
    /// `SIZE` in Flat.
    fn two_files() -> (Layout, u32, u32) {
        let mut t = SimpleTree::new();
        let large = t.add_file(SimpleTree::ROOT, 300, 3, 5);
        let small = t.add_file(SimpleTree::ROOT, 100, 3, 5);
        t.set_shade(large, 2);
        t.finish();
        let mut layout = Layout::new();
        layout.compute(
            &t,
            SimpleTree::ROOT,
            SIZE.0,
            SIZE.1,
            &MapStyle::Flat.layout_options(),
        );
        (layout, large, small)
    }

    /// The pixel in the middle of `entry`'s rectangle (Flat: its plain colour there).
    fn middle(layout: &Layout, pixels: &[u32], entry: u32) -> u32 {
        let r = layout
            .rects()
            .iter()
            .find(|r| r.entry == entry)
            .expect("the file is drawn")
            .rect;
        let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
        pixels[y as usize * SIZE.0 as usize + x as usize]
    }

    #[test]
    fn a_file_is_drawn_in_its_shade_of_its_category() {
        let (layout, large, small) = two_files();
        let mut pixels = vec![0u32; (SIZE.0 * SIZE.1) as usize];
        Renderer::new().render(
            &layout,
            MapStyle::Flat,
            &THEME,
            &shaded_palette(),
            None,
            &mut pixels,
        );
        assert_eq!(middle(&layout, &pixels, large), rgba(SHADED[2]), "shade 2");
        assert_eq!(middle(&layout, &pixels, small), rgba(SHADED[0]), "the base");
    }

    /// The «now» of the age tests.
    const NOW: u32 = 1_798_329_600;
    /// `Data.age`, newest first, and `Data.colour(other, base)` for no date.
    const RAMP: AgeRamp = AgeRamp {
        ages: [0xffb984, 0xe79551, 0xba7c4c, 0x8e6445, 0x664d3a, 0x453b33],
        undated: 0x55585d,
    };

    /// The files of a tree, each with its `mtime`, laid out at `SIZE` in Flat and painted by age: the layout and the
    /// pixels.
    fn by_age(t: &SimpleTree) -> (Layout, Vec<u32>) {
        let mut layout = Layout::new();
        layout.compute(
            t,
            SimpleTree::ROOT,
            SIZE.0,
            SIZE.1,
            &MapStyle::Flat.layout_options(),
        );
        let mut pixels = vec![0u32; (SIZE.0 * SIZE.1) as usize];
        let palette = shaded_palette();
        Renderer::new().render_by(
            &layout,
            MapStyle::Flat,
            &THEME,
            Fill::new(Colouring::Age { now: NOW }, &palette, &RAMP),
            None,
            &mut pixels,
        );
        (layout, pixels)
    }

    /// «Colours: Age» paints a file in its age bucket's colour of the ramp, whatever its category and shade.
    #[test]
    fn by_age_a_file_takes_its_age_buckets_colour() {
        let mut t = SimpleTree::new();
        let recent = t.add_file(SimpleTree::ROOT, 300, 3, 5);
        let old = t.add_file(SimpleTree::ROOT, 100, 3, 5);
        t.set_shade(recent, 2);
        t.set_mtime(recent, NOW - 2 * DAY);
        t.set_mtime(old, NOW - 400 * DAY);
        t.finish();
        let (layout, pixels) = by_age(&t);
        assert_eq!(
            middle(&layout, &pixels, recent),
            rgba(RAMP.ages[0]),
            "7 days"
        );
        assert_eq!(middle(&layout, &pixels, old), rgba(RAMP.ages[4]), "3 years");
    }

    /// A file with no date has no age: «Colours: Age» paints it in the neutral colour, not as the oldest.
    #[test]
    fn by_age_an_undated_file_takes_the_neutral_colour() {
        let mut t = SimpleTree::new();
        let dated = t.add_file(SimpleTree::ROOT, 300, 3, 5);
        let undated = t.add_file(SimpleTree::ROOT, 100, 3, 5);
        t.set_mtime(dated, NOW - 2_000 * DAY);
        t.finish();
        let (layout, pixels) = by_age(&t);
        assert_eq!(middle(&layout, &pixels, dated), rgba(RAMP.ages[5]), "older");
        assert_eq!(
            middle(&layout, &pixels, undated),
            rgba(RAMP.undated),
            "no date"
        );
    }

    /// `colour` with `opacity` of it left over `bg` (§ 4.4 «Highlight», `Opacity.dimmed`), per channel.
    fn dimmed(colour: u32, opacity: f32) -> [u8; 3] {
        let [r, g, b, _] = rgba(colour).to_le_bytes();
        let [gr, gg, gb, _] = rgba(THEME.bg).to_le_bytes();
        let mix = |ground: u8, c: u8| {
            (f32::from(ground) + (f32::from(c) - f32::from(ground)) * opacity).round() as u8
        };
        [mix(gr, r), mix(gg, g), mix(gb, b)]
    }

    fn near(pixel: u32, want: [u8; 3]) -> bool {
        let got = pixel.to_le_bytes();
        got[..3].iter().zip(want).all(|(&a, b)| a.abs_diff(b) <= 1)
    }

    /// A highlight drawn into the buffer: the kept file keeps its colour, the other is blended toward `bg` with
    /// `opacity` of its colour left, and the `bg` between them stays `bg`.
    #[test]
    fn a_dim_blends_every_rectangle_but_the_kept_toward_bg() {
        const OPACITY: f32 = 0.30;
        let (layout, large, small) = two_files();
        let keep: Vec<bool> = layout.rects().iter().map(|r| r.entry == large).collect();
        let dim = Dim {
            keep: &keep,
            opacity: OPACITY,
        };
        let mut pixels = vec![0u32; (SIZE.0 * SIZE.1) as usize];
        Renderer::new().render(
            &layout,
            MapStyle::Flat,
            &THEME,
            &shaded_palette(),
            Some(&dim),
            &mut pixels,
        );
        assert_eq!(middle(&layout, &pixels, large), rgba(SHADED[2]), "kept");
        let faded = middle(&layout, &pixels, small);
        assert!(
            near(faded, dimmed(SHADED[0], OPACITY)),
            "dimmed: {:?}",
            faded.to_le_bytes()
        );
        // Flat draws a `bg` line on a rectangle's right edge: blended toward `bg`, it stays `bg`.
        let edge = layout
            .rects()
            .iter()
            .find(|r| r.entry == small)
            .expect("drawn")
            .rect;
        let (x, y) = (edge.x1 - 1, (edge.y0 + edge.y1) / 2);
        assert_eq!(
            pixels[y as usize * SIZE.0 as usize + x as usize],
            rgba(THEME.bg),
            "bg stays bg"
        );
    }
}
