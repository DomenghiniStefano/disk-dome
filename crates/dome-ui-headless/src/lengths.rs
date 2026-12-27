//! Layout lengths read back from a test window (`docs/slint.md` › Off-screen tests): they are floats, and a share of a
//! width is rarely a whole pixel, so a length is compared give or take half a pixel.

/// How far a length may be from its computed value: half a pixel, under what the renderer could show.
const LENGTH_TOLERANCE: f32 = 0.5;

/// Whether a layout length is `expected`, give or take `LENGTH_TOLERANCE`.
pub fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= LENGTH_TOLERANCE
}
