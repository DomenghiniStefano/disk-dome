//! The Kit's Treemap (`crates/dome-ui/ui/components/treemap/treemap.slint`, `docs/slint.md` › The Kit): a fake drive
//! laid out and drawn by `diskdome-treemap` in Vignette and shown by the component, through the
//! app's own map (`src/map_view.rs`: the hit-test, the selection, the zoom and the placement of the names). Here: the
//! fake drive, the section's wiring and what the line under the map says.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use diskdome_core::FileCategory;
use diskdome_core::stats::Stats;
use diskdome_treemap::{CATEGORIES, MapStyle, NamesMode, SHADES, Theme};
use slint::{
    ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel, Weak,
};

use crate::file_types::{Highlight, WindowLook};
use crate::generated::{FileTypesFilter, KitTreemapData, KitWindow};
use crate::map_view::{
    Colours, EMPTY_RECT, MapOptions, MapView, NAMES, SelectMode, TreeDrive, map_direction, rect,
    rgb,
};
use crate::table_cells::size_text;
use crate::test_tree::{add, empty};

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
/// Three extensions by category, in the order of `FileCategory`, so a category's largest take their three shades (§ 2.1);
/// the core's own table must agree (a test checks it), so each top folder favours the categories it was made for.
/// System files have no extension of their own: they are named by `SYSTEM_NAMES`.
const EXTENSIONS: [[&str; SHADES]; CATEGORIES] = [
    ["mp4", "mkv", "mov"],
    ["png", "jpg", "webp"],
    ["mp3", "flac", "wav"],
    ["pdf", "docx", "txt"],
    ["pak", "vpk", "bundle"],
    ["exe", "dll", "msi"],
    ["db", "log", "dat"],
    ["rs", "js", "py"],
    ["o", "rlib", "pdb"],
    ["zip", "7z", "iso"],
    ["sys", "sys", "sys"],
    ["ttf", "ini", "woff"],
];
/// The names that make a file System, whatever the extension (`docs/slint.md` › Colour).
const SYSTEM_NAMES: [&str; 3] = ["pagefile.sys", "hiberfil.sys", "swapfile.sys"];
const SUBFOLDERS: usize = 6;
const FILES_PER_FOLDER: usize = 14;
/// A file is `1..=SIZE_SPREAD` shifted left by up to `MAX_SHIFT` bits: sizes from bytes to gigabytes, a few huge.
const SIZE_SPREAD: u64 = 1000;
const MAX_SHIFT: u64 = 24;
/// Each top folder favours a few categories, so the map has colour areas as a real drive has.
const FAVOURED: u64 = 4;
const SEED: u64 = 0x5eed;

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

/// The fake drive's map, and the side panel's totals of the same scan (`diskdome_core::stats`), where the map's shades
/// come from.
fn fake_map() -> (MapView, Stats) {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let mut rng = Rng(SEED);
    for (top, name) in (0u64..).zip(TOP_FOLDERS) {
        let folder = add(&mut tree, name, root, 0, true);
        for sub in 0..SUBFOLDERS {
            let parent = add(&mut tree, &format!("{name} {sub}"), folder, 0, true);
            for file in 0..FILES_PER_FOLDER {
                let category = ((top * FAVOURED + rng.next() % FAVOURED) % CATEGORIES as u64) as u8;
                let size = (1 + rng.next() % SIZE_SPREAD) << (rng.next() % MAX_SHIFT);
                add(&mut tree, &file_name(file, category), parent, size, false);
            }
        }
    }
    tree.finish(root);
    let stats = diskdome_core::stats(&tree);
    let mut map = MapView::new(TreeDrive::new(Arc::new(RwLock::new(tree)), &stats));
    // Not the app's default: the section shows a folder's header alone, and its tests read Vignette's pixels.
    map.set_options(MapOptions {
        style: MapStyle::Vignette,
        ..map.options()
    });
    (map, stats)
}

/// The name of file number `file` of a folder, in `category`: its extension, or for System one of Windows' own files.
fn file_name(file: usize, category: u8) -> String {
    if usize::from(category) == FileCategory::System as usize {
        SYSTEM_NAMES[file % SYSTEM_NAMES.len()].to_owned()
    } else {
        let extensions = EXTENSIONS[usize::from(category)];
        format!("file {file}.{}", extensions[file % extensions.len()])
    }
}

/// What the Kit says its theme and its data colours look like now.
fn kit_colours(kit: &KitWindow) -> Colours {
    let data = kit.global::<KitTreemapData>();
    let theme = Theme {
        bg: rgb(data.get_bg()),
        ink: rgb(data.get_ink()),
        surface: rgb(data.get_surface()),
        line: rgb(data.get_line()),
    };
    Colours::new(theme, data.get_dimmed(), &WindowLook(kit.as_weak()))
}

/// «Name · size · share of the zoom root»: the Kit's own line, untranslated (Explore's is built by its screen).
fn describe(map: &MapView, entry: u32) -> String {
    let size = map.drive.size(entry);
    let whole = map.drive.size(map.root()).max(1);
    format!(
        "{} · {} · {:.1} %",
        map.drive.name(entry),
        size_text(size as f64),
        size as f64 * 100.0 / whole as f64
    )
}

/// What a screen reader says the map shows, and the cursor when Ctrl moved it off the selection.
fn description(map: &MapView) -> String {
    let root = map.drive.name(map.root());
    let selection = match map.selected.as_slice() {
        [] => format!("{root}, nothing selected"),
        [one] => format!("{root}, selected: {}", describe(map, *one)),
        many => format!("{root}, {} items selected", many.len()),
    };
    match map.cursor.filter(|entry| !map.selected.contains(entry)) {
        Some(entry) => format!("{selection}; at {}", describe(map, entry)),
        None => selection,
    }
}

/// The map and the window it is shown in, cloned into each callback.
#[derive(Clone)]
struct Wired {
    map: Rc<RefCell<MapView>>,
    kit: Weak<KitWindow>,
}

impl Wired {
    /// Runs `change` on the map, then shows what it changed.
    fn run(&self, change: impl FnOnce(&mut MapView, &KitTreemapData<'_>) -> Show) {
        let Some(kit) = self.kit.upgrade() else {
            return;
        };
        let data = kit.global::<KitTreemapData>();
        let mut map = self.map.borrow_mut();
        match change(&mut map, &data) {
            Show::Nothing => {}
            Show::Hover => show_hover(&map, &data),
            Show::Selection => show_selection(&map, &data),
            Show::Names => show_labels(&mut map, &kit, &data),
            Show::Highlight => {
                let buffer = map.paint(&kit_colours(&kit));
                show_drawn(&mut map, &kit, &data, buffer);
            }
            Show::Map => {
                let buffer = map.draw(&kit_colours(&kit));
                show_drawn(&mut map, &kit, &data, buffer);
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
    /// The names alone, for another «Names» choice.
    Names,
    /// The buffer drawn again over the same layout, the side panel's highlight dimming the rest, and the names.
    Highlight,
    /// The buffer, the names, and everything over them.
    Map,
}

/// A buffer just drawn, and the names over it (faded where the buffer is dimmed).
fn show_drawn(
    map: &mut MapView,
    kit: &KitWindow,
    data: &KitTreemapData<'_>,
    buffer: SharedPixelBuffer<Rgba8Pixel>,
) {
    data.set_buffer(slint::Image::from_rgba8(buffer));
    show_labels(map, kit, data);
}

fn show_labels(map: &mut MapView, kit: &KitWindow, data: &KitTreemapData<'_>) {
    data.set_labels(ModelRc::new(VecModel::from(
        map.labels(kit.window().scale_factor()),
    )));
}

fn show_hover(map: &MapView, data: &KitTreemapData<'_>) {
    data.set_hover_rect(map.hover.map_or(EMPTY_RECT, |hit| rect(hit.rect)));
    data.set_hovered(map.hover.map_or_else(SharedString::new, |hit| {
        SharedString::from(describe(map, hit.entry))
    }));
}

fn show_selection(map: &MapView, data: &KitTreemapData<'_>) {
    data.set_selected_rects(ModelRc::new(VecModel::from(map.selected_rects())));
    data.set_cursor_rect(map.cursor_rect().unwrap_or(EMPTY_RECT));
    data.set_description(SharedString::from(description(map)));
}

fn say(data: &KitTreemapData<'_>, text: String) {
    data.set_said(SharedString::from(text));
}

/// Wires the Kit's Treemap: the size it asks for, the pointer, the selection, the zoom and the menu.
pub fn install(kit: &KitWindow) {
    let (map, stats) = fake_map();
    let wired = Wired {
        map: Rc::new(RefCell::new(map)),
        kit: kit.as_weak(),
    };
    let data = kit.global::<KitTreemapData>();
    wire_options(&data, &wired);
    wire_pointer(&data, &wired);
    wire_keys(&data, &wired);
    wire_zoom(&data, &wired);
    wire_side_panel(kit, &data, &wired, &stats);
    // The map measured itself while the window was built, before these handlers: the section says its size again
    // once `wired` is set (`docs/slint.md` › Slint 1.19 traps), so this goes last.
    data.set_wired(true);
}

/// The map's size, its style and its «Names» choice.
fn wire_options(data: &KitTreemapData<'_>, wired: &Wired) {
    let w = wired.clone();
    data.on_resized(move |width, height| {
        w.run(|map, _| {
            if map.resize(width, height) {
                Show::Map
            } else {
                Show::Nothing
            }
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
    // The «Names» choice (§ 4.4): its segments are `NamesMode::ALL` in order, the map's own default chosen first.
    data.set_names(
        NamesMode::ALL
            .iter()
            .position(|&mode| mode == NAMES)
            .and_then(|at| i32::try_from(at).ok())
            .unwrap_or(0),
    );
    let w = wired.clone();
    data.on_names_chosen(move |index| {
        w.run(|map, data| {
            let Some(&mode) = crate::at(&NamesMode::ALL, index) else {
                return Show::Nothing;
            };
            if !map.set_names(mode) {
                return Show::Nothing;
            }
            say(data, format!("names: {}", mode.key()));
            Show::Names
        });
    });
}

/// The pointer: hover, clicks, the release of a press and the context menu.
fn wire_pointer(data: &KitTreemapData<'_>, wired: &Wired) {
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
            map.click(x, y, SelectMode::of(control, shift));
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
    data.on_context_menu(move |x, y| {
        w.run(|map, data| {
            let text = match map.context_menu(x, y) {
                Some(entry) => format!("menu asked on {}", describe(map, entry)),
                None => "menu asked on nothing".to_owned(),
            };
            say(data, text);
            Show::Selection
        });
    });
}

/// The keys: the arrows and Space on the cursor.
fn wire_keys(data: &KitTreemapData<'_>, wired: &Wired) {
    let w = wired.clone();
    data.on_stepped(move |direction, control, shift| {
        w.run(|map, data| {
            if !map.step(map_direction(direction), SelectMode::of(control, shift)) {
                say(data, "no rectangle that way".to_owned());
                return Show::Nothing;
            }
            say(data, format!("{} selected", map.selected.len()));
            Show::Selection
        });
    });
    let w = wired.clone();
    data.on_cursor_selected(move |control, shift| {
        w.run(|map, data| {
            if !map.select_cursor(SelectMode::of(control, shift)) {
                say(data, "Space: no cursor yet".to_owned());
                return Show::Nothing;
            }
            say(data, format!("{} selected", map.selected.len()));
            Show::Selection
        });
    });
}

/// The zoom: a double click, Ctrl+wheel, Enter and Backspace.
fn wire_zoom(data: &KitTreemapData<'_>, wired: &Wired) {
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
}

/// The side panel of file types beside the map, and its filter bar.
fn wire_side_panel(kit: &KitWindow, data: &KitTreemapData<'_>, wired: &Wired, stats: &Stats) {
    // The side panel totals the same drive the map draws; its clicks highlight in the map, its double clicks add a chip
    // to the filter bar (the map does not filter yet).
    let (highlighting, filtering) = (wired.clone(), wired.clone());
    crate::file_types::install(
        kit,
        stats,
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
}

/// What the line under the map calls a highlight: `.mp4`, or the category's name.
fn highlight_name(highlight: Highlight) -> String {
    match highlight {
        Highlight::Extension(extension, _) => format!(".{}", extension.as_str()),
        Highlight::Category(category) => category.name().to_owned(),
        // The Kit's map is coloured by category only: its panel never offers an age.
        Highlight::Age(bucket) => format!("age {bucket}"),
    }
}

/// Zooms to `entry`'s folder and says so.
fn zoom_in(map: &mut MapView, data: &KitTreemapData<'_>, entry: u32) -> Show {
    if map.zoom_to(entry) {
        say(data, format!("zoomed to {}", map.drive.name(map.root())));
        Show::Map
    } else {
        say(data, "already at that folder".to_owned());
        Show::Nothing
    }
}

/// Zooms to the folder of the item at a pixel (a double click, Ctrl+wheel forward); nothing there, nothing to do.
fn zoom_at(map: &mut MapView, data: &KitTreemapData<'_>, x: i32, y: i32) -> Show {
    match map.hit(x, y) {
        Some(hit) => zoom_in(map, data, hit.entry),
        None => Show::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use diskdome_core::stats::Extension;
    use diskdome_core::{FilteredTotals, Passed, category_of};
    use diskdome_treemap::{Direction, MapRect, RectKind, neighbour};

    use super::*;
    use crate::file_types::FileTypes;
    use crate::file_types::tests::Stub;

    const SIZE: (u32, u32) = (400, 300);
    /// `Opacity.dimmed`.
    const DIMMED: f32 = 0.30;

    /// Dark theme, and the side panel's test colours (`Stub`: the category in red, the shade in green).
    fn colours() -> Colours {
        Colours::new(
            Theme {
                bg: 0x0f1113,
                ink: 0xe8eaec,
                surface: 0x161719,
                line: 0x282a2d,
            },
            DIMMED,
            &Stub,
        )
    }

    fn drawn() -> MapView {
        let (mut map, _) = fake_map();
        map.size = SIZE;
        map.draw(&colours());
        map
    }

    /// A pixel in the middle of the first file's rectangle.
    fn first_file(map: &MapView) -> (MapRect, i32, i32) {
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
        let (mut map, _) = fake_map();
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
        map.click(x, y, SelectMode::Replace);
        assert_eq!(map.selected, [file.entry]);
        map.click(ox, oy, SelectMode::Toggle);
        assert_eq!(map.selected, [file.entry, other.entry]);
        map.click(x, y, SelectMode::Toggle);
        assert_eq!(map.selected, [other.entry], "Ctrl+click removes it");
        map.click(ox, oy, SelectMode::Replace);
        assert_eq!(
            map.selected,
            [other.entry],
            "a click on a selected item keeps it"
        );
        map.click(-1, -1, SelectMode::Toggle);
        assert_eq!(
            map.selected,
            [other.entry],
            "Ctrl+click on nothing keeps the selection"
        );
        map.click(-1, -1, SelectMode::Replace);
        assert!(map.selected.is_empty(), "a click on nothing clears");
    }

    /// The first drawn rectangle's item, a way it has a neighbour in, and that neighbour's item.
    fn first_and_neighbour(map: &MapView) -> (u32, Direction, u32) {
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
        (
            map.layout.rects()[0].entry,
            way,
            map.layout.rects()[next].entry,
        )
    }

    /// From nothing the first drawn rectangle, then its neighbour; Shift keeps the anchor and selects the range.
    #[test]
    fn an_arrow_selects_the_neighbour_and_shift_extends_from_the_anchor() {
        let mut map = drawn();
        let (first, way, next) = first_and_neighbour(&map);
        assert!(map.step(Direction::Right, SelectMode::Replace));
        assert_eq!(map.selected, [first], "nothing selected: the first drawn");
        assert!(map.step(way, SelectMode::Extend));
        assert_eq!(
            map.selected,
            map.range(first, next),
            "Shift selects from the anchor to the neighbour"
        );
    }

    /// § 6.1, the table's rule in the map: Ctrl+arrow moves the cursor and leaves the selection, which the screen reader
    /// hears apart from the cursor; the map gets the cursor's rectangle to ring.
    #[test]
    fn ctrl_arrow_moves_the_cursor_without_selecting() {
        let mut map = drawn();
        let (first, way, next) = first_and_neighbour(&map);
        assert!(map.step(Direction::Right, SelectMode::Replace));

        assert!(map.step(way, SelectMode::Toggle));
        assert_eq!(map.selected, [first], "Ctrl+arrow selects nothing new");
        assert_eq!(map.cursor, Some(next), "the cursor moved");
        assert!(map.cursor_rect().is_some(), "the map rings the cursor");
        assert!(
            description(&map).contains("; at "),
            "the screen reader hears where the cursor is: {}",
            description(&map)
        );
    }

    /// Space selects the cursor as a click would; Ctrl+Space adds it to the selection, and again removes it.
    #[test]
    fn space_selects_the_cursor_and_ctrl_space_adds_or_removes_it() {
        let mut map = drawn();
        let (first, way, next) = first_and_neighbour(&map);
        assert!(map.step(Direction::Right, SelectMode::Replace));
        assert!(map.step(way, SelectMode::Toggle));

        assert!(map.select_cursor(SelectMode::Toggle));
        assert_eq!(map.selected, [first, next], "Ctrl+Space adds the cursor");
        assert!(map.select_cursor(SelectMode::Toggle));
        assert_eq!(map.selected, [first], "Ctrl+Space again removes it");
        assert!(map.select_cursor(SelectMode::Replace));
        assert_eq!(map.selected, [next], "Space selects only the cursor");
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
        let drive = map.drive.root();
        assert_ne!(folder, drive);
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
        assert_eq!(map.root(), drive);
        assert!(!map.zoom_out(), "the drive has no level above");
    }

    /// The breadcrumb: the trail runs from the drive to the zoom root; going back to a folder above keeps the levels
    /// above it and drops the rest, and the drive itself is the first level.
    #[test]
    fn the_trail_leads_down_to_the_zoom_root_and_back_to_goes_up_it() {
        let mut map = drawn();
        let (file, _, _) = first_file(&map);
        let folder = map.drive.folder_of(file.entry);
        let drive = map.drive.root();
        assert_eq!(map.trail(), [drive]);
        assert!(map.zoom_to(file.entry));
        let trail = map.trail();
        assert_eq!(trail.first(), Some(&drive));
        assert_eq!(trail.last(), Some(&folder));
        assert_eq!(trail.len(), 3, "C:\\, a top folder, one of its folders");

        assert!(map.zoom_back_to(trail[1]), "up to the top folder");
        assert_eq!(map.root(), trail[1]);
        assert!(!map.zoom_back_to(trail[1]), "already there");
        assert!(map.zoom_back_to(drive));
        assert_eq!(map.root(), drive);
        assert!(!map.zoom_out(), "back at the drive, no level is left above");
    }

    /// How many rectangles the highlight keeps undimmed.
    fn kept_files(map: &MapView) -> usize {
        map.kept()
            .map_or(0, |keep| keep.iter().filter(|&&kept| kept).count())
    }

    /// The first file of `.mp4` and the first of another extension, each at least 6 px a side (where Vignette keeps
    /// its full colour at the centre, see `every_extension_is_drawn_in_its_swatchs_colour`), with that centre pixel.
    fn mp4_and_other(map: &MapView) -> ((i32, i32), (i32, i32)) {
        const LARGE: i32 = 6;
        let centre = |mp4: bool| {
            let r = map
                .layout
                .rects()
                .iter()
                .find(|r| {
                    r.kind == RectKind::File
                        && r.rect.width() >= LARGE
                        && r.rect.height() >= LARGE
                        && map.drive.name(r.entry).ends_with(".mp4") == mp4
                })
                .expect("the fake drive draws such a file")
                .rect;
            ((r.x0 + r.x1) / 2, r.y0 + r.height() * 42 / 100)
        };
        (centre(true), centre(false))
    }

    /// § 4.4: highlighting `.mp4` draws the buffer again with every other rectangle blended toward `bg`, `Opacity.dimmed`
    /// of its colour left; the `.mp4` files keep theirs.
    #[test]
    fn a_highlight_dims_the_rest_of_the_map_in_the_buffer() {
        let mut map = drawn();
        let (kept, other) = mp4_and_other(&map);
        let before = (
            pixel_rgb(&map, kept.0, kept.1),
            pixel_rgb(&map, other.0, other.1),
        );
        map.highlight = Some(Highlight::Extension(
            Extension::of("a.mp4"),
            FileCategory::Video,
        ));
        map.paint(&colours());
        assert_eq!(
            pixel_rgb(&map, kept.0, kept.1),
            before.0,
            "the .mp4 file keeps its colour"
        );
        let bg = colours().theme.bg;
        let channel = |rgb: u32, shift: u32| ((rgb >> shift) & 0xff) as f32;
        let dimmed = pixel_rgb(&map, other.0, other.1);
        for shift in [16, 8, 0] {
            let want =
                channel(bg, shift) + (channel(before.1, shift) - channel(bg, shift)) * DIMMED;
            assert!(
                (channel(dimmed, shift) - want).abs() <= 1.0,
                "the other file, channel at bit {shift}: {dimmed:06x} from {:06x}",
                before.1
            );
        }
        map.highlight = None;
        map.paint(&colours());
        assert_eq!(
            pixel_rgb(&map, other.0, other.1),
            before.1,
            "cleared, the colour is back"
        );
    }

    /// § 4.4 and card 93: the names of the rectangles the highlight dims are faded with them, the others are not; with
    /// no highlight none is.
    #[test]
    fn the_names_fade_with_the_rectangles_the_highlight_dims() {
        let mut map = drawn();
        assert!(
            map.labels(1.0).iter().all(|label| !label.faded),
            "no highlight, no faded name"
        );
        // The category of the first named file: some names keep their colour.
        let named = map
            .placer
            .labels()
            .iter()
            .map(|place| map.layout.rects()[place.item as usize])
            .find(|r| r.kind == RectKind::File)
            .expect("a file is named");
        let category = FileCategory::ALL[usize::from(named.category)];
        map.highlight = Some(Highlight::Category(category));
        let keep = map.kept().expect("a highlight");
        let labels = map.labels(1.0);
        let placed = map.placer.labels();
        assert_eq!(placed.len(), labels.len());
        for (label, place) in labels.iter().zip(placed) {
            assert_eq!(
                label.faded, !keep[place.item as usize],
                "{}: faded only where dimmed",
                label.text
            );
        }
        assert!(labels.iter().any(|label| label.faded), "some names fade");
        assert!(
            labels.iter().any(|label| !label.faded),
            "the highlighted category's names do not"
        );
    }

    /// § 6.6: under the filters the map keeps in colour what passes them and dims the rest.
    #[test]
    fn the_filters_dim_what_they_leave_out() {
        let mut map = drawn();
        let len = map.drive.read().tree().len();
        let mut dim = FilteredTotals::default();
        dim.passed = vec![Passed::default(); len];
        let mp4 = map
            .layout
            .rects()
            .iter()
            .find(|r| r.kind == RectKind::File && map.drive.name(r.entry).ends_with(".mp4"))
            .expect("the fake drive draws an .mp4 file")
            .entry;
        dim.passed[mp4 as usize].files = 1;
        map.dim = Some(Arc::new(dim));
        let kept: Vec<u32> = map
            .kept()
            .expect("the filters dim the map")
            .iter()
            .zip(map.layout.rects())
            .filter(|&(&kept, _)| kept)
            .map(|(_, r)| r.entry)
            .collect();
        assert_eq!(kept, [mp4], "only the file that passes keeps its colour");
    }

    #[test]
    fn the_highlight_is_the_drawn_files_of_its_extension_or_category() {
        let mut map = drawn();
        let drawn_files = |wanted: &dyn Fn(&str) -> bool| {
            map.layout
                .rects()
                .iter()
                .filter(|r| r.kind == RectKind::File && wanted(&map.drive.name(r.entry)))
                .count()
        };
        let mp4 = drawn_files(&|name| name.ends_with(".mp4"));
        let images = drawn_files(&|name| category_of(name) == FileCategory::Image);
        assert!(
            mp4 > 0 && images > 0,
            "the fake drive has drawn .mp4 files and images"
        );
        assert!(map.kept().is_none(), "nothing highlighted, nothing dimmed");

        map.highlight = Some(Highlight::Extension(
            Extension::of("a.mp4"),
            FileCategory::Video,
        ));
        assert_eq!(kept_files(&map), mp4);
        map.highlight = Some(Highlight::Extension(
            Extension::of("a.mp4"),
            FileCategory::Audio,
        ));
        assert_eq!(
            kept_files(&map),
            0,
            "an extension in another category is another row"
        );
        map.highlight = Some(Highlight::Category(FileCategory::Image));
        assert_eq!(
            kept_files(&map),
            images,
            "every drawn image, whatever its extension"
        );
    }

    /// A pixel of the map as `0xRRGGBB`.
    fn pixel_rgb(map: &MapView, x: i32, y: i32) -> u32 {
        let [r, g, b, _] = map.pixels[y as usize * SIZE.0 as usize + x as usize].to_le_bytes();
        u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
    }

    /// § 2.1 «the exact shade»: a file's rectangle is drawn in the colour of its extension's swatch in the side panel,
    /// the darker and lighter shades of a category's second and third extensions too. Read where Vignette keeps the
    /// full colour: the pixel at the centre (50 % / 42 %) of a rectangle at least 6 px a side lies within a quarter of
    /// the radius, inside the 35 % that keeps it.
    #[test]
    fn every_extension_is_drawn_in_its_swatchs_colour() {
        const LARGE: i32 = 6;
        let (mut map, stats) = fake_map();
        map.size = SIZE;
        map.draw(&colours());
        let panel = FileTypes::new(&stats, Box::new(Stub));
        let (mut checked, mut shaded) = (0, 0);
        for row in 0..panel.row_count() {
            let Some(highlight @ Highlight::Extension(..)) = panel.target(row) else {
                continue;
            };
            let Some(file) = map.layout.rects().iter().find(|r| {
                r.kind == RectKind::File
                    && r.rect.width() >= LARGE
                    && r.rect.height() >= LARGE
                    && map.covered_by(highlight, r)
            }) else {
                continue;
            };
            let swatch = rgb(panel.row_data(row).expect("a row").swatch);
            let (x, y) = (
                (file.rect.x0 + file.rect.x1) / 2,
                file.rect.y0 + file.rect.height() * 42 / 100,
            );
            assert_eq!(
                pixel_rgb(&map, x, y),
                swatch,
                "{highlight:?}: the map and the panel disagree"
            );
            checked += 1;
            if file.shade != 0 {
                shaded += 1;
            }
        }
        assert!(
            checked > 1 && shaded > 0,
            "extensions checked: {checked}, of them in a lighter or darker shade: {shaded}"
        );
    }

    /// The fake names land in the categories they were made for (the core's own table), so each top folder favours its
    /// categories; and the side panel counts every file the map draws.
    #[test]
    fn the_fake_names_are_in_their_categories_and_the_panel_counts_every_file() {
        for (category, extensions) in EXTENSIONS.iter().enumerate() {
            for file in 0..extensions.len() {
                let name = file_name(file, category as u8);
                assert_eq!(category_of(&name) as usize, category, "{name}");
            }
        }
        let (map, stats) = fake_map();
        let drive = map.drive.read();
        let tree = drive.tree();
        let files = (0..tree.len() as u32)
            .filter(|&entry| !tree.is_dir(entry))
            .count();
        assert_eq!(files, TOP_FOLDERS.len() * SUBFOLDERS * FILES_PER_FOLDER);
        let counted: u64 = stats.categories.iter().map(|totals| totals.files).sum();
        assert_eq!(
            counted as usize, files,
            "the panel counts every file the map draws"
        );
    }

    /// The names are placed at the window's scale: at 300 % a name takes three times the pixels, so on the same buffer
    /// fewer rectangles have room for one (card 93: at 150 % the Kit placed them as at 100 %).
    #[test]
    fn the_names_are_placed_at_the_screens_scale() {
        let mut map = drawn();
        let at_100 = map.labels(1.0).len();
        let at_300 = map.labels(3.0).len();
        assert!(at_100 > 0, "the fake drive has names");
        assert!(
            at_300 < at_100,
            "{at_300} names at 300 %, {at_100} at 100 %"
        );
    }

    /// § 4.4 «Names»: None names nothing, Few at most 64, Many (the default) more and at most 260, All at most 700; the
    /// same choice again places nothing anew.
    #[test]
    fn the_names_choice_sets_how_many_names_the_map_gets() {
        let mut map = drawn();
        assert_eq!(map.names(), NamesMode::Many, "Many until the user chooses");
        assert!(!map.set_names(NamesMode::Many));
        let mut count = |mode| {
            map.set_names(mode);
            map.labels(1.0).len()
        };
        let (none, few, many, all) = (
            count(NamesMode::None),
            count(NamesMode::Few),
            count(NamesMode::Many),
            count(NamesMode::All),
        );
        assert_eq!(none, 0);
        assert!(few > 0 && few <= NamesMode::Few.cap(), "{few} with Few");
        assert!(
            many > few && many <= NamesMode::Many.cap(),
            "{many} with Many, {few} with Few"
        );
        assert!(
            all >= many && all <= NamesMode::All.cap(),
            "{all} with All, {many} with Many"
        );
    }

    #[test]
    fn selected_items_are_outlined_where_they_are_drawn() {
        let mut map = drawn();
        let (file, x, y) = first_file(&map);
        map.click(x, y, SelectMode::Replace);
        let rects = map.selected_rects();
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, file.rect.x0);
        assert_eq!(rects[0].width, file.rect.width());
    }

    /// The first `count` items drawn (frames aside), in the layout's order, each with a pixel in the middle of its first
    /// piece.
    fn items(map: &MapView, count: usize) -> Vec<(u32, i32, i32)> {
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
        map.click(f[1].1, f[1].2, SelectMode::Replace);
        map.click(f[3].1, f[3].2, SelectMode::Extend);
        assert_eq!(
            map.selected,
            [f[1].0, f[2].0, f[3].0],
            "from the anchor to here"
        );
        map.click(f[0].1, f[0].2, SelectMode::Extend);
        assert_eq!(
            map.selected,
            [f[0].0, f[1].0],
            "the anchor stays: backwards it is the range up to it, instead of the last"
        );
        map.click(f[4].1, f[4].2, SelectMode::Toggle);
        map.click(f[3].1, f[3].2, SelectMode::ExtendAdd);
        assert_eq!(
            map.selected,
            [f[0].0, f[1].0, f[4].0, f[3].0],
            "Ctrl+Shift adds the range from the Ctrl click's anchor"
        );
        assert!(map.zoom_to(f[0].0));
        map.draw(&colours());
        let inside = items(&map, 1);
        map.click(inside[0].1, inside[0].2, SelectMode::Extend);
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
        map.click(f[0].1, f[0].2, SelectMode::Replace);
        map.click(f[2].1, f[2].2, SelectMode::Extend);
        assert_eq!(map.selected.len(), 3);

        map.click(f[1].1, f[1].2, SelectMode::Replace);
        assert_eq!(map.selected.len(), 3, "the press keeps the selection whole");
        map.release(true);
        assert_eq!(map.selected.len(), 3, "a drag takes them all");

        map.click(f[1].1, f[1].2, SelectMode::Replace);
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
