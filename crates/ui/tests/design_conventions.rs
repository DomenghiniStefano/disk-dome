//! The design system's rules on the `.slint` sources (`docs/design-system.md` § 10), read as text.
//!
//! Every rule runs on the real sources and on its fixtures in `tests/fixtures/conventions/`: each `bad_<rule>.slint`
//! must break that rule, `good.slint` must break none. The fixtures are checked as if they sat at the path written in
//! their first line (`// as: <path>`), so the rules' «where» is tested too.
//!
//! Paths: the app's files relative to `crates/ui/ui`; the design system's (Dome UI) as `dome-ui/` plus their path in
//! `crates/dome-ui/ui`; the components' test windows as `dome-ui-harness/` plus their path in
//! `crates/dome-ui-harness/ui`.

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

/// Throwaway spikes, not checked: the step-3 proof table (card 3c) and the title bar test (card 4.T1).
const EXEMPT: &[&str] = &["proof.slint", "spike/titlebar.slint"];

/// The files that set font properties, as the rule `font-literal` allows: `Label` draws every text, `SelectableLabel`
/// every selectable one, `TextEntry` every editable one. One path per line, in alphabetical order.
const FONT_OWNERS: &[&str] = &[
    "dome-ui/components/label.slint",
    "dome-ui/components/selectable-label.slint",
    "dome-ui/primitives/text-entry.slint",
];

struct Rule {
    name: &'static str,
    check: fn(&Source) -> Vec<String>,
}

struct Source {
    /// `crates/ui/ui/<path>`, or `dome-ui/<path in crates/dome-ui/ui>` for the design system, or
    /// `dome-ui-harness/<path in crates/dome-ui-harness/ui>` for the test windows, with `/`.
    path: String,
    /// The text with comments blanked out.
    code: String,
    /// `code` with the contents of string literals blanked out too.
    bare: String,
}

impl Source {
    fn new(path: &str, text: &str) -> Source {
        let code = strip_comments(text);
        let bare = Regex::new(r#""(?:[^"\\]|\\.)*""#)
            .expect("test data is valid")
            .replace_all(&code, "\"\"")
            .into_owned();
        Source {
            path: path.to_owned(),
            code,
            bare,
        }
    }
    fn in_tokens(&self) -> bool {
        self.path.starts_with("dome-ui/tokens/")
    }
    fn is_screen(&self) -> bool {
        self.path.starts_with("screens/") || self.path == "app.slint"
    }
}

fn strip_comments(text: &str) -> String {
    let block = Regex::new(r"(?s)/\*.*?\*/").expect("test data is valid");
    let text = block.replace_all(text, |c: &regex::Captures| {
        c[0].chars()
            .map(|ch| if ch == '\n' { '\n' } else { ' ' })
            .collect::<String>()
    });
    Regex::new(r"(?m)//.*$")
        .expect("test data is valid")
        .replace_all(&text, "")
        .into_owned()
}

fn hits(re: &str, text: &str) -> Vec<String> {
    Regex::new(re)
        .expect("test data is valid")
        .find_iter(text)
        .map(|m| m.as_str().to_owned())
        .collect()
}

const RULES: &[Rule] = &[
    Rule {
        name: "literal-colour",
        check: |s| {
            if s.in_tokens() {
                return vec![];
            }
            hits(
                r"#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b|\brgba?\(|\bhsla?\(|\bColors\.",
                &s.bare,
            )
        },
    },
    Rule {
        name: "literal-length",
        check: |s| {
            if s.in_tokens() {
                return vec![];
            }
            hits(r"\b\d*\.?\d+(?:px|phx|rem|pt|cm|mm|in)\b", &s.bare)
                .into_iter()
                .filter(|h| {
                    h.trim_start_matches(['0', '.'])
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit())
                })
                .collect()
        },
    },
    Rule {
        name: "literal-duration",
        check: |s| {
            if s.in_tokens() {
                return vec![];
            }
            hits(r"\b\d*\.?\d+(?:ms|s)\b", &s.bare)
        },
    },
    Rule {
        name: "font-literal",
        check: |s| {
            if s.in_tokens() || FONT_OWNERS.contains(&s.path.as_str()) {
                return vec![];
            }
            hits(
                r"\b(?:font-size|font-weight|font-family|letter-spacing)\s*:",
                &s.bare,
            )
        },
    },
    Rule {
        name: "std-widgets",
        check: |s| {
            if s.path.starts_with("dome-ui/components/") {
                return vec![];
            }
            hits(r#"from\s+"std-widgets\.slint""#, &s.code)
        },
    },
    Rule {
        name: "boundary",
        check: |s| {
            if !s.is_screen() {
                return vec![];
            }
            // Only the library itself, `@dome-ui`: never one of its files, by the library or by a relative path.
            hits(r#"from\s+"(?:@dome-ui/[^"]*|[^"@]*dome-ui[^"]*)""#, &s.code)
        },
    },
    Rule {
        name: "raw-element",
        check: |s| {
            if !s.is_screen() {
                return vec![];
            }
            hits(
                r"\b(?:Text|TextInput|TouchArea|FocusScope|Image|PopupWindow|Flickable)\s*(?:\{|inherits)|inherits\s+(?:Text|TextInput|TouchArea|FocusScope|Image|PopupWindow|Flickable)\b",
                &s.bare,
            )
        },
    },
    Rule {
        name: "flickable-drag",
        check: |s| {
            // A Flickable that pans on a mouse drag takes the drag from a scroll bar, a grip or a header inside it.
            Regex::new(r"\bFlickable\s*\{")
                .expect("test data is valid")
                .find_iter(&s.bare)
                .filter(|m| {
                    !Regex::new(r"(?:^|[^\w-])mouse-drag-pan-enabled\s*:\s*false\b")
                        .expect("test data is valid")
                        .is_match(block_after(&s.bare, m.end()))
                })
                .map(|m| m.as_str().to_owned())
                .collect()
        },
    },
    Rule {
        name: "untranslated",
        check: |s| {
            if s.path.starts_with("kit/") || s.path.starts_with("dome-ui-harness/") {
                return vec![];
            }
            hits(r#"\btext\s*:\s*"(?:[^"\\]|\\.)+""#, &s.code)
        },
    },
    Rule {
        name: "icon-label",
        check: |s| {
            // An `IconButton`, or a `Button`, `ToggleButton` or `MenuButton` with an `icon` and no `text`. Blind
            // spot: a button whose text is bound to an empty string is not recognised.
            let mut found = vec![];
            for m in Regex::new(r"\b(?:IconButton|ToggleButton|MenuButton|Button)\s*\{")
                .expect("test data is valid")
                .find_iter(&s.bare)
            {
                // The component's own definition is not a use of it.
                if s.bare[..m.start()].trim_end().ends_with("component") {
                    continue;
                }
                let body = block_after(&s.bare, m.end());
                let icon_only = m.as_str().starts_with("Icon")
                    || (has_property(body, "icon") && !has_property(body, "text"));
                if icon_only && !body.contains("accessible-label") {
                    found.push(m.as_str().to_owned());
                }
            }
            found
        },
    },
    Rule {
        name: "binary-units",
        check: |s| {
            if s.in_tokens() {
                return vec![];
            }
            hits(r#""[^"]*\b(?:GiB|MiB|TiB)\b[^"]*""#, &s.code)
        },
    },
];

/// Whether a component body sets `name` (`name: …`), not a longer property ending in it (`accessible-name:`).
fn has_property(body: &str, name: &str) -> bool {
    Regex::new(&format!(r"(?:^|[^\w-]){name}\s*:"))
        .expect("test data is valid")
        .is_match(body)
}

/// The text of the `{ … }` block that opens just before `start`.
fn block_after(text: &str, start: usize) -> &str {
    let mut depth = 1usize;
    for (i, c) in text[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &text[start..start + i];
                }
            }
            _ => {}
        }
    }
    &text[start..]
}

/// The roots of the sources and the prefix their paths get.
fn roots() -> [(PathBuf, &'static str); 3] {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    [
        (manifest.join("ui"), ""),
        (manifest.join("../dome-ui/ui"), "dome-ui/"),
        (manifest.join("../dome-ui-harness/ui"), "dome-ui-harness/"),
    ]
}

fn slint_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("test data is valid") {
        let path = entry.expect("test data is valid").path();
        if path.is_dir() {
            slint_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "slint") {
            out.push(path);
        }
    }
}

fn violations(source: &Source) -> Vec<String> {
    RULES
        .iter()
        .flat_map(|rule| {
            (rule.check)(source)
                .into_iter()
                .map(move |hit| format!("{}: {} `{}`", source.path, rule.name, hit))
        })
        .collect()
}

#[test]
fn sources_follow_the_rules() {
    let mut found = vec![];
    let mut sources = vec![];
    for (root, prefix) in roots() {
        let mut files = vec![];
        slint_files(&root, &mut files);
        for file in files {
            let rel = format!(
                "{prefix}{}",
                file.strip_prefix(&root)
                    .expect("test data is valid")
                    .to_string_lossy()
                    .replace('\\', "/")
            );
            if EXEMPT.contains(&rel.as_str()) {
                continue;
            }
            let source = Source::new(
                &rel,
                &fs::read_to_string(&file).expect("test data is valid"),
            );
            found.extend(violations(&source));
            sources.push(source);
        }
    }
    found.extend(kit_coverage(&sources));
    assert!(
        found.is_empty(),
        "design rules broken:\n{}",
        found.join("\n")
    );
}

/// `kit-coverage`: every component the library exports (`dome-ui/index.slint`) from `dome-ui/components/` appears in
/// `kit/kit.slint` or one of the sections it places from their own files (`kit/kit-<component>-section.slint`). A
/// component the library keeps to itself (`ButtonContent`) cannot be imported by the Kit; it shows through the
/// components built on it. Blind spot: a section file the Kit window does not place still counts.
fn kit_coverage(sources: &[Source]) -> Vec<String> {
    let kit_files: Vec<&str> = sources
        .iter()
        .filter(|s| {
            s.path == "kit/kit.slint"
                || (s.path.starts_with("kit/kit-") && s.path.ends_with("-section.slint"))
        })
        .map(|s| s.code.as_str())
        .collect();
    let kit = (!kit_files.is_empty()).then(|| kit_files.join("\n"));
    let index = sources.iter().find(|s| s.path == "dome-ui/index.slint");
    let export = Regex::new(r"export\s+component\s+([A-Za-z][\w-]*)").expect("test data is valid");
    sources
        .iter()
        .filter(|s| s.path.starts_with("dome-ui/components/"))
        .flat_map(|s| {
            export
                .captures_iter(&s.code)
                .map(|c| c[1].to_owned())
                .collect::<Vec<_>>()
        })
        .filter(|name| {
            index.is_none_or(|i| {
                Regex::new(&format!(r"\b{name}\b"))
                    .expect("test data is valid")
                    .is_match(&i.code)
            })
        })
        .filter(|name| {
            kit.as_deref().is_none_or(|k| {
                !Regex::new(&format!(r"\b{name}\b"))
                    .expect("test data is valid")
                    .is_match(k)
            })
        })
        .map(|name| format!("kit/kit.slint: kit-coverage `{name}` missing"))
        .collect()
}

fn fixture(name: &str) -> Source {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/conventions")
        .join(name);
    let text = fs::read_to_string(&path).expect("test data is valid");
    let first = text.lines().next().expect("test data is valid");
    let as_path = first
        .strip_prefix("// as: ")
        .expect("a fixture starts with `// as: <path>`");
    Source::new(as_path.trim(), &text)
}

#[test]
fn every_rule_catches_its_bad_fixture() {
    for rule in RULES {
        let source = fixture(&format!("bad_{}.slint", rule.name));
        assert!(
            !(rule.check)(&source).is_empty(),
            "rule {} missed its bad fixture",
            rule.name
        );
    }
}

#[test]
fn the_good_fixture_breaks_no_rule() {
    let source = fixture("good.slint");
    assert_eq!(violations(&source), Vec::<String>::new());
}

#[test]
fn kit_coverage_catches_a_missing_component() {
    let component = Source::new("dome-ui/components/chip.slint", "export component Chip {}");
    let kit = Source::new(
        "kit/kit.slint",
        "export component KitWindow { Rectangle {} }",
    );
    assert_eq!(kit_coverage(&[component, kit]).len(), 1);
}

#[test]
fn kit_coverage_reads_the_section_files() {
    let component = Source::new("dome-ui/components/chip.slint", "export component Chip {}");
    let kit = Source::new(
        "kit/kit.slint",
        "export component KitWindow { KitChipSection {} }",
    );
    let section = Source::new(
        "kit/kit-chip-section.slint",
        "export component KitChipSection { Chip {} }",
    );
    assert!(kit_coverage(&[component, kit, section]).is_empty());
}

#[test]
fn icon_label_catches_an_icon_only_button() {
    let rule = RULES
        .iter()
        .find(|r| r.name == "icon-label")
        .expect("test data is valid");
    let count = |code: &str| (rule.check)(&Source::new("screens/main/main.slint", code)).len();
    assert_eq!(count("Button { icon: Icons.x; }"), 1);
    assert_eq!(count("ToggleButton { icon: Icons.regex; }"), 1);
    assert_eq!(
        count(r#"ToggleButton { icon: Icons.regex; accessible-label: @tr("Regex"); }"#),
        0
    );
    assert_eq!(
        count(r#"Button { icon: Icons.x; accessible-label: @tr("Close"); }"#),
        0
    );
    assert_eq!(
        count(r#"Button { icon: Icons.play; text: @tr("Scan"); }"#),
        0
    );
    assert_eq!(count(r#"Button { text: @tr("Scan"); }"#), 0);
    assert_eq!(
        count(r#"ToggleButton { icon: Icons.filter; text: @tr("Filters"); }"#),
        0
    );
}
