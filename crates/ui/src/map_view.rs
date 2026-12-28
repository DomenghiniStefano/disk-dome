//! The map of a scan (`crates/dome-ui/ui/components/treemap/treemap.slint`, `docs/screens.md` § 4.4, § 6.1): a `Tree`
//! laid out and drawn by `diskdome-treemap` in the default style (Vignette), and what the component leaves to the app:
//! the hit-test on the layout, the selection, the keyboard cursor, the zoom and the placement of the names. Explore
//! draws a real scan with it (`src/explore.rs`), the Kit its fake drive (`src/kit_treemap.rs`). No Slint window in it,
//! so the tests reach it.

use std::sync::{Arc, RwLockReadGuard};

use diskdome_core::stats::{Extension, Stats};
use diskdome_core::{FileCategory, FilteredTotals, SharedTree, Tree, category_of};
use diskdome_treemap::{
    CATEGORIES, CoreSource, Dim, Direction, Label, LabelMetrics, Layout, MapRect, MapSource,
    MapStyle, NamePlacer, NamesMode, Palette, RectKind, Renderer, Theme, Tier, neighbour,
};
use slint::{Color, Rgba8Pixel, SharedPixelBuffer, SharedString};

use crate::explore_tree::{in_tree, read};
use crate::file_types::{Highlight, Look, shade_slot, shaded_extensions, ui_category};
use crate::generated::{
    FileCategory as UiCategory, TreemapDirection, TreemapLabel, TreemapLabelTier, TreemapRect,
};
use crate::table_cells::size_text;

/// The map's style: the default (§ 4.4).
pub const STYLE: MapStyle = MapStyle::Vignette;
/// How many names the map asks for until the user chooses: the default (§ 4.4 «Names»).
pub const NAMES: NamesMode = NamesMode::Many;
pub const EMPTY_RECT: TreemapRect = TreemapRect {
    x: 0,
    y: 0,
    width: 0,
    height: 0,
};

/// The colours the buffer is drawn with, `0xRRGGBB`.
pub struct Colours {
    pub theme: Theme,
    pub palette: Palette,
    /// What a rectangle the highlight dims keeps of its colour over `bg` (`Opacity.dimmed`).
    pub dimmed: f32,
}

pub fn rgb(colour: Color) -> u32 {
    u32::from(colour.red()) << 16 | u32::from(colour.green()) << 8 | u32::from(colour.blue())
}

impl Colours {
    /// `theme` and its `dimmed` opacity, and every shade of every category as `look` gives it: the side panel's own
    /// look, so a swatch and its rectangles are one colour (§ 2.1 «the exact shade»).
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
            dimmed,
        }
    }
}

pub fn rect(rect: diskdome_treemap::Rect) -> TreemapRect {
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

/// A scanned tree as the map reads it: sizes, children and names in place, and a byte per entry for its colour's
/// category and another for its shade. Those two are copied once out of a `CoreSource`, which borrows the tree and so
/// cannot be kept beside the `SharedTree` (an owning source in `diskdome-treemap` would save the copy); an entry added
/// since (an edit of the model) takes its colour from its name.
pub struct TreeDrive {
    tree: SharedTree,
    /// The three largest extensions of each category with their shades: the colour of an entry added since.
    shaded: Vec<(Extension, FileCategory, u8)>,
    category: Vec<u8>,
    shade: Vec<u8>,
}

impl TreeDrive {
    /// `tree`'s colours: every file in its category, the three largest extensions of each category (`stats`, the side
    /// panel's totals) in their shades (§ 2.1 «the exact shade»).
    pub fn new(tree: SharedTree, stats: &Stats) -> Self {
        let shaded: Vec<(Extension, FileCategory, u8)> = shaded_extensions(stats)
            .into_iter()
            .filter_map(|(row, shade)| {
                let slot = u8::try_from(shade_slot(shade))
                    .ok()
                    .filter(|&slot| slot != 0)?;
                Some((row.extension, row.category, slot))
            })
            .collect();
        let (category, shade) = {
            let tree = read(&tree);
            let source =
                CoreSource::new(&tree, |tree, entry| file_colour(&shaded, tree.name(entry)));
            let entries = 0..u32::try_from(tree.len()).unwrap_or(u32::MAX);
            (
                entries
                    .clone()
                    .map(|entry| source.category(entry))
                    .collect(),
                entries.map(|entry| source.shade(entry)).collect(),
            )
        };
        Self {
            tree,
            shaded,
            category,
            shade,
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

/// Whether the file named `name`, drawn as `r`, is one of `highlight`'s: by its extension and the category its colour
/// says.
fn covers(highlight: Highlight, name: &str, r: &MapRect) -> bool {
    FileCategory::ALL
        .get(usize::from(r.category))
        .is_some_and(|&category| highlight.covers(&Extension::of(name), category))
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
}

/// The map's state: what is laid out, selected and under the pointer.
pub struct MapView {
    pub drive: TreeDrive,
    pub layout: Layout,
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
    /// The «Names» choice (§ 4.4).
    names: NamesMode,
    /// The choice and the scale the placer's names were placed for; none once the layout changes.
    placed: Option<(NamesMode, f32)>,
}

impl MapView {
    pub fn new(drive: TreeDrive) -> Self {
        let root = drive.root();
        Self {
            drive,
            layout: Layout::new(),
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
            names: NAMES,
            placed: None,
        }
    }

    pub fn names(&self) -> NamesMode {
        self.names
    }

    /// Takes the «Names» choice; false when it is the current one, so nothing is placed again.
    pub fn set_names(&mut self, names: NamesMode) -> bool {
        let changed = names != self.names;
        self.names = names;
        changed
    }

    pub fn root(&self) -> u32 {
        self.zoom
            .last()
            .copied()
            .unwrap_or_else(|| self.drive.root())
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

    /// Lays the zoom root out over the current size and draws it.
    pub fn draw(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let ((width, height), root) = (self.size, self.root());
        self.layout.compute(
            &self.drive.read(),
            root,
            width,
            height,
            &STYLE.layout_options(),
        );
        self.hover = None;
        self.placed = None;
        self.paint(colours)
    }

    /// Draws the layout, every rectangle the side panel's highlight leaves out blended toward `bg` (§ 4.4): the only
    /// place the buffer is made. One redraw however many files the highlight keeps (card 219).
    pub fn paint(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let (width, height) = self.size;
        let kept = self.kept();
        let dim = kept.as_deref().map(|keep| Dim {
            keep,
            opacity: colours.dimmed,
        });
        self.pixels.clear();
        self.pixels.resize(width as usize * height as usize, 0);
        self.renderer.render(
            &self.layout,
            STYLE,
            &colours.theme,
            &colours.palette,
            dim.as_ref(),
            &mut self.pixels,
        );
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width, height);
        for (bytes, pixel) in buffer
            .make_mut_bytes()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&self.pixels)
        {
            *bytes = pixel.to_le_bytes();
        }
        buffer
    }

    /// The names the layout has room for, at the screen's `scale` (the window's scale factor: the layout is in
    /// physical pixels, the names' sizes in logical ones, § 4.4), faded on the rectangles the highlight dims. Placed
    /// again only when the layout (a resize, a zoom), the «Names» choice or the scale changed; a highlight reuses them.
    pub fn labels(&mut self, scale: f32) -> Vec<TreemapLabel> {
        let kept = self.kept();
        let drive = self.drive.read();
        if self.placed != Some((self.names, scale)) {
            self.placer.place(
                &self.layout,
                &drive,
                self.names,
                &LabelMetrics::at_scale(scale),
            );
            self.placed = Some((self.names, scale));
        }
        self.placer
            .labels()
            .iter()
            .map(|label| {
                let faded = kept
                    .as_ref()
                    .is_some_and(|keep| !keep.get(label.item as usize).copied().unwrap_or(false));
                self.treemap_label(&drive, label, faded)
            })
            .collect()
    }

    fn treemap_label(&self, drive: &DriveRead<'_>, label: &Label, faded: bool) -> TreemapLabel {
        let item = self.layout.rects().get(label.item as usize);
        let category = item.map_or(0, |item| item.category);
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
            category: FileCategory::ALL
                .get(usize::from(category))
                .map_or(UiCategory::Other, |&category| ui_category(category)),
            rect: rect(label.rect),
            // A folder drawn as one piece is named with the folder icon (§ 4.4 «Names»).
            folder: item.is_some_and(|item| item.kind == RectKind::Piece),
            faded,
        }
    }

    /// The rectangle drawn last (on top) that covers the pixel; a folder's frame is only a backdrop.
    pub fn hit(&self, x: i32, y: i32) -> Option<MapRect> {
        self.layout
            .rects()
            .iter()
            .rev()
            .find(|r| {
                r.kind != RectKind::Frame
                    && (r.rect.x0..r.rect.x1).contains(&x)
                    && (r.rect.y0..r.rect.y1).contains(&y)
            })
            .copied()
    }

    /// Every drawn piece of the selected items. The selection is sorted once, so a large one (Ctrl+A in the table)
    /// costs a search per rectangle, not a scan.
    pub fn selected_rects(&self) -> Vec<TreemapRect> {
        let mut selected = self.selected.clone();
        selected.sort_unstable();
        self.layout
            .rects()
            .iter()
            .filter(|r| r.kind != RectKind::Frame && selected.binary_search(&r.entry).is_ok())
            .map(|r| rect(r.rect))
            .collect()
    }

    /// Per rectangle of the layout, in its order, whether it keeps its colour: under the side panel's highlight the files
    /// of its extension or category (§ 4.4: choosing one there dims the rest), under the filters what passes them
    /// (§ 6.6), under both what both keep; none when nothing is highlighted or filtered.
    pub fn kept(&self) -> Option<Vec<bool>> {
        if self.highlight.is_none() && self.dim.is_none() {
            return None;
        }
        let drive = self.drive.read();
        Some(
            self.layout
                .rects()
                .iter()
                .map(|r| {
                    let highlighted = self.highlight.is_none_or(|highlight| {
                        r.kind == RectKind::File && covers(highlight, drive.name(r.entry), r)
                    });
                    highlighted && self.dim.as_ref().is_none_or(|dim| dim.passes(r.entry))
                })
                .collect(),
        )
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

    /// Whether the file drawn as `r` is one of `highlight`'s: by its extension and the category its colour says.
    pub fn covered_by(&self, highlight: Highlight, r: &MapRect) -> bool {
        covers(highlight, self.drive.read().name(r.entry), r)
    }

    /// § 6.1 on a press: a click selects the item under it, Ctrl+click adds or removes it, a click on nothing clears.
    /// Where § 6.1 is silent, Windows Explorer's rules: Shift+click selects from the anchor to the item in the map's
    /// order, Ctrl+Shift+click adds that range, and a plain press on an item selected with others keeps them all until
    /// the release (`release`), so a drag would take them all.
    pub fn click(&mut self, x: i32, y: i32, control: bool, shift: bool) {
        self.pressed = None;
        let Some(entry) = self.hit(x, y).map(|hit| hit.entry) else {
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

    /// An arrow (`docs/slint.md` › Accessibility and languages): selects the rectangle next to the cursor that way,
    /// the first drawn when there is no cursor; with Shift, from the anchor to it, as a Shift+click; with Ctrl alone,
    /// moves only the cursor (§ 6.1, the table's rule: the cursor is not the selection). False at the map's edge.
    pub fn step(&mut self, direction: Direction, control: bool, shift: bool) -> bool {
        let rects = self.layout.rects();
        let from = self.cursor.and_then(|entry| {
            rects
                .iter()
                .position(|r| r.entry == entry && r.kind != RectKind::Frame)
        });
        let to = match from {
            Some(from) => neighbour(rects, from, direction),
            None => rects.iter().position(|r| r.kind != RectKind::Frame),
        };
        let Some(entry) = to.and_then(|to| rects.get(to)).map(|r| r.entry) else {
            return false;
        };
        self.cursor = Some(entry);
        if !control || shift {
            self.select(entry, control, shift);
        }
        true
    }

    /// The cursor's first drawn piece, for its ring; none when it is not drawn (no cursor, or left in another zoom).
    pub fn cursor_rect(&self) -> Option<TreemapRect> {
        let entry = self.cursor?;
        self.layout
            .rects()
            .iter()
            .find(|r| r.entry == entry && r.kind != RectKind::Frame)
            .map(|r| rect(r.rect))
    }

    /// The release of a press: a click on an item selected with others keeps only it; a drag leaves them all.
    pub fn release(&mut self, dragged: bool) {
        if let (Some(entry), false) = (self.pressed.take(), dragged) {
            self.selected = vec![entry];
        }
    }

    /// The items from `from` to `to`, both in, in the order the layout draws them (largest first in each folder); only
    /// `to` when `from` is not drawn (an anchor left in another zoom).
    pub fn range(&self, from: u32, to: u32) -> Vec<u32> {
        let drawn: Vec<u32> = self
            .layout
            .rects()
            .iter()
            .filter(|r| r.kind != RectKind::Frame)
            .map(|r| r.entry)
            .collect();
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
        let hit = self.hit(x, y)?;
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
