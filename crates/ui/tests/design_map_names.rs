//! The map's names are laid out in Rust (`diskdome_treemap::names`) and drawn by Dome UI's `Treemap`
//! (`crates/dome-ui/ui/components/treemap/treemap.slint`), which clips each name to the room Rust gave it. So the room's
//! text heights and the folder icon's room are the tokens the names are drawn with, read from the compiled `Type` and
//! `Size` globals: a change of `Type.line` would otherwise cut the names with no test failing (`CLAUDE.md` ›
//! Implementation rules, «one fact, one language»).

#![cfg(feature = "kit")]

use diskdome_treemap::{LabelMetrics, Tier};
use diskdome_ui::generated::{MainWindow, Size, Type, TypeStep};
use dome_ui_headless::Headless;
use slint::ComponentHandle;

/// `Spacing.space-2`, the gap between a folder's icon and its name on the map: a grid step's name is its value
/// (`tests/design_tokens.rs`).
const SPACE_2: f32 = 2.0;

#[test]
fn the_names_room_is_the_tokens_they_are_drawn_with() {
    let _headless = Headless::install(64, 64).expect("headless platform");
    let window = MainWindow::new().expect("the window builds");
    let line = |step| window.global::<Type>().invoke_line(step);
    // A rectangle's name and its size under it are `caption-strong` and `caption`; the smaller tiers one line of
    // `map-name` and `map-name-xs` (`TreemapLook.step`).
    for (tier, height) in [
        (
            Tier::NameSize,
            line(TypeStep::CaptionStrong) + line(TypeStep::Caption),
        ),
        (Tier::Name, line(TypeStep::MapName)),
        (Tier::Small, line(TypeStep::MapNameXs)),
    ] {
        assert_eq!(
            tier.text_height() as f32,
            height,
            "{tier:?}: the text's room is its lines"
        );
    }
    assert_eq!(
        LabelMetrics::DEFAULT.folder_icon,
        window.global::<Size>().get_icon_sm() + SPACE_2,
        "a folder's icon takes the small icon and its gap"
    );
}
