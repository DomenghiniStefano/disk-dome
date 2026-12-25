//! The Kit's half of the compare with the design canvas (`scripts/kit-compare.mjs`, `docs/slint.md` › The Kit): every
//! pair of `scripts/kit-compare.map` shows at least one Kit section, and its sections fit the shot.
//!
//! `DISKDOME_KIT_COMPARE=<folder>` also saves each pair's sections as `<name>.bmp`, with `<name>.json` holding the rows
//! the script keeps (below the top bar, above the empty page).

#![cfg(feature = "kit")]

use std::path::PathBuf;

use diskdome_ui::generated::{KitSearch, Size};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use slint::ComponentHandle;

/// The canvas frames are 1280 wide (`project/canvas.json` of the canvas).
const WIDTH: u32 = 1280;
/// Taller than the tallest pair's sections: a pair that reaches the bottom fails below, and this grows.
const HEIGHT: u32 = 4200;
/// The Kit's stack, as in `tests/kit_headless.rs`: the whole Kit window fits in it.
const KIT_STACK: usize = 8 << 20;
const MAP: &str = include_str!("../../../scripts/kit-compare.map");

/// One pair of the map: its name and the Kit's search pattern (the canvas side is the script's).
fn pairs() -> Vec<(&'static str, &'static str)> {
    MAP.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 4, "four tab-separated fields: {line}");
            (fields[0], fields[1])
        })
        .collect()
}

/// The last row, plus one, that is not the page's ground (the bottom right pixel), from `top` down.
fn content_bottom(headless: &Headless, top: usize) -> usize {
    let (width, height) = headless.size();
    let ground = headless.pixel(width - 1, height - 1);
    (top..height)
        .rev()
        .find(|&y| (0..width).any(|x| headless.pixel(x, y) != ground))
        .map_or(top, |y| y + 1)
}

#[test]
fn every_pair_shows_kit_sections_that_fit_the_shot() {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(shoot_pairs)
        .expect("the Kit's thread starts")
        .join()
        .expect("every pair shows sections that fit");
}

fn shoot_pairs() {
    let folder = std::env::var_os("DISKDOME_KIT_COMPARE").map(PathBuf::from);
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    kit.show().expect("the Kit shows off screen");
    // The top bar is drawn at one logical pixel per pixel: the headless platform has no scale.
    let top = kit.global::<Size>().get_toolbar() as usize;
    let search = kit.global::<KitSearch>();
    search.set_regex(true);
    search.set_match_case(true);
    for (name, pattern) in pairs() {
        search.set_query(pattern.into());
        headless.frame();
        let bottom = content_bottom(&headless, top);
        assert!(bottom > top, "{name}: «{pattern}» shows no Kit section");
        assert!(
            bottom < HEIGHT as usize,
            "{name}: the sections reach the shot's bottom, raise HEIGHT"
        );
        if let Some(folder) = &folder {
            std::fs::write(folder.join(format!("{name}.bmp")), headless.bmp())
                .expect("the compare folder is writable");
            std::fs::write(
                folder.join(format!("{name}.json")),
                format!("{{\"top\":{top},\"bottom\":{bottom}}}"),
            )
            .expect("the compare folder is writable");
        }
    }
}
