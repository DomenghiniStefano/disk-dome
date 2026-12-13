//! The Kit's Treemap (`docs/design-system.md` § 5.11, § 9): a fake drive laid out and drawn by `diskdome-treemap` in the
//! default style (Vignette) and shown by the component. What the component leaves to the app is here: the hit-test on
//! the layout, the selection, the zoom and the placement of the names.

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_treemap::{
    CATEGORIES, Label, LabelMetrics, Layout, MapRect, MapSource, MapStyle, NamePlacer, NamesMode,
    Palette, RectKind, Renderer, SimpleTree, Theme, Tier,
};
use slint::{
    Color, ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
    Weak,
};

use crate::generated::{
    FileCategory, KitTreemapData, KitWindow, TreemapLabel, TreemapLabelTier, TreemapRect,
};
use crate::kit_table::size_text;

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
/// A file's extension by category, in the order of `FileCategory`.
const EXTENSIONS: [&str; CATEGORIES] = [
    "mp4", "png", "mp3", "pdf", "pak", "exe", "db", "rs", "o", "zip", "dll", "tmp",
];
const CATEGORY_NAMES: [FileCategory; CATEGORIES] = [
    FileCategory::Video,
    FileCategory::Image,
    FileCategory::Audio,
    FileCategory::Document,
    FileCategory::Game,
    FileCategory::App,
    FileCategory::Data,
    FileCategory::Code,
    FileCategory::Build,
    FileCategory::Archive,
    FileCategory::System,
    FileCategory::Other,
];
/// The extension the section's «Highlight» check box stands for (its text says the same).
const HIGHLIGHTED: &str = ".mp4";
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

/// The fake drive: the tree the map is drawn from, with a name and a parent for each entry.
struct FakeDrive {
    tree: SimpleTree,
    names: Vec<String>,
    parents: Vec<u32>,
}

impl FakeDrive {
    fn new() -> Self {
        let mut drive = Self {
            tree: SimpleTree::new(),
            names: vec!["C:\\".to_owned()],
            parents: vec![SimpleTree::ROOT],
        };
        let mut rng = Rng(SEED);
        for (top, name) in (0u64..).zip(TOP_FOLDERS) {
            let folder = drive.add_dir(SimpleTree::ROOT, name.to_owned());
            for sub in 0..SUBFOLDERS {
                let parent = drive.add_dir(folder, format!("{name} {sub}"));
                for file in 0..FILES_PER_FOLDER {
                    let category =
                        ((top * FAVOURED + rng.next() % FAVOURED) % CATEGORIES as u64) as u8;
                    let size = (1 + rng.next() % SIZE_SPREAD) << (rng.next() % MAX_SHIFT);
                    let extension = EXTENSIONS[usize::from(category)];
                    drive.add_file(parent, format!("file {file}.{extension}"), size, category);
                }
            }
        }
        drive.tree.finish();
        drive
    }

    fn add_dir(&mut self, parent: u32, name: String) -> u32 {
        let entry = self.tree.add_dir(parent, chars(&name));
        self.names.push(name);
        self.parents.push(parent);
        entry
    }

    fn add_file(&mut self, parent: u32, name: String, size: u64, category: u8) {
        self.tree.add_file(parent, size, category, chars(&name));
        self.names.push(name);
        self.parents.push(parent);
    }

    fn name(&self, entry: u32) -> &str {
        self.names.get(entry as usize).map_or("", String::as_str)
    }

    /// The folder a zoom on `entry` goes to: itself for a folder, its folder for a file.
    fn folder_of(&self, entry: u32) -> u32 {
        if self.tree.is_dir(entry) {
            entry
        } else {
            self.parents
                .get(entry as usize)
                .copied()
                .unwrap_or(SimpleTree::ROOT)
        }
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
    hover: Option<MapRect>,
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
            hover: None,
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
        let category = self
            .layout
            .rects()
            .get(label.item as usize)
            .map_or(0, |item| item.category);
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
            category: CATEGORY_NAMES
                .get(usize::from(category))
                .copied()
                .unwrap_or(FileCategory::Other),
            rect: rect(label.rect),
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

    /// The files with the highlighted extension (§ 4.4: choosing an extension in the side panel dims the rest).
    fn highlight_rects(&self) -> Vec<TreemapRect> {
        self.layout
            .rects()
            .iter()
            .filter(|r| r.kind == RectKind::File && self.drive.name(r.entry).ends_with(HIGHLIGHTED))
            .map(|r| rect(r.rect))
            .collect()
    }

    /// § 6.1: a click selects the item under it, Ctrl+click adds or removes it, a click on nothing clears.
    fn click(&mut self, x: i32, y: i32, control: bool) {
        match (self.hit(x, y), control) {
            (Some(hit), true) => match self.selected.iter().position(|&e| e == hit.entry) {
                Some(at) => {
                    self.selected.remove(at);
                }
                None => self.selected.push(hit.entry),
            },
            (Some(hit), false) => self.selected = vec![hit.entry],
            (None, false) => self.selected.clear(),
            (None, true) => {}
        }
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
        true
    }

    /// Up one level; false at the drive.
    fn zoom_out(&mut self) -> bool {
        if self.zoom.len() <= 1 {
            return false;
        }
        self.zoom.pop();
        self.selected.clear();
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
            Show::Map => {
                let colours = Colours::read(&data);
                let buffer = map.draw(&colours);
                data.set_buffer(slint::Image::from_rgba8(buffer));
                data.set_labels(ModelRc::new(VecModel::from(map.labels())));
                data.set_highlight_rects(ModelRc::new(VecModel::from(map.highlight_rects())));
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
    /// The buffer, the names, and everything over them.
    Map,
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
    data.on_clicked(move |x, y, control| {
        w.run(|map, data| {
            map.click(x, y, control);
            say(data, format!("{} selected", map.selected.len()));
            Show::Selection
        });
    });
    let w = wired.clone();
    data.on_double_clicked(move |x, y| {
        w.run(|map, data| match map.hit(x, y) {
            Some(hit) => zoom_in(map, data, hit.entry),
            None => Show::Nothing,
        });
    });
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

#[cfg(test)]
mod tests {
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
        map.click(x, y, false);
        assert_eq!(map.selected, [file.entry]);
        map.click(ox, oy, true);
        assert_eq!(map.selected, [file.entry, other.entry]);
        map.click(x, y, true);
        assert_eq!(map.selected, [other.entry], "Ctrl+click removes it");
        map.click(ox, oy, false);
        assert_eq!(
            map.selected,
            [other.entry],
            "a click on a selected item keeps it"
        );
        map.click(-1, -1, true);
        assert_eq!(
            map.selected,
            [other.entry],
            "Ctrl+click on nothing keeps the selection"
        );
        map.click(-1, -1, false);
        assert!(map.selected.is_empty(), "a click on nothing clears");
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
    fn the_highlight_is_the_drawn_files_with_its_extension() {
        let map = drawn();
        let expected = map
            .layout
            .rects()
            .iter()
            .filter(|r| r.kind == RectKind::File && map.drive.name(r.entry).ends_with(".mp4"))
            .count();
        assert!(expected > 0, "the fake drive has drawn .mp4 files");
        assert_eq!(map.highlight_rects().len(), expected);
    }

    #[test]
    fn selected_items_are_outlined_where_they_are_drawn() {
        let mut map = drawn();
        let (file, x, y) = first_file(&map);
        map.click(x, y, false);
        let rects = map.selected_rects();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, file.rect.x0);
        assert_eq!(rects[0].width, file.rect.width());
    }
}
