//! Two rules on the token values of Dome UI's `tokens/`, the source of every value (`docs/slint.md` › Tokens): a
//! spacing step's name is its value (`spacing.slint`), and no compact size is larger than its normal one
//! (`size.slint`).
//!
//! Blind spot: a density-dependent size written other than `compact ? <n>px : <n>px` is not compared.

use std::fs;
use std::path::Path;

use regex::Regex;

/// The text of `crates/dome-ui/ui/tokens/<file>`.
fn tokens(file: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../dome-ui/ui/tokens")
            .join(file),
    )
    .expect("test data is valid")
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
