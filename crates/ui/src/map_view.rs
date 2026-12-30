//! The map of a scan (`crates/dome-ui/ui/components/treemap/treemap.slint`, `docs/screens.md` § 4.4, § 4.5, § 6.1): a
//! `Tree` laid out and drawn by `diskdome-treemap` in the shape, the colours, the style and with the free space the
//! window's options say (§ 4.4 options menu), and what the component leaves to the app: the hit-test on the layout, the
//! selection, the keyboard cursor, the zoom, the placement of the names and, for the Rings, the legend in the bands a
//! wide map leaves at their sides. Explore draws a real scan with it (`src/explore.rs`, its options from
//! `src/explore_map.rs`), the Kit its fake drive (`src/kit_treemap.rs`). No Slint window in it, so the tests reach it.

mod drive;
mod paint;
mod select;

use std::sync::Arc;

use diskdome_core::{FileCategory, FilteredTotals};
use diskdome_treemap::{
    AGES, AgeRamp, CATEGORIES, Colouring, Direction, LayersLayout, Layout, MapRect, MapSource,
    MapStyle, NamePlacer, NamesMode, Palette, Rect, RectKind, Renderer, RingsLayout, Shape, Theme,
};
use slint::{Color, Rgba8Pixel, SharedPixelBuffer};

pub use self::drive::{DriveRead, TreeDrive};
pub use self::select::SelectMode;
use crate::explore_selection::covered;
use crate::explore_tree::in_tree;
use crate::file_types::{Highlight, Look};
use crate::generated::{DataShade, TreemapDirection, TreemapRect};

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
        let drawn: Vec<Rect> = match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .filter(|r| r.kind != RectKind::Free && covered(tree, r.entry, &[folder]))
                .map(|r| r.rect)
                .collect(),
            Shape::Rings => Vec::new(),
            Shape::Layers => self.layers.outline(folder).into_iter().collect(),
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

    /// Zooms to the folder of `entry`; false when that is where the map already is.
    pub fn zoom_to(&mut self, entry: u32) -> bool {
        let (folder, size) = {
            let drive = self.drive.read();
            let folder = drive.tree().folder_of(entry);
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use diskdome_core::{DAY, Tree};
    use diskdome_treemap::{
        AGES, Colouring, Direction, Fill, MapRect, MapStyle, NamesMode, Shape, Theme, age_bucket,
    };

    use super::{Colours, LegendMetrics, MapOptions, MapView, SelectMode, TreeDrive};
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
        map.click(1, 5, SelectMode::Replace);
        assert!(map.selected.is_empty(), "a click");
        map.click(1, 50, SelectMode::Replace);
        map.click(1, 5, SelectMode::Extend);
        assert_eq!(map.selected, [iso], "a Shift+click keeps big.iso alone");
    }

    /// The arrows walk the Layers' items and never reach the zoom root's bar: ↑ from the first level goes nowhere.
    #[test]
    fn an_arrow_never_reaches_the_layers_root_bar() {
        let (mut map, [_, _, _, iso]) = layers();
        assert!(map.step(Direction::Right, SelectMode::Replace));
        assert_eq!(map.selected, [iso], "the first item drawn: big.iso");
        assert!(
            !map.step(Direction::Up, SelectMode::Replace),
            "nothing above"
        );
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
                crate::table_cells::size_text(6_000.0),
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
        map.click(x, y, SelectMode::Replace);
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
        assert!(map.step(Direction::Right, SelectMode::Replace));
        let first = map.cursor;
        assert!(map.step(Direction::Right, SelectMode::Replace));
        assert_ne!(map.cursor, first, "the next arc on the ring");
        map.cursor = Some(docs);
        assert!(map.step(Direction::Down, SelectMode::Replace));
        assert_eq!(map.cursor, Some(new), "docs' largest file");
        assert!(map.step(Direction::Up, SelectMode::Replace));
        assert_eq!(map.cursor, Some(docs));
    }
}
