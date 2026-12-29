//! The design rules that read across files (`docs/slint.md` › Automatic checks): every exported component has an
//! off-screen test (`test-coverage`), every token is shown in the Kit (`token-kit-coverage`), the UI tests never sleep
//! (`test-sleep`), every `§` or `›` reference in the code and the docs names a heading (`spec-ref`), and the tests' helpers
//! and waits have one home and their code is written once (`test-helper-home`, `test-waits`, `dup-block` over the
//! tests). Each rule's blind spots are written beside it; a fixture of `tests/fixtures/conventions/` or a unit test proves it fires.

mod conventions;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use regex::Regex;

use conventions::{
    APP_COMPONENTS, Source, against_allowed, block_after, crate_path, crates_dir, duplicate_blocks,
    exported_components, files, fixture, hits, library_components, names, out_of_order, read_file,
    slint_sources,
};

/// The Kit's token page, the only file `token-kit-coverage` reads.
const TOKEN_PAGE: &str = "kit/kit-tokens.slint";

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
        "Tooltip",
        "drawn by the controls' `tooltip` property: `tooltip_headless.rs` drives it on two Buttons",
    ),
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

/// `token-kit-coverage`: every token (an `out` property of an exported global in Dome UI's `tokens/`) is named on the
/// Kit's token page (`TOKEN_PAGE`) as `Global.token`; a name in another Kit file does not count. The run-time switches
/// (`in-out`: the theme, the density, the palette, reduced motion) are set, not shown; the primitive ramps (`Palette`,
/// a global its file keeps to itself) show through the roles that use them. Blind spot: a token named on the page's
/// code but not drawn.
fn token_kit_coverage(sources: &[Source]) -> Vec<String> {
    let named = Regex::new(r"\b([A-Z]\w*)\.([\w-]+)").expect("test data is valid");
    let shown: BTreeSet<String> = sources
        .iter()
        .filter(|s| s.path == TOKEN_PAGE)
        .flat_map(|s| {
            named
                .captures_iter(&s.code)
                .map(|c| format!("{}.{}", &c[1], &c[2]))
                .collect::<Vec<_>>()
        })
        .collect();
    let global = Regex::new(r"\bexport\s+global\s+(\w+)\s*\{").expect("test data is valid");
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

/// The doc a `§ n` with no doc's path before it names.
const SPEC: &str = "docs/screens.md";

/// The text of every heading (`10. Automatic checks`, `8.4 Names`, `Tokens`) of the doc at `path`.
fn headings(path: &Path) -> BTreeSet<String> {
    Regex::new(r"(?m)^#+[ \t]+(.+?)[ \t]*$")
        .expect("test data is valid")
        .captures_iter(&read_file(path))
        .map(|c| c[1].to_owned())
        .collect()
}

/// The number a heading opens with: `10. Automatic checks` → `10`, `8.4 Names` → `8.4`, `Tokens` → none.
fn heading_number(heading: &str) -> Option<&str> {
    let number = heading.split_whitespace().next()?.trim_end_matches('.');
    number
        .split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        .then_some(number)
}

/// Whether `text` (what follows a `›`) opens with one of `headings` and the heading ends there (`Tokens: the
/// families` names `Tokens`; `Tokenset` does not).
fn opens_with_heading(text: &str, headings: &BTreeSet<String>) -> bool {
    headings.iter().any(|h| {
        text.strip_prefix(h.as_str())
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
    })
}

/// The line of `text` at byte `at`, from 1.
fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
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

/// `spec-ref`: in `source`'s text, comments included,
/// - every `§ n`, `§ n.m`, `§ n.m.k`, the end of a range (`§ 6.11–6.14`) and the numbers of a list
///   (`§ 6.17 / 6.5 / 6.18`, `§ 6.2, 6.3`) names a numbered heading of `SPEC`, or of the doc whose path (ending in
///   `.md`) is written just before it;
/// - every `<path>.md › <Heading>` (a `«` before the heading allowed, the heading free to run on to the next line)
///   names the exact text of a heading of that doc, case included.
///
/// `docs` keeps each doc's headings, read once. Blind spots: a `§` by title (`§ Performance targets`) and a `›` with no
/// doc's path before it; a heading that exists but is the wrong one; a `›` heading followed by more words reads as
/// that heading (`› Tokens rules`); a list item without a dot (`§ 6.2, 6`); after a doc's path, a later `§` of the
/// same sentence is read against `SPEC`.
fn spec_refs(source: &Source, docs: &mut BTreeMap<PathBuf, BTreeSet<String>>) -> Vec<String> {
    let reference = Regex::new(
        r"(?:([\w./-]+\.md)`?\s*)?§\s*(\d+(?:\.\d+)*)((?:\s*(?:[–/,-])\s*\d+(?:\.\d+)+)*)",
    )
    .expect("test data is valid");
    let item = Regex::new(r"\d+(?:\.\d+)+").expect("test data is valid");
    let titled = Regex::new(r"([\w./-]+\.md)`?\s*›\s*«?").expect("test data is valid");
    let mut headings_of = |doc: &str| {
        doc_path(&source.path, doc).map(|path| {
            docs.entry(path.clone())
                .or_insert_with(|| headings(&path))
                .clone()
        })
    };
    let mut found = vec![];
    for c in reference.captures_iter(&source.text) {
        let doc = c.get(1).map_or(SPEC, |d| d.as_str());
        let known = headings_of(doc);
        let line = line_at(&source.text, c.get(0).map_or(0, |m| m.start()));
        let tail = c.get(3).map_or("", |t| t.as_str());
        for number in std::iter::once(&c[2]).chain(item.find_iter(tail).map(|m| m.as_str())) {
            if !known
                .as_ref()
                .is_some_and(|k| k.iter().any(|h| heading_number(h) == Some(number)))
            {
                found.push(format!(
                    "{}:{line}: spec-ref `§ {number}` names no heading of {doc}",
                    source.path
                ));
            }
        }
    }
    for c in titled.captures_iter(&source.text) {
        let doc = &c[1];
        let whole = c.get(0).expect("test data is valid");
        // A heading cut by the line's end goes on after the next line's comment marks or indent.
        let text = source.text[whole.end()..]
            .lines()
            .take(2)
            .map(|l| l.trim_start().trim_start_matches(['/', '!']).trim())
            .collect::<Vec<_>>()
            .join(" ");
        if !headings_of(doc).is_some_and(|k| opens_with_heading(&text, &k)) {
            let line = line_at(&source.text, whole.start());
            let shown: String = text.chars().take(40).collect();
            found.push(format!(
                "{}:{line}: spec-ref `› {shown}` names no heading of {doc}",
                source.path
            ));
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
    let missing = token_kit_coverage(&slint_sources());
    assert!(
        missing.is_empty(),
        "token-kit-coverage:\n{}",
        missing.join("\n")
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

/// The docs outside `crates/`: the `.md` files at the repository's root, in `docs/` and in `.claude/`, with their
/// path from the root.
fn docs_outside_crates() -> Vec<Source> {
    let root = crates_dir().join("..");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("{}: {e}", root.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "md"))
        .collect();
    for dir in ["docs", ".claude"] {
        files(&root.join(dir), "md", &mut paths);
    }
    paths
        .iter()
        .map(|path| {
            let name = path
                .strip_prefix(&root)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .to_string_lossy()
                .replace('\\', "/");
            Source::new(&name, &read_file(path))
        })
        .collect()
}

#[test]
fn every_spec_reference_names_a_heading() {
    let mut paths = vec![];
    for ext in ["slint", "rs", "md"] {
        files(&crates_dir(), ext, &mut paths);
    }
    let mut docs = BTreeMap::new();
    let found: Vec<String> = paths
        .iter()
        .filter(|path| {
            let name = crate_path(path);
            !name.contains("/fixtures/") && !name.contains("/target/")
        })
        .map(|path| read(path))
        .chain(docs_outside_crates())
        .flat_map(|source| spec_refs(&source, &mut docs))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Every `.slint` or `.rs` file a table row of Dome UI's map (`crates/dome-ui/README.md`) names exists under `crates/`:
/// a path from `crates/`, or the end of one (`kit-cards-section.slint`). Blind spot: a name that exists in another
/// folder than the one its column means.
#[test]
fn the_dome_ui_map_names_real_files() {
    let map = read_file(&crates_dir().join("dome-ui/README.md"));
    let mut paths = vec![];
    for ext in ["slint", "rs"] {
        files(&crates_dir(), ext, &mut paths);
    }
    let known: Vec<String> = paths.iter().map(|path| crate_path(path)).collect();
    let named = Regex::new(r"`([\w./-]+\.(?:slint|rs))`").expect("test data is valid");
    let missing: Vec<String> = map
        .lines()
        .filter(|line| line.starts_with('|'))
        .flat_map(|line| {
            named
                .captures_iter(line)
                .map(|c| c[1].to_owned())
                .collect::<Vec<_>>()
        })
        .filter(|name| {
            let from_crates = name.trim_start_matches("crates/");
            !known
                .iter()
                .any(|k| k == from_crates || k.ends_with(&format!("/{name}")))
        })
        .collect();
    assert!(missing.is_empty(), "missing: {missing:?}");
}

#[test]
fn the_rules_catch_their_bad_fixtures() {
    assert_eq!(test_sleep(&fixture("bad_test-sleep.rs")).len(), 1);
    let refs = spec_refs(&fixture("bad_spec-ref.slint"), &mut BTreeMap::new());
    assert_eq!(refs.len(), 4, "{refs:?}");
    assert!(refs[0].contains("99.1") && refs[0].ends_with(SPEC));
    assert!(refs[1].contains("5.15") && refs[1].ends_with("docs/architecture.md"));
    assert!(refs[2].contains("› Automatic check)") && refs[2].ends_with("docs/slint.md"));
    assert!(refs[3].contains("› tokens") && refs[3].ends_with("docs/slint.md"));
    let good = spec_refs(&fixture("good.slint"), &mut BTreeMap::new());
    assert!(good.is_empty(), "{good:?}");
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
    let kit = Source::new(TOKEN_PAGE, "x: Size.row;");
    assert_eq!(token_kit_coverage(&[tokens, kit]), vec!["Size.row-h"]);
}

#[test]
fn token_kit_coverage_skips_the_private_ramps() {
    let tokens = Source::new(
        "dome-ui/tokens/theme.slint",
        "global Palette { out property <color> grey-500: #808080; }\nexport global Theme { out property <color> bg: Palette.grey-500; }",
    );
    let kit = Source::new(TOKEN_PAGE, "x: Theme.bg;");
    assert!(token_kit_coverage(&[tokens, kit]).is_empty());
}

#[test]
fn token_kit_coverage_reads_the_token_page_only() {
    let tokens = Source::new(
        "dome-ui/tokens/size.slint",
        "export global Size { out property <length> row: 1px; }",
    );
    let page = Source::new(TOKEN_PAGE, "x: Size.row;");
    let elsewhere = Source::new("kit/kit-chip-section.slint", "width: Size.row;");
    assert_eq!(
        token_kit_coverage(&[tokens, elsewhere]),
        vec!["Size.row"],
        "a name in another Kit file is not the token page"
    );
    let tokens = Source::new(
        "dome-ui/tokens/size.slint",
        "export global Size { out property <length> row: 1px; }",
    );
    assert!(token_kit_coverage(&[tokens, page]).is_empty());
}

#[test]
fn the_allow_list_is_sorted() {
    let untested: Vec<String> = UNTESTED.iter().map(|(name, _)| name.to_string()).collect();
    assert_eq!(out_of_order(&untested), Vec::<String>::new());
}

#[test]
fn spec_ref_reads_lists_and_ranges() {
    // `\u{a7}` is `§`, written so that `spec-ref` does not read these samples in this file.
    let refs = |text: &str| spec_refs(&Source::new("dome-ui/src/x.rs", text), &mut BTreeMap::new());
    assert!(refs("(\u{a7} 6.17 / 6.5 / 6.18, \u{a7} 6.11–6.14, \u{a7} 6.2, 6.3)").is_empty());
    // A product section: the components' sections leave `docs/screens.md` as their behaviour moves to tests.
    assert_eq!(refs("(\u{a7} 6.2 / 6.99)").len(), 1);
    assert_eq!(refs("(\u{a7} 6.2, 6.98, 6.99)").len(), 2);
    assert_eq!(refs("(\u{a7} 6.2–6.97)").len(), 1);
}

// The test helpers' own rules (`CLAUDE.md` › Implementation rules: test helpers have one home): a helper the shared
// crates hold is not written again in a test, a wait is named after its token in `dome_ui_headless::waits`, and the
// code of the tests is written once (`dup-block` over the tests, gestures aside).

/// The helpers that live in `dome-ui-headless` (`Headless`, `access`, `lengths`, `pixels`) or in `tests/support/`: a test
/// file calls them and never writes its own; with the names its copies were written under before (`raised_pixels`,
/// `rgb`). One per line, in byte order.
const HOMED_HELPERS: &[&str] = &[
    "bubble",
    "count_pixels",
    "description",
    "ink_columns",
    "ink_columns_in_box",
    "ink_rows",
    "key",
    "named",
    "near",
    "near_within",
    "on_kit_thread",
    "only",
    "over",
    "pixel",
    "pixels_in",
    "press_button",
    "raised_pixels",
    "rgb",
    "rgba",
    "save_shot",
    "settle",
    "show_sections",
    "type_keys",
    "value",
];

/// The names a wait of the tests takes when it is written again instead of read from `dome_ui_headless::waits`:
/// its own names, and those the waits replaced (named after a gesture, not a token). One per line, in byte order.
const WAIT_NAMES: &[&str] = &[
    "AFTER_CLICKS",
    "AFTER_DELAY",
    "AFTER_EASE",
    "AFTER_FADE",
    "AFTER_FAST",
    "AFTER_REST",
    "AFTER_TOOLTIP_DELAY",
    "BEFORE_DELAY",
    "BEFORE_TOOLTIP_DELAY",
    "COLOUR",
    "FADE",
    "INTO_BASE",
    "INTO_EXIT",
    "INTO_EXIT_FADE",
    "MENU_FADE",
    "MENU_GONE",
    "MENU_SHOWN",
    "OPENED",
    "PAST_BASE",
    "PAST_DOUBLE_CLICK",
    "PAST_FAST",
    "PAST_MODAL_WATCH",
    "PAST_REST",
    "PAST_SEARCH_REST",
    "PAST_TOOLTIP_DELAY",
    "PAST_TOOLTIP_WATCH",
    "PAST_TYPEAHEAD_RESET",
    "POPUP_SHOWN",
    "QUARTER_SPIN",
    "QUARTER_TURN",
    "SHORT_OF_TOOLTIP_DELAY",
    "SHORT_OF_TYPEAHEAD_RESET",
    "TOOLTIP_WAIT",
    "TYPEAHEAD_RESET",
];

/// The pairs of test files (in byte order; a file with itself for a repeat inside it) whose shared blocks stay, with
/// why. A pair that no longer shares a block fails, so the list only shrinks. Sorted.
const ALLOWED_TEST_DUPLICATES: &[(&str, &str, &str)] = &[
    (
        "dome-ui-harness/tests/search_chips_headless.rs",
        "dome-ui-harness/tests/search_chips_headless.rs",
        "the opener's result taken apart, one name a line, as rustfmt lays it out",
    ),
    (
        "dome-ui-harness/tests/segmented_headless.rs",
        "dome-ui-harness/tests/tabs_headless.rs",
        "one `assert_eq!` on two components' test windows, which name their parts alike: the windows are two types, so \
         a shared helper would only take the two widths and hold that one assert",
    ),
];

/// The tests' code: the off-screen tests and `tests/support/`, with their path under `crates/`.
fn test_sources() -> Vec<Source> {
    let mut support = vec![];
    files(&crates_dir().join("ui/tests/support"), "rs", &mut support);
    let mut sources = headless_tests();
    sources.extend(support.iter().map(|path| read(path)));
    sources
}

/// `test-helper-home`: a test file that writes a helper of `HOMED_HELPERS` at its top level. Blind spots: the same
/// helper under another name; a closure doing its job.
fn test_helper_home(source: &Source) -> Vec<String> {
    hits(
        &format!(r"(?m)^fn ({})\b", HOMED_HELPERS.join("|")),
        &source.code,
    )
}

/// `test-waits`: a test file that declares a wait of `WAIT_NAMES`, its type written `Duration` or
/// `std::time::Duration`. Blind spots: a wait under a new name (`SHORT_OF_SUBMENU`, `HALF_FAST`: a wait one file reads
/// stays there, one that two files read goes to `waits`); a duration written at the call.
fn test_waits(source: &Source) -> Vec<String> {
    hits(
        &format!(
            r"(?m)^const ({}): (?:std::time::)?Duration\b",
            WAIT_NAMES.join("|")
        ),
        &source.code,
    )
}

/// One allowed pair of `ALLOWED_TEST_DUPLICATES`, as `duplicate_blocks` names it.
fn allowed_test_pair((first, second, _): &(&str, &str, &str)) -> String {
    format!("{first} | {second}")
}

#[test]
fn test_helpers_live_in_their_home() {
    let found: Vec<String> = headless_tests()
        .iter()
        .flat_map(|s| {
            test_helper_home(s)
                .into_iter()
                .map(move |hit| format!("{}: test-helper-home `{hit}`", s.path))
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn test_waits_come_from_their_tokens() {
    let found: Vec<String> = headless_tests()
        .iter()
        .flat_map(|s| {
            test_waits(s)
                .into_iter()
                .map(move |hit| format!("{}: test-waits `{hit}`", s.path))
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn test_code_is_written_once() {
    let found = duplicate_blocks(&test_sources());
    let pairs: Vec<String> = found.keys().cloned().collect();
    let allowed: Vec<String> = ALLOWED_TEST_DUPLICATES
        .iter()
        .map(allowed_test_pair)
        .collect();
    let differ: Vec<String> = against_allowed(&pairs, &allowed)
        .into_iter()
        .map(|pair| match found.get(&pair) {
            Some(block) => format!("{pair}:\n{block}"),
            None => pair,
        })
        .collect();
    assert!(
        differ.is_empty(),
        "dup-block: test code written twice (extract it into the file, `tests/support/` or `dome-ui-headless`, or \
         list the pair in ALLOWED_TEST_DUPLICATES with why):\n\n{}",
        differ.join("\n\n")
    );
}

#[test]
fn the_test_lists_are_sorted() {
    let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    assert_eq!(out_of_order(&names(HOMED_HELPERS)), Vec::<String>::new());
    assert_eq!(out_of_order(&names(WAIT_NAMES)), Vec::<String>::new());
    let allowed: Vec<String> = ALLOWED_TEST_DUPLICATES
        .iter()
        .map(allowed_test_pair)
        .collect();
    assert_eq!(out_of_order(&allowed), Vec::<String>::new());
    for (first, second, reason) in ALLOWED_TEST_DUPLICATES {
        assert!(first <= second && !reason.is_empty(), "{first} | {second}");
    }
}

#[test]
fn the_test_rules_catch_their_bad_fixtures() {
    assert_eq!(
        test_helper_home(&fixture("bad_test-helper-home.rs")),
        ["fn settle", "fn near"]
    );
    assert_eq!(
        test_waits(&fixture("bad_test-waits.rs")),
        [
            "const AFTER_FADE: Duration",
            "const MENU_SHOWN: std::time::Duration"
        ]
    );
    let copies: Vec<String> = duplicate_blocks(&[fixture("bad_dup-block-test.rs")])
        .into_keys()
        .collect();
    assert_eq!(
        copies,
        ["dome-ui-harness/tests/chip_headless.rs | dome-ui-harness/tests/chip_headless.rs"]
    );
}

#[test]
fn dup_block_leaves_a_tests_gestures_out() {
    // Six gestures and the opener, twice: a script of gestures, no copy.
    let script = "let (mut headless, harness) = open();\nheadless.key(Key::Tab);\nheadless.key(Key::Tab);\n\
                  headless.key(Key::Down);\nheadless.key(Key::Down);\nheadless.key(Key::Return);\n\
                  headless.settle();\n";
    let twice = Source::new(
        "dome-ui-harness/tests/chip_headless.rs",
        &format!("#[test]\nfn one() {{\n{script}}}\n#[test]\nfn two() {{\n{script}}}\n"),
    );
    assert!(duplicate_blocks(&[twice]).is_empty());
    // A `.slint` file keeps every line: the same lines there are a copy.
    let slint = Source::new("components/one.slint", &format!("{script}x: 1;\n{script}"));
    assert_eq!(duplicate_blocks(&[slint]).len(), 1);
}
