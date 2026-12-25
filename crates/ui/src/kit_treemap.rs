//! The Kit's Treemap (`crates/dome-ui/ui/components/treemap/treemap.slint`, `docs/slint.md` › The Kit): a fake drive
//! laid out and drawn by `diskdome-treemap` in the default style (Vignette) and shown by the component. What the
//! component leaves to the app is here: the hit-test on the layout, the selection, the zoom and the placement of the
//! names.

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_core::stats::Extension;
use diskdome_core::{Entry, FileCategory, Tree, flag};
use diskdome_treemap::{
    CATEGORIES, Direction, Label, LabelMetrics, Layout, MapRect, MapSource, MapStyle, NamePlacer,
    NamesMode, Palette, RectKind, Renderer, SimpleTree, Theme, Tier, neighbour,
};
use slint::{
    Color, ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
    Weak,
};

use crate::file_types::{Highlight, ui_category};
use crate::generated::{
    FileCategory as UiCategory, FileTypesFilter, KitTreemapData, KitWindow, TreemapDirection,
    TreemapLabel, TreemapLabelTier, TreemapRect,
};
use crate::table_cells::size_text;

/// The map's style: the default (§ 4.4).
const STYLE: MapStyle = MapStyle::Vignette;
/// How many names the Kit asks for: the default (§ 4.4 «Names»).
const NAMES: NamesMode = NamesMode::Many;

const TOP_FOLDERS: [&str; 8] = [
    "Users",
    "Windows",
    "Program Files",
    "Games",
    "Videos",
    "Projects",
    "Downloads",
    "Backups",
];
/// A file's extension by category, in the order of `FileCategory`; the core's own table must agree (a test checks it),
/// so the map's colours and the side panel's totals say the same. System files have no extension of their own: they
/// are named by `SYSTEM_NAMES`.
const EXTENSIONS: [&str; CATEGORIES] = [
    "mp4", "png", "mp3", "pdf", "pak", "exe", "db", "rs", "o", "zip", "sys", "ttf",
];
/// The names that make a file System, whatever the extension (`docs/slint.md` › Colour).
const SYSTEM_NAMES: [&str; 3] = ["pagefile.sys", "hiberfil.sys", "swapfile.sys"];
/// The size of a cluster of the fake drive, for the core tree's size on disk.
const CLUSTER: u32 = 4096;
const SUBFOLDERS: usize = 6;
const FILES_PER_FOLDER: usize = 14;
/// A file is `1..=SIZE_SPREAD` shifted left by up to `MAX_SHIFT` bits: sizes from bytes to gigabytes, a few huge.
const SIZE_SPREAD: u64 = 1000;
const MAX_SHIFT: u64 = 24;
/// Each top folder favours a few categories, so the map has colour areas as a real drive has.
const FAVOURED: u64 = 4;
const SEED: u64 = 0x5eed;
const EMPTY_RECT: TreemapRect = TreemapRect {
    x: 0,
    y: 0,
    width: 0,
    height: 0,
};

/// A small deterministic generator, so the fake drive is the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

/// The fake drive: the tree the map is drawn from, and the same entries as the scanned tree the side panel totals
/// (`diskdome_core::stats`), which also holds the names and the parents. Both number their entries alike.
struct FakeDrive {
    tree: SimpleTree,
    core: Tree,
}

impl FakeDrive {
    fn new() -> Self {
        let mut drive = Self {
            tree: SimpleTree::new(),
            core: Tree {
                cluster_size: CLUSTER,
                ..Tree::default()
            },
        };
        drive.push_core("C:\\", SimpleTree::ROOT, 0, true);
        let mut rng = Rng(SEED);
        for (top, name) in (0u64..).zip(TOP_FOLDERS) {
            let folder = drive.add_dir(SimpleTree::ROOT, name.to_owned());
            for sub in 0..SUBFOLDERS {
                let parent = drive.add_dir(folder, format!("{name} {sub}"));
                for file in 0..FILES_PER_FOLDER {
                    let category =
                        ((top * FAVOURED + rng.next() % FAVOURED) % CATEGORIES as u64) as u8;
                    let size = (1 + rng.next() % SIZE_SPREAD) << (rng.next() % MAX_SHIFT);
                    drive.add_file(parent, file_name(file, category), size, category);
                }
            }
        }
        drive.tree.finish();
        drive.core.finish(SimpleTree::ROOT);
        drive
    }

    fn push_core(&mut self, name: &str, parent: u32, size: u64, dir: bool) {
        let name_off = self.core.names.push(name.as_bytes());
        self.core.push(Entry {
            name_off,
            name_len: u16::try_from(name.len()).unwrap_or(u16::MAX),
            parent,
            size,
            alloc: u32::try_from(size.div_ceil(u64::from(CLUSTER))).unwrap_or(u32::MAX),
            flags: flag::PRESENT | if dir { flag::DIR } else { 0 },
            ..Entry::default()
        });
    }

    fn add_dir(&mut self, parent: u32, name: String) -> u32 {
        self.push_core(&name, parent, 0, true);
        self.tree.add_dir(parent, chars(&name))
    }

    fn add_file(&mut self, parent: u32, name: String, size: u64, category: u8) {
        self.push_core(&name, parent, size, false);
        self.tree.add_file(parent, size, category, chars(&name));
    }

    fn name(&self, entry: u32) -> &str {
        if (entry as usize) < self.core.len() {
            self.core.name(entry)
        } else {
            ""
        }
    }

    /// The folder a zoom on `entry` goes to: itself for a folder, its folder for a file.
    fn folder_of(&self, entry: u32) -> u32 {
        if self.tree.is_dir(entry) {
            entry
        } else {
            self.core
                .parent
                .get(entry as usize)
                .copied()
                .unwrap_or(SimpleTree::ROOT)
        }
    }
}

/// The name of file number `file` of a folder, in `category`: its extension, or for System one of Windows' own files.
fn file_name(file: usize, category: u8) -> String {
    if usize::from(category) == FileCategory::System as usize {
        SYSTEM_NAMES[file % SYSTEM_NAMES.len()].to_owned()
    } else {
        format!("file {file}.{}", EXTENSIONS[usize::from(category)])
    }
}

fn chars(name: &str) -> u16 {
    u16::try_from(name.chars().count()).unwrap_or(u16::MAX)
}

/// The colours the buffer is drawn with, `0xRRGGBB`.
struct Colours {
    theme: Theme,
    palette: Palette,
}

fn rgb(colour: Color) -> u32 {
    u32::from(colour.red()) << 16 | u32::from(colour.green()) << 8 | u32::from(colour.blue())
}

impl Colours {
    /// What the section says its theme and its categories look like now.
    fn read(data: &KitTreemapData<'_>) -> Self {
        let mut palette = Palette([0; CATEGORIES]);
        for (slot, colour) in palette.0.iter_mut().zip(data.get_palette().iter()) {
            *slot = rgb(colour);
        }
        Self {
            theme: Theme {
                bg: rgb(data.get_bg()),
                ink: rgb(data.get_ink()),
                surface: rgb(data.get_surface()),
                line: rgb(data.get_line()),
            },
            palette,
        }
    }
}

fn rect(rect: diskdome_treemap::Rect) -> TreemapRect {
    TreemapRect {
        x: rect.x0,
        y: rect.y0,
        width: rect.width(),
        height: rect.height(),
    }
}

/// The map's state: what is laid out, selected and under the pointer. No Slint in it, so the tests reach it.
struct KitMap {
    drive: FakeDrive,
    layout: Layout,
    renderer: Renderer,
    placer: NamePlacer,
    pixels: Vec<u32>,
    /// The zoom roots, the current one last.
    zoom: Vec<u32>,
    selected: Vec<u32>,
    /// The item a Shift+click extends from: the last plain or Ctrl click (§ 6.1).
    anchor: Option<u32>,
    /// The item the arrows move from: the last one clicked or reached by an arrow.
    cursor: Option<u32>,
    /// A plain press on an item selected with others: the selection stays whole until the release says it was no drag.
    pressed: Option<u32>,
    hover: Option<MapRect>,
    /// What the side panel highlights.
    highlight: Option<Highlight>,
    size: (u32, u32),
}

impl KitMap {
    fn new() -> Self {
        Self {
            drive: FakeDrive::new(),
            layout: Layout::new(),
            renderer: Renderer::new(),
            placer: NamePlacer::new(),
            pixels: Vec::new(),
            zoom: vec![SimpleTree::ROOT],
            selected: Vec::new(),
            anchor: None,
            cursor: None,
            pressed: None,
            hover: None,
            highlight: None,
            size: (0, 0),
        }
    }

    fn root(&self) -> u32 {
        self.zoom.last().copied().unwrap_or(SimpleTree::ROOT)
    }

    /// Lays the zoom root out over the current size and draws it: the only place the buffer is made.
    fn draw(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let (width, height) = self.size;
        self.layout.compute(
            &self.drive.tree,
            self.root(),
            width,
            height,
            &STYLE.layout_options(),
        );
        self.pixels.clear();
        self.pixels.resize(width as usize * height as usize, 0);
        self.renderer.render(
            &self.layout,
            STYLE,
            &colours.theme,
            &colours.palette,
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
        self.hover = None;
        buffer
    }

    /// The names the layout has room for.
    fn labels(&mut self) -> Vec<TreemapLabel> {
        let placed = self
            .placer
            .place(
                &self.layout,
                &self.drive.tree,
                NAMES,
                &LabelMetrics::DEFAULT,
            )
            .to_vec();
        placed
            .iter()
            .map(|label| self.treemap_label(label))
            .collect()
    }

    fn treemap_label(&self, label: &Label) -> TreemapLabel {
        let item = self.layout.rects().get(label.item as usize);
        let category = item.map_or(0, |item| item.category);
        let (tier, detail) = match label.tier {
            Tier::NameSize => (
                TreemapLabelTier::NameSize,
                size_text(self.drive.tree.size(label.entry) as f64),
            ),
            Tier::Name => (TreemapLabelTier::Name, String::new()),
            Tier::Small => (TreemapLabelTier::Small, String::new()),
        };
        TreemapLabel {
            text: SharedString::from(self.drive.name(label.entry)),
            detail: SharedString::from(detail),
            tier,
            category: FileCategory::ALL
                .get(usize::from(category))
                .map_or(UiCategory::Other, |&category| ui_category(category)),
            rect: rect(label.rect),
            // A folder drawn as one piece is named with the folder icon (§ 4.4 «Names»).
            folder: item.is_some_and(|item| item.kind == RectKind::Piece),
        }
    }

    /// The rectangle drawn last (on top) that covers the pixel; a folder's frame is only a backdrop.
    fn hit(&self, x: i32, y: i32) -> Option<MapRect> {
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

    /// Every drawn piece of the selected items.
    fn selected_rects(&self) -> Vec<TreemapRect> {
        self.layout
            .rects()
            .iter()
            .filter(|r| r.kind != RectKind::Frame && self.selected.contains(&r.entry))
            .map(|r| rect(r.rect))
            .collect()
    }

    /// The files the side panel highlights (§ 4.4: choosing an extension or a category there dims the rest); none
    /// when nothing is highlighted.
    fn highlight_rects(&self) -> Vec<TreemapRect> {
        let Some(highlight) = self.highlight else {
            return Vec::new();
        };
        self.layout
            .rects()
            .iter()
            .filter(|r| r.kind == RectKind::File && self.covered_by(highlight, r))
            .map(|r| rect(r.rect))
            .collect()
    }

    /// Whether the file drawn as `r` is one of `highlight`'s: by its extension and the category its colour says.
    fn covered_by(&self, highlight: Highlight, r: &MapRect) -> bool {
        FileCategory::ALL
            .get(usize::from(r.category))
            .is_some_and(|&category| {
                highlight.covers(&Extension::of(self.drive.name(r.entry)), category)
            })
    }

    /// § 6.1 on a press: a click selects the item under it, Ctrl+click adds or removes it, a click on nothing clears.
    /// Where § 6.1 is silent, Windows Explorer's rules: Shift+click selects from the anchor to the item in the map's
    /// order, Ctrl+Shift+click adds that range, and a plain press on an item selected with others keeps them all until
    /// the release (`release`), so a drag would take them all.
    fn click(&mut self, x: i32, y: i32, control: bool, shift: bool) {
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
        } else if self.selected.len() > 1 && self.selected.contains(&entry) {
            self.pressed = Some(entry);
        } else {
            self.selected = vec![entry];
        }
        self.anchor = Some(entry);
    }

    /// An arrow (`docs/slint.md` › Accessibility and languages): selects the rectangle next to the cursor that way,
    /// the first drawn when there is no cursor; with Shift, from the anchor to it, as a Shift+click. False at the map's
    /// edge.
    fn step(&mut self, direction: Direction, shift: bool) -> bool {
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
        if shift {
            self.selected = self.range(self.anchor.unwrap_or(entry), entry);
        } else {
            self.selected = vec![entry];
            self.anchor = Some(entry);
        }
        true
    }

    /// The release of a press: a click on an item selected with others keeps only it; a drag leaves them all.
    fn release(&mut self, dragged: bool) {
        if let (Some(entry), false) = (self.pressed.take(), dragged) {
            self.selected = vec![entry];
        }
    }

    /// The items from `from` to `to`, both in, in the order the layout draws them (largest first in each folder); only
    /// `to` when `from` is not drawn (an anchor left in another zoom).
    fn range(&self, from: u32, to: u32) -> Vec<u32> {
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
    fn context_menu(&mut self, x: i32, y: i32) -> Option<u32> {
        let hit = self.hit(x, y)?;
        if !self.selected.contains(&hit.entry) {
            self.selected = vec![hit.entry];
        }
        Some(hit.entry)
    }

    /// Zooms to the folder of `entry`; false when that is where the map already is.
    fn zoom_to(&mut self, entry: u32) -> bool {
        let folder = self.drive.folder_of(entry);
        if folder == self.root() || self.drive.tree.size(folder) == 0 {
            return false;
        }
        self.zoom.push(folder);
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        true
    }

    /// Up one level; false at the drive.
    fn zoom_out(&mut self) -> bool {
        if self.zoom.len() <= 1 {
            return false;
        }
        self.zoom.pop();
        self.selected.clear();
        self.anchor = None;
        true
    }

    /// «Name · size · share of the zoom root».
    fn describe(&self, entry: u32) -> String {
        let size = self.drive.tree.size(entry);
        let whole = self.drive.tree.size(self.root()).max(1);
        format!(
            "{} · {} · {:.1} %",
            self.drive.name(entry),
            size_text(size as f64),
            size as f64 * 100.0 / whole as f64
        )
    }

    /// What a screen reader says the map shows.
    fn description(&self) -> String {
        let root = self.drive.name(self.root());
        match self.selected.as_slice() {
            [] => format!("{root}, nothing selected"),
            [one] => format!("{root}, selected: {}", self.describe(*one)),
            many => format!("{root}, {} items selected", many.len()),
        }
    }
}

/// The map and the window it is shown in, cloned into each callback.
#[derive(Clone)]
struct Wired {
    map: Rc<RefCell<KitMap>>,
    kit: Weak<KitWindow>,
}

impl Wired {
    /// Runs `change` on the map, then shows what it changed.
    fn run(&self, change: impl FnOnce(&mut KitMap, &KitTreemapData<'_>) -> Show) {
        let Some(kit) = self.kit.upgrade() else {
            return;
        };
        let data = kit.global::<KitTreemapData>();
        let mut map = self.map.borrow_mut();
        match change(&mut map, &data) {
            Show::Nothing => {}
            Show::Hover => show_hover(&map, &data),
            Show::Selection => show_selection(&map, &data),
            Show::Highlight => show_highlight(&map, &data),
            Show::Map => {
                let colours = Colours::read(&data);
                let buffer = map.draw(&colours);
                data.set_buffer(slint::Image::from_rgba8(buffer));
                data.set_labels(ModelRc::new(VecModel::from(map.labels())));
                show_highlight(&map, &data);
                show_hover(&map, &data);
                show_selection(&map, &data);
            }
        }
    }
}

/// What a change of the map asks the section to show again.
enum Show {
    Nothing,
    Hover,
    Selection,
    /// The files kept undimmed by the side panel's highlight.
    Highlight,
    /// The buffer, the names, and everything over them.
    Map,
}

fn show_highlight(map: &KitMap, data: &KitTreemapData<'_>) {
    data.set_highlight_rects(ModelRc::new(VecModel::from(map.highlight_rects())));
}

fn show_hover(map: &KitMap, data: &KitTreemapData<'_>) {
    data.set_hover_rect(map.hover.map_or(EMPTY_RECT, |hit| rect(hit.rect)));
    data.set_hovered(map.hover.map_or_else(SharedString::new, |hit| {
        SharedString::from(map.describe(hit.entry))
    }));
}

fn show_selection(map: &KitMap, data: &KitTreemapData<'_>) {
    data.set_selected_rects(ModelRc::new(VecModel::from(map.selected_rects())));
    data.set_description(SharedString::from(map.description()));
}

fn say(data: &KitTreemapData<'_>, text: String) {
    data.set_said(SharedString::from(text));
}

/// Wires the Kit's Treemap: the size it asks for, the pointer, the selection, the zoom and the menu.
pub fn install(kit: &KitWindow) {
    let wired = Wired {
        map: Rc::new(RefCell::new(KitMap::new())),
        kit: kit.as_weak(),
    };
    let data = kit.global::<KitTreemapData>();

    let w = wired.clone();
    data.on_resized(move |width, height| {
        w.run(|map, _| {
            let size = (
                u32::try_from(width).unwrap_or(0),
                u32::try_from(height).unwrap_or(0),
            );
            if size == map.size || size.0 == 0 || size.1 == 0 {
                return Show::Nothing;
            }
            map.size = size;
            Show::Map
        });
    });
    let w = wired.clone();
    data.on_restyled(move || {
        w.run(|map, _| {
            if map.size == (0, 0) {
                return Show::Nothing;
            }
            Show::Map
        });
    });
    let w = wired.clone();
    data.on_pointer_moved(move |x, y| {
        w.run(|map, _| {
            map.hover = map.hit(x, y);
            Show::Hover
        });
    });
    let w = wired.clone();
    data.on_pointer_left(move || {
        w.run(|map, _| {
            map.hover = None;
            Show::Hover
        });
    });
    let w = wired.clone();
    data.on_clicked(move |x, y, control, shift| {
        w.run(|map, data| {
            map.click(x, y, control, shift);
            say(data, format!("{} selected", map.selected.len()));
            Show::Selection
        });
    });
    let w = wired.clone();
    data.on_released(move |dragged| {
        w.run(|map, data| {
            map.release(dragged);
            if dragged {
                say(data, format!("dragged {} items", map.selected.len()));
            }
            Show::Selection
        });
    });
    let w = wired.clone();
    data.on_stepped(move |direction, shift| {
        w.run(|map, data| {
            if !map.step(map_direction(direction), shift) {
                say(data, "no rectangle that way".to_owned());
                return Show::Nothing;
            }
            say(data, format!("{} selected", map.selected.len()));
            Show::Selection
        });
    });
    let w = wired.clone();
    data.on_double_clicked(move |x, y| w.run(|map, data| zoom_at(map, data, x, y)));
    let w = wired.clone();
    data.on_zoomed_in_at(move |x, y| w.run(|map, data| zoom_at(map, data, x, y)));
    let w = wired.clone();
    data.on_zoomed_in(move || {
        w.run(|map, data| match map.selected.first().copied() {
            Some(entry) => zoom_in(map, data, entry),
            None => {
                say(data, "Enter: nothing selected to zoom to".to_owned());
                Show::Nothing
            }
        });
    });
    let w = wired.clone();
    data.on_zoomed_out(move || {
        w.run(|map, data| {
            if map.zoom_out() {
                say(data, format!("up to {}", map.drive.name(map.root())));
                Show::Map
            } else {
                say(data, "already at the drive".to_owned());
                Show::Nothing
            }
        });
    });
    // The side panel totals the same drive the map draws; its clicks highlight in the map, its double clicks add a chip
    // to the filter bar (the map does not filter yet).
    let stats = diskdome_core::stats(&wired.map.borrow().drive.core);
    let (highlighting, filtering) = (wired.clone(), wired.clone());
    crate::file_types::install(
        kit,
        &stats,
        move |highlight| {
            highlighting.run(|map, data| {
                map.highlight = highlight;
                say(
                    data,
                    highlight.map_or_else(
                        || "highlight cleared".to_owned(),
                        |h| format!("highlighting {}", highlight_name(h)),
                    ),
                );
                Show::Highlight
            });
        },
        move |target, filter| {
            filtering.run(|_, data| {
                // The filter bar holds one chip per filter: asking for the same one again adds nothing.
                let mut filters: Vec<FileTypesFilter> = data.get_filters().iter().collect();
                if !filters.contains(&filter) {
                    filters.push(filter);
                    data.set_filters(ModelRc::new(VecModel::from(filters)));
                }
                say(data, format!("filter on {}", highlight_name(target)));
                Show::Nothing
            });
        },
    );
    let w = wired.clone();
    data.on_filter_opened(move |index| {
        w.run(|_, data| {
            say(
                data,
                format!("would open the Filters panel at chip {index}"),
            );
            Show::Nothing
        });
    });
    let w = wired.clone();
    data.on_filter_removed(move |index| {
        w.run(|_, data| {
            let mut filters: Vec<FileTypesFilter> = data.get_filters().iter().collect();
            if let Some(at) = usize::try_from(index).ok().filter(|&at| at < filters.len()) {
                filters.remove(at);
                data.set_filters(ModelRc::new(VecModel::from(filters)));
                say(data, "filter removed".to_owned());
            }
            Show::Nothing
        });
    });
    let w = wired;
    data.on_context_menu(move |x, y| {
        w.run(|map, data| {
            let text = match map.context_menu(x, y) {
                Some(entry) => format!("menu asked on {}", map.describe(entry)),
                None => "menu asked on nothing".to_owned(),
            };
            say(data, text);
            Show::Selection
        });
    });
    // The map measured itself while the window was built, before these handlers: the section says its size again
    // once `wired` is set (`docs/slint.md` › Slint 1.19 traps), so this goes last.
    data.set_wired(true);
}

/// What the line under the map calls a highlight: `.mp4`, or the category's name.
/// The arrow's way, as the layout names it.
fn map_direction(direction: TreemapDirection) -> Direction {
    match direction {
        TreemapDirection::Left => Direction::Left,
        TreemapDirection::Right => Direction::Right,
        TreemapDirection::Up => Direction::Up,
        TreemapDirection::Down => Direction::Down,
    }
}

fn highlight_name(highlight: Highlight) -> String {
    match highlight {
        Highlight::Extension(extension, _) => format!(".{}", extension.as_str()),
        Highlight::Category(category) => category.name().to_owned(),
    }
}

/// Zooms to `entry`'s folder and says so.
fn zoom_in(map: &mut KitMap, data: &KitTreemapData<'_>, entry: u32) -> Show {
    if map.zoom_to(entry) {
        say(data, format!("zoomed to {}", map.drive.name(map.root())));
        Show::Map
    } else {
        say(data, "already at that folder".to_owned());
        Show::Nothing
    }
}

/// Zooms to the folder of the item at a pixel (a double click, Ctrl+wheel forward); nothing there, nothing to do.
fn zoom_at(map: &mut KitMap, data: &KitTreemapData<'_>, x: i32, y: i32) -> Show {
    match map.hit(x, y) {
        Some(hit) => zoom_in(map, data, hit.entry),
        None => Show::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use diskdome_core::category_of;

    use super::*;

    const SIZE: (u32, u32) = (400, 300);

    /// Dark theme and the standard palette, as the section reads them.
    fn colours() -> Colours {
        Colours {
            theme: Theme {
                bg: 0x0f1113,
                ink: 0xe8eaec,
                surface: 0x161719,
                line: 0x282a2d,
            },
            palette: Palette([0x808080; CATEGORIES]),
        }
    }

    fn drawn() -> KitMap {
        let mut map = KitMap::new();
        map.size = SIZE;
        map.draw(&colours());
        map
    }

    /// A pixel in the middle of the first file's rectangle.
    fn first_file(map: &KitMap) -> (MapRect, i32, i32) {
        let file = *map
            .layout
            .rects()
            .iter()
            .find(|r| r.kind == RectKind::File)
            .expect("the fake drive has files");
        let (x, y) = (
            (file.rect.x0 + file.rect.x1) / 2,
            (file.rect.y0 + file.rect.y1) / 2,
        );
        (file, x, y)
    }

    #[test]
    fn the_buffer_has_the_size_asked_for() {
        let mut map = KitMap::new();
        map.size = SIZE;
        let buffer = map.draw(&colours());
        assert_eq!((buffer.width(), buffer.height()), SIZE);
    }

    #[test]
    fn a_point_hits_the_rectangle_over_it_and_nothing_outside_the_map() {
        let map = drawn();
        let (file, x, y) = first_file(&map);
        assert_eq!(map.hit(x, y).map(|r| r.entry), Some(file.entry));
        assert!(map.hit(-1, y).is_none());
        assert!(map.hit(x, SIZE.1 as i32).is_none());
    }

    #[test]
    fn a_click_selects_ctrl_adds_and_removes_and_nothing_clears() {
        let mut map = drawn();
        let (file, x, y) = first_file(&map);
        let other = map
            .layout
            .rects()
            .iter()
            .find(|r| r.kind == RectKind::File && r.entry != file.entry)
            .copied()
            .expect("more than one file");
        let (ox, oy) = (
            (other.rect.x0 + other.rect.x1) / 2,
            (other.rect.y0 + other.rect.y1) / 2,
        );
        map.click(x, y, false, false);
        assert_eq!(map.selected, [file.entry]);
        map.click(ox, oy, true, false);
        assert_eq!(map.selected, [file.entry, other.entry]);
        map.click(x, y, true, false);
        assert_eq!(map.selected, [other.entry], "Ctrl+click removes it");
        map.click(ox, oy, false, false);
        assert_eq!(
            map.selected,
            [other.entry],
            "a click on a selected item keeps it"
        );
        map.click(-1, -1, true, false);
        assert_eq!(
            map.selected,
            [other.entry],
            "Ctrl+click on nothing keeps the selection"
        );
        map.click(-1, -1, false, false);
        assert!(map.selected.is_empty(), "a click on nothing clears");
    }

    /// From nothing the first drawn rectangle, then its neighbour; Shift keeps the anchor and selects the range.
    #[test]
    fn an_arrow_selects_the_neighbour_and_shift_extends_from_the_anchor() {
        let mut map = drawn();
        let first = map.layout.rects()[0].entry;
        assert!(map.step(Direction::Right, false));
        assert_eq!(map.selected, [first], "nothing selected: the first drawn");
        let ways = [
            Direction::Right,
            Direction::Down,
            Direction::Left,
            Direction::Up,
        ];
        let (way, next) = ways
            .into_iter()
            .find_map(|way| neighbour(map.layout.rects(), 0, way).map(|next| (way, next)))
            .expect("the first rectangle has a neighbour");
        let next = map.layout.rects()[next].entry;
        assert!(map.step(way, true));
        assert_eq!(
            map.selected,
            map.range(first, next),
            "Shift selects from the anchor to the neighbour"
        );
    }

    #[test]
    fn a_right_click_selects_only_an_unselected_item() {
        let mut map = drawn();
        let (file, x, y) = first_file(&map);
        assert_eq!(map.context_menu(x, y), Some(file.entry));
        assert_eq!(map.selected, [file.entry]);
        map.selected.push(u32::MAX);
        assert_eq!(map.context_menu(x, y), Some(file.entry));
        assert_eq!(
            map.selected,
            [file.entry, u32::MAX],
            "on a selected item the selection stays whole"
        );
        assert_eq!(map.context_menu(-1, -1), None);
    }

    #[test]
    fn zoom_goes_to_the_folder_and_back_up() {
        let mut map = drawn();
        let (file, _, _) = first_file(&map);
        let folder = map.drive.folder_of(file.entry);
        assert_ne!(folder, SimpleTree::ROOT);
        assert!(map.zoom_to(file.entry));
        assert_eq!(map.root(), folder);
        assert!(!map.zoom_to(file.entry), "already there");
        map.draw(&colours());
        assert!(
            map.layout
                .rects()
                .iter()
                .all(|r| map.drive.folder_of(r.entry) == folder),
            "only the folder's own files are drawn"
        );
        assert!(map.zoom_out());
        assert_eq!(map.root(), SimpleTree::ROOT);
        assert!(!map.zoom_out(), "the drive has no level above");
    }

    #[test]
    fn the_highlight_is_the_drawn_files_of_its_extension_or_category() {
        let mut map = drawn();
        let drawn_files = |name_ends: &str| {
            map.layout
                .rects()
                .iter()
                .filter(|r| {
                    r.kind == RectKind::File && map.drive.name(r.entry).ends_with(name_ends)
                })
                .count()
        };
        let (mp4, mkv_like) = (drawn_files(".mp4"), drawn_files(".png"));
        assert!(
            mp4 > 0 && mkv_like > 0,
            "the fake drive has drawn .mp4 and .png files"
        );
        assert!(
            map.highlight_rects().is_empty(),
            "nothing highlighted, nothing kept undimmed"
        );

        map.highlight = Some(Highlight::Extension(
            Extension::of("a.mp4"),
            FileCategory::Video,
        ));
        assert_eq!(map.highlight_rects().len(), mp4);
        map.highlight = Some(Highlight::Extension(
            Extension::of("a.mp4"),
            FileCategory::Audio,
        ));
        assert!(
            map.highlight_rects().is_empty(),
            "an extension in another category is another row"
        );
        map.highlight = Some(Highlight::Category(FileCategory::Image));
        assert_eq!(
            map.highlight_rects().len(),
            mkv_like,
            "the only image extension of the fake drive is .png"
        );
    }

    #[test]
    fn the_core_tree_and_the_map_agree_on_every_category() {
        let drive = FakeDrive::new();
        let mut files = 0;
        for entry in 0..drive.core.len() as u32 {
            if drive.core.is_dir(entry) {
                continue;
            }
            files += 1;
            assert_eq!(
                category_of(drive.name(entry)) as u8,
                drive.tree.category(entry),
                "{}",
                drive.name(entry)
            );
        }
        assert_eq!(files, TOP_FOLDERS.len() * SUBFOLDERS * FILES_PER_FOLDER);
        let stats = diskdome_core::stats(&drive.core);
        let counted: u64 = stats.categories.iter().map(|totals| totals.files).sum();
        assert_eq!(
            counted as usize, files,
            "the panel counts every file the map draws"
        );
    }

    #[test]
    fn selected_items_are_outlined_where_they_are_drawn() {
        let mut map = drawn();
        let (file, x, y) = first_file(&map);
        map.click(x, y, false, false);
        let rects = map.selected_rects();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, file.rect.x0);
        assert_eq!(rects[0].width, file.rect.width());
    }

    /// The first `count` items drawn (frames aside), in the layout's order, each with a pixel in the middle of its first
    /// piece.
    fn items(map: &KitMap, count: usize) -> Vec<(u32, i32, i32)> {
        let mut items: Vec<(u32, i32, i32)> = Vec::new();
        for r in map
            .layout
            .rects()
            .iter()
            .filter(|r| r.kind != RectKind::Frame)
        {
            if items.len() < count && items.iter().all(|&(entry, _, _)| entry != r.entry) {
                items.push((
                    r.entry,
                    (r.rect.x0 + r.rect.x1) / 2,
                    (r.rect.y0 + r.rect.y1) / 2,
                ));
            }
        }
        assert_eq!(items.len(), count, "the fake drive draws {count} items");
        items
    }

    #[test]
    fn shift_selects_from_the_anchor_in_the_maps_order() {
        let mut map = drawn();
        let f = items(&map, 5);
        map.click(f[1].1, f[1].2, false, false);
        map.click(f[3].1, f[3].2, false, true);
        assert_eq!(
            map.selected,
            [f[1].0, f[2].0, f[3].0],
            "from the anchor to here"
        );
        map.click(f[0].1, f[0].2, false, true);
        assert_eq!(
            map.selected,
            [f[0].0, f[1].0],
            "the anchor stays: backwards it is the range up to it, instead of the last"
        );
        map.click(f[4].1, f[4].2, true, false);
        map.click(f[3].1, f[3].2, true, true);
        assert_eq!(
            map.selected,
            [f[0].0, f[1].0, f[4].0, f[3].0],
            "Ctrl+Shift adds the range from the Ctrl click's anchor"
        );
        assert!(map.zoom_to(f[0].0));
        map.draw(&colours());
        let inside = items(&map, 1);
        map.click(inside[0].1, inside[0].2, false, true);
        assert_eq!(
            map.selected,
            [inside[0].0],
            "a zoom drops the anchor: Shift+click selects only the item"
        );
    }

    #[test]
    fn a_press_on_a_selection_keeps_it_for_a_drag_and_a_click_keeps_only_that_item() {
        let mut map = drawn();
        let f = items(&map, 3);
        map.click(f[0].1, f[0].2, false, false);
        map.click(f[2].1, f[2].2, false, true);
        assert_eq!(map.selected.len(), 3);

        map.click(f[1].1, f[1].2, false, false);
        assert_eq!(map.selected.len(), 3, "the press keeps the selection whole");
        map.release(true);
        assert_eq!(map.selected.len(), 3, "a drag takes them all");

        map.click(f[1].1, f[1].2, false, false);
        map.release(false);
        assert_eq!(map.selected, [f[1].0], "a click keeps only the item");
        map.release(false);
        assert_eq!(
            map.selected,
            [f[1].0],
            "a release with no press waiting changes nothing"
        );
    }
}
