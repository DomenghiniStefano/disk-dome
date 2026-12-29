//! The map of a scan (`crates/dome-ui/ui/components/treemap/treemap.slint`, `docs/screens.md` § 4.4, § 4.5, § 6.1): a
//! `Tree` laid out and drawn by `diskdome-treemap` in the shape, the colours, the style and with the free space the
//! window's options say (§ 4.4 options menu), and what the component leaves to the app: the hit-test on the layout, the
//! selection, the keyboard cursor, the zoom, the placement of the names and, for the Rings, the legend in the bands a
//! wide map leaves at their sides. Explore draws a real scan with it (`src/explore.rs`, its options from
//! `src/explore_map.rs`), the Kit its fake drive (`src/kit_treemap.rs`). No Slint window in it, so the tests reach it.

use std::sync::{Arc, RwLockReadGuard};

use diskdome_core::stats::{Extension, Stats};
use diskdome_core::{DAY, FileCategory, FilteredTotals, SharedTree, Totals, Tree, category_of};
use diskdome_treemap::{
    AGES, AgeRamp, CATEGORIES, Colouring, CoreSource, Dim, Direction, Fill, Label, LabelMetrics,
    LayersLayout, Layout, LayoutOptions, MapRect, MapSource, MapStyle, NamePlacer, NamesMode,
    Palette, Rect, RectKind, Renderer, RingArc, RingsLayout, Shape, Theme, Tier, age_bucket,
    neighbour,
};
use slint::{Color, Rgba8Pixel, SharedPixelBuffer, SharedString};

use crate::explore_tree::{in_tree, read};
use crate::file_types::{Highlight, Look, shade_slot, shaded_extensions, ui_category};
use crate::generated::{
    DataShade, FileCategory as UiCategory, TreemapDirection, TreemapLabel, TreemapLabelTier,
    TreemapRect,
};
use crate::table_cells::size_text;

/// The map's style until the settings say otherwise: the default (§ 4.4).
pub const STYLE: MapStyle = MapStyle::Folders;
/// How many names the map asks for until the user chooses: the default (§ 4.4 «Names»).
pub const NAMES: NamesMode = NamesMode::Many;
pub const EMPTY_RECT: TreemapRect = TreemapRect {
    x: 0,
    y: 0,
    width: 0,
    height: 0,
};
/// The category whose base colour a file with no date is painted in under «Colours: Age», and whose ink names it:
/// `Data.colour(other, base)`, the neutral grey of what has no known type, far from the age ramp's amber.
const UNDATED: FileCategory = FileCategory::Other;

/// The colours the buffer is drawn with, `0xRRGGBB`.
pub struct Colours {
    pub theme: Theme,
    pub palette: Palette,
    /// The age ramp, newest bucket first (`Data.age`), for «Colours: Age» (§ 4.5).
    pub ramp: AgeRamp,
    /// Per age bucket, a category whose name ink (`Data.on-data`) is the bucket's (`Data.on-age`): what a name on
    /// that colour is drawn with.
    pub age_ink: [FileCategory; AGES],
    /// What a rectangle the highlight dims keeps of its colour over `bg` (`Opacity.dimmed`).
    pub dimmed: f32,
}

pub fn rgb(colour: Color) -> u32 {
    u32::from(colour.red()) << 16 | u32::from(colour.green()) << 8 | u32::from(colour.blue())
}

impl Colours {
    /// `theme` and its `dimmed` opacity, every shade of every category and the age ramp as `look` gives them: the side
    /// panel's own look, so a swatch and its rectangles are one colour (§ 2.1 «the exact shade»).
    pub fn new(theme: Theme, dimmed: f32, look: &dyn Look) -> Self {
        let mut palette = Palette::flat([0; CATEGORIES]);
        for (row, &category) in palette.0.iter_mut().zip(FileCategory::ALL.iter()) {
            for (slot, &shade) in row.iter_mut().zip(crate::file_types::SHADES.iter()) {
                *slot = rgb(look.colour(category, shade));
            }
        }
        Self {
            theme,
            palette,
            ramp: AgeRamp {
                ages: std::array::from_fn(|bucket| rgb(look.age(bucket))),
                undated: rgb(look.colour(UNDATED, DataShade::Base)),
            },
            age_ink: std::array::from_fn(|bucket| look.age_ink(bucket)),
            dimmed,
        }
    }
}

/// The renderer's `width` × `height` pixels as the image Slint shows: Explore's map, Settings' style tiles.
pub fn pixel_buffer(pixels: &[u32], width: u32, height: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
    for (bytes, pixel) in buffer
        .make_mut_bytes()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(pixels)
    {
        *bytes = pixel.to_le_bytes();
    }
    buffer
}

pub fn rect(rect: Rect) -> TreemapRect {
    TreemapRect {
        x: rect.x0,
        y: rect.y0,
        width: rect.width(),
        height: rect.height(),
    }
}

/// The arrow's way, as the layout names it.
pub fn map_direction(direction: TreemapDirection) -> Direction {
    match direction {
        TreemapDirection::Left => Direction::Left,
        TreemapDirection::Right => Direction::Right,
        TreemapDirection::Up => Direction::Up,
        TreemapDirection::Down => Direction::Down,
    }
}

/// A scanned tree as the map reads it: sizes, children and names in place, a byte per entry for its colour's category
/// and another for its shade, and the totals of the six age buckets (§ 4.5 «Colours: Age»: the side panel's «File
/// ages»). The colours are copied once out of a `CoreSource`, which borrows the tree and so cannot be kept beside the
/// `SharedTree` (an owning source in `diskdome-treemap` would save the copy); an entry added since (an edit of the
/// model) takes its colour from its name. A clone shares the colours: the Overview's small map draws the same scan
/// (`src/overview.rs`).
#[derive(Clone)]
pub struct TreeDrive {
    tree: SharedTree,
    /// The three largest extensions of each category with their shades: the colour of an entry added since.
    shaded: Arc<[(Extension, FileCategory, u8)]>,
    category: Arc<[u8]>,
    shade: Arc<[u8]>,
    /// When the ages are counted from, Unix seconds: the moment this map was prepared. The map's age colours count
    /// from it too, so a rectangle's colour and the panel's bucket always agree.
    now: u32,
    /// The files of each age bucket, newest first (`diskdome_core::views::dates`).
    ages: [Totals; AGES],
}

impl TreeDrive {
    /// `tree`'s colours: every file in its category, the three largest extensions of each category (`stats`, the side
    /// panel's totals) in their shades (§ 2.1 «the exact shade»); and its age buckets, counted from now.
    pub fn new(tree: SharedTree, stats: &Stats) -> Self {
        let now = u32::try_from(crate::scan_time::now()).unwrap_or(0);
        Self::at(tree, stats, now)
    }

    /// [`TreeDrive::new`] with the ages counted from `now` (Unix seconds).
    pub fn at(tree: SharedTree, stats: &Stats, now: u32) -> Self {
        let shaded: Vec<(Extension, FileCategory, u8)> = shaded_extensions(stats)
            .into_iter()
            .filter_map(|(row, shade)| {
                let slot = u8::try_from(shade_slot(shade))
                    .ok()
                    .filter(|&slot| slot != 0)?;
                Some((row.extension, row.category, slot))
            })
            .collect();
        let (category, shade, ages) = {
            let tree = read(&tree);
            let source =
                CoreSource::new(&tree, |tree, entry| file_colour(&shaded, tree.name(entry)));
            let entries = 0..u32::try_from(tree.len()).unwrap_or(u32::MAX);
            // Only the ages are read: the day each moment falls on needs no time zone for them.
            let ages = diskdome_core::views::dates(&tree, tree.root, None, now, &|moment| {
                i32::try_from(moment / DAY).unwrap_or(i32::MAX)
            })
            .ages;
            (
                entries
                    .clone()
                    .map(|entry| source.category(entry))
                    .collect::<Arc<[u8]>>(),
                entries
                    .map(|entry| source.shade(entry))
                    .collect::<Arc<[u8]>>(),
                ages,
            )
        };
        Self {
            tree,
            shaded: shaded.into(),
            category,
            shade,
            now,
            ages,
        }
    }

    /// The tree this map is of, to tell it from another scan's.
    pub fn shared(&self) -> &SharedTree {
        &self.tree
    }

    /// The tree and its colours under the read lock, as the layout and the names read them: never held across another
    /// call of this drive.
    pub fn read(&self) -> DriveRead<'_> {
        DriveRead {
            tree: read(&self.tree),
            drive: self,
        }
    }

    pub fn root(&self) -> u32 {
        self.read().tree.root
    }

    pub fn size(&self, entry: u32) -> u64 {
        self.read().size(entry)
    }

    pub fn name(&self, entry: u32) -> String {
        self.read().name(entry).to_owned()
    }

    /// The folder a zoom on `entry` goes to: itself for a folder, its folder for a file.
    pub fn folder_of(&self, entry: u32) -> u32 {
        self.read().folder_of(entry)
    }

    /// The folders from the root down to `entry`, both in; only `entry` when the walk up never meets the root.
    pub fn trail(&self, entry: u32) -> Vec<u32> {
        self.read().trail(entry)
    }

    /// When the ages are counted from.
    pub fn now(&self) -> u32 {
        self.now
    }

    /// The files of each age bucket, newest first.
    pub fn ages(&self) -> &[Totals; AGES] {
        &self.ages
    }

    /// Whether any file has a last-modified date: «Colours: Age» needs them (§ 4.7: without dates the option is
    /// disabled with its reason).
    pub fn dated(&self) -> bool {
        self.ages.iter().any(|totals| totals.files > 0)
    }
}

/// A [`TreeDrive`] under the read lock.
pub struct DriveRead<'a> {
    tree: RwLockReadGuard<'a, Tree>,
    drive: &'a TreeDrive,
}

impl DriveRead<'_> {
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn name(&self, entry: u32) -> &str {
        if (entry as usize) < self.tree.len() {
            self.tree.name(entry)
        } else {
            ""
        }
    }

    pub fn folder_of(&self, entry: u32) -> u32 {
        if self.tree.is_dir(entry) {
            entry
        } else {
            self.parent(entry)
        }
    }

    /// The folder holding `entry`; the root for the root.
    fn parent(&self, entry: u32) -> u32 {
        self.tree
            .parent
            .get(entry as usize)
            .copied()
            .unwrap_or(self.tree.root)
    }

    pub fn trail(&self, entry: u32) -> Vec<u32> {
        let mut trail = vec![entry];
        let mut at = entry;
        // Bounded by the entries: a broken parent link cannot loop.
        for _ in 0..self.tree.len() {
            if at == self.tree.root {
                trail.reverse();
                return trail;
            }
            at = self.parent(at);
            trail.push(at);
        }
        vec![entry]
    }

    /// The colour of an entry the scan's copy does not have: one added by an edit of the model.
    fn added_colour(&self, i: u32) -> (u8, u8) {
        file_colour(&self.drive.shaded, self.name(i))
    }
}

/// A file's colour in the map: its category and, for one of its category's three largest extensions, that one's shade.
fn file_colour(shaded: &[(Extension, FileCategory, u8)], name: &str) -> (u8, u8) {
    let category = category_of(name);
    let extension = Extension::of(name);
    let shade = shaded
        .iter()
        .find(|&&(e, c, _)| e == extension && c == category)
        .map_or(0, |&(_, _, shade)| shade);
    (category as u8, shade)
}

/// The age bucket of a file last modified at `mtime`, seen at `now`; none with no date (`mtime` 0), which «File ages»
/// leaves out (`diskdome_core::views::dates`) and the map paints in the neutral colour.
fn age_of(mtime: u32, now: u32) -> Option<usize> {
    (mtime != 0).then(|| age_bucket(mtime, now))
}

/// Whether the file named `name`, of the category its colour says and last modified at `mtime`, is one of
/// `highlight`'s, its age seen at `now`.
fn covers(highlight: Highlight, name: &str, category: u8, mtime: u32, now: u32) -> bool {
    FileCategory::ALL
        .get(usize::from(category))
        .is_some_and(|&category| {
            highlight.covers(&Extension::of(name), category, age_of(mtime, now))
        })
}

impl MapSource for DriveRead<'_> {
    fn size(&self, i: u32) -> u64 {
        self.tree.size.get(i as usize).copied().unwrap_or(0)
    }

    fn is_dir(&self, i: u32) -> bool {
        self.tree.is_dir(i)
    }

    fn children(&self, i: u32) -> &[u32] {
        self.tree.children(i)
    }

    fn category(&self, i: u32) -> u8 {
        self.drive
            .category
            .get(i as usize)
            .copied()
            .unwrap_or_else(|| self.added_colour(i).0)
    }

    fn shade(&self, i: u32) -> u8 {
        self.drive
            .shade
            .get(i as usize)
            .copied()
            .unwrap_or_else(|| self.added_colour(i).1)
    }

    fn name_chars(&self, i: u32) -> u32 {
        u32::try_from(self.tree.name(i).chars().count()).unwrap_or(u32::MAX)
    }

    fn mtime(&self, i: u32) -> u32 {
        self.tree.mtime.get(i as usize).copied().unwrap_or(0)
    }
}

/// The Rings' legend (§ 4.5 Rings, in the bands a map wider or taller than square leaves beside the disc), in logical
/// pixels from the tokens: a row's height (`Size.row`), the swatch's side (`Size.swatch`), the room after it
/// (`Spacing.label-gap`), the band's padding (`Size.panel-pad`) and the narrowest row worth drawing (`Size.column-min`).
/// All 0, the default, draws no legend.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LegendMetrics {
    pub row: f32,
    pub swatch: f32,
    pub gap: f32,
    pub pad: f32,
    pub least: f32,
}

/// What the window chose for its maps (§ 4.4 options menu) and what the screen measures for them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapOptions {
    pub shape: Shape,
    /// «Colours: Age» (§ 4.5) instead of the file types.
    pub by_age: bool,
    /// «Map style» (§ 4.4): the rectangles' only.
    pub style: MapStyle,
    pub names: NamesMode,
    /// The drive's free space, bytes, drawn beside the data at the drive's root (§ 4.4 «Free space»); 0 draws none.
    pub free_space: u64,
    /// The drive's capacity, bytes: what the free space's share is of (§ 4.4 «29.8 % of the drive»); 0 off a drive.
    pub capacity: u64,
    /// Physical pixels per logical one (the window's scale factor): the Rings and the Layers size their names with it.
    pub scale: f32,
    pub legend: LegendMetrics,
}

impl Default for MapOptions {
    fn default() -> Self {
        Self {
            shape: Shape::Rectangles,
            by_age: false,
            style: STYLE,
            names: NAMES,
            free_space: 0,
            capacity: 0,
            scale: 1.0,
            legend: LegendMetrics::default(),
        }
    }
}

/// One row of the Rings' legend: a level-1 arc (its place in `RingsLayout::arcs`), its swatch, then its name and size.
#[derive(Debug, Clone, Copy)]
struct LegendRow {
    arc: usize,
    entry: u32,
    /// The whole row, which the pointer hits as the arc.
    row: Rect,
    swatch: Rect,
    text: Rect,
}

/// The map's state: what is laid out, selected and under the pointer.
pub struct MapView {
    pub drive: TreeDrive,
    /// The rectangles' layout (Shape: Rectangles).
    pub layout: Layout,
    rings: RingsLayout,
    layers: LayersLayout,
    legend: Vec<LegendRow>,
    renderer: Renderer,
    pub placer: NamePlacer,
    pub pixels: Vec<u32>,
    /// The zoom roots, the current one last.
    zoom: Vec<u32>,
    pub selected: Vec<u32>,
    /// The item a Shift+click extends from: the last plain or Ctrl click (§ 6.1).
    anchor: Option<u32>,
    /// The item the arrows move from: the last one clicked or reached by an arrow.
    pub cursor: Option<u32>,
    /// A plain press on an item selected with others: the selection stays whole until the release says it was no drag.
    pressed: Option<u32>,
    pub hover: Option<MapRect>,
    /// What the side panel highlights.
    pub highlight: Option<Highlight>,
    /// What the filters let through (§ 6.6): the rest is dimmed as a highlight dims it.
    pub dim: Option<Arc<FilteredTotals>>,
    pub size: (u32, u32),
    options: MapOptions,
    /// The names' ink per age bucket, from the colours last painted with.
    age_ink: [FileCategory; AGES],
    /// The choice and the scale the placer's names were placed for; none once the layout changes.
    placed: Option<(NamesMode, f32)>,
    /// The Rings draw their outlines into the buffer: the selection and the outlined arc it was last painted with.
    painted: (Vec<u32>, Option<u32>),
    /// The folder being read again (F5, § 6.17), its box veiled over the map.
    pub reading: Option<u32>,
}

impl MapView {
    pub fn new(drive: TreeDrive) -> Self {
        let root = drive.root();
        Self {
            drive,
            layout: Layout::new(),
            rings: RingsLayout::default(),
            layers: LayersLayout::default(),
            legend: Vec::new(),
            renderer: Renderer::new(),
            placer: NamePlacer::new(),
            pixels: Vec::new(),
            zoom: vec![root],
            selected: Vec::new(),
            anchor: None,
            cursor: None,
            pressed: None,
            hover: None,
            highlight: None,
            dim: None,
            size: (0, 0),
            options: MapOptions::default(),
            age_ink: [FileCategory::Other; AGES],
            placed: None,
            painted: (Vec::new(), None),
            reading: None,
        }
    }

    /// The box `folder` fills in the map: the bounds of what is drawn of it and below it (its item in the Layers); none
    /// in the Rings, whose arcs have no box, or where it is not drawn.
    pub fn box_of(&self, folder: u32) -> TreemapRect {
        let drive = self.drive.read();
        let tree = drive.tree();
        let inside = |entry: u32| {
            let mut node = entry;
            loop {
                if node == folder {
                    return true;
                }
                if node == tree.root || !in_tree(tree, node) {
                    return false;
                }
                node = tree.parent[node as usize];
            }
        };
        let drawn: Vec<Rect> = match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .filter(|r| r.kind != RectKind::Free && inside(r.entry))
                .map(|r| r.rect)
                .collect(),
            Shape::Rings => Vec::new(),
            Shape::Layers => self
                .layers
                .items()
                .iter()
                .filter(|item| item.entry == folder)
                .map(|item| item.rect)
                .collect(),
        };
        drawn
            .into_iter()
            .reduce(|a, b| {
                Rect::new(
                    a.x0.min(b.x0),
                    a.y0.min(b.y0),
                    a.x1.max(b.x1),
                    a.y1.max(b.y1),
                )
            })
            .map_or(EMPTY_RECT, rect)
    }

    pub fn options(&self) -> MapOptions {
        self.options
    }

    /// Takes the window's options; false when they are the current ones. Any change asks for a new `draw`.
    pub fn set_options(&mut self, options: MapOptions) -> bool {
        let changed = options != self.options;
        self.options = options;
        changed
    }

    pub fn names(&self) -> NamesMode {
        self.options.names
    }

    /// Takes the «Names» choice; false when it is the current one, so nothing is placed again.
    pub fn set_names(&mut self, names: NamesMode) -> bool {
        let changed = names != self.options.names;
        self.options.names = names;
        changed
    }

    pub fn root(&self) -> u32 {
        self.zoom
            .last()
            .copied()
            .unwrap_or_else(|| self.drive.root())
    }

    /// What the data is coloured by: the file types, or the ages counted from the drive's own moment.
    fn colouring(&self) -> Colouring {
        if self.options.by_age {
            Colouring::Age {
                now: self.drive.now(),
            }
        } else {
            Colouring::Category
        }
    }

    /// Takes the size the map reports, in pixels; false when there is nothing new to draw (the same size, or none: a
    /// hidden map).
    pub fn resize(&mut self, width: i32, height: i32) -> bool {
        let size = (
            u32::try_from(width).unwrap_or(0),
            u32::try_from(height).unwrap_or(0),
        );
        if size == self.size || size.0 == 0 || size.1 == 0 {
            return false;
        }
        self.size = size;
        true
    }

    /// Lays the zoom root out over the current size in the shape chosen and draws it. The rectangles take the style's
    /// layout and, at the drive's root, the free space beside the data (§ 4.4: zoomed into a folder it is not shown).
    pub fn draw(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let ((width, height), root) = (self.size, self.root());
        {
            let drive = self.drive.read();
            let options = self.options;
            match options.shape {
                Shape::Rectangles => {
                    let free_space = if root == drive.tree().root {
                        options.free_space
                    } else {
                        0
                    };
                    self.layout.compute(
                        &drive,
                        root,
                        width,
                        height,
                        &LayoutOptions {
                            free_space,
                            ..options.style.layout_options()
                        },
                    );
                }
                Shape::Rings => {
                    self.rings = RingsLayout::new(&drive, root, width, height, options.scale);
                }
                Shape::Layers => {
                    self.layers = LayersLayout::new(&drive, root, width, height, options.scale);
                }
            }
        }
        self.lay_legend();
        self.hover = None;
        self.placed = None;
        self.paint(colours)
    }

    /// The Rings' legend: the zoom root's level-1 arcs, largest first, a row each down the first band beside the disc,
    /// then the second, as many as fit; none in another shape, or where a band is narrower than a row worth drawing
    /// (owner's rule «no empty space»: the bands carry what the rings show).
    fn lay_legend(&mut self) {
        self.legend.clear();
        if self.options.shape != Shape::Rings {
            return;
        }
        let metrics = self.options.legend;
        let px = |length: f32| (length * self.options.scale).round() as i32;
        let (row, swatch, gap, pad, least) = (
            px(metrics.row),
            px(metrics.swatch),
            px(metrics.gap),
            px(metrics.pad),
            px(metrics.least),
        );
        if row <= 0 {
            return;
        }
        let disc = self.rings.disc();
        let (width, height) = (
            i32::try_from(self.size.0).unwrap_or(0),
            i32::try_from(self.size.1).unwrap_or(0),
        );
        let bands = if width > height {
            [
                Rect::new(0, 0, disc.x0, height),
                Rect::new(disc.x1, 0, width, height),
            ]
        } else {
            [
                Rect::new(0, 0, width, disc.y0),
                Rect::new(0, disc.y1, width, height),
            ]
        };
        let mut arcs = self
            .rings
            .arcs()
            .iter()
            .enumerate()
            .filter(|(_, arc)| arc.level == 1);
        for band in bands {
            let (x0, x1) = (band.x0 + pad, band.x1 - pad);
            if x1 - x0 < least {
                continue;
            }
            let mut y = band.y0 + pad;
            while y + row <= band.y1 - pad {
                let Some((k, arc)) = arcs.next() else {
                    return;
                };
                let top = y + (row - swatch) / 2;
                self.legend.push(LegendRow {
                    arc: k,
                    entry: arc.entry,
                    row: Rect::new(x0, y, x1, y + row),
                    swatch: Rect::new(x0, top, x0 + swatch, top + swatch),
                    text: Rect::new(x0 + swatch + gap, y, x1, y + row),
                });
                y += row;
            }
        }
    }

    /// Draws the layout in its shape, every item the side panel's highlight or the filters leave out blended toward
    /// `bg` (§ 4.4): the only place the buffer is made. One redraw however many files the highlight keeps (card 219).
    /// The Rings draw their outlines into it too: the selection, and the arc under the pointer or else the cursor's.
    pub fn paint(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let (width, height) = self.size;
        let kept = self.kept();
        let dim = kept.as_deref().map(|keep| Dim {
            keep,
            opacity: colours.dimmed,
        });
        self.age_ink = colours.age_ink;
        self.pixels.clear();
        self.pixels.resize(width as usize * height as usize, 0);
        let fill = Fill::new(self.colouring(), &colours.palette, &colours.ramp);
        match self.options.shape {
            Shape::Rectangles => self.renderer.render_by(
                &self.layout,
                self.options.style,
                &colours.theme,
                fill,
                dim.as_ref(),
                &mut self.pixels,
            ),
            Shape::Rings => {
                let outlined = self.outlined();
                self.rings.render(
                    &mut self.pixels,
                    &colours.theme,
                    fill,
                    dim.as_ref(),
                    outlined,
                    &self.selected,
                );
                self.painted = (self.selected.clone(), outlined);
                self.paint_legend(fill);
            }
            Shape::Layers => {
                self.layers
                    .render(&mut self.pixels, &colours.theme, fill, dim.as_ref());
            }
        }
        pixel_buffer(&self.pixels, width, height)
    }

    /// The legend's swatches, each in its arc's colour.
    fn paint_legend(&mut self, fill: Fill) {
        let width = self.size.0 as usize;
        for row in &self.legend {
            let colour = self.rings.colour(row.arc, fill);
            let s = row.swatch;
            for y in s.y0.max(0)..s.y1 {
                let start = y as usize * width;
                if let Some(line) = self
                    .pixels
                    .get_mut(start + s.x0.max(0) as usize..start + s.x1.max(0) as usize)
                {
                    line.fill(colour);
                }
            }
        }
    }

    /// The arc the Rings outline as the pointer's: the one under it, or else the keyboard cursor's.
    fn outlined(&self) -> Option<u32> {
        self.hover.map(|hit| hit.entry).or(self.cursor)
    }

    /// Whether the buffer's outlines no longer show the selection or the arc under the pointer (only the Rings draw them
    /// into it): the screen paints it again.
    pub fn outlines_stale(&self) -> bool {
        self.options.shape == Shape::Rings
            && (self.painted.0 != self.selected || self.painted.1 != self.outlined())
    }

    /// The names the layout has room for, at the screen's `scale` (the window's scale factor: the layout is in
    /// physical pixels, the names' sizes in logical ones, § 4.4), faded on the items the highlight dims. The rectangles'
    /// are placed again only when the layout (a resize, a zoom), the «Names» choice or the scale changed; a highlight
    /// reuses them. Under the Folders style every header gets its folder's name and size (§ 4.4). The Rings and the
    /// Layers name what their own rules say (§ 4.5, § 4.7); none with «Names: None», headers included; the Rings'
    /// legend names its arcs whatever the choice.
    pub fn labels(&mut self, scale: f32) -> Vec<TreemapLabel> {
        let kept = self.kept();
        let faded = |item: u32| {
            kept.as_ref()
                .is_some_and(|keep| !keep.get(item as usize).copied().unwrap_or(false))
        };
        let named = self.options.names != NamesMode::None;
        let drive = self.drive.read();
        match self.options.shape {
            Shape::Rectangles => {
                if self.placed != Some((self.options.names, scale)) {
                    self.placer.place(
                        &self.layout,
                        &drive,
                        self.options.names,
                        &LabelMetrics::at_scale(scale),
                    );
                    self.placed = Some((self.options.names, scale));
                }
                // Each frame is laid just before its header, in the same order: the name fades as its frame does.
                let metrics = LabelMetrics::at_scale(scale);
                let frames = (0u32..)
                    .zip(self.layout.rects())
                    .filter(|(_, r)| named && r.kind == RectKind::Frame)
                    .map(|(item, _)| item);
                let headers =
                    frames
                        .zip(self.layout.headers())
                        .map(|(item, header)| TreemapLabel {
                            text: SharedString::from(drive.name(header.entry)),
                            detail: SharedString::from(size_text(drive.size(header.entry) as f64)),
                            tier: TreemapLabelTier::Header,
                            category: UiCategory::Other,
                            rect: rect(header.text_rect(&metrics)),
                            folder: false,
                            faded: faded(item),
                        });
                self.placer
                    .labels()
                    .iter()
                    .map(|label| self.treemap_label(&drive, label, faded(label.item)))
                    .chain(headers)
                    .collect()
            }
            Shape::Rings => {
                let arcs = if named {
                    self.rings.labels()
                } else {
                    Vec::new()
                };
                arcs.iter()
                    .map(|label| self.treemap_label(&drive, label, faded(label.item)))
                    .chain(self.legend.iter().map(|row| TreemapLabel {
                        text: SharedString::from(drive.name(row.entry)),
                        detail: SharedString::from(size_text(drive.size(row.entry) as f64)),
                        tier: TreemapLabelTier::Header,
                        category: UiCategory::Other,
                        rect: rect(row.text),
                        folder: false,
                        faded: faded(u32::try_from(row.arc).unwrap_or(u32::MAX)),
                    }))
                    .collect()
            }
            Shape::Layers => {
                if !named {
                    return Vec::new();
                }
                self.layers
                    .labels()
                    .iter()
                    .map(|label| self.treemap_label(&drive, label, faded(label.item)))
                    .collect()
            }
        }
    }

    fn treemap_label(&self, drive: &DriveRead<'_>, label: &Label, faded: bool) -> TreemapLabel {
        // A folder drawn as one piece is named with the folder icon (§ 4.4 «Names»); the arcs and the layers are not.
        let (category, folder) = match self.options.shape {
            Shape::Rectangles => {
                let item = self.layout.rects().get(label.item as usize);
                (
                    item.map_or(0, |item| item.category),
                    item.is_some_and(|item| item.kind == RectKind::Piece),
                )
            }
            Shape::Rings | Shape::Layers => (drive.category(label.entry), false),
        };
        // The ink reads on the colour as drawn: the age's under «Colours: Age», the neutral colour's with no date.
        let ink = if self.options.by_age {
            age_of(drive.mtime(label.entry), self.drive.now())
                .map_or(UNDATED, |bucket| self.age_ink[bucket])
        } else {
            FileCategory::ALL
                .get(usize::from(category))
                .copied()
                .unwrap_or(FileCategory::Other)
        };
        let (tier, detail) = match label.tier {
            Tier::NameSize => (
                TreemapLabelTier::NameSize,
                size_text(drive.size(label.entry) as f64),
            ),
            Tier::Name => (TreemapLabelTier::Name, String::new()),
            Tier::Small => (TreemapLabelTier::Small, String::new()),
        };
        TreemapLabel {
            text: SharedString::from(drive.name(label.entry)),
            detail: SharedString::from(detail),
            tier,
            category: ui_category(ink),
            rect: rect(label.rect),
            folder,
            faded,
        }
    }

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

    /// Per item of the shape's layout, in its order, whether it keeps its colour: under the side panel's highlight the
    /// files of its extension, category or age (§ 4.4: choosing one there dims the rest), under the filters what passes
    /// them (§ 6.6), under both what both keep; none when nothing is highlighted or filtered.
    pub fn kept(&self) -> Option<Vec<bool>> {
        if self.highlight.is_none() && self.dim.is_none() {
            return None;
        }
        let drive = self.drive.read();
        let now = self.drive.now();
        let keeps = |entry: u32, file: bool, category: u8, mtime: u32| {
            let highlighted = self.highlight.is_none_or(|highlight| {
                file && covers(highlight, drive.name(entry), category, mtime, now)
            });
            highlighted && self.dim.as_ref().is_none_or(|dim| dim.passes(entry))
        };
        let item = |entry: u32| {
            keeps(
                entry,
                !drive.is_dir(entry),
                drive.category(entry),
                drive.mtime(entry),
            )
        };
        Some(match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .map(|r| keeps(r.entry, r.kind == RectKind::File, r.category, r.mtime))
                .collect(),
            Shape::Rings => self
                .rings
                .arcs()
                .iter()
                .map(|arc| item(arc.entry))
                .collect(),
            Shape::Layers => self
                .layers
                .items()
                .iter()
                .map(|layer| item(layer.entry))
                .collect(),
        })
    }

    /// The same tree after an edit of the model: the zoom goes back up to the nearest folder still in the tree, the
    /// selection, its anchor and the cursor keep only what is still in it, and the next `draw` lays it out again.
    pub fn refresh(&mut self) {
        let drive = self.drive.read();
        let kept = |entry: &u32| in_tree(drive.tree(), *entry);
        while self.zoom.len() > 1 && !self.zoom.last().is_some_and(kept) {
            self.zoom.pop();
        }
        self.selected.retain(kept);
        self.anchor = self.anchor.filter(kept);
        self.cursor = self.cursor.filter(kept);
        self.pressed = None;
        self.hover = None;
        self.placed = None;
    }

    /// Whether the file drawn as `r` is one of `highlight`'s: by its extension, the category its colour says and its age
    /// (none with no date).
    pub fn covered_by(&self, highlight: Highlight, r: &MapRect) -> bool {
        covers(
            highlight,
            self.drive.read().name(r.entry),
            r.category,
            r.mtime,
            self.drive.now(),
        )
    }

    /// § 6.1 on a press: a click selects the item under it, Ctrl+click adds or removes it, a click on nothing (the free
    /// space too) clears. Where § 6.1 is silent, Windows Explorer's rules: Shift+click selects from the anchor to the
    /// item in the map's order, Ctrl+Shift+click adds that range, and a plain press on an item selected with others
    /// keeps them all until the release (`release`), so a drag would take them all.
    pub fn click(&mut self, x: i32, y: i32, control: bool, shift: bool) {
        self.pressed = None;
        let Some(entry) = self.item_at(x, y).map(|hit| hit.entry) else {
            if !control && !shift {
                self.selected.clear();
                self.anchor = None;
                self.cursor = None;
            }
            return;
        };
        self.cursor = Some(entry);
        if !control && !shift && self.selected.len() > 1 && self.selected.contains(&entry) {
            self.pressed = Some(entry);
            self.anchor = Some(entry);
            return;
        }
        self.select(entry, control, shift);
    }

    /// The selection gestures a click and a key share: alone, only `entry`; Ctrl adds or removes it; Shift selects from
    /// the anchor to it in the map's order, Ctrl+Shift adds that range. Shift keeps the anchor, the others move it.
    fn select(&mut self, entry: u32, control: bool, shift: bool) {
        if shift {
            let range = self.range(self.anchor.unwrap_or(entry), entry);
            if control {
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
        if control {
            match self.selected.iter().position(|&e| e == entry) {
                Some(at) => {
                    self.selected.remove(at);
                }
                None => self.selected.push(entry),
            }
        } else {
            self.selected = vec![entry];
        }
        self.anchor = Some(entry);
    }

    /// Space on the cursor (§ 6.1, the table's rule): selects it as a click would, Ctrl+Space adds or removes it,
    /// Shift+Space extends from the anchor. False with no cursor.
    pub fn select_cursor(&mut self, control: bool, shift: bool) -> bool {
        let Some(entry) = self.cursor else {
            return false;
        };
        self.select(entry, control, shift);
        true
    }

    /// An arrow (`docs/slint.md` › Accessibility and languages): selects the item next to the cursor that way, the
    /// first drawn when there is no cursor; with Shift, from the anchor to it, as a Shift+click; with Ctrl alone, moves
    /// only the cursor (§ 6.1, the table's rule: the cursor is not the selection). False at the map's edge. In the
    /// Rings, ← → move along the ring, ↑ toward the centre (the arc's folder), ↓ outward (its first arc).
    pub fn step(&mut self, direction: Direction, control: bool, shift: bool) -> bool {
        let next = match self.options.shape {
            Shape::Rectangles => step_on(self.layout.rects(), self.cursor, direction),
            Shape::Layers => step_on(&self.layer_rects(), self.cursor, direction),
            Shape::Rings => ring_step(self.rings.arcs(), self.cursor, direction),
        };
        let Some(entry) = next else {
            return false;
        };
        self.cursor = Some(entry);
        if !control || shift {
            self.select(entry, control, shift);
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
    fn forget_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }

    /// Zooms to the folder of `entry`; false when that is where the map already is.
    pub fn zoom_to(&mut self, entry: u32) -> bool {
        let (folder, size) = {
            let drive = self.drive.read();
            let folder = drive.folder_of(entry);
            (folder, drive.size(folder))
        };
        if folder == self.root() || size == 0 {
            return false;
        }
        self.zoom.push(folder);
        self.forget_selection();
        true
    }

    /// Up one level; false at the drive.
    pub fn zoom_out(&mut self) -> bool {
        if self.zoom.len() <= 1 {
            return false;
        }
        self.zoom.pop();
        self.selected.clear();
        self.anchor = None;
        true
    }

    /// Back to `folder`, one of the folders above the zoom root (the breadcrumb): the zoom levels under it go, and it
    /// becomes the root when no level was it; false when it already is.
    pub fn zoom_back_to(&mut self, folder: u32) -> bool {
        if folder == self.root() {
            return false;
        }
        let above = self.drive.trail(folder);
        while self.zoom.len() > 1 && self.zoom.last().is_some_and(|top| !above.contains(top)) {
            self.zoom.pop();
        }
        if self.root() != folder {
            self.zoom.push(folder);
        }
        self.forget_selection();
        true
    }

    /// The folders from the drive down to the zoom root: the map header's breadcrumb.
    pub fn trail(&self) -> Vec<u32> {
        self.drive.trail(self.root())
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
    use std::sync::{Arc, RwLock};

    use diskdome_core::{DAY, Tree};
    use diskdome_treemap::{
        AGES, Colouring, Direction, Fill, MapRect, MapStyle, NamesMode, Shape, Theme, age_bucket,
    };

    use super::{Colours, LegendMetrics, MapOptions, MapView, TreeDrive};
    use crate::file_types::Highlight;
    use crate::file_types::tests::Stub;
    use crate::test_tree::{add, empty};

    /// The moment the ages are counted from in these tests.
    const NOW: u32 = 1_800_000_000;
    /// A map wider than tall, the Rings' bands 200 px each.
    const SIZE: (u32, u32) = (800, 400);
    /// `Size.row`, `Size.swatch`, `Spacing.label-gap`, `Size.panel-pad`, `Size.column-min` at normal density.
    const LEGEND: LegendMetrics = LegendMetrics {
        row: 22.0,
        swatch: 10.0,
        gap: 6.0,
        pad: 8.0,
        least: 72.0,
    };

    /// The root holds `docs` (6 000 bytes in two files: one modified yesterday, one ten years ago) and `big.iso` (7 000
    /// bytes), a year and a half old.
    fn drive() -> (MapView, [u32; 4]) {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let docs = add(&mut tree, "docs", root, 0, true);
        let new = add(&mut tree, "new.txt", docs, 4_000, false);
        let old = add(&mut tree, "old.txt", docs, 2_000, false);
        let iso = add(&mut tree, "big.iso", root, 7_000, false);
        tree.mtime[new as usize] = NOW - DAY;
        tree.mtime[old as usize] = NOW - 3_650 * DAY;
        tree.mtime[iso as usize] = NOW - 550 * DAY;
        tree.finish(root);
        (map_of(tree), [docs, new, old, iso])
    }

    /// The map of a finished `tree`, its ages counted from `NOW`, `SIZE` large.
    fn map_of(tree: Tree) -> MapView {
        let stats = diskdome_core::stats(&tree);
        let mut map = MapView::new(TreeDrive::at(Arc::new(RwLock::new(tree)), &stats, NOW));
        map.size = SIZE;
        map
    }

    fn colours() -> Colours {
        Colours::new(
            Theme {
                bg: 0x0f1113,
                ink: 0xe8eaec,
                surface: 0x161719,
                line: 0x282a2d,
            },
            0.3,
            &Stub,
        )
    }

    fn with(map: &mut MapView, change: impl FnOnce(&mut MapOptions)) {
        let mut options = map.options();
        change(&mut options);
        map.set_options(options);
        map.draw(&colours());
    }

    /// § 4.5 «Colours: Age»: the files are counted in the six buckets from the drive's own moment, newest first.
    #[test]
    fn the_drive_counts_its_files_by_age() {
        let (map, _) = drive();
        let ages = map.drive.ages();
        let files: Vec<u64> = ages.iter().map(|totals| totals.files).collect();
        assert_eq!(files, [1, 0, 0, 0, 1, 1], "7 days, 3 years, older");
        assert_eq!(ages[0].size, 4_000);
        assert!(map.drive.dated());
        assert_eq!(age_bucket(NOW - 550 * DAY, map.drive.now()), 4);
    }

    /// The age colours paint every file by its own date: the map's source gives each entry its `mtime`.
    #[test]
    fn the_map_reads_each_files_last_modified_date() {
        use diskdome_treemap::MapSource;
        let (map, [_, new, _, iso]) = drive();
        let drive = map.drive.read();
        assert_eq!(drive.mtime(new), NOW - DAY);
        assert_eq!(drive.mtime(iso), NOW - 550 * DAY);
    }

    /// § 6.17: a folder being read again is veiled over the box it fills: the bounds of what is drawn of it (its frame
    /// in the Folders style) and of its two files, never «big.iso»; the Rings have no box.
    #[test]
    fn a_folders_box_is_the_bounds_of_what_is_drawn_of_it() {
        let (mut map, [docs, new, old, iso]) = drive();
        map.draw(&colours());
        let of = |entries: &[u32]| -> Vec<diskdome_treemap::Rect> {
            map.layout
                .rects()
                .iter()
                .filter(|r| entries.contains(&r.entry))
                .map(|r| r.rect)
                .collect()
        };
        let parts = of(&[docs, new, old]);
        assert!(parts.len() >= 2, "both files are drawn: {parts:?}");
        let expected = super::rect(diskdome_treemap::Rect::new(
            parts.iter().map(|r| r.x0).min().unwrap_or(0),
            parts.iter().map(|r| r.y0).min().unwrap_or(0),
            parts.iter().map(|r| r.x1).max().unwrap_or(0),
            parts.iter().map(|r| r.y1).max().unwrap_or(0),
        ));
        assert_eq!(map.box_of(docs), expected);
        let iso = of(&[iso])[0];
        assert!(
            expected.x >= iso.x1
                || expected.x + expected.width <= iso.x0
                || expected.y >= iso.y1
                || expected.y + expected.height <= iso.y0,
            "big.iso lies outside the box"
        );
        with(&mut map, |options| options.shape = Shape::Rings);
        assert_eq!(map.box_of(docs), super::EMPTY_RECT);
    }

    /// The options menu's «Shape» (§ 4.4): another shape draws the same zoom root, and Rectangles come back there.
    #[test]
    fn a_shape_change_keeps_the_zoom_root() {
        let (mut map, [docs, ..]) = drive();
        map.draw(&colours());
        assert!(map.zoom_to(docs));
        for shape in [Shape::Rings, Shape::Layers, Shape::Rectangles] {
            with(&mut map, |options| options.shape = shape);
            assert_eq!(map.root(), docs, "{shape:?}");
        }
        assert_eq!(map.trail().last(), Some(&docs));
    }

    /// The Layers are hit, outlined and selected as rectangles; the Rings draw their outlines into the buffer, so they
    /// hand Slint none and paint again when the selection changes.
    #[test]
    fn layers_hand_their_outlines_and_rings_draw_theirs() {
        let (mut map, [_, _, _, iso]) = drive();
        with(&mut map, |options| options.shape = Shape::Layers);
        // Under the 22 px root bar, the first row: big.iso, the largest, starts it.
        let hit = map.hit(1, 50).map(|hit| (hit.entry, hit.rect.width() > 0));
        assert_eq!(hit, Some((iso, true)));
        map.selected = vec![iso];
        assert_eq!(map.selected_rects().len(), 1);
        with(&mut map, |options| options.shape = Shape::Rings);
        assert!(map.selected_rects().is_empty());
        assert!(!map.outlines_stale(), "just painted with the selection");
        map.selected = Vec::new();
        assert!(map.outlines_stale(), "the selection changed");
    }

    /// The Layers of `drive()`, drawn: the zoom root's bar on top (0 to 22 px), then big.iso and docs.
    fn layers() -> (MapView, [u32; 4]) {
        let (mut map, entries) = drive();
        with(&mut map, |options| options.shape = Shape::Layers);
        (map, entries)
    }

    /// The zoom root's bar is the Layers' header, not an item (rule 3: selected, it would hand the whole drive to the
    /// file actions): a click on it, a plain one or with Shift, selects nothing.
    #[test]
    fn a_click_on_the_layers_root_bar_selects_nothing() {
        let (mut map, [_, _, _, iso]) = layers();
        assert!(map.hit(1, 5).is_none(), "nothing under the pointer");
        map.click(1, 5, false, false);
        assert!(map.selected.is_empty(), "a click");
        map.click(1, 50, false, false);
        map.click(1, 5, false, true);
        assert_eq!(map.selected, [iso], "a Shift+click keeps big.iso alone");
    }

    /// The arrows walk the Layers' items and never reach the zoom root's bar: ↑ from the first level goes nowhere.
    #[test]
    fn an_arrow_never_reaches_the_layers_root_bar() {
        let (mut map, [_, _, _, iso]) = layers();
        assert!(map.step(Direction::Right, false, false));
        assert_eq!(map.selected, [iso], "the first item drawn: big.iso");
        assert!(!map.step(Direction::Up, false, false), "nothing above");
        assert_eq!(map.selected, [iso]);
    }

    /// A Shift range in the Layers runs over their items only, never the zoom root's bar.
    #[test]
    fn a_shift_range_never_holds_the_layers_root_bar() {
        let (map, [docs, ..]) = layers();
        assert_eq!(
            map.range(map.root(), docs),
            [docs],
            "the bar is in no range"
        );
    }

    /// § 4.4 «Folders» (the default style): a framed folder's 18 px header carries its name and size, on one line inside
    /// the name-and-size tier's 4 px padding at its sides; «Names: None» names nothing, headers included.
    #[test]
    fn a_folders_header_is_named_with_its_size() {
        let (mut map, [docs, ..]) = drive();
        map.draw(&colours());
        assert_eq!(map.options().style, MapStyle::Folders, "the default");
        let header = map
            .layout
            .headers()
            .iter()
            .find(|header| header.entry == docs)
            .map(|header| header.rect)
            .expect("docs is framed");
        let named: Vec<_> = map
            .labels(1.0)
            .into_iter()
            .filter(|label| label.tier == crate::generated::TreemapLabelTier::Header)
            .map(|label| (label.text.to_string(), label.detail.to_string(), label.rect))
            .collect();
        assert_eq!(
            named,
            [(
                "docs".to_owned(),
                super::size_text(6_000.0),
                super::rect(diskdome_treemap::Rect::new(
                    header.x0 + 4,
                    header.y0,
                    header.x1 - 4,
                    header.y0 + 18
                ))
            )]
        );
        // A highlight dims every frame (only files are highlighted): the header's name fades with it.
        map.highlight = Some(Highlight::Category(diskdome_core::FileCategory::Archive));
        assert!(
            map.labels(1.0)
                .iter()
                .filter(|label| label.tier == crate::generated::TreemapLabelTier::Header)
                .all(|label| label.faded),
            "the header fades with its frame"
        );
        map.highlight = None;
        with(&mut map, |options| options.names = NamesMode::None);
        assert!(map.labels(1.0).is_empty(), "no name at all");
    }

    /// The owner's rule «no empty space»: in a wide map the Rings' bands list the zoom root's arcs, largest first, a
    /// row each with a swatch in the arc's colour, and a row is hit as its arc.
    #[test]
    fn the_rings_legend_fills_the_bands_of_a_wide_map() {
        let (mut map, [docs, _, _, iso]) = drive();
        with(&mut map, |options| {
            options.shape = Shape::Rings;
            options.legend = LEGEND;
        });
        let legend: Vec<String> = map
            .labels(1.0)
            .iter()
            .filter(|label| label.tier == crate::generated::TreemapLabelTier::Header)
            .map(|label| label.text.to_string())
            .collect();
        assert_eq!(legend, ["big.iso", "docs"], "largest first");
        // The first row: 8 px from the band's top-left corner, 22 px tall, its swatch 6 px down.
        assert_eq!(map.hit(100, 8 + 11).map(|hit| hit.entry), Some(iso));
        assert_eq!(map.hit(100, 8 + 22 + 11).map(|hit| hit.entry), Some(docs));
        // The first swatch, 10 px square, 8 px in and 6 px down its 22 px row.
        let colours = colours();
        let fill = Fill::new(Colouring::Category, &colours.palette, &colours.ramp);
        let swatch = map.pixels[(8 + 6 + 5) * SIZE.0 as usize + 8 + 5];
        assert_eq!(swatch, map.rings.colour(0, fill), "big.iso's arc colour");
        with(&mut map, |options| {
            options.legend = LegendMetrics::default()
        });
        assert!(map.hit(100, 19).is_none(), "no legend, nothing in the band");
    }

    /// § 4.4 «Free space»: drawn beside the data at the drive's root, never selected nor zoomed into, and not at all
    /// once zoomed into a folder.
    #[test]
    fn free_space_shows_at_the_drives_root_and_cannot_be_selected() {
        let (mut map, [docs, ..]) = drive();
        with(&mut map, |options| options.free_space = 12_000);
        let free = map.free_rect().expect("drawn at the root");
        let (x, y) = (free.x0 + 1, free.y0 + 1);
        assert!(map.hit(x, y).is_some(), "hovered");
        map.click(x, y, false, false);
        assert!(map.selected.is_empty(), "not selected");
        assert!(map.context_menu(x, y).is_none());
        assert!(map.zoom_to(docs));
        map.draw(&colours());
        assert!(map.free_rect().is_none(), "zoomed in: no free space");
    }

    /// A highlight of an age (the «File ages» panel, § 4.5) keeps the files of that bucket and dims the others.
    #[test]
    fn an_age_highlight_keeps_that_buckets_files() {
        let (mut map, [_, new, _, iso]) = drive();
        map.draw(&colours());
        map.highlight = Some(crate::file_types::Highlight::Age(0));
        let kept = map.kept().expect("a highlight");
        let keeps = |entry: u32| {
            map.layout
                .rects()
                .iter()
                .position(|r| r.entry == entry)
                .and_then(|at| kept.get(at).copied())
        };
        assert_eq!(keeps(new), Some(true), "modified yesterday");
        assert_eq!(keeps(iso), Some(false), "a year and a half old");
    }

    /// A file with no date has no age («File ages» leaves it out): no age's highlight keeps it, not even the oldest's.
    #[test]
    fn no_age_covers_an_undated_file() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let old = add(&mut tree, "old.txt", root, 4_000, false);
        let undated = add(&mut tree, "undated.txt", root, 2_000, false);
        tree.mtime[old as usize] = NOW - 3_650 * DAY;
        tree.finish(root);
        let mut map = map_of(tree);
        map.draw(&colours());
        let oldest = Highlight::Age(AGES - 1);
        let rect = |map: &MapView, entry: u32| -> MapRect {
            *map.layout
                .rects()
                .iter()
                .find(|r| r.entry == entry)
                .expect("drawn")
        };
        assert!(map.covered_by(oldest, &rect(&map, old)), "ten years old");
        assert!(!map.covered_by(oldest, &rect(&map, undated)), "no date");
        map.highlight = Some(oldest);
        let kept = map.kept().expect("a highlight");
        let at = map
            .layout
            .rects()
            .iter()
            .position(|r| r.entry == undated)
            .expect("drawn");
        assert_eq!(kept.get(at), Some(&false), "dimmed with the rest");
    }

    /// The arrows in the Rings: → along the ring, ↓ outward into the folder, ↑ back to it.
    #[test]
    fn arrows_walk_the_rings() {
        let (mut map, [docs, new, ..]) = drive();
        with(&mut map, |options| options.shape = Shape::Rings);
        assert!(map.step(Direction::Right, false, false));
        let first = map.cursor;
        assert!(map.step(Direction::Right, false, false));
        assert_ne!(map.cursor, first, "the next arc on the ring");
        map.cursor = Some(docs);
        assert!(map.step(Direction::Down, false, false));
        assert_eq!(map.cursor, Some(new), "docs' largest file");
        assert!(map.step(Direction::Up, false, false));
        assert_eq!(map.cursor, Some(docs));
    }
}
