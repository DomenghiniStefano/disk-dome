//! The Treemap off screen (`crates/dome-ui/ui/components/treemap/treemap.slint`, § 4.4, § 6.2), on its test window
//! `KitTreemapHarness`, fed with a small generated buffer: the buffer is drawn pixel for pixel from the top left, never
//! scaled; the component reports its size in physical pixels; the hover outline (1 px), the selection outline (2 px
//! with a 1 px `bg` halo) and the names are drawn where the rectangles say, a faded one fading with the map (the app
//! dims the buffer); the pointer reports buffer pixels (move, leave, click with its modifiers, double click, right
//! click); Enter, Backspace, Alt+↑, the Menu key and Shift+F10 are reported, the focus frame shows only for the
//! keyboard; a disabled map does nothing. Ctrl+wheel zooms in at the pointer and out, a notch at a time (small moves
//! add up), a plain wheel does not; a release says whether the press moved past `drag-start`; the cursor the app gives
//! wears the focus ring while the keyboard moves (and the map's own focus frame goes), inside the map's edge where the
//! cursor reaches it, Space asks to select it with its modifiers, and the Menu key opens the menu at it. A box being
//! read again is veiled by `bg` with an `accent` line along its top as wide as the reading's progress.
//!
//! The accessible role and label (`image`, `label`, `description`) have no off-screen reader to ask: they are read in
//! the source.

use crate::generated::{
    FileCategory, KitTreemapHarness, Theme, TreemapDirection, TreemapLabel, TreemapLabelTier,
    TreemapRect,
};
use dome_ui_headless::Headless;
use dome_ui_headless::pixels::{near, near_within, over, rgba};
use dome_ui_headless::waits::{INTO_BASE, PAST_BASE, PAST_DOUBLE_CLICK};
use slint::platform::{Key, WindowEvent};
use slint::{
    ComponentHandle, Image, ModelRc, PhysicalSize, Rgba8Pixel, SharedPixelBuffer, SharedString,
    VecModel,
};

dome_ui_harness::test_window!("kit-treemap-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// The harness's geometry, from the tokens it is built with (normal density).
/// `space-48`: the map's left and top.
const MARGIN: f32 = 48.0;
/// `dialog-sm` and its three quarters: the map's size in pixels at scale 1.
const MAP_W: i32 = 400;
const MAP_H: i32 = 300;

// What the test draws into the buffer: red on the left half, blue on the right half.
const RED: [u8; 4] = [200, 40, 40, 255];
const BLUE: [u8; 4] = [40, 40, 200, 255];
const GREEN: [u8; 4] = [40, 200, 40, 255];
const HALF: i32 = MAP_W / 2;
/// `Opacity.reading` and `Border.border-reading`: the veil over a box being read again, and its line's thickness.
const READING: f32 = 0.40;
const READING_LINE: i32 = 2;
/// A drag of the window's corner as the tests make it: the scale grows by `SCALE_STEP` a step, both sizes with it.
const DRAG_STEPS: i32 = 5;
const SCALE_STEP: f32 = 0.125;
/// A veil's opacity becomes an alpha the renderer rounds once more than a plain blend.
const VEIL_TOLERANCE: u8 = 3;

/// Changes the window's scale factor and keeps its physical size, which the headless buffer is made for.
fn set_scale(harness: &KitTreemapHarness, scale_factor: f32) {
    let window = harness.window();
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    window.set_size(PhysicalSize::new(WIDTH, HEIGHT));
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> TreemapRect {
    TreemapRect {
        x,
        y,
        width,
        height,
    }
}

/// A buffer of `width` × `height`: `left` up to column `HALF`, `right` after it.
fn buffer(width: i32, height: i32, left: [u8; 4], right: [u8; 4]) -> Image {
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, height as u32);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let c = if (i as i32 % width) < HALF {
            left
        } else {
            right
        };
        *pixel = Rgba8Pixel::new(c[0], c[1], c[2], c[3]);
    }
    Image::from_rgba8(pixels)
}

fn rects(list: &[TreemapRect]) -> ModelRc<TreemapRect> {
    ModelRc::new(VecModel::from(list.to_vec()))
}

/// The window's pixel at the map's `(x, y)`.
fn at(headless: &Headless, x: i32, y: i32) -> [u8; 4] {
    headless.pixel((MARGIN as i32 + x) as usize, (MARGIN as i32 + y) as usize)
}

/// A point of the map as the window's.
fn point(x: i32, y: i32) -> (f32, f32) {
    (MARGIN + x as f32, MARGIN + y as f32)
}

/// The first and last column of the map's `columns` where something stands out from the buffer's red, in `rows`.
fn ink_in(
    headless: &Headless,
    columns: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
) -> Option<(usize, usize)> {
    let origin = MARGIN as usize;
    headless.ink_columns(
        origin + columns.start..origin + columns.end,
        origin + rows.start..origin + rows.end,
        RED,
    )
}

fn assert_pixel(headless: &Headless, x: i32, y: i32, expected: [u8; 4], what: &str) {
    let got = at(headless, x, y);
    assert!(
        near(got, expected),
        "{what}: at ({x}, {y}) {got:?}, not {expected:?}"
    );
}

/// The test window with the map filled: red on the left half, blue on the right.
fn open_with_halves() -> (Headless, KitTreemapHarness) {
    let (mut headless, harness) = open();
    harness.set_buffer(buffer(MAP_W, MAP_H, RED, BLUE));
    headless.settle();
    (headless, harness)
}

/// A name of the map, not a folder's.
fn label(text: &str, detail: &str, tier: TreemapLabelTier, rect: TreemapRect) -> TreemapLabel {
    TreemapLabel {
        text: SharedString::from(text),
        detail: SharedString::from(detail),
        tier,
        category: FileCategory::Other,
        rect,
        folder: false,
        faded: false,
    }
}

/// The halved map with three names: one in the `name-size` tier, one too long and one too tall for their rectangles.
fn open_with_labels() -> (Headless, KitTreemapHarness) {
    let (mut headless, harness) = open_with_halves();
    harness.set_labels(ModelRc::new(VecModel::from(vec![
        label(
            "Documents",
            "1.2 GB",
            TreemapLabelTier::NameSize,
            rect(10, 10, 120, 32),
        ),
        label(
            "A very long name that cannot fit",
            "",
            TreemapLabelTier::Name,
            rect(10, 100, 40, 13),
        ),
        // Shorter than its own lines (a fallback font's, or a rectangle too small): the text stays inside.
        label(
            "Documents",
            "1.2 GB",
            TreemapLabelTier::NameSize,
            rect(10, 150, 100, 8),
        ),
    ])));
    headless.settle();
    (headless, harness)
}

/// A click gives the map the focus, then a right click asks for its menu once.
fn click_then_right_click(headless: &mut Headless) {
    let (x, y) = point(120, 80);
    headless.click(x, y);
    headless.settle();
    headless.wait(PAST_DOUBLE_CLICK);
    let (mx, my) = point(50, 60);
    headless.right_click(mx, my);
    headless.settle();
}

/// The geometry the numbers of these tests are computed from, and the size reported in physical pixels.
#[test]
fn the_map_reports_its_first_size() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_margin(), MARGIN);
    assert_eq!(harness.get_map_width(), MAP_W as f32);
    assert_eq!(harness.get_map_height(), MAP_H as f32);
    assert_eq!(harness.get_pixel_width(), MAP_W);
    assert_eq!(harness.get_pixel_height(), MAP_H);
    assert_eq!(
        (harness.get_resized_width(), harness.get_resized_height()),
        (MAP_W, MAP_H),
        "the first size is reported"
    );
}

/// At twice the scale the same map is twice the pixels, and the app is told.
#[test]
fn a_new_scale_reports_the_size_in_physical_pixels() {
    let (mut headless, harness) = open();
    set_scale(&harness, 2.0);
    headless.settle();
    assert_eq!(
        (harness.get_pixel_width(), harness.get_pixel_height()),
        (MAP_W * 2, MAP_H * 2),
        "the size is in physical pixels"
    );
    assert_eq!(
        (harness.get_resized_width(), harness.get_resized_height()),
        (MAP_W * 2, MAP_H * 2),
        "a new scale reports the new size"
    );
    set_scale(&harness, 1.0);
    headless.settle();
    assert_eq!(harness.get_pixel_width(), MAP_W);
}

/// Both sizes changing at once (a window's corner dragged, here a growing scale) are said once per step, together: the
/// app draws once per step, not once per size.
#[test]
fn each_step_of_a_drag_is_reported_once_with_both_sizes() {
    let (mut headless, harness) = open_with_halves();
    let before = harness.get_resizes();
    for step in 1..=DRAG_STEPS {
        set_scale(&harness, 1.0 + step as f32 * SCALE_STEP);
        headless.settle();
    }
    assert_eq!(harness.get_resizes() - before, DRAG_STEPS, "one report a step");
    assert_eq!(
        (harness.get_resized_width(), harness.get_resized_height()),
        (harness.get_pixel_width(), harness.get_pixel_height()),
        "both new sizes in it"
    );
}

/// The point 60 × 40 logical px into the map is pixel 120 × 80, and the hover outline (1 logical px) is 2 pixels wide.
#[test]
fn at_twice_the_scale_the_pointer_and_the_overlays_are_in_physical_pixels() {
    let (mut headless, harness) = open();
    let hover = rgba(harness.global::<Theme>().get_data_hover());
    set_scale(&harness, 2.0);
    headless.settle();
    harness.set_buffer(buffer(MAP_W, MAP_H, RED, BLUE));
    harness.set_hover_rect(rect(20, 20, 60, 40));
    headless.settle();
    headless.hover(MARGIN + 60.0, MARGIN + 40.0);
    headless.settle();
    assert_eq!((harness.get_moved_x(), harness.get_moved_y()), (120, 80));
    let origin = (2.0 * MARGIN) as usize;
    let drawn = |x: usize, y: usize| headless.pixel(origin + x, origin + y);
    assert!(
        near(drawn(20, 40), hover) && near(drawn(21, 40), hover),
        "hover, 2 px at twice the scale"
    );
    assert!(
        near(drawn(22, 40), RED) && near(drawn(19, 40), RED),
        "hover, only 2 px"
    );
}

/// From the top left, never scaled: a smaller buffer leaves `bg`, a full one fills the map.
#[test]
fn the_buffer_is_drawn_from_the_top_left_at_its_own_size() {
    let (mut headless, harness) = open();
    let bg = rgba(harness.global::<Theme>().get_bg());
    harness.set_buffer(buffer(100, 50, GREEN, GREEN));
    headless.settle();
    assert_pixel(&headless, 50, 25, GREEN, "inside a small buffer");
    assert_pixel(&headless, 150, 25, bg, "beside a small buffer");
    assert_pixel(&headless, 50, 75, bg, "under a small buffer");
    harness.set_buffer(buffer(MAP_W, MAP_H, RED, BLUE));
    headless.settle();
    assert_pixel(&headless, 10, 10, RED, "the left half");
    assert_pixel(&headless, HALF + 10, 10, BLUE, "the right half");
    assert_pixel(&headless, HALF - 1, 10, RED, "the last left column");
    assert_pixel(&headless, HALF, 10, BLUE, "the first right column");
}

/// 1 px of `ink` inside the rectangle's edge.
#[test]
fn the_hover_rectangle_is_outlined_with_1_px_of_ink() {
    let (mut headless, harness) = open_with_halves();
    let hover = rgba(harness.global::<Theme>().get_data_hover());
    harness.set_hover_rect(rect(20, 20, 60, 40));
    headless.settle();
    assert_pixel(&headless, 20, 40, hover, "hover, left edge");
    assert_pixel(&headless, 79, 40, hover, "hover, right edge");
    assert_pixel(&headless, 50, 20, hover, "hover, top edge");
    assert_pixel(&headless, 50, 59, hover, "hover, bottom edge");
    assert_pixel(&headless, 21, 40, RED, "hover, inside the edge");
    assert_pixel(&headless, 19, 40, RED, "hover, outside the edge");
    assert_pixel(&headless, 80, 40, RED, "hover, past the right edge");
    assert_pixel(&headless, 50, 60, RED, "hover, past the bottom edge");
    harness.set_hover_rect(rect(0, 0, 0, 0));
    headless.settle();
    assert_pixel(&headless, 20, 40, RED, "no hover rectangle draws nothing");
}

/// 2 px of `ink` inside the edge, a 1 px `bg` halo just outside; one for each rectangle.
#[test]
fn each_selected_rectangle_is_outlined_with_2_px_of_ink_and_a_bg_halo() {
    let (mut headless, harness) = open_with_halves();
    let outline = rgba(harness.global::<Theme>().get_data_selection());
    let halo = rgba(harness.global::<Theme>().get_bg());
    harness.set_selected_rects(rects(&[rect(100, 100, 80, 50), rect(220, 100, 40, 40)]));
    headless.settle();
    for (x, y, expected, what) in [
        (100, 120, outline, "left edge"),
        (101, 120, outline, "left edge, second pixel"),
        (102, 120, RED, "inside the outline"),
        (99, 120, halo, "left halo"),
        (98, 120, RED, "outside the halo"),
        (178, 120, outline, "right edge, second pixel"),
        (179, 120, outline, "right edge"),
        (180, 120, halo, "right halo"),
        (140, 100, outline, "top edge"),
        (140, 101, outline, "top edge, second pixel"),
        (140, 102, RED, "under the top outline"),
        (140, 99, halo, "top halo"),
        (140, 149, outline, "bottom edge"),
        (140, 150, halo, "bottom halo"),
        (220, 120, outline, "the second rectangle's edge"),
        (219, 120, halo, "the second rectangle's halo"),
        (240, 120, BLUE, "inside the second rectangle"),
    ] {
        assert_pixel(&headless, x, y, expected, &format!("selection, {what}"));
    }
    harness.set_selected_rects(rects(&[]));
    headless.settle();
    assert_pixel(&headless, 100, 120, RED, "an empty selection draws nothing");
}

/// Ink on the colour, inside the rectangle; the `name-size` tier has a second line.
#[test]
fn a_name_and_its_size_are_drawn_inside_their_rectangle() {
    let (headless, _harness) = open_with_labels();
    assert!(
        ink_in(&headless, 10..130, 10..26).is_some(),
        "the name is drawn in its rectangle"
    );
    assert!(
        ink_in(&headless, 10..130, 26..42).is_some(),
        "the size is drawn on the second line"
    );
    assert!(
        ink_in(&headless, 131..190, 5..45).is_none()
            && ink_in(&headless, 10..130, 42..60).is_none(),
        "nothing is drawn outside the rectangle"
    );
}

#[test]
fn a_name_too_long_for_its_rectangle_stops_at_its_edge() {
    let (headless, _harness) = open_with_labels();
    let (_, last) = ink_in(&headless, 10..190, 100..113).expect("the long name is drawn");
    assert!(
        last < MARGIN as usize + 50,
        "a name too long for its rectangle stops at its edge (elided or clipped), ends at {last}"
    );
}

#[test]
fn a_name_taller_than_its_rectangle_is_clipped_to_it() {
    let (headless, _harness) = open_with_labels();
    assert!(
        ink_in(&headless, 10..110, 150..158).is_some()
            && ink_in(&headless, 10..110, 158..190).is_none(),
        "a name taller than its rectangle is clipped to it"
    );
}

#[test]
fn taking_the_labels_away_takes_the_names_away() {
    let (mut headless, harness) = open_with_labels();
    harness.set_labels(ModelRc::new(VecModel::from(Vec::<TreemapLabel>::new())));
    headless.settle();
    assert!(
        ink_in(&headless, 10..190, 5..190).is_none(),
        "no labels, no names"
    );
}

#[test]
fn the_pointer_reports_buffer_pixels_and_leaving_the_map() {
    let (mut headless, harness) = open_with_halves();
    let (x, y) = point(120, 80);
    headless.hover(x, y);
    headless.settle();
    assert_eq!((harness.get_moved_x(), harness.get_moved_y()), (120, 80));
    assert_eq!(harness.get_lefts(), 0);
    headless.hover(MARGIN / 2.0, MARGIN / 2.0);
    headless.settle();
    assert_eq!(harness.get_lefts(), 1, "leaving the map is reported");
}

/// One `clicked` each.
#[test]
fn a_click_reports_its_pixel_and_modifiers_and_takes_the_focus() {
    let (mut headless, harness) = open_with_halves();
    let (x, y) = point(120, 80);
    headless.click(x, y);
    headless.settle();
    assert_eq!(harness.get_clicks(), 1);
    assert_eq!((harness.get_click_x(), harness.get_click_y()), (120, 80));
    assert!(!harness.get_click_control() && !harness.get_click_shift());
    assert!(harness.get_focused(), "a click gives the map the focus");
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click_with(Key::Control, x, y);
    headless.settle();
    assert_eq!(harness.get_clicks(), 2);
    assert!(harness.get_click_control() && !harness.get_click_shift());
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click_with(Key::Shift, x, y);
    headless.settle();
    assert_eq!(harness.get_clicks(), 3);
    assert!(harness.get_click_shift() && !harness.get_click_control());
}

#[test]
fn a_double_click_reports_its_pixel_after_two_clicks() {
    let (mut headless, harness) = open_with_halves();
    let before = harness.get_clicks();
    let (dx, dy) = point(300, 200);
    headless.double_click(dx, dy);
    headless.settle();
    assert_eq!(harness.get_double_clicks(), 1);
    assert_eq!((harness.get_double_x(), harness.get_double_y()), (300, 200));
    assert_eq!(harness.get_clicks(), before + 2);
}

#[test]
fn a_right_click_asks_for_the_menu_and_selects_nothing() {
    let (mut headless, harness) = open_with_halves();
    // Two clicks first, so the count shows the right button adds none.
    let before = harness.get_clicks();
    let (dx, dy) = point(300, 200);
    headless.double_click(dx, dy);
    headless.settle();
    headless.wait(PAST_DOUBLE_CLICK);
    let (mx, my) = point(50, 60);
    headless.right_click(mx, my);
    headless.settle();
    assert_eq!(harness.get_menus(), 1);
    assert_eq!((harness.get_menu_x(), harness.get_menu_y()), (50, 60));
    assert_eq!(
        harness.get_clicks(),
        before + 2,
        "the right button does not select"
    );
}

/// A mouse press hides the focus frame, a key shows it.
#[test]
fn the_focus_frame_shows_only_for_the_keyboard() {
    let (mut headless, harness) = open_with_halves();
    let focus = rgba(harness.global::<Theme>().get_focus());
    let (x, y) = point(120, 80);
    headless.click(x, y);
    headless.settle();
    assert_pixel(&headless, 0, 150, RED, "no focus frame after the mouse");
    headless.press_key(Key::Return);
    headless.settle();
    assert_pixel(&headless, 0, 150, focus, "the focus frame, left edge");
    assert_pixel(&headless, 1, 150, focus, "the focus frame is 2 px");
    assert_pixel(&headless, 2, 150, RED, "inside the focus frame");
    assert_pixel(
        &headless,
        MAP_W - 1,
        150,
        focus,
        "the focus frame, right edge",
    );
    assert_pixel(
        &headless,
        100,
        MAP_H - 1,
        focus,
        "the focus frame, bottom edge",
    );
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click(x, y);
    headless.settle();
    assert_pixel(&headless, 0, 150, RED, "the frame goes with the mouse");
}

#[test]
fn enter_zooms_in_and_backspace_or_alt_up_go_up_a_level() {
    let (mut headless, harness) = open_with_halves();
    let (x, y) = point(120, 80);
    headless.click(x, y);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_zoomed_in(), 1, "Enter zooms in");
    headless.press_key(Key::Backspace);
    headless.settle();
    assert_eq!(harness.get_zoomed_out(), 1, "Backspace goes up a level");
    headless.press_key_with(Key::Alt, Key::UpArrow);
    headless.settle();
    assert_eq!(harness.get_zoomed_out(), 2, "Alt+Up goes up a level");
}

#[test]
fn other_keys_are_left_to_the_window() {
    let (mut headless, harness) = open_with_halves();
    // One menu, one zoom in and two levels up first, so the counts show the other keys add nothing.
    click_then_right_click(&mut headless);
    headless.press_key(Key::Return);
    headless.press_key(Key::Backspace);
    headless.press_key_with(Key::Alt, Key::UpArrow);
    headless.settle();
    headless.press_key(Key::Home);
    headless.type_text("a");
    // § 6.2: Alt+Enter is Windows Properties, the window's, not a zoom.
    headless.press_key_with(Key::Alt, Key::Return);
    headless.settle();
    assert_eq!(
        (
            harness.get_zoomed_out(),
            harness.get_zoomed_in(),
            harness.get_menus()
        ),
        (2, 1, 1),
        "other keys do nothing on the map"
    );
    assert_eq!(
        harness.get_window_keys(),
        3,
        "Home, «a» and Alt+Enter reach the window"
    );
}

/// At the middle of the first selected rectangle, or of the map.
#[test]
fn the_menu_key_and_shift_f10_ask_for_the_menu_in_the_middle() {
    let (mut headless, harness) = open_with_halves();
    // One right click first: it is the first of the menus counted.
    click_then_right_click(&mut headless);
    headless.press_key(Key::Menu);
    headless.settle();
    assert_eq!(
        (
            harness.get_menus(),
            harness.get_menu_x(),
            harness.get_menu_y()
        ),
        (2, MAP_W / 2, MAP_H / 2),
        "with nothing selected, the middle of the map"
    );
    harness.set_selected_rects(rects(&[rect(100, 100, 80, 50), rect(220, 100, 40, 40)]));
    headless.settle();
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    assert_eq!(
        (
            harness.get_menus(),
            harness.get_menu_x(),
            harness.get_menu_y()
        ),
        (3, 140, 125),
        "with a selection, the middle of its first rectangle"
    );
}

#[test]
fn a_disabled_map_takes_no_pointer_and_no_keys() {
    let (mut headless, harness) = open_with_halves();
    let (x, y) = point(120, 80);
    // Focused while still enabled, so Enter would reach it.
    headless.click(x, y);
    headless.settle();
    harness.set_enabled(false);
    headless.settle();
    let (clicks, menus, zoomed) = (
        harness.get_clicks(),
        harness.get_menus(),
        harness.get_zoomed_in(),
    );
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click(x, y);
    headless.right_click(x, y);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (
            harness.get_clicks(),
            harness.get_menus(),
            harness.get_zoomed_in()
        ),
        (clicks, menus, zoomed),
        "a disabled map reports nothing"
    );
}

/// The test window shown, at scale 1.
fn open() -> (Headless, KitTreemapHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTreemapHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    assert_eq!(harness.get_margin(), MARGIN);
    (headless, harness)
}

/// `wheel-notch`: one notch of a mouse wheel as Slint reports it.
const NOTCH: f32 = 60.0;
/// Less than `drag-start` (4 px), and more.
const JITTER: f32 = 2.0;
const DRAG: f32 = 100.0;
const STEPS: u32 = 8;

#[test]
fn ctrl_wheel_zooms_by_notches_and_a_plain_wheel_is_left_to_the_page() {
    let (mut headless, harness) = open();
    let (x, y) = point(100, 50);
    let zooms =
        |harness: &KitTreemapHarness| (harness.get_zoomed_in_at(), harness.get_zoomed_out());

    headless.wheel_burst(x, y, NOTCH, 2);
    headless.settle();
    assert_eq!(zooms(&harness), (0, 0), "a plain wheel does not zoom");

    headless.wheel_with(Key::Control, x, y, NOTCH);
    headless.settle();
    assert_eq!(zooms(&harness), (1, 0), "Ctrl+wheel forward zooms in");
    assert_eq!(
        (harness.get_zoom_x(), harness.get_zoom_y()),
        (100, 50),
        "at the pixel under the pointer"
    );
    headless.wheel_with(Key::Control, x, y, -NOTCH);
    headless.settle();
    assert_eq!(zooms(&harness), (1, 1), "Ctrl+wheel back zooms out");

    // A touchpad's small moves add up to a notch: a third of one twice does nothing, the third time zooms.
    for _ in 0..2 {
        headless.wheel_with(Key::Control, x, y, NOTCH / 3.0);
        headless.settle();
    }
    assert_eq!(zooms(&harness), (1, 1), "less than a notch does not zoom");
    headless.wheel_with(Key::Control, x, y, NOTCH / 3.0);
    headless.settle();
    assert_eq!(zooms(&harness), (2, 1), "the third makes a notch");

    harness.set_enabled(false);
    headless.settle();
    headless.wheel_with(Key::Control, x, y, NOTCH);
    headless.wheel_with(Key::Control, x, y, -NOTCH);
    headless.settle();
    assert_eq!(zooms(&harness), (2, 1), "a disabled map does not zoom");
}

#[test]
fn a_release_says_whether_the_press_became_a_drag() {
    let (mut headless, harness) = open();
    let (x, y) = point(50, 50);

    headless.click(x, y);
    headless.settle();
    assert_eq!(harness.get_clicks(), 1, "the press is reported");
    assert_eq!(
        (harness.get_releases(), harness.get_release_dragged()),
        (1, false),
        "a click is no drag"
    );

    headless.wait(PAST_DOUBLE_CLICK);
    headless.drag((x, y), (x + DRAG, y), STEPS);
    headless.settle();
    assert_eq!(
        (
            harness.get_clicks(),
            harness.get_releases(),
            harness.get_release_dragged()
        ),
        (2, 2, true),
        "a press that moves past `drag-start` is a drag"
    );

    // A hand that shakes under `drag-start` still clicks.
    headless.wait(PAST_DOUBLE_CLICK);
    headless.press(x, y);
    headless.frame();
    headless.sweep((x, y), (x + JITTER, y + JITTER), STEPS);
    headless.release(x + JITTER, y + JITTER);
    headless.settle();
    assert_eq!(
        (harness.get_releases(), harness.get_release_dragged()),
        (3, false),
        "a move under `drag-start` is no drag"
    );
}

/// The last column of ink on the map's rows `rows` once `labels` alone are drawn.
fn ink_end_with(
    headless: &mut Headless,
    harness: &KitTreemapHarness,
    labels: Vec<TreemapLabel>,
    rows: std::ops::Range<usize>,
) -> usize {
    harness.set_labels(ModelRc::new(VecModel::from(labels)));
    headless.settle();
    ink_in(headless, 0..HALF as usize, rows).map_or(0, |(_, last)| last)
}

/// § 4.4, Folders: a folder's header says its name and its size on one line, the size after the name.
#[test]
fn a_folders_header_says_its_size_after_its_name_on_one_line() {
    let (mut headless, harness) = open_with_halves();
    let line = rect(10, 200, 180, 16);
    let header = |detail| {
        vec![label(
            "Documents",
            detail,
            TreemapLabelTier::Header,
            line.clone(),
        )]
    };
    let name_alone = ink_end_with(&mut headless, &harness, header(""), 200..216);
    let with_size = ink_end_with(&mut headless, &harness, header("1.2 GB"), 200..216);
    assert!(
        with_size > name_alone + 10,
        "the size follows the name on its line: {name_alone} then {with_size}"
    );
}

/// § 4.4 «Names»: a folder's name is led by the folder icon (`icon-sm`, 12 px, then 2 px).
#[test]
fn a_folders_name_is_led_by_the_folder_icon() {
    let (mut headless, harness) = open_with_halves();
    let named = |folder| {
        vec![TreemapLabel {
            folder,
            ..label("Music", "", TreemapLabelTier::Name, rect(10, 200, 180, 16))
        }]
    };
    let file = ink_end_with(&mut headless, &harness, named(false), 200..216);
    let folder = ink_end_with(&mut headless, &harness, named(true), 200..216);
    assert!(
        folder >= file + 12,
        "the name moves past the icon: {file} then {folder}"
    );
}

/// How far the pixel of the map's `columns` × `rows` farthest from the buffer's red is from it: the strength of the
/// ink drawn there.
fn ink_strength(
    headless: &Headless,
    columns: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
) -> u32 {
    let origin = MARGIN as usize;
    headless
        .pixels_in(
            origin + columns.start..origin + columns.end,
            origin + rows.start..origin + rows.end,
        )
        .into_iter()
        .map(|pixel| {
            pixel
                .iter()
                .zip(RED)
                .map(|(&a, b)| u32::from(a.abs_diff(b)))
                .sum::<u32>()
        })
        .max()
        .unwrap_or(0)
}

/// § 4.4 and card 93: a name on a rectangle the app dims (`faded`) fades with the map, by `Opacity.dimmed` (0.30): its
/// ink stands out from the ground by about 0.30 of what it does at full strength, and is still drawn. Its folder icon
/// fades with it, as one piece.
#[test]
fn a_faded_name_fades_with_the_map() {
    let (mut headless, harness) = open_with_halves();
    let name = |faded| {
        vec![TreemapLabel {
            faded,
            folder: true,
            ..label("Music", "", TreemapLabelTier::Name, rect(10, 200, 180, 16))
        }]
    };
    let strength = |headless: &mut Headless, faded| {
        harness.set_labels(ModelRc::new(VecModel::from(name(faded))));
        headless.settle();
        ink_strength(headless, 10..190, 200..216)
    };
    let full = strength(&mut headless, false);
    let faded = strength(&mut headless, true);
    assert!(full > 0, "the name is drawn");
    assert!(
        faded > 0 && faded * 2 < full,
        "faded to about 0.30 of its strength: {faded} against {full}"
    );
}

/// `docs/slint.md` › Accessibility and languages: an arrow asks the app for the neighbour that way, with its
/// modifiers; Alt+↑ stays the zoom out.
#[test]
fn an_arrow_asks_for_the_neighbour_that_way() {
    let (mut headless, harness) = open_with_halves();
    let (x, y) = point(120, 80);
    headless.click(x, y);
    headless.settle();
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_steps(), 1, "→ asks once");
    assert_eq!(harness.get_step_direction(), TreemapDirection::Right);
    headless.press_key_with(Key::Shift, Key::DownArrow);
    headless.settle();
    assert_eq!(
        (harness.get_step_direction(), harness.get_step_shift()),
        (TreemapDirection::Down, true),
        "Shift+↓ asks down, extending"
    );
    headless.press_key_with(Key::Alt, Key::UpArrow);
    headless.settle();
    assert_eq!(harness.get_steps(), 2, "Alt+↑ is no step");
}

/// The cursor the app says, at (100, 100), 50 × 40, on the red half; the map clicked, then → so the keyboard moves.
const CURSOR: (i32, i32, i32, i32) = (100, 100, 50, 40);
/// A row through the cursor's middle, and its left edge.
const CURSOR_ROW: i32 = 120;
const CURSOR_LEFT: i32 = 100;
/// `focus-gap` (1) then `border-focus` (2) outside the cursor's edge.
const GAP: i32 = 1;
const RING: i32 = 2;

fn open_with_cursor() -> (Headless, KitTreemapHarness) {
    let (mut headless, harness) = open_with_halves();
    let (x, y, width, height) = CURSOR;
    harness.set_cursor_rect(rect(x, y, width, height));
    let (cx, cy) = point(120, 80);
    headless.click(cx, cy);
    headless.settle();
    (headless, harness)
}

/// § 6.1, the table's cursor in the map: the focus ring, `focus-gap` outside the cursor's edge on `data-gap`, only
/// while the keyboard moves.
#[test]
fn the_cursor_wears_the_focus_ring_while_the_keyboard_moves() {
    let (mut headless, harness) = open_with_cursor();
    let gap = rgba(harness.global::<Theme>().get_data_gap());
    let focus = rgba(harness.global::<Theme>().get_focus());
    assert_pixel(
        &headless,
        CURSOR_LEFT - GAP - 1,
        CURSOR_ROW,
        RED,
        "no ring after the mouse",
    );

    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_pixel(
        &headless,
        CURSOR_LEFT,
        CURSOR_ROW,
        RED,
        "the cursor's inside",
    );
    assert_pixel(
        &headless,
        CURSOR_LEFT - GAP,
        CURSOR_ROW,
        gap,
        "the gap, on `data-gap`",
    );
    assert_pixel(
        &headless,
        CURSOR_LEFT - GAP - 1,
        CURSOR_ROW,
        focus,
        "the ring",
    );
    assert_pixel(
        &headless,
        CURSOR_LEFT - GAP - RING,
        CURSOR_ROW,
        focus,
        "the ring is `border-focus` wide",
    );
    assert_pixel(
        &headless,
        CURSOR_LEFT - GAP - RING - 1,
        CURSOR_ROW,
        RED,
        "outside the ring",
    );
}

/// A cursor filling the map (a zoom into a folder holding one large file): the ring would fall outside the map, so it
/// comes inside its edge, the gap inside the ring.
#[test]
fn a_cursor_at_the_maps_edge_wears_its_ring_inside_it() {
    let (mut headless, harness) = open_with_halves();
    let gap = rgba(harness.global::<Theme>().get_data_gap());
    let focus = rgba(harness.global::<Theme>().get_focus());
    harness.set_cursor_rect(rect(0, 0, MAP_W, MAP_H));
    let (cx, cy) = point(120, 80);
    headless.click(cx, cy);
    headless.settle();
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_pixel(&headless, 0, 150, focus, "the ring, at the map's left edge");
    assert_pixel(
        &headless,
        RING - 1,
        150,
        focus,
        "the ring is `border-focus` wide",
    );
    assert_pixel(&headless, RING, 150, gap, "the gap, inside the ring");
    assert_pixel(&headless, RING + GAP, 150, RED, "the cursor's inside");
    assert_pixel(
        &headless,
        MAP_W - 1,
        150,
        focus,
        "the ring, at the map's right edge",
    );
    assert_pixel(
        &headless,
        100,
        MAP_H - 1,
        focus,
        "the ring, at the map's bottom edge",
    );
}

/// The Menu key opens the menu at the cursor, where the keys are, not at the selection (as the table's).
#[test]
fn the_menu_key_opens_the_menu_at_the_cursor() {
    let (mut headless, harness) = open_with_cursor();
    harness.set_selected_rects(rects(&[rect(200, 200, 40, 40)]));
    headless.settle();
    headless.press_key(Key::Menu);
    headless.settle();
    let (x, y, width, height) = CURSOR;
    assert_eq!(
        (harness.get_menu_x(), harness.get_menu_y()),
        (x + width / 2, y + height / 2)
    );
}

/// With a cursor the ring says where the keys are: the frame inside the map's edge goes.
#[test]
fn with_a_cursor_the_maps_own_focus_frame_goes() {
    let (mut headless, _harness) = open_with_cursor();

    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_pixel(&headless, 0, 150, RED, "no frame at the map's left edge");
}

/// Space asks the app to select the cursor, with its modifiers (Ctrl+Space adds or removes it), once per press.
#[test]
fn space_asks_to_select_the_cursor_with_its_modifiers() {
    let (mut headless, harness) = open_with_cursor();

    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_cursor_selections(), 1, "Space asks once");
    assert!(!harness.get_cursor_control(), "plain Space");
    headless.press_key_with(Key::Control, Key::Space);
    headless.settle();
    assert_eq!(
        (
            harness.get_cursor_selections(),
            harness.get_cursor_control()
        ),
        (2, true),
        "Ctrl+Space asks with Ctrl"
    );
}

/// Rounds of a timing measure, and the names it shows (`NamesMode::Many`'s cap).
const MEASURE_ROUNDS: usize = 30;
const MEASURE_NAMES: usize = 260;

/// Cards 93 and 219, the interface's side of a highlight now that the app draws it into the buffer: a change shows one
/// new buffer and the names again (some faded), whatever the number of rectangles the highlight keeps; the app's
/// redraw is timed by `cargo run -p diskdome-treemap --release --example map_bench`. Prints the median frame, the set
/// included. Run with `cargo test -p dome-ui-harness --release --test treemap_headless -- --ignored --nocapture`.
#[test]
#[ignore = "a measure, printed: run with --ignored --nocapture"]
fn a_highlight_change_shows_one_new_buffer() {
    let (mut headless, harness) = open_with_halves();
    let names = |faded: bool| {
        let names: Vec<TreemapLabel> = (0..MEASURE_NAMES)
            .map(|i| TreemapLabel {
                faded: faded && i % 2 == 0,
                ..label(
                    "Documents",
                    "1.2 GB",
                    TreemapLabelTier::NameSize,
                    rect((i % 20) as i32 * 20, (i / 20) as i32 * 20, 20, 20),
                )
            })
            .collect();
        ModelRc::new(VecModel::from(names))
    };
    let mut frames = Vec::with_capacity(MEASURE_ROUNDS);
    for round in 0..MEASURE_ROUNDS {
        let highlighted = round % 2 == 0;
        let (left, right) = if highlighted {
            (BLUE, RED)
        } else {
            (RED, BLUE)
        };
        let start = std::time::Instant::now();
        harness.set_buffer(buffer(MAP_W, MAP_H, left, right));
        harness.set_labels(names(highlighted));
        headless.frame();
        frames.push(start.elapsed());
    }
    frames.sort();
    eprintln!(
        "highlight change, a {MAP_W} x {MAP_H} buffer and {MEASURE_NAMES} names: median {:?}, slowest {:?}",
        frames[MEASURE_ROUNDS / 2],
        frames[MEASURE_ROUNDS - 1]
    );
}

/// § 6.17 «Rescan this folder»: the box is veiled by `bg` at `Opacity.reading`, an `accent` line of `border-reading`
/// runs along its top for `reading-progress` of its width, and nothing is laid outside it; no box, no veil.
#[test]
fn a_box_being_read_again_is_veiled_with_a_line_that_grows_along_its_top() {
    let (mut headless, harness) = open_with_halves();
    let theme = harness.global::<Theme>();
    let accent = rgba(theme.get_accent());
    let bg = rgba(theme.get_bg());
    let veil = [bg[0], bg[1], bg[2], (READING * 255.0).round() as u8];
    let veiled = over(veil, RED);
    harness.set_reading_rect(rect(20, 40, 100, 60));
    harness.set_reading_progress(0.25);
    headless.wait(PAST_BASE);
    let veiled_at = |headless: &Headless, x, y, what: &str| {
        let got = at(headless, x, y);
        assert!(
            near_within(got, veiled, VEIL_TOLERANCE),
            "{what}: at ({x}, {y}) {got:?}, not {veiled:?}"
        );
    };
    veiled_at(&headless, 70, 70, "inside the box");
    veiled_at(&headless, 70, 40 + READING_LINE, "under the line's end");
    assert_pixel(&headless, 20, 40, accent, "the line, at its start");
    assert_pixel(
        &headless,
        44,
        40 + READING_LINE - 1,
        accent,
        "the line, a quarter along",
    );
    veiled_at(&headless, 46, 40, "past a quarter of the top");
    assert_pixel(&headless, 19, 70, RED, "left of the box");
    assert_pixel(&headless, 120, 70, RED, "right of the box");
    assert_pixel(&headless, 70, 39, RED, "above the box");
    harness.set_reading_progress(1.0);
    headless.wait(PAST_BASE);
    assert_pixel(&headless, 119, 40, accent, "the whole line once read");
    harness.set_reading_rect(rect(0, 0, 0, 0));
    headless.settle();
    assert_pixel(&headless, 70, 70, RED, "no box, no veil");
    assert_pixel(&headless, 20, 40, RED, "no box, no line");
}

/// § 6.17, motion follows the eye: the reading's line glides to a new share in `Motion.base` instead of jumping; two
/// frames read some milliseconds apart differ, and it ends on the share.
#[test]
fn the_reading_line_glides_to_its_new_share() {
    let (mut headless, harness) = open_with_halves();
    harness.set_reading_rect(rect(20, 40, 100, 60));
    harness.set_reading_progress(0.25);
    headless.wait(PAST_BASE);
    harness.set_reading_progress(0.75);
    headless.wait(INTO_BASE);
    let early = harness.get_reading_shown();
    headless.wait(INTO_BASE);
    let later = harness.get_reading_shown();
    assert!(
        0.25 < early && early < later && later < 0.75,
        "on its way: {early} then {later}"
    );
    headless.wait(PAST_BASE);
    assert!((harness.get_reading_shown() - 0.75).abs() < f32::EPSILON);
}
