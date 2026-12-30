//! The Kit as its off-screen tests drive it (`crates/ui/src/kit.rs`): on a thread with the app's stack, a section
//! brought to the top of the page through the Kit's search, and the four looks its shots are taken in. Only `kit_headless.rs`, which tests the search field, and
//! `kit_gestures_headless.rs`, which types into it as a user does, reach the field itself.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use diskdome_ui::generated::{KitSearch, KitWindow, Size, Theme, ThemeMode};
use dome_ui_headless::Headless;
use slint::ComponentHandle;

/// The stack the Kit is built on: the app binary's main stack (`MAIN_STACK` in `crates/ui/build.rs`). A debug build of
/// the whole Kit outgrows a test thread's 2 MB, and building it here on the binary's stack also proves the real window
/// fits in it.
const KIT_STACK: usize = 16 << 20;

/// Runs `checks` on a thread with the Kit's stack, and fails the test if they fail.
pub fn on_kit_thread(checks: fn()) {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(checks)
        .expect("the Kit's thread starts")
        .join()
        .expect("the Kit's checks pass");
}

/// Brings the Kit's sections whose title matches `query` to the top of the page, as the Kit's search does: the
/// sections further down are neither drawn nor in the accessibility tree.
pub fn show_sections(headless: &mut Headless, kit: &KitWindow, query: &str) {
    kit.global::<KitSearch>().set_query(query.into());
    headless.settle();
}

/// The four looks the Kit's shots are taken in: the theme, the compact density, and the name the shot carries.
pub const LOOKS: [(ThemeMode, bool, &str); 4] = [
    (ThemeMode::Dark, false, "dark-normal"),
    (ThemeMode::Light, true, "light-compact"),
    (ThemeMode::Light, false, "light-normal"),
    (ThemeMode::Dark, true, "dark-compact"),
];

/// Puts the Kit in a look of `LOOKS`.
pub fn wear(kit: &KitWindow, mode: ThemeMode, compact: bool) {
    kit.global::<Theme>().set_mode(mode);
    kit.global::<Size>().set_compact(compact);
}
