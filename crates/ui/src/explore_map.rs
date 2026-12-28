//! Explore's map (`crates/ui/ui/screens/map-pane.slint`, `docs/screens.md` § 4.4, § 6.1): the events of its Treemap
//! wired to the shown drive's `map_view::MapView`, and what each change shows again: the hover alone, the outlines and
//! the table's selection, the buffer painted again for the side panel's highlight, or the whole map drawn again (a
//! resize, a zoom, a new theme) with its names and its breadcrumb. A selection made in the map becomes the table's (§ 6.1:
//! one selection).

use std::rc::Rc;

use diskdome_treemap::{MapSource, Theme as MapTheme};
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};

use crate::explore::{ExploreWindow, Explorer};
use crate::explore_selection;
use crate::file_types::Look;
use crate::generated::{BreadcrumbItem, ExploreApi};
use crate::map_view::{Colours, EMPTY_RECT, MapView, map_direction, rect, rgb};
use crate::table_cells::{percent_text, size_text};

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
                    return;
                }
                Show::Selection => {}
                Show::Highlight => {
                    let buffer = explore.map.paint(&map_colours(&api, &*window.look()));
                    show_drawn(&api, &window, &mut explore.map, buffer);
                }
                Show::Map => draw(&api, &window, &mut explore.map),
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
            map.click(x, y, control, shift);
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
                map.step(map_direction(direction), control, shift),
                Show::Selection,
            )
        });
    });
    let e = this.clone();
    api.on_map_cursor_selected(move |control, shift| {
        e.map_change(|map| shown_if(map.select_cursor(control, shift), Show::Selection));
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
    let e = this.clone();
    api.on_trail_activated(move |index| {
        e.map_change(|map| {
            let folder = usize::try_from(index)
                .ok()
                .and_then(|at| map.trail().get(at).copied());
            shown_if(
                folder.is_some_and(|folder| map.zoom_back_to(folder)),
                Show::Map,
            )
        });
    });
}

/// `show` when the change happened, nothing otherwise.
fn shown_if(changed: bool, show: Show) -> Show {
    if changed { show } else { Show::Nothing }
}

/// Zooms to the folder of the item at a pixel (a double click, Ctrl+wheel forward); nothing there, nothing to do.
fn zoom_at(map: &mut MapView, x: i32, y: i32) -> Show {
    let zoomed = map.hit(x, y).is_some_and(|hit| map.zoom_to(hit.entry));
    shown_if(zoomed, Show::Map)
}

/// The whole map drawn again at its size: the buffer, the names, the item under the pointer and the breadcrumb.
pub(crate) fn draw<C: ExploreWindow>(api: &ExploreApi<'_>, window: &C, map: &mut MapView) {
    let buffer = map.draw(&map_colours(api, &*window.look()));
    show_drawn(api, window, map, buffer);
    show_hover(api, map);
    show_trail(api, map);
}

/// A buffer just drawn, and the names over it at the window's scale (faded where the buffer is dimmed).
fn show_drawn(
    api: &ExploreApi<'_>,
    window: &impl ComponentHandle,
    map: &mut MapView,
    buffer: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
) {
    api.set_map_buffer(Image::from_rgba8(buffer));
    let labels = map.labels(window.window().scale_factor());
    api.set_map_labels(ModelRc::new(VecModel::from(labels)));
}

/// The item under the pointer: its outline, and its name, size and share of the map's root for the header.
pub(crate) fn show_hover(api: &ExploreApi<'_>, map: &MapView) {
    api.set_map_hover_rect(map.hover.map_or(EMPTY_RECT, |hit| rect(hit.rect)));
    let (name, size, share) = map.hover.map_or_else(Default::default, |hit| {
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
fn map_colours(api: &ExploreApi<'_>, look: &dyn Look) -> Colours {
    let theme = MapTheme {
        bg: rgb(api.get_map_bg()),
        ink: rgb(api.get_map_ink()),
        surface: rgb(api.get_map_surface()),
        line: rgb(api.get_map_line()),
    };
    Colours::new(theme, api.get_map_dimmed(), look)
}
