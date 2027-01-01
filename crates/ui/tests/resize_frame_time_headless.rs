//! What one step of a resize costs (card #345): the window dragged by its corner and the map's splitter dragged, 60
//! steps each, on Explore's test window `KitExploreHarness` over a generated drive with a heavy tail (the tree of
//! `crates/treemap/examples/map_bench.rs`, on the real `Tree`), and the map's own parts at a few sizes: the layout, the
//! drawing into the pixel buffer, the copy into Slint's image and the names. Printed, with no limit: a measure, before
//! and after a fix. Run in release:
//!
//! ```text
//! cargo test -p diskdome-ui --features kit --release --test resize_frame_time_headless -- --ignored --nocapture --test-threads 1
//! ```
//!
//! `RESIZE_FILES` sets how many files the drive holds (600 000 by default: about 50 000 rectangles at 1920 × 1080).

#![cfg(feature = "kit")]

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use diskdome_core::{FileCategory, Tree};
use diskdome_treemap::Theme;
use diskdome_ui::design_system;
use diskdome_ui::explore::{install_on, show_on};
use diskdome_ui::file_types::Look;
use diskdome_ui::generated::{
    DataShade, ExploreApi, ExploreView, FileTypesColumn, KitExploreHarness, MapNamesChoice,
    TableColumn,
};
use diskdome_ui::map_view::{Colours, MapView, TreeDrive, pixel_buffer};
use diskdome_ui::test_tree::{add, empty};
use dome_ui_headless::Headless;
use slint::{Color, ComponentHandle, Image, Model};

/// Steps of one drag.
const STEPS: usize = 60;
/// How far the window's corner moves between two steps: a quick drag at 60 Hz.
const CORNER_STEP: (u32, u32) = (8, 4);
/// How far the splitter moves between two steps.
const SPLITTER_STEP: f32 = 4.0;
const DEFAULT_FILES: usize = 600_000;
/// The window sizes of the card.
const WINDOWS: [(u32, u32); 2] = [(1920, 1080), (2560, 1440)];
/// The map sizes measured on their own: a small pane, «Both» at 1080p, «Map» at 1080p and at 1440p.
const MAP_SIZES: [(u32, u32); 4] = [(800, 400), (1900, 440), (1600, 1000), (2200, 1340)];
/// The moment the ages are counted from.
const NOW: u32 = 1_798_329_600;

/// SplitMix64, as `map_bench`.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo)
    }

    fn normal(&mut self) -> f64 {
        let u = self.unit().max(1e-12);
        let v = self.unit();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Extensions spread over the categories, weighted like a real drive.
const EXTENSIONS: [(&str, u64); 12] = [
    ("mp4", 4),
    ("jpg", 10),
    ("png", 8),
    ("dll", 14),
    ("exe", 6),
    ("txt", 8),
    ("pdf", 4),
    ("zip", 4),
    ("rs", 2),
    ("iso", 1),
    ("dat", 29),
    ("log", 10),
];

/// `map_bench`'s tree on the real model: folders four levels deep, `files` files with log-normal sizes (median 64 KiB,
/// σ 2.6), some folders much fuller than others.
fn drive(files: usize) -> Tree {
    let mut rng = Rng(0x00d1_5cd0_3e00_0001);
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let mut dirs = vec![root];
    let mut level = vec![root];
    for depth in 0..4 {
        let mut next = Vec::new();
        for &parent in &level {
            let n = if depth == 0 { 10 } else { rng.range(2, 8) };
            for k in 0..n {
                next.push(add(
                    &mut tree,
                    &format!("folder{depth}_{k}"),
                    parent,
                    0,
                    true,
                ));
            }
        }
        dirs.extend_from_slice(&next);
        level = next;
    }
    let weights: Vec<f64> = dirs.iter().map(|_| rng.unit().powi(3) + 0.02).collect();
    let total: f64 = weights.iter().sum();
    let mut acc = 0.0;
    let cumulative: Vec<f64> = weights
        .iter()
        .map(|w| {
            acc += w / total;
            acc
        })
        .collect();
    let ext_total: u64 = EXTENSIONS.iter().map(|(_, w)| w).sum();
    for n in 0..files {
        let pick = rng.unit();
        let slot = cumulative
            .partition_point(|&c| c < pick)
            .min(dirs.len() - 1);
        let size = (65_536.0 * (2.6 * rng.normal()).exp()) as u64 + 1;
        let mut c = rng.range(0, ext_total);
        let mut ext = "dat";
        for (e, w) in EXTENSIONS {
            if c < w {
                ext = e;
                break;
            }
            c -= w;
        }
        add(
            &mut tree,
            &format!("file{n}.{ext}"),
            dirs[slot],
            size,
            false,
        );
    }
    tree.finish(root);
    tree
}

fn files() -> usize {
    std::env::var("RESIZE_FILES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_FILES)
}

/// Total, median and 95th percentile of the steps, in milliseconds.
fn summary(times: &[Duration]) -> String {
    let mut ms: Vec<f64> = times.iter().map(|t| t.as_secs_f64() * 1000.0).collect();
    let total: f64 = ms.iter().sum();
    ms.sort_by(f64::total_cmp);
    let median = ms[ms.len() / 2];
    let p95 = ms[((ms.len() * 95).div_ceil(100)).min(ms.len()) - 1];
    format!("{total:.0} / {median:.2} / {p95:.2}")
}

/// A flat look: every category one grey per shade, enough for the buffer's cost.
struct Flat;

impl Look for Flat {
    fn colour(&self, category: FileCategory, _shade: DataShade) -> Color {
        Color::from_rgb_u8(category as u8 * 20, 90, 120)
    }
    fn category_name(&self, category: FileCategory) -> String {
        category.name().to_owned()
    }
    fn no_extension(&self) -> String {
        String::new()
    }
    fn column(&self, _column: FileTypesColumn) -> TableColumn {
        TableColumn::default()
    }
    fn age(&self, bucket: usize) -> Color {
        Color::from_rgb_u8(bucket as u8 * 30, 60, 40)
    }
    fn age_ink(&self, _bucket: usize) -> FileCategory {
        FileCategory::Other
    }
    fn age_name(&self, _bucket: usize) -> String {
        String::new()
    }
}

/// The map's parts per step, with no window: 60 sizes shrinking from each of `MAP_SIZES` as a drag does, each drawn
/// in full (`MapView::draw`: the layout, the buffer and its copy into Slint's image) and named (`MapView::labels`).
#[test]
#[ignore = "a measure, not a check: run it in release with --ignored"]
fn the_maps_parts_per_resize_step_are_printed() {
    let files = files();
    let started = Instant::now();
    let tree = drive(files);
    let entries = tree.len();
    let stats = diskdome_core::stats(&tree);
    let shared = Arc::new(RwLock::new(tree));
    println!(
        "drive: {entries} entries, {files} files, built in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    let colours = Colours::new(
        Theme {
            bg: 0x0f1113,
            ink: 0xe8eaec,
            surface: 0x161719,
            line: 0x282a2d,
        },
        0.3,
        &Flat,
    );
    let mut map = MapView::new(TreeDrive::at(shared, &stats, NOW));
    println!();
    println!(
        "| Map size | Rectangles | draw = layout + paint (total / median / p95 ms) | paint = render + copy | copy into the image | labels |"
    );
    println!("| --- | --- | --- | --- | --- | --- |");
    for (width, height) in MAP_SIZES {
        // A warm-up at the first size, so the buffers are allocated.
        map.resize(width as i32, height as i32);
        map.draw(&colours);
        map.labels(1.0);
        let (mut draw, mut paint, mut copy, mut labels) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut rects = 0;
        for step in 1..=STEPS as u32 {
            let (w, h) = (width - step * CORNER_STEP.0, height - step * CORNER_STEP.1);
            assert!(map.resize(w as i32, h as i32), "a new size");
            let start = Instant::now();
            let buffer = map.draw(&colours);
            let image = Image::from_rgba8(buffer);
            draw.push(start.elapsed());
            std::hint::black_box(image);
            rects = map.layout.rects().len();
            let start = Instant::now();
            std::hint::black_box(Image::from_rgba8(map.paint(&colours)));
            paint.push(start.elapsed());
            let start = Instant::now();
            std::hint::black_box(Image::from_rgba8(pixel_buffer(&map.pixels, w, h)));
            copy.push(start.elapsed());
            // The names are placed once per layout: a fresh draw (untimed) makes them due again.
            map.draw(&colours);
            let start = Instant::now();
            std::hint::black_box(map.labels(1.0));
            labels.push(start.elapsed());
        }
        println!(
            "| {width}×{height} | {rects} | {} | {} | {} | {} |",
            summary(&draw),
            summary(&paint),
            summary(&copy),
            summary(&labels)
        );
    }
}

/// The window's steps: the time of the handlers the resize sets off (the map drawn again, the table's rows, the side
/// panel) and of Slint's software render of the whole window, per step.
struct Steps {
    /// The whole step: from the new size to the frame drawn.
    whole: Vec<Duration>,
    /// Slint's render of the window alone (`draw_if_needed`).
    render: Vec<Duration>,
    /// Steps that needed a second frame (a handler that ran after the first).
    second_frames: usize,
}

impl Steps {
    fn new() -> Self {
        Self {
            whole: Vec::new(),
            render: Vec::new(),
            second_frames: 0,
        }
    }

    /// One step of a gesture and the loop after it, timed: a pointer event can run the handlers it sets off at once.
    fn step(&mut self, headless: &mut Headless, gesture: impl FnOnce(&mut Headless)) {
        let start = Instant::now();
        gesture(headless);
        let first = headless.frame();
        let second = headless.frame();
        self.whole.push(start.elapsed());
        self.render
            .push(first.unwrap_or_default() + second.unwrap_or_default());
        if second.is_some() {
            self.second_frames += 1;
        }
    }

    fn print(&self, what: &str) {
        let handlers: Vec<Duration> = self
            .whole
            .iter()
            .zip(&self.render)
            .map(|(whole, render)| whole.saturating_sub(*render))
            .collect();
        println!(
            "| {what} | {} | {} | {} | {} |",
            summary(&self.whole),
            summary(&handlers),
            summary(&self.render),
            self.second_frames
        );
    }
}

/// The screen over the generated drive at `width` × `height`.
fn window(width: u32, height: u32, tree: &Arc<RwLock<Tree>>) -> (Headless, KitExploreHarness) {
    let mut headless = Headless::install(width, height).expect("headless platform");
    let harness = KitExploreHarness::new().expect("the harness compiles");
    slint::select_bundled_translation("en").expect("a bundled language");
    design_system::install(&harness);
    install_on(&harness);
    show_on(&harness, "C:", tree.clone(), None);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// One test per window size: each installs the headless platform on its own thread.
fn window_steps(width: u32, height: u32) {
    let files = files();
    let tree = Arc::new(RwLock::new(drive(files)));
    let (mut headless, harness) = window(width, height, &tree);
    let api = harness.global::<ExploreApi>();
    println!();
    println!(
        "window {width}×{height}, drive of {files} files; per step: total / median / p95 ms over {STEPS} steps"
    );
    println!(
        "| Gesture | Whole step | Handlers (map, table, panel) | Slint render | Second frames |"
    );
    println!("| --- | --- | --- | --- | --- |");

    // A still frame: the whole window drawn again with nothing changed.
    let mut still = Steps::new();
    for _ in 0..STEPS {
        still.step(&mut headless, |headless| headless.request_redraw());
    }
    still.print("still frame (redraw only)");

    for (view, names, name) in [
        (ExploreView::Both, MapNamesChoice::Many, "corner drag, Both"),
        (ExploreView::Map, MapNamesChoice::Many, "corner drag, Map"),
        (
            ExploreView::Map,
            MapNamesChoice::None,
            "corner drag, Map, Names: None",
        ),
        (
            ExploreView::Table,
            MapNamesChoice::Many,
            "corner drag, Table (no map)",
        ),
    ] {
        api.set_view(view);
        api.set_map_names(names);
        api.invoke_map_options_chosen();
        headless.resize(width, height);
        headless.settle();
        let mut steps = Steps::new();
        for step in 1..=STEPS as u32 {
            let size = (width - step * CORNER_STEP.0, height - step * CORNER_STEP.1);
            steps.step(&mut headless, |headless| headless.resize(size.0, size.1));
        }
        steps.print(&format!(
            "{name} (map {:?}, {} names)",
            map_size(&api),
            api.get_map_labels().row_count()
        ));
    }
    api.set_map_names(MapNamesChoice::Many);
    api.invoke_map_options_chosen();

    // The splitter between the table and the map, in «Both», dragged up.
    api.set_view(ExploreView::Both);
    headless.resize(width, height);
    headless.settle();
    let splitter = dome_ui_headless::access::only(
        &harness,
        "Resize the map",
        i_slint_backend_testing::AccessibleRole::Slider,
    );
    let (at, size) = (splitter.absolute_position(), splitter.size());
    let (x, y) = (at.x + size.width / 2.0, at.y + size.height / 2.0);
    headless.hover(x, y);
    headless.press(x, y);
    headless.settle();
    let before = map_size(&api);
    let mut steps = Steps::new();
    for step in 1..=STEPS {
        let to = y - step as f32 * SPLITTER_STEP;
        steps.step(&mut headless, |headless| headless.hover(x, to));
    }
    let during = map_size(&api);
    let mut release = Steps::new();
    release.step(&mut headless, |headless| {
        headless.release(x, y - STEPS as f32 * SPLITTER_STEP)
    });
    steps.print(&format!(
        "splitter drag, Both (map {before:?} → {during:?} at the last step)"
    ));
    release.print(&format!("splitter release (map {:?})", map_size(&api)));
}

/// The size of the map's buffer Rust last handed over.
fn map_size(api: &ExploreApi<'_>) -> (u32, u32) {
    let size = api.get_map_buffer().size();
    (size.width, size.height)
}

#[test]
#[ignore = "a measure, not a check: run it in release with --ignored"]
fn window_steps_at_1080p_are_printed() {
    let (width, height) = WINDOWS[0];
    window_steps(width, height);
}

#[test]
#[ignore = "a measure, not a check: run it in release with --ignored"]
fn window_steps_at_1440p_are_printed() {
    let (width, height) = WINDOWS[1];
    window_steps(width, height);
}
