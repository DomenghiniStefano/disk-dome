//! The design rules that read across files (`docs/design-system.md` § 10): every exported component has an off-screen
//! test (`test-coverage`), every token is shown in the Kit (`token-kit-coverage`), the UI tests never sleep
//! (`test-sleep`) and every `§` reference in the code names a heading of the spec (`spec-ref`). Each rule's blind
//! spots are written beside it; a fixture of `tests/fixtures/conventions/` or a unit test proves it fires.

mod conventions;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use regex::Regex;

use conventions::{
    APP_COMPONENTS, KIT, Source, against_allowed, block_after, crate_path, crates_dir,
    exported_components, files, fixture, hits, library_components, names, out_of_order, read_file,
    slint_sources,
};

/// Components with no test window that places them, each with its reason. One per line, in byte order.
const UNTESTED: &[(&str, &str)] = &[
    (
        "FieldLabel",
        "drawn by TextField, whose test window (`textfield_headless.rs`) sets its label",
    ),
    (
        "FieldMessage",
        "drawn by TextField, whose test window (`textfield_headless.rs`) sets its help and error",
    ),
    (
        "TabPanel",
        "a plain container for a tab's content, with no behaviour of its own; shown in the Kit",
    ),
    (
        "Tooltip",
        "drawn by the controls' `tooltip` property: `tooltip_headless.rs` drives it on two Buttons",
    ),
];

/// Tokens the Kit's token page does not show yet, though `kit/kit-tokens.slint` says every token gets its line there:
/// mostly a component's own sizes and timings, seen only through that component. Adding their lines changes the
/// Kit's look, so it waits for its own card. One per line, in byte order: the list only shrinks.
const NOT_IN_KIT: &[&str] = &[
    "Data.on-data-dark",
    "Data.on-data-light",
    "Motion.dialog-scale-from",
    "Motion.notice-max",
    "Motion.notice-min",
    "Motion.notice-min-action",
    "Motion.notice-per-character",
    "Motion.notice-read",
    "Motion.progress-sweep",
    "Motion.repeat-delay",
    "Motion.repeat-interval",
    "Motion.rise",
    "Motion.rise-easing",
    "Motion.scrollbar-linger",
    "Motion.search-rest",
    "Motion.spin",
    "Motion.submenu-delay",
    "Motion.tooltip-skip",
    "Motion.typeahead-reset",
    "Size.badge-gap",
    "Size.badge-h",
    "Size.badge-pad-x",
    "Size.breadcrumb-min-w",
    "Size.breadcrumb-pad-x",
    "Size.card-gap",
    "Size.checkbox",
    "Size.checkbox-bar-h",
    "Size.checkbox-bar-w",
    "Size.checkbox-check",
    "Size.chip-min-w",
    "Size.chip-pad-x",
    "Size.chip-remove",
    "Size.chip-swatch",
    "Size.choice-gap-x",
    "Size.choice-h",
    "Size.column-min",
    "Size.column-min-date",
    "Size.column-min-percent",
    "Size.dialog-button-gap",
    "Size.empty-gap",
    "Size.empty-icon",
    "Size.empty-w",
    "Size.field-gap",
    "Size.field-w-min",
    "Size.info-bar",
    "Size.info-bar-pad-x",
    "Size.kbd-gap",
    "Size.kbd-h",
    "Size.kbd-pad-x",
    "Size.option-card-gap",
    "Size.option-card-text-gap",
    "Size.option-card-w",
    "Size.popup-gap",
    "Size.popup-margin",
    "Size.progress-h",
    "Size.progress-segment",
    "Size.radio-dot",
    "Size.radio-mark",
    "Size.radius-item",
    "Size.ring",
    "Size.ring-busy-sweep",
    "Size.ring-px",
    "Size.ring-stroke",
    "Size.ring-stroke-px",
    "Size.scroll-arrow",
    "Size.scroll-step",
    "Size.scroll-thumb-min",
    "Size.search-w-min",
    "Size.side-panel-figure-w",
    "Size.splitter-step",
    "Size.status-dot",
    "Size.statusbar-gap",
    "Size.statusbar-pad-x",
    "Size.statusbar-separator-h",
    "Size.switch-h",
    "Size.switch-knob",
    "Size.switch-w",
    "Size.table-bar-gap",
    "Size.table-drag-start",
    "Size.table-drop-line",
    "Size.table-grip",
    "Size.table-key-step",
    "Size.table-name-gap",
    "Size.table-percent-slot",
    "Size.table-unit-gap",
    "Size.table-unit-slot",
    "Size.toast-action-pad-x",
    "Size.toast-close",
    "Size.toast-gap",
    "Size.toast-lines",
    "Size.toast-pad-x",
    "Size.toast-pad-y",
    "Size.toolbar-separator-h",
    "Size.usage-h",
    "Size.usage-h-sm",
    "Size.usage-warning",
    "Theme.dark",
    "Type.weight-bold",
    "Type.weight-regular",
];

/// The off-screen tests (`*_headless.rs` of `dome-ui-harness` and `ui`), with their path under `crates/`.
fn headless_tests() -> Vec<Source> {
    let mut found = vec![];
    for dir in ["dome-ui-harness/tests", "ui/tests"] {
        let mut paths = vec![];
        files(&crates_dir().join(dir), "rs", &mut paths);
        found.extend(
            paths
                .iter()
                .filter(|path| crate_path(path).ends_with("_headless.rs"))
                .map(|path| read(path)),
        );
    }
    found
}

/// The file at `path`, with its path under `crates/`.
fn read(path: &Path) -> Source {
    Source::new(&crate_path(path), &read_file(path))
}

/// `test-coverage`: every component Dome UI exports (through `index.slint`) and every component of the app's
/// `components/` is placed in a test window that an off-screen test drives, or named in such a test outside its
/// comments (strings count: a test finds an element by its type's name, `find_by_element_type_name`). Blind spots: what
/// the test checks about it; a component drawn only inside another one is not seen there (`UNTESTED`). The names of
/// the components found without a test.
fn test_coverage(sources: &[Source], tests: &[Source]) -> Vec<String> {
    let tests = tests
        .iter()
        .map(|t| t.code.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    // A name a window only imports is not placed there.
    let imports = Regex::new(r"import\s*\{[^}]*\}").expect("test data is valid");
    let windows = sources
        .iter()
        .filter(|s| s.path.ends_with("-harness.slint"))
        .filter(|s| exported_components(s).iter().any(|w| names(&tests, w)))
        .map(|s| imports.replace_all(&s.bare, "").into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    let app = sources
        .iter()
        .filter(|s| s.path.starts_with(APP_COMPONENTS))
        .flat_map(exported_components);
    library_components(sources)
        .into_iter()
        .chain(app)
        .filter(|name| !names(&tests, name) && !names(&windows, name))
        .collect()
}

/// `token-kit-coverage`: every token (an `out` property of a global in Dome UI's `tokens/`) is named in the Kit
/// (`kit/`) as `Global.token`. The run-time switches (`in-out`: the theme, the density, the palette, reduced motion)
/// are set, not shown. Blind spot: a token named in the Kit's code but not drawn.
fn token_kit_coverage(sources: &[Source]) -> Vec<String> {
    let named = Regex::new(r"\b([A-Z]\w*)\.([\w-]+)").expect("test data is valid");
    let shown: BTreeSet<String> = sources
        .iter()
        .filter(|s| s.path.starts_with(KIT))
        .flat_map(|s| {
            named
                .captures_iter(&s.code)
                .map(|c| format!("{}.{}", &c[1], &c[2]))
                .collect::<Vec<_>>()
        })
        .collect();
    let global = Regex::new(r"\bglobal\s+(\w+)\s*\{").expect("test data is valid");
    // Not the `out` of `in-out`.
    let token =
        Regex::new(r"(?:^|[^\w-])out\s+property\s*<[^>]*>\s*([\w-]+)").expect("test data is valid");
    sources
        .iter()
        .filter(|s| s.in_tokens())
        .flat_map(|s| {
            global
                .captures_iter(&s.code)
                .flat_map(|g| {
                    let body = block_after(&s.code, g.get(0).expect("test data is valid").end());
                    token
                        .captures_iter(body)
                        .map(|t| format!("{}.{}", &g[1], &t[1]))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .filter(|t| !shown.contains(t))
        .collect()
}

/// `test-sleep`: no real sleep in an off-screen test, in the test windows' helpers (`dome-ui-harness/src`) or in the
/// headless platform: their clock is simulated and moves only by `wait`, `advance` and the gestures (`docs/slint.md` ›
/// Off-screen tests). Blind spots: a wait by other means (a loop on `Instant`); a helper outside those folders.
fn test_sleep(source: &Source) -> Vec<String> {
    hits(r"\bsleep\s*\(", &source.code)
}

/// The numbered headings (`## 10. Automatic checks` → `10`, `### 8.4 Names` → `8.4`) of the doc at `path`.
fn headings(path: &Path) -> BTreeSet<String> {
    Regex::new(r"(?m)^#+\s+(\d+(?:\.\d+)*)\.?\s")
        .expect("test data is valid")
        .captures_iter(&read_file(path))
        .map(|c| c[1].to_owned())
        .collect()
}

/// The doc `doc` names, cited from the file at `path` (under `crates/`): beside the file's crate, at the repository's
/// root, or in `docs/`, the first that exists.
fn doc_path(path: &str, doc: &str) -> Option<PathBuf> {
    let root = crates_dir().join("..");
    let krate = crates_dir().join(path.split('/').next().unwrap_or_default());
    [krate.join(doc), root.join(doc), root.join("docs").join(doc)]
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// `spec-ref`: every `§ n`, `§ n.m`, `§ n.m.k`, the end of a range (`§ 5.13–5.15`) and the numbers of a list
/// (`§ 5.27 / 5.5 / 5.23`, `§ 5.2, 5.3`), in `source`'s text, comments included, names a numbered heading of
/// `docs/design-system.md`, or of the doc whose path (ending in `.md`) is written just before it. `docs` keeps each
/// doc's headings, read once. Blind spots: a reference by title (`§ Performance targets`); a heading that exists but is
/// the wrong one; a list item without a dot (`§ 5.2, 6`); after a doc's path, a later `§` of the same sentence is read
/// against the spec.
fn spec_refs(source: &Source, docs: &mut BTreeMap<PathBuf, BTreeSet<String>>) -> Vec<String> {
    let reference = Regex::new(
        r"(?:([\w./-]+\.md)`?\s*)?§\s*(\d+(?:\.\d+)*)((?:\s*(?:[–/,-])\s*\d+(?:\.\d+)+)*)",
    )
    .expect("test data is valid");
    let item = Regex::new(r"\d+(?:\.\d+)+").expect("test data is valid");
    let mut found = vec![];
    for c in reference.captures_iter(&source.text) {
        let doc = c.get(1).map_or("docs/design-system.md", |d| d.as_str());
        let known = doc_path(&source.path, doc)
            .map(|path| docs.entry(path.clone()).or_insert_with(|| headings(&path)));
        let line = source.text[..c.get(0).map_or(0, |m| m.start())]
            .matches('\n')
            .count()
            + 1;
        let tail = c.get(3).map_or("", |t| t.as_str());
        for number in std::iter::once(&c[2]).chain(item.find_iter(tail).map(|m| m.as_str())) {
            if !known.as_ref().is_some_and(|k| k.contains(number)) {
                found.push(format!(
                    "{}:{line}: spec-ref `§ {number}` names no heading of {doc}",
                    source.path
                ));
            }
        }
    }
    found
}

/// Fails unless `found` is exactly the names `allowed` keeps: a new break fails, and so does an allowed one that is
/// gone.
fn assert_only_allowed(rule: &str, found: &[String], allowed: &[&str]) {
    let allowed: Vec<String> = allowed.iter().map(|a| a.to_string()).collect();
    let differ = against_allowed(found, &allowed);
    assert!(differ.is_empty(), "{rule}:\n{}", differ.join("\n"));
}

#[test]
fn every_component_has_an_off_screen_test() {
    let untested: Vec<&str> = UNTESTED.iter().map(|(name, _)| *name).collect();
    assert_only_allowed(
        "test-coverage",
        &test_coverage(&slint_sources(), &headless_tests()),
        &untested,
    );
}

#[test]
fn the_kit_shows_every_token() {
    assert_only_allowed(
        "token-kit-coverage",
        &token_kit_coverage(&slint_sources()),
        NOT_IN_KIT,
    );
}

#[test]
fn ui_tests_never_sleep() {
    let mut sources = headless_tests();
    let mut helpers = vec![];
    for dir in ["dome-ui-harness/src", "dome-ui-headless/src"] {
        files(&crates_dir().join(dir), "rs", &mut helpers);
    }
    sources.extend(helpers.iter().map(|p| read(p)));
    let found: Vec<String> = sources
        .iter()
        .flat_map(|s| {
            test_sleep(s)
                .into_iter()
                .map(move |hit| format!("{}: test-sleep `{hit}`", s.path))
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn every_spec_reference_names_a_heading() {
    let mut paths = vec![];
    files(&crates_dir(), "slint", &mut paths);
    files(&crates_dir(), "rs", &mut paths);
    let mut docs = BTreeMap::new();
    let found: Vec<String> = paths
        .iter()
        .filter(|path| {
            let name = crate_path(path);
            !name.contains("/fixtures/") && !name.contains("/target/")
        })
        .flat_map(|path| spec_refs(&read(path), &mut docs))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_rules_catch_their_bad_fixtures() {
    assert_eq!(test_sleep(&fixture("bad_test-sleep.rs")).len(), 1);
    let refs = spec_refs(&fixture("bad_spec-ref.slint"), &mut BTreeMap::new());
    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(refs[0].contains("99.1") && refs[0].ends_with("docs/design-system.md"));
    assert!(refs[1].contains("5.15") && refs[1].ends_with("docs/architecture.md"));
}

#[test]
fn test_coverage_reads_the_driven_test_windows() {
    let sources = || {
        [
            Source::new(
                "dome-ui/components/chip/chip.slint",
                "export component Chip {}",
            ),
            Source::new(
                "dome-ui-harness/kit-chip-harness.slint",
                "export component KitChipHarness { Chip {} }",
            ),
        ]
    };
    let driven = Source::new(
        "dome-ui-harness/tests/chip_headless.rs",
        "KitChipHarness::new()",
    );
    let idle = Source::new(
        "dome-ui-harness/tests/other_headless.rs",
        "KitOtherHarness::new()",
    );
    let commented = Source::new(
        "dome-ui-harness/tests/chip_headless.rs",
        "// KitChipHarness::new()",
    );
    assert!(test_coverage(&sources(), std::slice::from_ref(&driven)).is_empty());
    assert_eq!(test_coverage(&sources(), &[idle]).len(), 1);
    assert_eq!(test_coverage(&sources(), &[commented]).len(), 1);
    let imported_only = [
        Source::new(
            "dome-ui/components/chip/chip.slint",
            "export component Chip {}",
        ),
        Source::new(
            "dome-ui-harness/kit-chip-harness.slint",
            "import { Chip } from \"@dome-ui\";\nexport component KitChipHarness { Rectangle {} }",
        ),
    ];
    assert_eq!(test_coverage(&imported_only, &[driven]).len(), 1);
}

#[test]
fn token_kit_coverage_skips_the_switches() {
    let tokens = Source::new(
        "dome-ui/tokens/size.slint",
        "export global Size { in-out property <bool> compact; out property <length> row: 1px; out property <length> row-h: 1px; }",
    );
    let kit = Source::new("kit/kit-tokens.slint", "x: Size.row;");
    assert_eq!(token_kit_coverage(&[tokens, kit]), vec!["Size.row-h"]);
}

#[test]
fn the_allow_lists_are_sorted() {
    let untested: Vec<&str> = UNTESTED.iter().map(|(name, _)| *name).collect();
    for list in [untested.as_slice(), NOT_IN_KIT] {
        let items: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        assert_eq!(out_of_order(&items), Vec::<String>::new());
    }
}

#[test]
fn spec_ref_reads_lists_and_ranges() {
    // `\u{a7}` is `§`, written so that `spec-ref` does not read these samples in this file.
    let refs = |text: &str| spec_refs(&Source::new("dome-ui/src/x.rs", text), &mut BTreeMap::new());
    assert!(refs("(\u{a7} 5.27 / 5.5 / 5.23, \u{a7} 5.13–5.15, \u{a7} 5.2, 5.3)").is_empty());
    assert_eq!(refs("(\u{a7} 5.27 / 5.99)").len(), 1);
    assert_eq!(refs("(\u{a7} 5.2, 5.98, 5.99)").len(), 2);
    assert_eq!(refs("(\u{a7} 5.13–5.97)").len(), 1);
}
