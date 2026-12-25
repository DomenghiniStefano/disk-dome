//! The Treemap off screen (`crates/dome-ui/ui/components/treemap/treemap.slint`, § 4.4, § 6.2), on its test window
//! `KitTreemapHarness`, fed with a small generated buffer: the buffer is drawn pixel for pixel from the top left, never
//! scaled; the component reports its size in physical pixels; the hover outline (1 px), the selection outline (2 px
//! with a 1 px `bg` halo) and the names are drawn where the rectangles say; a dimmed map is blended toward `bg`; the
//! pointer reports buffer pixels (move, leave, click with its modifiers, double click, right click); Enter, Backspace,
//! Alt+↑, the Menu key and Shift+F10 are reported, the focus frame shows only for the keyboard; a disabled map does
//! nothing. Ctrl+wheel zooms in at the pointer and out, a notch at a time (small moves add up), a plain wheel does not;
//! a release says whether the press moved past `drag-start`.
//!
//! The accessible role and label (`image`, `label`, `description`) have no off-screen reader to ask: they are read in
//! the source.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{
    FileCategory, KitTreemapHarness, TreemapDirection, TreemapLabel, TreemapLabelTier, TreemapRect,
};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_DOUBLE_CLICK;
use slint::platform::{Key, WindowEvent};
use slint::{
    ComponentHandle, Image, ModelRc, PhysicalSize, Rgba8Pixel, SharedPixelBuffer, SharedString,
    VecModel,
};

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
// The theme's colours (dark): `bg` (also `data-gap`), `ink` (`data-hover`, `data-selection`, and `focus`).
const BG: [u8; 4] = [0x0f, 0x11, 0x13, 0xff];
const INK: [u8; 4] = [0xe8, 0xea, 0xec, 0xff];
const FOCUS: [u8; 4] = INK;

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

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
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

/// A channel `c` of a dimmed map: `Opacity.dimmed` (0.30) of it is left over `bg`'s.
fn dimmed(bg: u8, c: u8) -> u8 {
    (f32::from(bg) * 0.7 + f32::from(c) * 0.3).round() as u8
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

/// The point 60 × 40 logical px into the map is pixel 120 × 80, and the hover outline (1 logical px) is 2 pixels wide.
#[test]
fn at_twice_the_scale_the_pointer_and_the_overlays_are_in_physical_pixels() {
    let (mut headless, harness) = open();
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
        near(drawn(20, 40), INK) && near(drawn(21, 40), INK),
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
    harness.set_buffer(buffer(100, 50, GREEN, GREEN));
    headless.settle();
    assert_pixel(&headless, 50, 25, GREEN, "inside a small buffer");
    assert_pixel(&headless, 150, 25, BG, "beside a small buffer");
    assert_pixel(&headless, 50, 75, BG, "under a small buffer");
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
    harness.set_hover_rect(rect(20, 20, 60, 40));
    headless.settle();
    assert_pixel(&headless, 20, 40, INK, "hover, left edge");
    assert_pixel(&headless, 79, 40, INK, "hover, right edge");
    assert_pixel(&headless, 50, 20, INK, "hover, top edge");
    assert_pixel(&headless, 50, 59, INK, "hover, bottom edge");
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
    harness.set_selected_rects(rects(&[rect(100, 100, 80, 50), rect(220, 100, 40, 40)]));
    headless.settle();
    for (x, y, expected, what) in [
        (100, 120, INK, "left edge"),
        (101, 120, INK, "left edge, second pixel"),
        (102, 120, RED, "inside the outline"),
        (99, 120, BG, "left halo"),
        (98, 120, RED, "outside the halo"),
        (178, 120, INK, "right edge, second pixel"),
        (179, 120, INK, "right edge"),
        (180, 120, BG, "right halo"),
        (140, 100, INK, "top edge"),
        (140, 101, INK, "top edge, second pixel"),
        (140, 102, RED, "under the top outline"),
        (140, 99, BG, "top halo"),
        (140, 149, INK, "bottom edge"),
        (140, 150, BG, "bottom halo"),
        (220, 120, INK, "the second rectangle's edge"),
        (219, 120, BG, "the second rectangle's halo"),
        (240, 120, BLUE, "inside the second rectangle"),
    ] {
        assert_pixel(&headless, x, y, expected, &format!("selection, {what}"));
    }
    harness.set_selected_rects(rects(&[]));
    headless.settle();
    assert_pixel(&headless, 100, 120, RED, "an empty selection draws nothing");
}

#[test]
fn a_dimmed_map_is_blended_toward_bg() {
    let (mut headless, harness) = open_with_halves();
    harness.set_dimmed(true);
    headless.settle();
    assert_pixel(
        &headless,
        10,
        200,
        [
            dimmed(BG[0], RED[0]),
            dimmed(BG[1], RED[1]),
            dimmed(BG[2], RED[2]),
            0xff,
        ],
        "dimmed",
    );
    harness.set_dimmed(false);
    headless.settle();
    assert_pixel(&headless, 10, 200, RED, "not dimmed");
}

/// The highlight keeps the buffer's own colours, here across the red / blue edge, so a wrong clip shows.
#[test]
fn a_highlight_keeps_the_buffers_colours_on_a_dimmed_map() {
    let (mut headless, harness) = open_with_halves();
    let dim = |c: [u8; 4]| {
        [
            dimmed(BG[0], c[0]),
            dimmed(BG[1], c[1]),
            dimmed(BG[2], c[2]),
            0xff,
        ]
    };
    harness.set_dimmed(true);
    harness.set_highlight_rects(rects(&[rect(HALF - 10, 200, 20, 20)]));
    headless.settle();
    assert_pixel(&headless, HALF - 5, 210, RED, "highlighted, red side");
    assert_pixel(&headless, HALF + 5, 210, BLUE, "highlighted, blue side");
    assert_pixel(
        &headless,
        HALF - 11,
        210,
        dim(RED),
        "dimmed beside the highlight",
    );
    assert_pixel(
        &headless,
        HALF + 10,
        210,
        dim(BLUE),
        "dimmed past the highlight",
    );
    assert_pixel(
        &headless,
        HALF - 5,
        220,
        dim(RED),
        "dimmed under the highlight",
    );
    harness.set_dimmed(false);
    headless.settle();
    assert_pixel(
        &headless,
        HALF - 11,
        210,
        RED,
        "not dimmed beside the highlight",
    );
    assert_pixel(
        &headless,
        HALF + 5,
        210,
        BLUE,
        "not dimmed in the highlight",
    );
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
    let (mut headless, _harness) = open_with_halves();
    let (x, y) = point(120, 80);
    headless.click(x, y);
    headless.settle();
    assert_pixel(&headless, 0, 150, RED, "no focus frame after the mouse");
    headless.press_key(Key::Return);
    headless.settle();
    assert_pixel(&headless, 0, 150, FOCUS, "the focus frame, left edge");
    assert_pixel(&headless, 1, 150, FOCUS, "the focus frame is 2 px");
    assert_pixel(&headless, 2, 150, RED, "inside the focus frame");
    assert_pixel(
        &headless,
        MAP_W - 1,
        150,
        FOCUS,
        "the focus frame, right edge",
    );
    assert_pixel(
        &headless,
        100,
        MAP_H - 1,
        FOCUS,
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
    headless.settle();
    assert_eq!(
        (
            harness.get_zoomed_out(),
            harness.get_zoomed_in(),
            harness.get_menus()
        ),
        (2, 1, 1),
        "other keys are left to the window"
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
