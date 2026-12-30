//! Explore's map (`crates/ui/ui/screens/map-pane.slint`, `docs/screens.md` § 4.4, § 6.1): the events of its Treemap
//! wired to the shown drive's `map_view::MapView`, and what each change shows again: the hover alone, the outlines and
//! the table's selection, the buffer painted again for the side panel's highlight, or the whole map drawn again (a
//! resize, a zoom, a new theme, an option) with its names and its breadcrumb. A selection made in the map becomes the
//! table's (§ 6.1: one selection). The options of the header's «⋯» and «Free space» (§ 4.4 options menu) are the
//! window's, held by `ExploreApi`: every drawing reads them, `install` puts back the settings' and keeps each new choice,
//! and `set_shape`, `set_colouring` and `set_names` choose one from Rust. A folder being read again (F5, § 6.17) has
//! its box veiled with the reading's line (`show_reading`).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use diskdome_core::FilteredTotals;
use diskdome_treemap::{
    Colouring, MapSource, MapStyle, NamesMode, Rect, RectKind, Shape, Theme as MapTheme,
};
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};

use crate::explore::{self, Explore, ExploreWindow, Explorer};
use crate::explore_selection;
use crate::file_types::Look;
use crate::generated::{
    BreadcrumbItem, DriveKind, ExploreApi, FileCategory as UiCategory, MainWindow, MapColouring,
    MapNamesChoice, MapShape, MapStyle as UiStyle, TreemapLabel, TreemapLabelTier,
};
use crate::map_view::{
    Colours, EMPTY_RECT, LegendMetrics, MapOptions, MapView, SelectMode, map_direction, rect, rgb,
};
use crate::settings;
use crate::table_cells::{percent_text, size_text};

/// The options the user chooses in the map's header, as the settings keep them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapChoices {
    pub shape: Shape,
    pub colouring: MapColouring,
    pub names: NamesMode,
    pub free_space: bool,
}

/// The figures of the drive shown, bytes: its free space, drawn beside the data, and its capacity, which the free
/// space's share is of (§ 4.4 «Free space · 284 GB · 29.8 % of the drive»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveSpace {
    pub free: u64,
    pub capacity: u64,
}

/// The figures of the drive shown, asked when the map draws.
type FreeSpace = Box<dyn Fn() -> Option<DriveSpace>>;
/// Keeps a new choice of the map's options.
type Keep = Box<dyn Fn(MapChoices)>;

thread_local! {
    // shortcut: the main window's answers, one per thread as `explore`'s explorer (each test runs its own thread). The
    // free space of the drive shown, none on a folder or a network path (§ 4.4 «Only for drives»).
    static FREE_SPACE: RefCell<Option<FreeSpace>> = const { RefCell::new(None) };
    // Keeps a new choice (in the settings).
    static KEEP: RefCell<Option<Keep>> = const { RefCell::new(None) };
}

/// Puts back the map's options the settings keep in the main window, and keeps each new one there; the free space is
/// the shown tab's, for a drive.
pub fn install(window: &MainWindow) {
    show_choices(
        &window.global::<ExploreApi>(),
        choices_of(&settings::current(window)),
    );
    let weak = window.as_weak();
    use_free_space(move || {
        let window = weak.upgrade()?;
        let drive = crate::navigation::shown_drive(&window)?;
        let local = matches!(drive.kind, DriveKind::Fixed | DriveKind::Removable);
        // The tab's own figures, read by Windows off the interface's thread when the drives were listed.
        (local && drive.total > 0.0).then(|| DriveSpace {
            free: (drive.total - drive.used).max(0.0) as u64,
            capacity: drive.total as u64,
        })
    });
    let weak = window.as_weak();
    keep_choices(move |choices| {
        if let Some(window) = weak.upgrade() {
            settings::update(&window, |settings| {
                settings.map_shape = choices.shape;
                settings.map_colours = choices.colouring;
                settings.map_names = choices.names;
                settings.map_free_space = choices.free_space;
            });
        }
    });
}

/// Where the map finds the free space and the capacity of the drive shown (a test gives its own): `None` off a drive.
pub fn use_free_space(free_space: impl Fn() -> Option<DriveSpace> + 'static) {
    FREE_SPACE.set(Some(Box::new(free_space)));
}

/// What keeps a new choice of the map's options.
pub fn keep_choices(keep: impl Fn(MapChoices) + 'static) {
    KEEP.set(Some(Box::new(keep)));
}

/// The options the settings keep, as the header's choices.
pub fn choices_of(settings: &settings::Settings) -> MapChoices {
    MapChoices {
        shape: settings.map_shape,
        colouring: settings.map_colours,
        names: settings.map_names,
        free_space: settings.map_free_space,
    }
}

/// The header's choices now.
pub fn choices(api: &ExploreApi<'_>) -> MapChoices {
    MapChoices {
        shape: shape(api.get_map_shape()),
        colouring: api.get_map_colouring(),
        names: names(api.get_map_names()),
        free_space: api.get_map_free_space(),
    }
}

/// Gives the header `choices`.
fn show_choices(api: &ExploreApi<'_>, choices: MapChoices) {
    api.set_map_shape(ui_shape(choices.shape));
    api.set_map_colouring(choices.colouring);
    api.set_map_names(ui_names(choices.names));
    api.set_map_free_space(choices.free_space);
}

/// Chooses the map's shape in the main window (§ 4.4 options menu, § 4.5, § 4.7): drawn at once, and kept.
pub fn set_shape(window: &MainWindow, shape: Shape) {
    set_shape_on(window, shape);
}

/// [`set_shape`] on any window that shows Explore.
pub fn set_shape_on<C: ExploreWindow>(window: &C, shape: Shape) {
    window.api().set_map_shape(ui_shape(shape));
    chosen::<C>();
}

/// Chooses what the map's data is coloured by in the main window (§ 4.5 «Colours: Age»): drawn at once, and kept. The
/// ages count from the moment the scan shown was read (`TreeDrive::now`), whatever `now` an `Age` carries, so the map and
/// the side panel's «File ages» always agree.
pub fn set_colouring(window: &MainWindow, colouring: Colouring) {
    set_colouring_on(window, colouring);
}

/// [`set_colouring`] on any window that shows Explore.
pub fn set_colouring_on<C: ExploreWindow>(window: &C, colouring: Colouring) {
    window.api().set_map_colouring(match colouring {
        Colouring::Category => MapColouring::FileType,
        Colouring::Age { .. } => MapColouring::Age,
    });
    chosen::<C>();
}

/// Chooses how many names the map shows in the main window (§ 4.4 «Names»): drawn at once, and kept.
pub fn set_names(window: &MainWindow, names: MapNamesChoice) {
    set_names_on(window, names);
}

/// [`set_names`] on any window that shows Explore.
pub fn set_names_on<C: ExploreWindow>(window: &C, names: MapNamesChoice) {
    window.api().set_map_names(names);
    chosen::<C>();
}

/// An option was chosen (it is already in `ExploreApi`): the map of the scan shown is drawn with it, and it is kept.
fn chosen<C: ExploreWindow>() {
    let Some(explorer) = explore::explorer::<C>() else {
        return;
    };
    explorer.map_change(|map| {
        if map.size == (0, 0) {
            Show::Nothing
        } else {
            Show::Map
        }
    });
    let Some(window) = explorer.window.upgrade() else {
        return;
    };
    let choices = choices(&window.api());
    KEEP.with_borrow(|keep| {
        if let Some(keep) = keep {
            keep(choices);
        }
    });
}

/// The engine's shape of the header's.
pub fn shape(shape: MapShape) -> Shape {
    match shape {
        MapShape::Rectangles => Shape::Rectangles,
        MapShape::Rings => Shape::Rings,
        MapShape::Layers => Shape::Layers,
    }
}

fn ui_shape(shape: Shape) -> MapShape {
    match shape {
        Shape::Rectangles => MapShape::Rectangles,
        Shape::Rings => MapShape::Rings,
        Shape::Layers => MapShape::Layers,
    }
}

/// The engine's names of the header's choice.
pub fn names(names: MapNamesChoice) -> NamesMode {
    match names {
        MapNamesChoice::None => NamesMode::None,
        MapNamesChoice::Few => NamesMode::Few,
        MapNamesChoice::Many => NamesMode::Many,
        MapNamesChoice::All => NamesMode::All,
    }
}

fn ui_names(names: NamesMode) -> MapNamesChoice {
    match names {
        NamesMode::None => MapNamesChoice::None,
        NamesMode::Few => MapNamesChoice::Few,
        NamesMode::Many => MapNamesChoice::Many,
        NamesMode::All => MapNamesChoice::All,
    }
}

/// The engine's style of `Data.style`.
pub fn style(style: UiStyle) -> MapStyle {
    match style {
        UiStyle::Vignette => MapStyle::Vignette,
        UiStyle::DiagonalLight => MapStyle::DiagonalLight,
        UiStyle::Mosaic => MapStyle::Mosaic,
        UiStyle::Structure => MapStyle::Structure,
        UiStyle::Flat => MapStyle::Flat,
        UiStyle::Cushion => MapStyle::Cushion,
        UiStyle::Relief => MapStyle::Relief,
        UiStyle::Folders => MapStyle::Folders,
    }
}

/// `Data.style` of the engine's style: the settings set it.
pub fn ui_style(style: MapStyle) -> UiStyle {
    match style {
        MapStyle::Vignette => UiStyle::Vignette,
        MapStyle::DiagonalLight => UiStyle::DiagonalLight,
        MapStyle::Mosaic => UiStyle::Mosaic,
        MapStyle::Structure => UiStyle::Structure,
        MapStyle::Flat => UiStyle::Flat,
        MapStyle::Cushion => UiStyle::Cushion,
        MapStyle::Relief => UiStyle::Relief,
        MapStyle::Folders => UiStyle::Folders,
    }
}

/// What the map is drawn with: the header's options, what the scan shown allows (dates for «Colours: Age», a drive for
/// its free space, said back to the header), the style and the legend's sizes of the screen, at the window's scale.
pub(crate) fn options(api: &ExploreApi<'_>, scale: f32, map: &MapView) -> MapOptions {
    let space = FREE_SPACE.with_borrow(|free| free.as_ref().and_then(|free| free()));
    let dated = map.drive.dated();
    api.set_map_on_drive(space.is_some());
    api.set_map_dated(dated);
    MapOptions {
        shape: shape(api.get_map_shape()),
        by_age: dated && api.get_map_colouring() == MapColouring::Age,
        style: style(api.get_map_style()),
        names: names(api.get_map_names()),
        free_space: space
            .filter(|_| api.get_map_free_space())
            .map_or(0, |space| space.free),
        capacity: space.map_or(0, |space| space.capacity),
        scale,
        legend: LegendMetrics {
            row: api.get_map_legend_row(),
            swatch: api.get_map_legend_swatch(),
            gap: api.get_map_legend_gap(),
            pad: api.get_map_legend_pad(),
            least: api.get_map_legend_least(),
        },
    }
}

/// What a change of the map asks the screen to show again.
pub(crate) enum Show {
    Nothing,
    Hover,
    /// The outlines, and the table's selection.
    Selection,
    /// The buffer drawn again over the same layout, the side panel's highlight dimming the rest, and the names.
    Highlight,
    /// The buffer, the names, the breadcrumb, and everything over them.
    Map,
}

impl<C: ExploreWindow> Explorer<C> {
    /// Runs `change` on the map of the scan shown (nothing before one), then shows what it changed; a selection made in
    /// the map becomes the table's.
    pub(crate) fn map_change(&self, change: impl FnOnce(&mut MapView) -> Show) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let api = window.api();
        {
            let mut scans = self.scans.borrow_mut();
            let Some(explore) = scans.shown_mut() else {
                return;
            };
            match change(&mut explore.map) {
                Show::Nothing => return,
                Show::Hover => {
                    show_hover(&api, &explore.map);
                    repaint_outlines(&api, &window, &mut explore.map);
                    return;
                }
                show @ (Show::Selection | Show::Highlight | Show::Map) => {
                    if matches!(show, Show::Map) {
                        show_ages(&api, explore);
                    }
                    repaint(&api, &window, &mut explore.map, &show);
                }
            }
            explore.selection.set(explore.map.selected.clone());
            explore_selection::show(&api, explore);
        }
        self.notify.reset();
    }
}

/// The map's events: its size and theme, the pointer, the selection, the keys and the zoom (§ 4.4, § 6.1).
pub(crate) fn wire<C: ExploreWindow>(this: &Rc<Explorer<C>>, api: &ExploreApi<'_>) {
    let e = this.clone();
    api.on_map_resized(move |width, height| {
        e.map_change(|map| shown_if(map.resize(width, height), Show::Map));
    });
    let e = this.clone();
    api.on_map_restyled(move || {
        e.map_change(|map| {
            if map.size == (0, 0) {
                Show::Nothing
            } else {
                Show::Map
            }
        });
    });
    let e = this.clone();
    api.on_map_pointer_moved(move |x, y| {
        e.map_change(|map| {
            map.hover = map.hit(x, y);
            Show::Hover
        });
    });
    let e = this.clone();
    api.on_map_pointer_left(move || {
        e.map_change(|map| {
            map.hover = None;
            Show::Hover
        });
    });
    let e = this.clone();
    api.on_map_clicked(move |x, y, control, shift| {
        e.map_change(|map| {
            map.click(x, y, SelectMode::of(control, shift));
            Show::Selection
        });
    });
    let e = this.clone();
    api.on_map_released(move |dragged| {
        e.map_change(|map| {
            map.release(dragged);
            Show::Selection
        });
    });
    let e = this.clone();
    api.on_map_context_menu(move |x, y| {
        e.map_change(|map| {
            map.context_menu(x, y);
            Show::Selection
        });
    });
    let e = this.clone();
    api.on_map_stepped(move |direction, control, shift| {
        e.map_change(|map| {
            shown_if(
                map.step(map_direction(direction), SelectMode::of(control, shift)),
                Show::Selection,
            )
        });
    });
    let e = this.clone();
    api.on_map_cursor_selected(move |control, shift| {
        e.map_change(|map| {
            shown_if(
                map.select_cursor(SelectMode::of(control, shift)),
                Show::Selection,
            )
        });
    });
    let e = this.clone();
    api.on_map_double_clicked(move |x, y| e.map_change(|map| zoom_at(map, x, y)));
    let e = this.clone();
    api.on_map_zoomed_in_at(move |x, y| e.map_change(|map| zoom_at(map, x, y)));
    let e = this.clone();
    api.on_map_zoomed_in(move || {
        e.map_change(|map| {
            let zoomed = map
                .selected
                .first()
                .copied()
                .is_some_and(|entry| map.zoom_to(entry));
            shown_if(zoomed, Show::Map)
        });
    });
    let e = this.clone();
    api.on_map_zoomed_out(move || e.map_change(|map| shown_if(map.zoom_out(), Show::Map)));
    api.on_map_options_chosen(chosen::<C>);
    let e = this.clone();
    api.on_map_outlines_asked(move || {
        e.map_change(|map| {
            if map.outlines_stale() {
                Show::Selection
            } else {
                Show::Nothing
            }
        });
    });
    let e = this.clone();
    api.on_trail_activated(move |index| {
        e.map_change(|map| {
            let folder = crate::at(&map.trail(), index).copied();
            shown_if(
                folder.is_some_and(|folder| map.zoom_back_to(folder)),
                Show::Map,
            )
        });
    });
}

/// The side panel as the map's colours say (§ 4.5): the six age buckets with «Colours: Age» (on a scan with dates), the
/// file types otherwise. A highlight of the list it leaves goes from the map too. Explore calls it on a side panel made
/// again (a filter's file types, a new scan's), so it keeps «File ages».
pub(crate) fn show_ages(api: &ExploreApi<'_>, explore: &mut Explore) {
    let by_age = api.get_map_colouring() == MapColouring::Age && explore.map.drive.dated();
    if explore
        .types
        .set_ages(by_age.then(|| explore.map.drive.ages()))
    {
        explore.map.highlight = None;
    }
}

/// `show` when the change happened, nothing otherwise.
fn shown_if(changed: bool, show: Show) -> Show {
    if changed { show } else { Show::Nothing }
}

/// Zooms to the folder of the item at a pixel (a double click, Ctrl+wheel forward); nothing there, nothing to do.
fn zoom_at(map: &mut MapView, x: i32, y: i32) -> Show {
    let zoomed = map.item_at(x, y).is_some_and(|hit| map.zoom_to(hit.entry));
    shown_if(zoomed, Show::Map)
}

/// What the filters let through, which the map keeps in colour (§ 6.6): App 11 computes it on a worker
/// (`FilteredTotals::compute`) and hands it over.
pub type Dim = Arc<FilteredTotals>;

/// Dims what `dim` leaves out in `drive`'s map in the main window (none: nothing dimmed by the filters); drawn at once
/// when that drive is the one shown.
pub fn set_dim(drive: &str, dim: Option<Dim>) {
    set_dim_on::<MainWindow>(drive, dim);
}

/// [`set_dim`] on any window that shows Explore.
pub fn set_dim_on<C: ExploreWindow>(drive: &str, dim: Option<Dim>) {
    let Some(explorer) = explore::explorer::<C>() else {
        return;
    };
    let Some(window) = explorer.window.upgrade() else {
        return;
    };
    explorer.update(&window, drive, |explore, _| {
        explore.map.dim = dim;
        Show::Highlight
    });
}

/// What `show` asks of the map once its state changed: the buffer painted again over the same layout (a highlight, a
/// dim, the Rings' outlines), or the whole map drawn again (a resize, a zoom, an edit, an option).
pub(crate) fn repaint<C: ExploreWindow>(
    api: &ExploreApi<'_>,
    window: &C,
    map: &mut MapView,
    show: &Show,
) {
    match show {
        Show::Nothing | Show::Hover | Show::Selection => repaint_outlines(api, window, map),
        Show::Highlight => {
            let buffer = map.paint(&map_colours(api, &*window.look()));
            show_drawn(api, window, map, buffer);
        }
        Show::Map => draw(api, window, map),
    }
}

/// The buffer painted again when it no longer shows the selection or the item under the pointer: only the Rings draw
/// those into it.
fn repaint_outlines<C: ExploreWindow>(api: &ExploreApi<'_>, window: &C, map: &mut MapView) {
    if map.outlines_stale() {
        let buffer = map.paint(&map_colours(api, &*window.look()));
        api.set_map_buffer(Image::from_rgba8(buffer));
    }
}

/// The whole map drawn again at its size, with the options of the header: the buffer, the names, the item under the
/// pointer and the breadcrumb.
pub(crate) fn draw<C: ExploreWindow>(api: &ExploreApi<'_>, window: &C, map: &mut MapView) {
    map.set_options(options(api, window.window().scale_factor(), map));
    let buffer = map.draw(&map_colours(api, &*window.look()));
    show_drawn(api, window, map, buffer);
    show_hover(api, map);
    show_trail(api, map);
    show_reading(api, map);
}

/// The box of the folder being read again (F5, § 6.17), veiled over the map at the layout drawn; none without one.
pub(crate) fn show_reading(api: &ExploreApi<'_>, map: &MapView) {
    api.set_map_reading_rect(map.reading.map_or(EMPTY_RECT, |folder| map.box_of(folder)));
}

/// A buffer just drawn, and the names over it at the window's scale (faded where the buffer is dimmed), the free-space
/// block's among them.
fn show_drawn(
    api: &ExploreApi<'_>,
    window: &impl ComponentHandle,
    map: &mut MapView,
    buffer: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
) {
    api.set_map_buffer(Image::from_rgba8(buffer));
    let scale = window.window().scale_factor();
    let mut labels = map.labels(scale);
    labels.extend(free_label(api, map, scale));
    api.set_map_labels(ModelRc::new(VecModel::from(labels)));
}

/// The free space's size, and its share of the drive's capacity (not of the data scanned and the free space: the
/// space Windows keeps or the scan could not read counts in the drive too).
fn free_texts(map: &MapView) -> (String, String) {
    let options = map.options();
    (
        size_text(options.free_space as f64),
        percent_text(options.free_space, options.capacity),
    )
}

/// The free-space block's own label (§ 4.4 «Free space · 284 GB · 29.8 % of the drive», `ink-muted` on its hatch), in
/// a row at its top left; none when it is not drawn or has no room for a row.
fn free_label(api: &ExploreApi<'_>, map: &MapView, scale: f32) -> Option<TreemapLabel> {
    let block = map.free_rect()?;
    let pad = (api.get_map_legend_pad() * scale).round() as i32;
    let row = (api.get_map_legend_row() * scale).round() as i32;
    let room = Rect::new(
        block.x0 + pad,
        block.y0 + pad,
        block.x1 - pad,
        block.y0 + pad + row,
    );
    if room.x1 <= room.x0 || room.y1 > block.y1 - pad {
        return None;
    }
    let (size, share) = free_texts(map);
    Some(TreemapLabel {
        text: api.get_map_free_name(),
        detail: api.invoke_map_free_detail(SharedString::from(size), SharedString::from(share)),
        tier: TreemapLabelTier::Header,
        category: UiCategory::Other,
        rect: rect(room),
        folder: false,
        // A highlight or a filter dims the block as every item it leaves out.
        faded: map.highlight.is_some() || map.dim.is_some(),
    })
}

/// The item under the pointer: its outline, and its name, size and share of the map's root for the header; the free
/// space's name, size and share of the drive.
pub(crate) fn show_hover(api: &ExploreApi<'_>, map: &MapView) {
    api.set_map_hover_rect(map.hover.map_or(EMPTY_RECT, |hit| rect(hit.rect)));
    let (name, size, share) = map.hover.map_or_else(Default::default, |hit| {
        if hit.kind == RectKind::Free {
            let (size, share) = free_texts(map);
            return (api.get_map_free_name().to_string(), size, share);
        }
        let root = map.root();
        let drive = map.drive.read();
        let size = drive.size(hit.entry);
        (
            drive.name(hit.entry).to_owned(),
            size_text(size as f64),
            percent_text(size, drive.size(root)),
        )
    });
    api.set_hovered_name(SharedString::from(name));
    api.set_hovered_size(SharedString::from(size));
    api.set_hovered_share(SharedString::from(share));
}

/// The breadcrumb: the folders from the drive down to the map's root.
pub(crate) fn show_trail(api: &ExploreApi<'_>, map: &MapView) {
    let trail = map.trail();
    let drive = map.drive.read();
    let items: Vec<BreadcrumbItem> = trail
        .into_iter()
        .map(|folder| BreadcrumbItem {
            text: SharedString::from(drive.name(folder)),
            ..BreadcrumbItem::default()
        })
        .collect();
    api.set_trail(ModelRc::new(VecModel::from(items)));
}

/// What the screen says its theme looks like now, and the window's data colours.
pub(crate) fn map_colours(api: &ExploreApi<'_>, look: &dyn Look) -> Colours {
    let theme = MapTheme {
        bg: rgb(api.get_map_bg()),
        ink: rgb(api.get_map_ink()),
        surface: rgb(api.get_map_surface()),
        line: rgb(api.get_map_line()),
    };
    Colours::new(theme, api.get_map_dimmed(), look)
}
