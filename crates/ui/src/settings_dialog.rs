//! The Settings dialog (`crates/ui/ui/screens/settings-dialog.slint`, `docs/screens.md` § 6.10): opened by Ctrl+, and
//! the toolbar's Settings at General, or at a section by the status bar's mode and unit, the map's «Change in Settings»
//! and the scan mode line. Every choice goes through `settings::update`, which saves it and sets the same run-time
//! switches the launch sets (theme, density, units, the map's style and palette): no second copy of any of them. What
//! the window already showed in the old units or palette is drawn again (Explore's rows and map, the Overview's map).
//! «Restore the defaults» keeps what the dialog does not show: the saved filters, the recent lists, the window, Explore's
//! layout and the map's shape, colours and free space (and the saved summaries, which are not settings at all).
//! The map styles' tiles are drawn by the treemap's own renderer on a small fixed tree.

use diskdome_core::FileCategory;
use diskdome_treemap::{Fill, Layout, MapStyle, Renderer, SimpleTree};
use slint::{ComponentHandle, Image, Model, SharedString};

use crate::commands::{self, Command};
use crate::explore_map::{self, map_colours};
use crate::file_types::WindowLook;
use crate::generated::{
    DataPalette, DriveKind, DrivesApi, ExploreApi, InkTone, MainWindow, MapNamesChoice,
    OverviewApi, ScanApi, ScanMode, SettingsApi, SettingsChoice, SettingsDrive, SettingsSection,
    SettingsSwitch, Size, TableEntryKind, TableRow,
};
use crate::map_view::{self, Colours};
use crate::settings::{self, CsvSeparator, Language, SavedScanMode, Settings, ThemeChoice, Units};
use crate::table_cells::{self, cell, flat_row, set_units, size_cell, size_text};
use crate::{explore, model, navigation};

/// The controls' items, in § 6.10's order: each index the dialog hands back is a place in one of these.
const LANGUAGES: [Language; 3] = [Language::LikeWindows, Language::Italian, Language::English];
const CSV: [CsvSeparator; 4] = [
    CsvSeparator::LikeWindows,
    CsvSeparator::Comma,
    CsvSeparator::Semicolon,
    CsvSeparator::Tab,
];
const THEMES: [ThemeChoice; 3] = [
    ThemeChoice::LikeWindows,
    ThemeChoice::Dark,
    ThemeChoice::Light,
];
/// Normal, then Compact.
const DENSITIES: [bool; 2] = [false, true];
const PALETTES: [DataPalette; 3] = [DataPalette::Standard, DataPalette::Soft, DataPalette::Vivid];
const NAMES: [MapNamesChoice; 4] = [
    MapNamesChoice::None,
    MapNamesChoice::Few,
    MapNamesChoice::Many,
    MapNamesChoice::All,
];

/// The drive § 6.10's units line speaks of: «A 1 TB drive shows 931 GB».
const TB: f64 = 1e12;

/// The density preview's three rows (§ 6.10): a name, folder or file, and its size.
const PREVIEW_ROWS: [(&str, u64, bool); 3] = [
    ("Users", 310 * GB, true),
    ("Windows", 32 * GB, true),
    ("pagefile.sys", 16 * GB, false),
];
const GB: u64 = table_cells::GIB as u64;

/// The map styles' tiles: four files in two folders, each its own category and size, so every style shows its edges,
/// its gradient and, for Folders, its frames.
const PREVIEW_FILES: [(usize, FileCategory, u64); 4] = [
    (0, FileCategory::Video, 40),
    (0, FileCategory::Image, 22),
    (1, FileCategory::Code, 24),
    (1, FileCategory::Archive, 14),
];
const PREVIEW_FOLDERS: usize = 2;
/// The tree's names are never drawn: any length does.
const NAME_CHARS: u16 = 4;

/// The place of `value` among `all`, 0 when it is not there.
fn index_of<T: PartialEq>(all: &[T], value: &T) -> i32 {
    place(all.iter().position(|item| item == value))
}

/// A place found in a list of a few items as Slint's index, 0 when none.
fn place(found: Option<usize>) -> i32 {
    found.and_then(|at| i32::try_from(at).ok()).unwrap_or(0)
}

/// The item at `index` of `all`, none out of range.
fn at<T: Copy>(all: &[T], index: i32) -> Option<T> {
    usize::try_from(index)
        .ok()
        .and_then(|at| all.get(at).copied())
}

/// The mode a scan uses with `saved` (§ 6.7): the drive's index where it is offered, when recommended or chosen;
/// folder by folder otherwise.
pub fn mode_of(saved: SavedScanMode, index_offered: bool) -> ScanMode {
    match saved {
        SavedScanMode::Recommended | SavedScanMode::Index if index_offered => ScanMode::Index,
        SavedScanMode::Recommended | SavedScanMode::Index | SavedScanMode::Folders => {
            ScanMode::Folders
        }
    }
}

/// The settings as at the start (§ 6.10 «Restore the defaults»), keeping what the dialog does not show: the saved
/// filters and the recent lists (searches, folders, network paths, destinations, commands), the window and Explore's
/// layout and sort, and the map's shape, colours and free space, which its own menu sets.
pub fn restored(current: &Settings) -> Settings {
    Settings {
        map_shape: current.map_shape,
        map_colours: current.map_colours,
        map_free_space: current.map_free_space,
        tree_sort: current.tree_sort.clone(),
        window: current.window,
        explore_layout: current.explore_layout,
        saved_filters: current.saved_filters.clone(),
        ready_filters_added: current.ready_filters_added,
        recent_searches: current.recent_searches.clone(),
        recent_folders: current.recent_folders.clone(),
        recent_network: current.recent_network.clone(),
        recent_destinations: current.recent_destinations.clone(),
        recent_commands: current.recent_commands.clone(),
        ..Settings::default()
    }
}

/// Opens the dialog at `section`.
pub fn open(window: &MainWindow, section: SettingsSection) {
    window.global::<SettingsApi>().invoke_open(section);
}

/// Wires the dialog: Ctrl+, (after `commands::install`, which clears the handlers), the choices, «Restore the
/// defaults», the tiles; and gives the scans the mode the settings keep.
pub fn install(window: &MainWindow) {
    let saved = settings::current(window).scan_mode;
    let scan = window.global::<ScanApi>();
    scan.set_mode(mode_of(saved, scan.get_index_offered()));
    commands::on(
        Command::Settings,
        Box::new(|window: &MainWindow| open(window, SettingsSection::General)),
    );
    let api = window.global::<SettingsApi>();
    api.set_windows_language_known(settings::current(window).language == Language::LikeWindows);
    api.set_list_separator(SharedString::from(
        diskdome_platform::appearance::list_separator().to_string(),
    ));
    let weak = window.as_weak();
    api.on_opened(move || {
        if let Some(window) = weak.upgrade() {
            show(&window);
            draw_previews(&window);
        }
    });
    let weak = window.as_weak();
    api.on_previews_asked(move || {
        if let Some(window) = weak.upgrade() {
            draw_previews(&window);
        }
    });
    let weak = window.as_weak();
    api.on_chosen(move |choice, index| {
        if let Some(window) = weak.upgrade() {
            choose(&window, choice, index);
        }
    });
    let weak = window.as_weak();
    api.on_toggled(move |switch, on| {
        if let Some(window) = weak.upgrade() {
            settings::update(&window, |s| match switch {
                SettingsSwitch::NotifyScanEnd => s.notify_scan_end = on,
                SettingsSwitch::LiveUpdates => s.live_updates = on,
                SettingsSwitch::RescanAtLaunch => s.rescan_at_launch = on,
            });
            show(&window);
        }
    });
    let weak = window.as_weak();
    api.on_drive_toggled(move |name, shown| {
        if let Some(window) = weak.upgrade() {
            settings::update(&window, |s| {
                s.hidden_drives
                    .retain(|hidden| hidden.as_str() != name.as_str());
                if !shown {
                    s.hidden_drives.push(name.to_string());
                }
            });
            show(&window);
        }
    });
    let weak = window.as_weak();
    api.on_scan_mode_chosen(move |mode| {
        if let Some(window) = weak.upgrade() {
            window.global::<ScanApi>().set_mode(mode);
            settings::update(&window, |s| {
                s.scan_mode = match mode {
                    ScanMode::Index => SavedScanMode::Index,
                    ScanMode::Folders => SavedScanMode::Folders,
                };
            });
        }
    });
    let weak = window.as_weak();
    api.on_restore_requested(move || {
        if let Some(window) = weak.upgrade() {
            restore(&window);
        }
    });
    show(window);
    commands::refresh(window);
}

/// One of the dialog's choices: saved and applied at once.
fn choose(window: &MainWindow, choice: SettingsChoice, index: i32) {
    match choice {
        SettingsChoice::Language => {
            if let Some(language) = at(&LANGUAGES, index) {
                settings::update(window, |s| s.language = language);
            }
        }
        SettingsChoice::Units => {
            if let Some(units) = at(&Units::ALL, index) {
                settings::update(window, |s| s.units = units);
                written_again(window);
            }
        }
        SettingsChoice::Csv => {
            if let Some(csv) = at(&CSV, index) {
                settings::update(window, |s| s.csv = csv);
            }
        }
        SettingsChoice::Theme => {
            if let Some(theme) = at(&THEMES, index) {
                settings::update(window, |s| s.theme = theme);
            }
        }
        SettingsChoice::Density => {
            if let Some(compact) = at(&DENSITIES, index) {
                settings::update(window, |s| s.compact = compact);
            }
        }
        SettingsChoice::MapStyle => {
            if let Some(style) = at(&MapStyle::ALL, index) {
                settings::update(window, |s| s.map_style = style);
            }
        }
        SettingsChoice::MapPalette => {
            if let Some(palette) = at(&PALETTES, index) {
                settings::update(window, |s| s.map_palette = palette);
                repainted(window);
            }
        }
        SettingsChoice::MapNames => {
            if let Some(names) = at(&NAMES, index) {
                // The map's menu's own way: drawn at once, and kept in the settings.
                explore_map::set_names(window, names);
            }
        }
    }
    show(window);
}

/// «Restore the defaults» (§ 6.10): every setting the dialog shows back as at the start, applied at once, the tables'
/// columns included.
fn restore(window: &MainWindow) {
    settings::update(window, |s| *s = restored(s));
    let defaults = Settings::default();
    if let Some(names) = NAMES
        .iter()
        .copied()
        .find(|&names| explore_map::names(names) == defaults.map_names)
    {
        explore_map::set_names(window, names);
    }
    let explore = window.global::<ExploreApi>();
    explore.invoke_columns_restore_requested();
    explore.invoke_list_columns_restore_requested();
    let scan = window.global::<ScanApi>();
    scan.set_mode(mode_of(defaults.scan_mode, scan.get_index_offered()));
    written_again(window);
    repainted(window);
    show(window);
}

/// The sizes already shown, written again in the units now: Explore's rows and map of the drive shown.
fn written_again(window: &MainWindow) {
    if let Some(drive) = navigation::shown_drive(window) {
        explore::refresh(window, &drive.name);
    }
}

/// The maps already drawn, painted again with the palette now (the theme's ground is watched by the screens).
fn repainted(window: &MainWindow) {
    window.global::<ExploreApi>().invoke_map_restyled();
    window.global::<OverviewApi>().invoke_map_restyled();
}

/// Writes `write`'s text in `units`, then puts the units chosen back: the labels of a choice not made yet.
fn in_units(units: Units, chosen: Units, write: impl FnOnce() -> String) -> String {
    set_units(units);
    let text = write();
    set_units(chosen);
    text
}

/// The unit a size of about a gigabyte is written with: «GB», or «GiB» in binary units.
fn gigabyte_unit() -> SharedString {
    size_cell(GB, InkTone::Normal).unit
}

/// Gives the dialog the settings now, the status bar its unit, and the words that hold figures.
pub fn show(window: &MainWindow) {
    let s = settings::current(window);
    let api = window.global::<SettingsApi>();
    api.set_language(index_of(&LANGUAGES, &s.language));
    api.set_units(index_of(&Units::ALL, &s.units));
    api.set_csv(index_of(&CSV, &s.csv));
    api.set_theme(index_of(&THEMES, &s.theme));
    api.set_density(index_of(&DENSITIES, &s.compact));
    api.set_map_style(index_of(&MapStyle::ALL, &s.map_style));
    api.set_map_palette(index_of(&PALETTES, &s.map_palette));
    api.set_map_names(place(
        NAMES
            .iter()
            .position(|&names| explore_map::names(names) == s.map_names),
    ));
    api.set_notify_scan_end(s.notify_scan_end);
    api.set_live_updates(s.live_updates);
    api.set_rescan_at_launch(s.rescan_at_launch);
    api.set_explorer_entry(s.explorer_entry);
    api.set_unit_text(gigabyte_unit());
    api.set_binary_unit(SharedString::from(in_units(Units::Binary, s.units, || {
        gigabyte_unit().to_string()
    })));
    api.set_example(SharedString::from(size_text(TB)));
    api.set_drives(model(drives(window, &s.hidden_drives)));
    api.set_preview_rows(model(preview_rows()));
}

/// This PC's drives as Settings › Scan lists them: the local drives of the tabs and the drives of the «+» menu, each
/// ticked unless the settings hide it.
fn drives(window: &MainWindow, hidden: &[String]) -> Vec<SettingsDrive> {
    let api = window.global::<DrivesApi>();
    let (tabs, picker) = (api.get_tabs(), api.get_picker_drives());
    tabs.iter()
        .filter(|drive| matches!(drive.kind, DriveKind::Fixed | DriveKind::Removable))
        .chain(picker.iter())
        .map(|drive| SettingsDrive {
            shown: !hidden
                .iter()
                .any(|name| name.as_str() == drive.name.as_str()),
            drive,
        })
        .collect()
}

/// The density preview's rows, their sizes in the units now.
fn preview_rows() -> Vec<TableRow> {
    PREVIEW_ROWS
        .iter()
        .map(|&(name, bytes, folder)| TableRow {
            kind: if folder {
                TableEntryKind::Folder
            } else {
                TableEntryKind::File
            },
            ..flat_row(
                model(vec![
                    cell(name.to_owned(), InkTone::Normal),
                    size_cell(bytes, InkTone::Normal),
                ]),
                false,
            )
        })
        .collect()
}

/// The tree every style's tile shows.
fn preview_tree() -> SimpleTree {
    let mut tree = SimpleTree::new();
    let folders: Vec<u32> = (0..PREVIEW_FOLDERS)
        .map(|_| tree.add_dir(SimpleTree::ROOT, NAME_CHARS))
        .collect();
    for &(folder, category, size) in &PREVIEW_FILES {
        tree.add_file(folders[folder], size, category as u8, NAME_CHARS);
    }
    tree.finish();
    tree
}

/// `tree` laid out and drawn in `style` over `width` × `height` pixels, with the window's colours.
fn preview(
    tree: &SimpleTree,
    style: MapStyle,
    colours: &Colours,
    width: u32,
    height: u32,
) -> Image {
    let mut layout = Layout::new();
    layout.compute(
        tree,
        SimpleTree::ROOT,
        width,
        height,
        &style.layout_options(),
    );
    let mut pixels = vec![0; width as usize * height as usize];
    Renderer::new().render_by(
        &layout,
        style,
        &colours.theme,
        Fill::Category(&colours.palette),
        None,
        &mut pixels,
    );
    Image::from_rgba8(map_view::pixel_buffer(&pixels, width, height))
}

/// Draws the eight styles' tiles (§ 6.10 Appearance), at the window's scale, in the theme and palette now.
fn draw_previews(window: &MainWindow) {
    let size = window.global::<Size>();
    let scale = window.window().scale_factor();
    let pixels = |length: f32| (length * scale).round().max(1.0) as u32;
    let (width, height) = (
        pixels(size.get_option_tile_image_w()),
        pixels(size.get_option_tile_image_h()),
    );
    let colours = map_colours(
        &window.global::<ExploreApi>(),
        &WindowLook(window.as_weak()),
    );
    let tree = preview_tree();
    let tiles: Vec<Image> = MapStyle::ALL
        .iter()
        .map(|&style| preview(&tree, style, &colours, width, height))
        .collect();
    window
        .global::<SettingsApi>()
        .set_style_previews(model(tiles));
}

#[cfg(test)]
mod tests {
    use diskdome_treemap::{MapStyle, Shape};

    use super::{CSV, LANGUAGES, NAMES, PALETTES, THEMES, at, index_of, mode_of, restored};
    use crate::explore_map;
    use crate::generated::{MapColouring, ScanMode};
    use crate::settings::{
        CsvSeparator, Language, SavedFilter, SavedScanMode, SavedWindow, Settings, ThemeChoice,
        Units,
    };

    /// Restore keeps the saved filters, the recent lists, the window and the map's own options, and puts back the rest.
    #[test]
    fn restore_keeps_filters_and_recents_and_resets_the_rest() {
        let current = Settings {
            theme: ThemeChoice::Light,
            compact: true,
            units: Units::Binary,
            language: Language::English,
            map_style: MapStyle::Cushion,
            scan_mode: SavedScanMode::Folders,
            hidden_drives: vec!["D:".into()],
            map_shape: Shape::Rings,
            map_colours: MapColouring::Age,
            window: SavedWindow {
                size: Some((1500.0, 900.0)),
                maximized: true,
            },
            saved_filters: vec![SavedFilter {
                name: "Big videos".into(),
                written: "size:>1GB type:video".into(),
            }],
            ready_filters_added: true,
            recent_searches: vec!["vhdx".into()],
            recent_folders: vec![r"C:\Users\me".into()],
            ..Settings::default()
        };
        let expected = Settings {
            map_shape: Shape::Rings,
            map_colours: MapColouring::Age,
            window: current.window,
            saved_filters: current.saved_filters.clone(),
            ready_filters_added: true,
            recent_searches: current.recent_searches.clone(),
            recent_folders: current.recent_folders.clone(),
            ..Settings::default()
        };
        assert_eq!(restored(&current), expected);
    }

    /// § 6.7: the drive's index only where it is offered, whatever was saved.
    #[test]
    fn the_saved_mode_reads_the_index_only_where_offered() {
        assert_eq!(mode_of(SavedScanMode::Recommended, true), ScanMode::Index);
        assert_eq!(
            mode_of(SavedScanMode::Recommended, false),
            ScanMode::Folders
        );
        assert_eq!(mode_of(SavedScanMode::Index, true), ScanMode::Index);
        assert_eq!(mode_of(SavedScanMode::Index, false), ScanMode::Folders);
        assert_eq!(mode_of(SavedScanMode::Folders, true), ScanMode::Folders);
    }

    /// § 6.10's orders, first the default: an index from the dialog is the choice the user saw.
    #[test]
    fn the_controls_list_the_defaults_first() {
        let defaults = Settings::default();
        assert_eq!(index_of(&LANGUAGES, &defaults.language), 0);
        assert_eq!(index_of(&THEMES, &defaults.theme), 0);
        assert_eq!(index_of(&CSV, &defaults.csv), 0);
        assert_eq!(index_of(&PALETTES, &defaults.map_palette), 0);
        assert_eq!(at(&CSV, 3), Some(CsvSeparator::Tab));
        assert_eq!(at(&CSV, 4), None);
        assert_eq!(at(&CSV, -1), None);
        assert_eq!(
            NAMES.map(explore_map::names),
            diskdome_treemap::NamesMode::ALL,
            "None · Few · Many · All"
        );
    }
}
