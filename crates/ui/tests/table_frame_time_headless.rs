//! How long a frame of the Table's wheel glide takes (`crates/dome-ui/ui/components/table/table.slint`, `docs/slint.md`
//! › Principles «Speed is felt»), on its test window `KitTableHarness` with the Kit section's six columns over 14
//! million fake rows. A glide frame only moves the rows already built, so it costs what any full redraw costs; a
//! binding that built the rows again at every frame made it 39 ms against 11 in debug.
//!
//! In a debug build the limit is a ratio to a still frame drawn in the same run, so a slow or busy machine slows both
//! and only a gross regression fails; in a release build it is one 60 Hz frame. The medians are printed: run with
//! `--release -- --nocapture` for the real numbers.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::design_system;
use diskdome_ui::generated::KitTableHarness;
use diskdome_ui::kit_table::{FakeRows, KIT_ROWS};
use diskdome_ui::table_columns::{section_columns, wire_harness};
use dome_ui_headless::Headless;
use slint::{ComponentHandle, ModelRc};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The Kit section's columns (804) and the Columns… button (22).
const TABLE_WIDTH: f32 = 826.0;
/// A point over the rows: x = y = `space-32` puts the table at 32, its header is 24 tall.
const ROWS_AT: (f32, f32) = (400.0, 150.0);
/// One notch of a mouse wheel (Slint's winit backend: 60 px).
const NOTCH: f32 = 60.0;
/// Rounds of one still frame and one wheel notch, and the glide frames watched after each notch: the harness glides
/// for 900 ms, so they are all mid-glide.
const ROUNDS: usize = 30;
const GLIDE_FRAMES: usize = 5;
/// About the pace of a 120 Hz screen, between two glide frames.
const BETWEEN_FRAMES: Duration = Duration::from_millis(8);

/// The limit on the median glide frame. Debug, measured on the owner's desktop (card 96): a glide frame costs 1.08× a
/// still frame (10.7 against 9.9 ms), 1.06–1.12× with three Kit tests running beside it, and 3.4–3.5× (34 against 10
/// ms) when `above` read the per-frame `glide` again; 2× fails that regression and leaves the busy runs almost a still
/// frame of room. Release, not measured yet: no frame over one 60 Hz frame, the limit of `docs/slint.md` › Principles
/// «Speed is felt» and the map's redraw.
#[cfg(debug_assertions)]
const GLIDE_TO_STILL: f64 = 2.0;
#[cfg(not(debug_assertions))]
const FRAME_BUDGET: Duration = Duration::from_micros(16_700);

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[test]
fn a_glide_frame_costs_no_more_than_a_still_frame() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let columns = section_columns();
    harness.set_rows(ModelRc::from(FakeRows::new(KIT_ROWS, &columns)));
    harness.set_table_width(TABLE_WIDTH);
    wire_harness(&harness, &columns);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    headless.frame();

    // Still and glide frames interleaved, so a busy moment of the machine falls on both. Reduced motion ends the last
    // glide (Windows' «Animation effects» off), so the still frame is a full redraw with nothing moving.
    let mut still = Vec::new();
    let mut glide = Vec::new();
    for _ in 0..ROUNDS {
        harness.set_reduced(true);
        headless.frame();
        headless.frame();
        assert_eq!(harness.get_glide(), 0.0, "nothing moves in a still frame");
        headless.request_redraw();
        still.extend(headless.frame());
        harness.set_reduced(false);
        headless.frame();
        // The first frame after a notch builds the rows it brings in: not a glide frame.
        headless.wheel(ROWS_AT.0, ROWS_AT.1, -NOTCH);
        headless.frame();
        for _ in 0..GLIDE_FRAMES {
            headless.advance(BETWEEN_FRAMES);
            glide.extend(headless.frame());
        }
        assert!(
            harness.get_glide() > 0.0,
            "the frames watched are mid-glide"
        );
    }
    assert_eq!(
        (still.len(), glide.len()),
        (ROUNDS, ROUNDS * GLIDE_FRAMES),
        "every frame drew"
    );
    let (still, glide) = (median(still), median(glide));
    eprintln!("median frame: still {still:?}, glide {glide:?}");

    #[cfg(debug_assertions)]
    assert!(
        glide.as_secs_f64() <= GLIDE_TO_STILL * still.as_secs_f64(),
        "a glide frame takes {glide:?}, over {GLIDE_TO_STILL}× a still frame's {still:?}"
    );
    #[cfg(not(debug_assertions))]
    assert!(
        glide <= FRAME_BUDGET,
        "a glide frame takes {glide:?}, over one 60 Hz frame"
    );
}
