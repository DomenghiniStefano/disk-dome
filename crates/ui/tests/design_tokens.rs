//! Rules on the token values of Dome UI's `tokens/`, the source of every value (`docs/slint.md` › Tokens): a spacing
//! step's name is its value and every spacing role is bound to a step (`spacing.slint`), no compact size is larger
//! than its normal one (`size.slint`), and the waits of the off-screen tests (`dome_ui_headless::waits`) fall where
//! their names say against the `Motion` tokens they are named after (`motion.slint`).
//!
//! Blind spots: a density-dependent size written other than `compact ? <n>px : <n>px` is not compared; a duration
//! written other than in `ms` is not read.

mod conventions;

use std::collections::BTreeMap;

use conventions::{crates_dir, read_file};
use dome_ui_headless::waits::{
    INTO_BASE, INTO_EXIT_FADE, PAST_BASE, PAST_FAST, PAST_MODAL_WATCH, PAST_SEARCH_REST,
    PAST_TOOLTIP_DELAY, PAST_TOOLTIP_WATCH, PAST_TYPEAHEAD_RESET, QUARTER_SPIN,
    SHORT_OF_TOOLTIP_DELAY, SHORT_OF_TYPEAHEAD_RESET,
};
use regex::Regex;

/// The text of `crates/dome-ui/ui/tokens/<file>`.
fn tokens(file: &str) -> String {
    read_file(&crates_dir().join("dome-ui/ui/tokens").join(file))
}

#[test]
fn spacing_grid_names_say_their_value() {
    let spacing = tokens("spacing.slint");
    let steps: Vec<(String, String)> = Regex::new(r"space-(\d+): (\d+)px;")
        .expect("test data is valid")
        .captures_iter(&spacing)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect();
    assert!(!steps.is_empty(), "no `space-<n>` token found");
    for (name, value) in steps {
        assert_eq!(name, value, "space-{name} is {value}px");
    }
}

#[test]
fn compact_is_never_larger_than_normal() {
    let size = tokens("size.slint");
    for c in Regex::new(r"([\w-]+): compact \? (\d+)px : (\d+)px;")
        .expect("test data is valid")
        .captures_iter(&size)
    {
        let (compact, normal): (u32, u32) = (
            c[2].parse().expect("test data is valid"),
            c[3].parse().expect("test data is valid"),
        );
        assert!(
            compact <= normal,
            "{}: compact {compact} > normal {normal}",
            &c[1]
        );
    }
    assert!(
        size.contains("row: compact ? 18px"),
        "row is at least 18 px"
    );
    assert!(
        size.contains("control: compact ? 24px"),
        "control is at least 20 px"
    );
}

#[test]
fn spacing_roles_are_grid_steps() {
    let spacing = tokens("spacing.slint");
    let off_grid: Vec<String> = Regex::new(r"(?m)^\s*out property <length> ([\w-]+): \d+px;")
        .expect("test data is valid")
        .captures_iter(&spacing)
        .map(|c| c[1].to_owned())
        .filter(|name| !name.starts_with("space-"))
        .collect();
    assert!(
        off_grid.is_empty(),
        "spacing roles written as a number, not bound to a grid step: {off_grid:?}"
    );
}

/// Each `Motion` duration written as a number of milliseconds (`motion.slint`), by name: the last `<n>ms` of its line,
/// the value it takes with the animations on.
fn motion_ms() -> BTreeMap<String, u128> {
    Regex::new(r"(?m)^\s*out property <duration> ([\w-]+): [^;\n]*?\b(\d+)ms;")
        .expect("test data is valid")
        .captures_iter(&tokens("motion.slint"))
        .map(|c| (c[1].to_owned(), c[2].parse().expect("test data is valid")))
        .collect()
}

#[test]
fn the_tests_waits_fall_where_their_names_say_against_motion() {
    let motion = motion_ms();
    let token = |name: &str| {
        *motion
            .get(name)
            .unwrap_or_else(|| panic!("`Motion.{name}` is written in ms in motion.slint"))
    };
    // A wait past `times` of its token: what the token times has happened.
    for (name, wait, of, times) in [
        ("PAST_FAST", PAST_FAST, "fast", 1),
        ("PAST_BASE", PAST_BASE, "base", 1),
        ("PAST_TOOLTIP_DELAY", PAST_TOOLTIP_DELAY, "tooltip-delay", 1),
        ("PAST_TOOLTIP_WATCH", PAST_TOOLTIP_WATCH, "tooltip-watch", 2),
        ("PAST_MODAL_WATCH", PAST_MODAL_WATCH, "modal-watch", 2),
        ("PAST_SEARCH_REST", PAST_SEARCH_REST, "search-rest", 1),
        (
            "PAST_TYPEAHEAD_RESET",
            PAST_TYPEAHEAD_RESET,
            "typeahead-reset",
            1,
        ),
    ] {
        assert!(
            wait.as_millis() > times * token(of),
            "{name} ({} ms) is past {times} × Motion.{of} ({} ms)",
            wait.as_millis(),
            token(of)
        );
    }
    // A wait short of its token: what the token times has not happened yet.
    for (name, wait, of) in [
        ("INTO_BASE", INTO_BASE, "base"),
        ("INTO_EXIT_FADE", INTO_EXIT_FADE, "fast"),
        (
            "SHORT_OF_TOOLTIP_DELAY",
            SHORT_OF_TOOLTIP_DELAY,
            "tooltip-delay",
        ),
        (
            "SHORT_OF_TYPEAHEAD_RESET",
            SHORT_OF_TYPEAHEAD_RESET,
            "typeahead-reset",
        ),
    ] {
        assert!(
            wait.as_millis() < token(of),
            "{name} ({} ms) is short of Motion.{of} ({} ms)",
            wait.as_millis(),
            token(of)
        );
    }
    assert!(
        2 * INTO_BASE.as_millis() < token("base"),
        "two INTO_BASE are still short of Motion.base"
    );
    assert!(
        2 * SHORT_OF_TYPEAHEAD_RESET.as_millis() > token("typeahead-reset"),
        "two SHORT_OF_TYPEAHEAD_RESET run past Motion.typeahead-reset"
    );
    assert_eq!(
        4 * QUARTER_SPIN.as_millis(),
        token("spin"),
        "QUARTER_SPIN is a quarter of Motion.spin"
    );
}
