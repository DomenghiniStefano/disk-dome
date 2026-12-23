//! The design system's rules on the `.slint` sources (`docs/design-system.md` § 10), read as text, one file at a
//! time; the rules that read across files are in `design_cross_checks.rs`.
//!
//! Every rule runs on the real sources and on its fixtures in `tests/fixtures/conventions/`: each `bad_<rule>.slint`
//! must break that rule, `good.slint` must break none. Each rule's blind spots are written beside it.

mod conventions;

use regex::Regex;

use conventions::{Source, block_after, fixture, hits, slint_sources};

/// Throwaway spikes, not checked: the step-3 proof table (card 3c) and the title bar test (card 4.T1).
const EXEMPT: &[&str] = &["proof.slint", "spike/titlebar.slint"];

// The owners of the raw elements in Dome UI (rule `raw-element`), one path per line, in alphabetical order. Every
// other Dome UI file builds on them.

/// The files that draw text, the only ones that place `Text` or `TextInput` and set font properties (rule
/// `font-literal` too): `Label` draws every text, `SelectableLabel` every selectable one, `TextEntry` every editable
/// one.
const TEXT_OWNERS: &[&str] = &[
    "dome-ui/components/label.slint",
    "dome-ui/components/selectable-label.slint",
    "dome-ui/primitives/text-entry.slint",
];

/// The files that place an `Image`: `Icon` draws every icon, the Treemap its pixel buffer.
const IMAGE_OWNERS: &[&str] = &[
    "dome-ui/components/icon.slint",
    "dome-ui/components/treemap.slint",
];

/// The files that place a `TouchArea`: `Pressable` gives a control its clicks; the others drag, watch the hover or
/// catch a click outside, which `Pressable` does not do.
const POINTER_OWNERS: &[&str] = &[
    "dome-ui/components/context-menu.slint",
    "dome-ui/components/dialog.slint",
    "dome-ui/components/field-label.slint",
    "dome-ui/components/menu-list.slint",
    "dome-ui/components/scroll-bar.slint",
    "dome-ui/components/search-field.slint",
    "dome-ui/components/splitter.slint",
    "dome-ui/components/table.slint",
    "dome-ui/components/text-field.slint",
    "dome-ui/components/toast.slint",
    "dome-ui/components/tooltip.slint",
    "dome-ui/components/treemap.slint",
    "dome-ui/primitives/pressable.slint",
];

/// The files that place a `FocusScope`: `FocusTarget` gives a control its focus and keys; the others hold the keys
/// of a whole popup, list or field.
const FOCUS_OWNERS: &[&str] = &[
    "dome-ui/components/context-menu.slint",
    "dome-ui/components/dialog.slint",
    "dome-ui/components/menu-button.slint",
    "dome-ui/components/menu-list.slint",
    "dome-ui/components/menu.slint",
    "dome-ui/components/search-field.slint",
    "dome-ui/components/select.slint",
    "dome-ui/components/table.slint",
    "dome-ui/components/text-field.slint",
    "dome-ui/components/toast.slint",
    "dome-ui/components/treemap.slint",
    "dome-ui/primitives/focus-target.slint",
];

/// A break the tree keeps on purpose, with its reason: a rule's hit containing `hit` in the file at `path`. An entry
/// that no longer matches anything fails the tree's test, so the list only shrinks. Sorted by rule, path and hit.
struct Allowed {
    rule: &'static str,
    path: &'static str,
    hit: &'static str,
    reason: &'static str,
}

const ALLOWED: &[Allowed] = &[
    Allowed {
        rule: "callback-name",
        path: "dome-ui/components/table.slint",
        hit: "room-changed",
        reason: "the Table's report of its room, wired by Rust in three files (`on_room_changed`): renaming it is an \
                 interface change for the table's own card",
    },
    Allowed {
        rule: "callback-name",
        path: "file-types-panel.slint",
        hit: "room-changed",
        reason: "hands the Table's `room-changed` to Rust under the same name: renamed with it",
    },
    Allowed {
        rule: "raw-element",
        path: "components/action-progress.slint",
        hit: "Flickable",
        reason: "the running operations' popup scrolls its rows itself: Dome UI has no popup panel to build it from yet",
    },
    Allowed {
        rule: "raw-element",
        path: "components/action-progress.slint",
        hit: "FocusScope",
        reason: "the running operations' popup holds the focus itself: Dome UI has no popup panel to build it from yet",
    },
    Allowed {
        rule: "raw-element",
        path: "components/action-progress.slint",
        hit: "PopupWindow",
        reason: "the running operations' popup is its own `PopupWindow`: Dome UI has no popup panel to build it from yet",
    },
];

struct Rule {
    name: &'static str,
    check: fn(&Source) -> Vec<String>,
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
            if s.in_tokens() || TEXT_OWNERS.contains(&s.path.as_str()) {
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
            if s.is_screen() {
                return hits(
                    &raw("Text|TextInput|TouchArea|FocusScope|Image|PopupWindow|Flickable"),
                    &s.bare,
                );
            }
            // In Dome UI each of these elements is placed only by its owners. Blind spots: `PopupWindow`,
            // `Flickable` and `Path` have no owners list; the Kit and the test windows are not checked.
            if !s.path.starts_with("dome-ui/") {
                return vec![];
            }
            [
                ("Text|TextInput", TEXT_OWNERS),
                ("Image", IMAGE_OWNERS),
                ("TouchArea", POINTER_OWNERS),
                ("FocusScope", FOCUS_OWNERS),
            ]
            .iter()
            .filter(|(_, owners)| !owners.contains(&s.path.as_str()))
            .flat_map(|(elements, _)| hits(&raw(elements), &s.bare))
            .collect()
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
    Rule {
        name: "file-header",
        check: |s| {
            // The file opens with a comment line (its role and spec section). Blind spot: what the line says.
            let first = s.text.lines().next().unwrap_or_default();
            if first
                .strip_prefix("//")
                .is_some_and(|rest| !rest.trim().is_empty())
            {
                return vec![];
            }
            vec![first.to_owned()]
        },
    },
    Rule {
        name: "variant-type",
        check: |s| {
            // A variant, size, kind, tone, side, alignment or mode held in a string, as a property or a struct
            // field: they are enums. Blind spots: such a string under another name; a name ending in `-size` is a
            // size written out as text (`total-size`), not a variant.
            if !s.ships() {
                return vec![];
            }
            let name = r"(?:(?:[\w-]+-)?(?:variant|kind|tone|mode|side|align)|size)";
            [
                format!(r"\bproperty\s*<string>\s*{name}\s*[;:<]"),
                format!(r"(?:^|[{{,\s]){name}\s*:\s*string\b"),
            ]
            .iter()
            .flat_map(|re| hits(re, &s.bare))
            .collect()
        },
    },
    Rule {
        name: "callback-name",
        check: |s| {
            // Callbacks are events (`selected`), never `changed`, which reads like a `changed <property>` handler.
            // Blind spot: a change said in other words (`updated`).
            if !s.ships() {
                return vec![];
            }
            hits(r"\bcallback\s+[\w-]*changed\b", &s.bare)
        },
    },
    Rule {
        name: "index-name",
        check: |s| {
            // An index ends in `-index`: an `int` named after what it points at (`highlighted`) is caught. Blind
            // spot: an index under another name (`row`, `at`).
            if !s.ships() {
                return vec![];
            }
            hits(
                r"\bproperty\s*<int>\s*(?:[\w-]+-)?(?:current|selected|highlighted)\s*[;:<]",
                &s.bare,
            )
        },
    },
    Rule {
        name: "popup-name",
        check: |s| {
            // What floats over the window is a popup, never a popover or a flyout. Blind spot: comments and visible
            // text are not read (they may quote another library's word).
            hits(r"(?i)popover|flyout", &s.bare)
        },
    },
    Rule {
        name: "in-out-reason",
        check: |s| {
            // An `in-out` property, or one bound both ways (`<=>`), carries a comment saying why: on its line, or
            // just above it or above the declarations it is grouped with. Blind spots: what the comment says; a
            // `<=>` on a child element (the property it feeds is the one declared); globals, whose properties Rust
            // and Slint both write by nature; the Kit and the test windows.
            if !s.ships() {
                return vec![];
            }
            let declared =
                Regex::new(r"\bin-out\s+property\b|\bproperty\b.*<=>").expect("test data is valid");
            let opens =
                Regex::new(r"^\s*(?:export\s+)?(global|component)\b").expect("test data is valid");
            let text: Vec<&str> = s.text.lines().collect();
            let code: Vec<&str> = s.code.lines().collect();
            let mut in_global = false;
            let mut found = vec![];
            for (i, line) in code.iter().enumerate() {
                if let Some(c) = opens.captures(line) {
                    in_global = &c[1] == "global";
                }
                if in_global || !declared.is_match(line) || text[i].contains("//") {
                    continue;
                }
                let explained = text[..i]
                    .iter()
                    .zip(&code[..i])
                    .rev()
                    .find(|(t, c)| t.trim_start().starts_with("//") || !c.contains("property"))
                    .is_some_and(|(t, _)| t.trim_start().starts_with("//"));
                if !explained {
                    found.push(line.trim().to_owned());
                }
            }
            found
        },
    },
    Rule {
        name: "no-transform",
        check: |s| {
            // The software renderer draws no rotation and no scale (`docs/slint.md`, Slint 1.19 traps).
            hits(
                r"(?m)(?:^|[^\w-])(?:transform-rotation|transform-scale(?:-[xy])?|rotation-angle)\s*:",
                &s.bare,
            )
        },
    },
    Rule {
        name: "flickable-viewport",
        check: |s| {
            // `Flickable` takes `content-*`; `viewport-*` is deprecated (`docs/slint.md`, Slint 1.19 traps).
            hits(r"(?m)(?:^|[^\w-])viewport-(?:x|y|width|height)\b", &s.bare)
        },
    },
    Rule {
        name: "accessible-role",
        check: |s| {
            // A component that places a control's behaviour (`Pressable`, `FocusTarget`) tells Narrator what the
            // control is. Blind spots: one `accessible-role` in the file covers all of its controls; a control built
            // on a raw `TouchArea` or `FocusScope` is not seen; the primitives themselves are not checked.
            if !(s.path.starts_with("dome-ui/components/") || s.is_screen())
                || s.bare.contains("accessible-role")
            {
                return vec![];
            }
            hits(r"\b(?:Pressable|FocusTarget)\s*\{", &s.bare)
                .into_iter()
                .take(1)
                .collect()
        },
    },
    Rule {
        name: "sorted-lists",
        check: |s| {
            // The lists every component registers in hold one item per line in alphabetical order, so two branches
            // never touch the same line (`docs/slint.md` › Where a new component registers): the files listed by
            // `index.slint`, `enums.slint` and `harness.slint`, and the names in the multi-line exports of
            // `app.slint` and `harness.slint` (what Rust wires). Blind spots: the order of the names one file
            // exports in `index.slint` and `enums.slint`; the Rust lists (`design_system.rs`, `lib.rs`).
            let mut found = vec![];
            let listed = match s.path.as_str() {
                "dome-ui/index.slint" => Some("components/"),
                "dome-ui/enums.slint" => Some("enums/"),
                "dome-ui-harness/harness.slint" => Some("kit-"),
                _ => None,
            };
            if let Some(listed) = listed {
                let files: Vec<String> = Regex::new(&format!(r#"from\s+"({listed}[^"]*)\.slint""#))
                    .expect("test data is valid")
                    .captures_iter(&s.code)
                    .map(|c| c[1].to_owned())
                    .collect();
                found.extend(out_of_order(&files));
            }
            if matches!(
                s.path.as_str(),
                "app.slint" | "dome-ui-harness/harness.slint"
            ) {
                for block in Regex::new(r"export\s*\{([^}]*\n[^}]*)\}")
                    .expect("test data is valid")
                    .captures_iter(&s.code)
                {
                    let names: Vec<String> = block[1]
                        .split(',')
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned)
                        .collect();
                    found.extend(out_of_order(&names));
                }
            }
            found
        },
    },
];

/// The pattern of a raw element among `elements` (`Text|Image`), placed or inherited.
fn raw(elements: &str) -> String {
    format!(r"\b(?:{elements})\s*(?:\{{|inherits)|inherits\s+(?:{elements})\b")
}

/// Each item of `items` that does not come after the one before it, as `<item> after <previous>`.
fn out_of_order(items: &[String]) -> Vec<String> {
    items
        .windows(2)
        .filter(|pair| pair[0] >= pair[1])
        .map(|pair| format!("{} after {}", pair[1], pair[0]))
        .collect()
}

/// Whether a component body sets `name` (`name: …`), not a longer property ending in it (`accessible-name:`).
fn has_property(body: &str, name: &str) -> bool {
    Regex::new(&format!(r"(?:^|[^\w-]){name}\s*:"))
        .expect("test data is valid")
        .is_match(body)
}

/// Every rule's hits in `source`, as `(rule, hit)`.
fn violations(source: &Source) -> Vec<(&'static str, String)> {
    RULES
        .iter()
        .flat_map(|rule| {
            (rule.check)(source)
                .into_iter()
                .map(move |hit| (rule.name, hit))
        })
        .collect()
}

#[test]
fn sources_follow_the_rules() {
    let sources: Vec<Source> = slint_sources()
        .into_iter()
        .filter(|s| !EXEMPT.contains(&s.path.as_str()))
        .collect();
    let mut used = vec![false; ALLOWED.len()];
    let mut found = vec![];
    for source in &sources {
        for (rule, hit) in violations(source) {
            match ALLOWED
                .iter()
                .position(|a| a.rule == rule && a.path == source.path && hit.contains(a.hit))
            {
                Some(at) => used[at] = true,
                None => found.push(format!("{}: {rule} `{hit}`", source.path)),
            }
        }
    }
    found.extend(kit_coverage(&sources));
    found.extend(
        ALLOWED
            .iter()
            .zip(used)
            .filter(|(_, used)| !used)
            .map(|(a, _)| {
                format!(
                    "{}: {} `{}` is allowed ({}) but no longer found: remove it from `ALLOWED`",
                    a.path, a.rule, a.hit, a.reason
                )
            }),
    );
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
    assert_eq!(violations(&source), Vec::<(&str, String)>::new());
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

fn rule(name: &str) -> &'static Rule {
    RULES
        .iter()
        .find(|r| r.name == name)
        .expect("test data is valid")
}

#[test]
fn icon_label_catches_an_icon_only_button() {
    let rule = rule("icon-label");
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

#[test]
fn in_out_reason_reads_the_comment_above_a_group() {
    let rule = rule("in-out-reason");
    let count =
        |code: &str| (rule.check)(&Source::new("dome-ui/components/chip.slint", code)).len();
    assert_eq!(count("component C {\n    in-out property <int> a;\n}"), 1);
    assert_eq!(
        count(
            "component C {\n    // Both write.\n    in property <int> b;\n    in-out property <int> a;\n}"
        ),
        0
    );
    assert_eq!(
        count("component C {\n    // Both write.\n\n    in-out property <int> a;\n}"),
        1
    );
    assert_eq!(
        count("component C {\n    in property <bool> on <=> t.on;\n}"),
        1
    );
    assert_eq!(count("global G {\n    in-out property <int> a;\n}"), 0);
}

#[test]
fn the_screens_include_the_app_components_and_root_files() {
    for path in [
        "app.slint",
        "components/drive-tabs.slint",
        "screens/main/main.slint",
    ] {
        assert!(Source::new(path, "").is_screen(), "{path}");
    }
    for path in ["kit/kit.slint", "dome-ui/components/label.slint"] {
        assert!(!Source::new(path, "").is_screen(), "{path}");
    }
}

#[test]
fn raw_element_holds_dome_ui_to_its_owners() {
    let rule = rule("raw-element");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    assert_eq!(count("dome-ui/components/chip.slint", "Text { }"), 1);
    assert_eq!(
        count("dome-ui/components/chip.slint", "t := TextInput { }"),
        1
    );
    assert_eq!(count("dome-ui/components/chip.slint", "TouchArea { }"), 1);
    assert_eq!(count("dome-ui/components/label.slint", "Text { }"), 0);
    assert_eq!(
        count("dome-ui/primitives/pressable.slint", "TouchArea { }"),
        0
    );
    assert_eq!(count("dome-ui/components/icon.slint", "Image { }"), 0);
    assert_eq!(count("dome-ui/components/icon.slint", "FocusScope { }"), 1);
    assert_eq!(count("kit/kit-parts.slint", "Text { }"), 0);
}

#[test]
fn the_rules_own_lists_are_sorted() {
    let lists: [&[&str]; 5] = [
        EXEMPT,
        TEXT_OWNERS,
        IMAGE_OWNERS,
        POINTER_OWNERS,
        FOCUS_OWNERS,
    ];
    for list in lists {
        let items: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        assert_eq!(out_of_order(&items), Vec::<String>::new());
    }
    let allowed: Vec<String> = ALLOWED
        .iter()
        .map(|a| format!("{} {} {}", a.rule, a.path, a.hit))
        .collect();
    assert_eq!(out_of_order(&allowed), Vec::<String>::new());
}
