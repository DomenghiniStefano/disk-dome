//! The design system's rules on the `.slint` sources (`docs/slint.md` › Automatic checks), read as text, one file at a
//! time, `kit-coverage`, and `dup-block` (no block of code written twice across them); the rules that also read the
//! tests, the tokens' use or the spec are in `design_cross_checks.rs`.
//!
//! Every rule runs on the real sources and on its fixtures in `tests/fixtures/conventions/`: each `bad_<rule>.slint`
//! must break that rule, `good.slint` must break none. Each rule's blind spots are written beside it.

mod conventions;

use regex::Regex;

use conventions::{
    APP_COMPONENTS, DOME_UI, DOME_UI_COMPONENTS, HARNESS, KIT, SCREENS, Source, against_allowed,
    block_after, block_lines, duplicate_blocks, fixture, hits, library_components, names,
    out_of_order, slint_sources,
};

// The owners of the raw elements in Dome UI (rule `raw-element`), one path per line, in byte order. Every other Dome UI
// file builds on them.

/// The files that draw text, the only ones that place `Text` or `TextInput` and set font properties (rule
/// `font-literal` too): `Label` draws every text, `SelectableLabel` every selectable one, `TextEntry` every editable
/// one.
const TEXT_OWNERS: &[&str] = &[
    "dome-ui/components/label/label.slint",
    "dome-ui/components/label/selectable-label.slint",
    "dome-ui/primitives/text-entry.slint",
];

/// The files that place an `Image`: `Icon` draws every icon, the Treemap its pixel buffer, an option card tile its
/// picture (a rendered preview in full colour, which `Icon` would tint as a glyph).
const IMAGE_OWNERS: &[&str] = &[
    "dome-ui/components/icon/icon.slint",
    "dome-ui/components/option-card-group/option-card-group.slint",
    "dome-ui/components/treemap/treemap.slint",
];

/// The files that place a `TouchArea`: `Pressable` gives a control its clicks, and holds the parts laid over the control
/// (a chip's `pencil` and `x`) so its hover covers them; `FieldFrame` does the same for a field's box; `PointerShield`
/// keeps the pointer off what is under it (a dialog's scrim, a title bar under a dialog); the others drag, watch the
/// hover or catch a click outside, which `Pressable` does not do.
const POINTER_OWNERS: &[&str] = &[
    "dome-ui/components/field/field-label.slint",
    "dome-ui/components/field/text-field.slint",
    "dome-ui/components/menu/anchored-popup.slint",
    "dome-ui/components/menu/context-menu.slint",
    "dome-ui/components/menu/menu-list.slint",
    "dome-ui/components/menu/menu-row.slint",
    "dome-ui/components/notice/toast.slint",
    "dome-ui/components/scroll-bar/scroll-bar.slint",
    "dome-ui/components/search-field/search-field.slint",
    "dome-ui/components/splitter/splitter.slint",
    "dome-ui/components/table/table-header.slint",
    "dome-ui/components/table/table-row.slint",
    "dome-ui/components/table/table.slint",
    "dome-ui/components/tooltip/tooltip.slint",
    "dome-ui/components/treemap/treemap.slint",
    "dome-ui/primitives/field-frame.slint",
    "dome-ui/primitives/pointer-shield.slint",
    "dome-ui/primitives/pressable.slint",
];

/// The files that place a `FocusScope`: `FocusTarget` gives a control or an area (the table, the map) its focus and
/// keys, `FocusSentinel` is a zero-size stop at a focus trap's ends; `DomeWindow` hears the keys its content leaves;
/// `SelectableLabel` hears the Tab that brought the focus into its text (Slint gives a `TextInput` no focus reason),
/// never a Tab stop itself; the others hold the keys of a whole popup, list or field.
const FOCUS_OWNERS: &[&str] = &[
    "dome-ui/components/dialog/dialog.slint",
    "dome-ui/components/dome-window/dome-window.slint",
    "dome-ui/components/label/selectable-label.slint",
    "dome-ui/components/menu/anchored-popup.slint",
    "dome-ui/components/menu/context-menu.slint",
    "dome-ui/components/menu/menu-list.slint",
    "dome-ui/components/menu/menu-trigger.slint",
    "dome-ui/components/menu/menu.slint",
    "dome-ui/components/notice/toast.slint",
    "dome-ui/components/popup/popup.slint",
    "dome-ui/components/search-field/search-field.slint",
    "dome-ui/components/tool-bar/tool-bar-row.slint",
    "dome-ui/primitives/focus-sentinel.slint",
    "dome-ui/primitives/focus-target.slint",
    "dome-ui/primitives/text-entry.slint",
];

/// The file that places a `PopupWindow`: `AnchoredPopup` is the popup of every menu level and of the SearchField's
/// suggestions, and the one fade out they share (`docs/slint.md` › Slint 1.19 traps).
const POPUP_OWNERS: &[&str] = &["dome-ui/components/menu/anchored-popup.slint"];

/// The files that place a `Flickable`: `ScrollArea` scrolls every content under our bars; the SearchField's line of
/// chips and text scrolls sideways under its caret, with no bar.
const FLICKABLE_OWNERS: &[&str] = &[
    "dome-ui/components/scroll-area/scroll-area.slint",
    "dome-ui/components/search-field/search-field.slint",
];

/// The file that places a `Timer` (rule `raw-timer`): `Wait` starts a running wait again, which a bare `Timer` does
/// not (`docs/slint.md`, Slint 1.19 traps).
const TIMER_OWNERS: &[&str] = &["dome-ui/primitives/wait.slint"];

/// The file that reads the Menu key (rule `context-key`): `MenuKeys.opens-context` answers the Menu key and Shift+F10
/// for every area that opens a context menu.
const MENU_KEY_OWNERS: &[&str] = &["dome-ui/components/menu/menu-types.slint"];

/// The file that names the hand (rule `pointer-cursor`): `Cursor.clickable`, which `Pressable` and every other clickable
/// pointer area read.
const CURSOR_OWNERS: &[&str] = &["dome-ui/primitives/cursor.slint"];

/// The input tests a primitive answers once (rule `input-helper`), each with the one file that writes it: Tab in either
/// direction (`FocusKeys.moves-focus`, `backwards`; also caught written as `Key.Tab || FocusKeys.backwards`), a letter typed into a type-ahead (`MenuKeys.types-letter`) and a
/// press moved far enough to be a drag (`PointerDrag.past-start`).
const INPUT_HELPERS: &[(&str, &str)] = &[
    (r"\bKey\.Backtab\b", "dome-ui/primitives/focus-keys.slint"),
    (
        r"\bKey\.Tab\s*\|\|\s*FocusKeys\.backwards\b",
        "dome-ui/primitives/focus-keys.slint",
    ),
    (
        r"\bMenuNav\.printable\b",
        "dome-ui/components/menu/menu-types.slint",
    ),
    (
        r"\bSize\.drag-start(?:[^\w-]|$)",
        "dome-ui/primitives/pointer-drag.slint",
    ),
];

/// Breaks the tree keeps on purpose, with their reason: `count` hits of `rule` that are exactly `hit` in the file at
/// `path`. One more such hit fails, and so does one fewer, so the list only shrinks. Sorted by rule, path and hit.
struct Allowed {
    rule: &'static str,
    path: &'static str,
    hit: &'static str,
    count: usize,
    #[allow(dead_code, reason = "read by people: why the break stays")]
    reason: &'static str,
}

const ALLOWED: &[Allowed] = &[
    Allowed {
        rule: "pointer-cursor",
        path: "dome-ui/components/field/field-label.slint",
        hit: "TouchArea {",
        count: 1,
        reason: "a field's label moves the focus to its field and acts on nothing: the arrow, as Windows' labels",
    },
    Allowed {
        rule: "pointer-cursor",
        path: "dome-ui/components/menu/anchored-popup.slint",
        hit: "TouchArea {",
        count: 1,
        reason: "the press outside the popup, which closes it: the arrow over what lies under",
    },
    Allowed {
        rule: "pointer-cursor",
        path: "dome-ui/components/menu/context-menu.slint",
        hit: "TouchArea {",
        count: 1,
        reason: "the right click and the press and hold on an area that has its own controls and cursor",
    },
    Allowed {
        rule: "pointer-cursor",
        path: "dome-ui/components/menu/menu-list.slint",
        hit: "TouchArea {",
        count: 1,
        reason: "the moves and the press outside the rows, handed to the menu levels under them",
    },
    Allowed {
        rule: "pointer-cursor",
        path: "dome-ui/components/scroll-bar/scroll-bar.slint",
        hit: "TouchArea {",
        count: 1,
        reason: "a scroll bar drags and pages: the arrow, as Windows' own bars",
    },
    Allowed {
        rule: "pointer-cursor",
        path: "dome-ui/primitives/field-frame.slint",
        hit: "TouchArea {",
        count: 1,
        reason: "a text field's box: the I-beam comes from the text area inside it",
    },
];

/// Why the wiring of a control's primitives repeats: each line sets one input of `Pressable`, `Tooltip` or
/// `RovingGroup` to the control's own property; nothing behavioural is left to extract.
const WIRING: &str = "the same inputs given to the shared primitives (Pressable, Tooltip, RovingGroup), no behaviour";

/// The pairs of files (in byte order; a file with itself for a repeat inside it) whose shared blocks the tree keeps,
/// with why. A pair that no longer shares a block fails, so the list only shrinks. Sorted.
const ALLOWED_DUPLICATES: &[(&str, &str, &str)] = &[
    (
        "components/drive-tabs.slint",
        "kit/kit-drives-section.slint",
        "the Kit's fake PC answers DriveTabs' events: the same callbacks declared on its global; Slint shares no declaration between a component and a global",
    ),
    (
        "dome-ui/components/button/button.slint",
        "dome-ui/components/chip/chip.slint",
        WIRING,
    ),
    (
        "dome-ui/components/button/button.slint",
        "dome-ui/components/dismiss-button/dismiss-button.slint",
        WIRING,
    ),
    (
        "dome-ui/components/button/button.slint",
        "dome-ui/components/toggle-button/toggle-button.slint",
        WIRING,
    ),
    (
        "dome-ui/components/chart/heatmap.slint",
        "dome-ui/components/chart/stacked-bar.slint",
        "two charts laying the shared ChartGroup over their whole area: its inputs, no behaviour",
    ),
    (
        "dome-ui/components/choice/checkbox.slint",
        "dome-ui/components/choice/switch.slint",
        "two controls on one ChoiceRow: its size, accessibility and primitives' inputs, no behaviour",
    ),
    (
        "dome-ui/components/choice/checkbox.slint",
        "dome-ui/components/dismiss-button/dismiss-button.slint",
        WIRING,
    ),
    (
        "dome-ui/components/choice/checkbox.slint",
        "dome-ui/components/toggle-button/toggle-button.slint",
        WIRING,
    ),
    (
        "dome-ui/components/choice/radio-group.slint",
        "dome-ui/components/option-card-group/option-card-group.slint",
        "two looks of one radio group: the grid's size and the RovingGroup's and Pressable's inputs, no behaviour",
    ),
    (
        "dome-ui/components/choice/radio-group.slint",
        "dome-ui/components/tabs/tabs.slint",
        WIRING,
    ),
    (
        "dome-ui/components/dismiss-button/dismiss-button.slint",
        "dome-ui/components/toggle-button/toggle-button.slint",
        WIRING,
    ),
    (
        "dome-ui/components/field/text-field.slint",
        "dome-ui/components/search-field/search-field.slint",
        "two fields on one FieldFrame (its edge, hover area and ring): the frame's four inputs, no behaviour",
    ),
    (
        "dome-ui/components/label/label.slint",
        "dome-ui/components/label/selectable-label.slint",
        "one type step's font set on a `Text` and on a `TextInput`, through LabelLook and Type: Slint cannot share bindings across element types",
    ),
    (
        "dome-ui/components/menu/menu-button.slint",
        "dome-ui/components/select/select.slint",
        "two buttons that open a list, as a screen reader sees them: the root's accessible properties and actions, which Slint keeps on the element itself; each opens through its own `open`",
    ),
    (
        "dome-ui/components/progress-bar/progress-bar.slint",
        "dome-ui/components/usage-bar/usage-bar.slint",
        "two bars' roots: their stretch and their accessible role, label and value, an element's own, no behaviour",
    ),
    (
        "dome-ui/components/status-bar/status-bar-item.slint",
        "dome-ui/components/status-bar/status-bar-item.slint",
        "a plain and an expandable button's accessible element: Slint fixes an element's accessible actions when it compiles, so the one that expands is its own element",
    ),
    (
        "dome-ui/components/tool-bar/tool-bar-row.slint",
        "dome-ui/components/tool-bar/tool-bar-row.slint",
        "two control types in one cell: the item's fields given to Button and ToggleButton, and their behaviour too, the focus a move asks for and the length handed to the cell (an element inside an `if` can be neither focused nor read from outside, and the cell's own size comes from that length); Slint cannot share bindings across types",
    ),
];

/// The registries every component adds one line to (rule `sorted-lists`), with the folder their listed files sit in.
const SORTED_FILE_LISTS: &[(&str, &str)] = &[
    ("dome-ui-harness/harness.slint", "kit-"),
    ("dome-ui/index.slint", "components/"),
];

/// The files whose multi-line exports name what Rust wires, one name per line (rule `sorted-lists`).
const SORTED_EXPORTS: &[&str] = &[
    "app.slint",
    "dome-ui-harness/globals.slint",
    "dome-ui-harness/harness.slint",
];

/// The Kit's shared data (rule `kit-states`), and the fields of its types as patterns: `KitStateItem`, `KitTone`.
const KIT_DATA: &str = "kit/kit-data.slint";
const KIT_DATA_TYPES: &[&str] = &[
    r"name\s*:\s*string\s*,\s*state\s*:\s*KitState\s*,\s*enabled\s*:\s*bool",
    r"name\s*:\s*string\s*,\s*tone\s*:\s*InkTone",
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
            if s.path.starts_with(DOME_UI_COMPONENTS) {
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
            // In Dome UI each of these elements is placed only by its owners. Blind spots: `Path` has no owners list;
            // the Kit and the test windows are not checked.
            if !s.path.starts_with(DOME_UI) {
                return vec![];
            }
            [
                ("Text|TextInput", TEXT_OWNERS),
                ("Image", IMAGE_OWNERS),
                ("TouchArea", POINTER_OWNERS),
                ("FocusScope", FOCUS_OWNERS),
                ("PopupWindow", POPUP_OWNERS),
                ("Flickable", FLICKABLE_OWNERS),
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
            if s.path.starts_with(KIT) || s.path.starts_with(HARNESS) {
                return vec![];
            }
            hits(r#"\btext\s*:\s*"(?:[^"\\]|\\.)+""#, &s.code)
        },
    },
    Rule {
        name: "icon-label",
        check: |s| {
            // An `IconButton`, a `Button`, `ToggleButton` or `MenuButton` with an `icon` and no `text`, or a `Checkbox`
            // with no `text` (a table's checkbox column). Blind spot: a text bound to an empty string is not recognised.
            let mut found = vec![];
            for m in Regex::new(r"\b(?:IconButton|ToggleButton|MenuButton|Button|Checkbox)\s*\{")
                .expect("test data is valid")
                .find_iter(&s.bare)
            {
                // The component's own definition is not a use of it.
                if s.bare[..m.start()].trim_end().ends_with("component") {
                    continue;
                }
                let body = block_after(&s.bare, m.end());
                let icon_only = m.as_str().starts_with("Icon")
                    || (m.as_str().starts_with("Checkbox") && !has_property(body, "text"))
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
            let name = r"(?:(?:[\w-]+-)?(?:variant|kind|tone|mode|side|align(?:ment)?)|size)";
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
            uncommented(
                s,
                Block::Component,
                r"\bin-out\s+property\b|\bproperty\b.*<=>",
                r"\bproperty\b",
            )
        },
    },
    Rule {
        name: "token-comment",
        check: |s| {
            // Every token (an `out` property or a function of a global in `tokens/`) says what it is for: a comment
            // on its line, or just above it or above the tokens it is grouped with. A group is made of `out`
            // properties and function lines only: an `in-out` switch ends it, so its own comment does not cover the
            // token under it. Blind spots: what the comment says; one comment above a group covers every token of
            // the group.
            if !s.in_tokens() {
                return vec![];
            }
            // Not the `out` of `in-out`.
            let token = r"(?:^|[^\w-])(?:out\s+property\b|function\s+[\w-]+\s*\()";
            uncommented(s, Block::Global, token, token)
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
        name: "raw-timer",
        check: |s| {
            // Every wait is a `Wait`, everywhere, the Kit and the test windows too; one that fires again and again
            // starts its `Wait` again from `elapsed`. Blind spots: none known (`Timer {` and `inherits Timer` both
            // count).
            if TIMER_OWNERS.contains(&s.path.as_str()) {
                return vec![];
            }
            hits(&raw("Timer"), &s.bare)
        },
    },
    Rule {
        name: "context-key",
        check: |s| {
            // The keys that open a context menu are one test, `MenuKeys.opens-context(event)`, everywhere: a copy would
            // drift (Shift+F10 forgotten in one area). Blind spot: Shift+F10 tested alone, without the Menu key.
            if MENU_KEY_OWNERS.contains(&s.path.as_str()) {
                return vec![];
            }
            hits(r"\bKey\.Menu\b", &s.bare)
        },
    },
    Rule {
        name: "pointer-cursor",
        check: |s| {
            // What acts on a click shows the hand, chosen once (`Cursor.clickable`): a pointer area with a click or
            // pointer handler of its own sets `mouse-cursor` (a kept arrow is in `ALLOWED` with its reason), and the
            // hand is named nowhere else. Blind spots: a handler bound on the area from outside (`area.clicked`
            // cannot be), a component inheriting `TouchArea` whose handlers its users bind; the Kit and the test
            // windows.
            if !s.ships() {
                return vec![];
            }
            let handler = Regex::new(
                r"(?:^|[^\w-])(?:clicked|double-clicked|pointer-event)\s*(?:\([^)]*\))?\s*=>",
            )
            .expect("test data is valid");
            let cursor = Regex::new(r"(?:^|[^\w-])mouse-cursor\s*:").expect("test data is valid");
            let mut found: Vec<String> = Regex::new(&raw("TouchArea"))
                .expect("test data is valid")
                .find_iter(&s.bare)
                .filter(|m| {
                    let own = own_statements(&s.bare, m.end());
                    handler.is_match(&own) && !cursor.is_match(&own)
                })
                .map(|m| m.as_str().to_owned())
                .collect();
            if !CURSOR_OWNERS.contains(&s.path.as_str()) {
                found.extend(hits(r"\bMouseCursor\.pointer\b", &s.bare));
            }
            found
        },
    },
    Rule {
        name: "input-helper",
        check: |s| {
            // Tab in either direction, a typed letter and the drag's start are each asked of their primitive, never
            // tested by hand: a copy would drift (Shift+Tab's two forms, Ctrl+letter typing, one axis forgotten).
            // Blind spots: a test written without the key or token named (`Key.Tab` alone, the drag's distance as
            // a number of another token); the Kit and the test windows.
            if !s.ships() {
                return vec![];
            }
            INPUT_HELPERS
                .iter()
                .filter(|(_, owner)| s.path != *owner)
                .flat_map(|(test, _)| hits(test, &s.bare))
                .collect()
        },
    },
    Rule {
        name: "no-fill-hover",
        check: |s| {
            // A control with no fill at rest takes the veil (`StateLook.veil`) under the pointer, never the filled
            // controls' `control-hover` / `control-pressed`: caught when one of them and `transparent` share a statement.
            // Blind spots: a rest colour held in a property, or `transparent` returned by another statement; a veil
            // written by hand with `state-hover` / `state-press` is not seen.
            let step =
                Regex::new(r"(?:^|[^\w-])control-(?:hover|pressed)\b").expect("test data is valid");
            let rest = Regex::new(r"(?:^|[^\w-])transparent\b").expect("test data is valid");
            s.bare
                .split([';', '{', '}'])
                .filter(|statement| step.is_match(statement) && rest.is_match(statement))
                .map(|statement| statement.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect()
        },
    },
    Rule {
        name: "token-primitive",
        check: |s| {
            // The primitive ramps (`Palette`) stay inside `tokens/`: everything else reads `Theme`'s roles. `Palette`
            // has no `export`, so the compiler refuses an import of it; this catches a re-export or a copy of the name
            // in the Kit or a test window too. Blind spot: a ramp's value copied as a literal (rule `literal-colour`).
            if s.in_tokens() {
                return vec![];
            }
            hits(r"\bPalette\b", &s.bare)
        },
    },
    Rule {
        name: "switch-branch",
        check: |s| {
            // No component or screen picks a value by the theme or the density: the tokens follow the switches
            // (`Theme.mode`, `Theme.dark`, `Size.compact`), set by Rust, and the components read the tokens. The Kit and
            // the test windows set the switches and are not checked. Blind spot: a switch read through a property
            // bound to it elsewhere.
            if s.in_tokens() || !s.ships() {
                return vec![];
            }
            hits(
                r"(?:^|[^\w-])(?:Theme\.(?:mode|dark)|Size\.compact)(?:$|[^\w-])",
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
            if !(s.path.starts_with(DOME_UI_COMPONENTS) || s.is_screen())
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
            // The lists every component registers in hold one item per line in byte order (capitals before lowercase,
            // `TabNav` before `TableNav`), so two branches never touch the same line (`crates/dome-ui/README.md` › How
            // to add a component): the files of `SORTED_FILE_LISTS`, and the names in the multi-line exports of
            // `SORTED_EXPORTS` (what Rust wires). A registry whose listed folder matches nothing fails, so a move
            // cannot leave it unchecked. Blind spots: the order of the names one file exports in `index.slint`; the
            // Rust lists (`install!` and the `pub mod` lines of dome-ui's `lib.rs`).
            let mut found = vec![];
            if let Some((_, listed)) = SORTED_FILE_LISTS.iter().find(|(path, _)| *path == s.path) {
                let files: Vec<String> = Regex::new(&format!(r#"from\s+"({listed}[^"]*)\.slint""#))
                    .expect("test data is valid")
                    .captures_iter(&s.code)
                    .map(|c| c[1].to_owned())
                    .collect();
                if files.len() < 2 {
                    found.push(format!("no list of `from \"{listed}…\"` lines"));
                }
                found.extend(out_of_order(&files));
            }
            if SORTED_EXPORTS.contains(&s.path.as_str()) {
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
    Rule {
        name: "kit-states",
        check: |s| {
            // A Kit section reads the states and tones `KitData` holds, never a type of its own with the same fields.
            // Blind spots: the same fields in another order, under other names or with one more; a list of bare
            // `KitState` values; the values written out again in a list of another type.
            if !s.path.starts_with(KIT) || s.path == KIT_DATA {
                return vec![];
            }
            hits(
                &format!(
                    r"\bstruct\s+[\w-]+\s*\{{\s*(?:{})\s*,?\s*\}}",
                    KIT_DATA_TYPES.join("|")
                ),
                &s.bare,
            )
        },
    },
    // Card 111, the components' look (`docs/slint.md` › Components): one block, helpers and tests at the file's end.
    Rule {
        name: "variant-look",
        check: variant_look,
    },
    Rule {
        name: "state-ladder",
        check: |s| {
            // A filled control's fill steps through `StateLook` (`accent`, `danger`, `control`), written once: no
            // `pressed ? Theme.<x>-pressed : hovered ? Theme.<x>-hover` ladder anywhere else. Blind spots: the steps
            // under other names (`down`, `over`) or in another order; roles not named `-pressed` / `-hover`.
            if s.path == STATE_LOOK {
                return vec![];
            }
            hits(
                r"\bpressed\s*\?\s*Theme\.[\w-]+-pressed\s*:\s*hovered\s*\?\s*Theme\.[\w-]+-hover\b",
                &s.bare,
            )
        },
    },
    Rule {
        name: "disabled-fade",
        check: |s| {
            // What is disabled fades through `StateLook.faded`, written once: `Opacity.disabled` is read by the
            // tokens, by it and by the Kit's token page only. Blind spots: the same number written as another token
            // or a property that holds it; the global imported under another name.
            if s.in_tokens() || s.path == STATE_LOOK || s.path == KIT_TOKENS {
                return vec![];
            }
            hits(r"\bOpacity\.disabled\b", &s.bare)
        },
    },
    Rule {
        name: "density-prop",
        check: |s| {
            // Density is `Size.compact`, read by the tokens only, and a control's size is an enum (`ControlSize`): no
            // component or screen takes a `bool` named like a density (`compact`, `dense`, `small`…) to change its
            // look. Blind spots: such a switch under another name (`slim`) or of another type; a struct field.
            if s.in_tokens() || !s.ships() {
                return vec![];
            }
            hits(
                r"\bproperty\s*<bool>\s*(?:[\w-]+-)?(?:compact|dense|small|large|condensed|tight)\s*[;:<]",
                &s.bare,
            )
        },
    },
    Rule {
        name: "control-label",
        check: |s| {
            // A component of Dome UI or a screen that places a control's behaviour (`Pressable`, `FocusTarget`) names
            // it for Narrator (`accessible-label`), so an icon-only control is never nameless. Blind spots: one label
            // anywhere in the component covers all of its controls; a label bound to an empty string; a control on a
            // raw `TouchArea` or `FocusScope`.
            if !(s.path.starts_with(DOME_UI_COMPONENTS) || s.is_screen()) {
                return vec![];
            }
            let control =
                Regex::new(r"\b(?:Pressable|FocusTarget)\s*\{").expect("test data is valid");
            Regex::new(r"(?m)^\s*(?:export\s+)?component\s+[\w-]+[^{]*\{")
                .expect("test data is valid")
                .find_iter(&s.bare)
                .filter(|m| {
                    let body = block_after(&s.bare, m.end());
                    control.is_match(body) && !has_property(body, "accessible-label")
                })
                .map(|m| m.as_str().trim_end_matches('{').trim().to_owned())
                .collect()
        },
    },
    // The roots Slint copies into every use (`docs/slint.md` › Slint 1.19 traps): one block, helpers and tests at the
    // file's end.
    Rule {
        name: "inlined-root",
        check: inlined_root,
    },
    Rule {
        name: "button-tone",
        check: |s| {
            // A screen never restyles a Button (`docs/slint.md` › Components): its ink is its variant's
            // (`ButtonLook.tone`); `tone` is for Dome UI's controls built on it (the Select's). Only `screens/` and
            // `app.slint`. Blind spots: the app's `components/`; `MenuButton`, `ToggleButton` and `IconButton`; a tone
            // set inside a child of the Button.
            if !s.path.starts_with(SCREENS) && s.path != "app.slint" {
                return vec![];
            }
            Regex::new(r"\bButton\s*\{")
                .expect("test data is valid")
                .find_iter(&s.bare)
                .filter(|m| has_property(block_after(&s.bare, m.end()), "tone"))
                .map(|m| m.as_str().to_owned())
                .collect()
        },
    },
];

/// The pattern of a raw element among `elements` (`Text|Image`), placed or inherited.
fn raw(elements: &str) -> String {
    format!(r"\b(?:{elements})\s*\{{|inherits\s+(?:{elements})\b")
}

/// The statements of the element whose match of `raw` ends at `end`, without its children's: the text of its block at
/// its own depth.
fn own_statements(text: &str, end: usize) -> String {
    let open = if text[..end].ends_with('{') {
        end
    } else {
        text[end..].find('{').map_or(text.len(), |i| end + i + 1)
    };
    let mut depth = 0usize;
    block_after(text, open)
        .chars()
        .filter(|&c| {
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => return depth == 0,
            }
            false
        })
        .collect()
}

/// Where `uncommented` looks.
#[derive(PartialEq)]
enum Block {
    Global,
    Component,
}

/// The declarations matching `declared` inside a `block` of `source` that have no `//` comment on their line, just
/// above them, or above the declarations they are grouped with: the lines before them that match `group`, with no
/// blank or other line between. A comment above a line `group` does not match explains nothing below it.
fn uncommented(source: &Source, block: Block, declared: &str, group: &str) -> Vec<String> {
    let declared = Regex::new(declared).expect("test data is valid");
    let group = Regex::new(group).expect("test data is valid");
    let opens = Regex::new(r"^\s*(?:export\s+)?(global|component)\b").expect("test data is valid");
    let text: Vec<&str> = source.text.lines().collect();
    let code: Vec<&str> = source.code.lines().collect();
    let mut inside = None;
    let mut found = vec![];
    for (i, line) in code.iter().enumerate() {
        if let Some(c) = opens.captures(line) {
            inside = Some(if &c[1] == "global" {
                Block::Global
            } else {
                Block::Component
            });
        }
        // `code` differs from `text` on a line only where a comment was blanked, so a `//` inside a string is not one.
        if inside.as_ref() != Some(&block) || !declared.is_match(line) || code[i] != text[i] {
            continue;
        }
        let explained = text[..i]
            .iter()
            .zip(&code[..i])
            .rev()
            .find(|(t, c)| t.trim_start().starts_with("//") || !group.is_match(c))
            .is_some_and(|(t, _)| t.trim_start().starts_with("//"));
        if !explained {
            found.push(line.trim().to_owned());
        }
    }
    found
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
    let sources = slint_sources();
    let mut found: Vec<String> = sources
        .iter()
        .flat_map(|source| {
            violations(source)
                .into_iter()
                .map(|(rule, hit)| broken(&source.path, rule, &hit))
        })
        .collect();
    found.extend(kit_coverage(&sources));
    let allowed: Vec<String> = ALLOWED
        .iter()
        .flat_map(|a| std::iter::repeat_n(broken(a.path, a.rule, a.hit), a.count))
        .collect();
    let differ = against_allowed(&found, &allowed);
    assert!(
        differ.is_empty(),
        "design rules broken:\n{}",
        differ.join("\n")
    );
}

/// One break, as the tree's test reports it and `ALLOWED` names it.
fn broken(path: &str, rule: &str, hit: &str) -> String {
    format!("{path}: {rule} `{hit}`")
}

#[test]
fn every_listed_path_exists() {
    let sources = slint_sources();
    let paths: Vec<&str> = TEXT_OWNERS
        .iter()
        .chain(IMAGE_OWNERS)
        .chain(POINTER_OWNERS)
        .chain(FOCUS_OWNERS)
        .chain(POPUP_OWNERS)
        .chain(FLICKABLE_OWNERS)
        .chain(TIMER_OWNERS)
        .chain(MENU_KEY_OWNERS)
        .chain(CURSOR_OWNERS)
        .chain(INPUT_HELPERS.iter().map(|(_, owner)| owner))
        .chain(SORTED_EXPORTS)
        .chain(&[KIT_DATA])
        .copied()
        .chain(SORTED_FILE_LISTS.iter().map(|(path, _)| *path))
        .chain(ALLOWED.iter().map(|a| a.path))
        .chain(ALLOWED_DUPLICATES.iter().flat_map(|(a, b, _)| [*a, *b]))
        .collect();
    let missing: Vec<&&str> = paths
        .iter()
        .filter(|path| !sources.iter().any(|s| s.path == **path))
        .collect();
    assert!(
        missing.is_empty(),
        "listed by the rules but gone: {missing:?}"
    );
    for a in ALLOWED {
        assert!(a.count > 0 && !a.reason.is_empty(), "{}", a.path);
    }
}

/// `kit-coverage`: every component the library exports (`dome-ui/index.slint`) from `dome-ui/components/` appears in
/// `kit/kit.slint` or one of the sections it places from their own files (`kit/kit-<component>-section.slint`). A
/// component the library keeps to itself (`ButtonContent`) cannot be imported by the Kit; it shows through the
/// components built on it. Blind spot: a section file the Kit window does not place still counts.
fn kit_coverage(sources: &[Source]) -> Vec<String> {
    let kit_files: Vec<&str> = sources
        .iter()
        .filter(|s| {
            s.path == format!("{KIT}kit.slint")
                || (s.path.starts_with(&format!("{KIT}kit-")) && s.path.ends_with("-section.slint"))
        })
        .map(|s| s.code.as_str())
        .collect();
    let kit = (!kit_files.is_empty()).then(|| kit_files.join("\n"));
    library_components(sources)
        .into_iter()
        .filter(|name| kit.as_deref().is_none_or(|k| !names(k, name)))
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
    let component = Source::new(
        "dome-ui/components/chip/chip.slint",
        "export component Chip {}",
    );
    let kit = Source::new(
        "kit/kit.slint",
        "export component KitWindow { Rectangle {} }",
    );
    assert_eq!(kit_coverage(&[component, kit]).len(), 1);
}

#[test]
fn kit_coverage_reads_the_section_files() {
    let component = Source::new(
        "dome-ui/components/chip/chip.slint",
        "export component Chip {}",
    );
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
    assert_eq!(count("Checkbox { state: CheckboxState.checked; }"), 1);
    assert_eq!(
        count(r#"Checkbox { accessible-label: @tr("Select the row"); }"#),
        0
    );
    assert_eq!(count(r#"Checkbox { text: @tr("Show hidden files"); }"#), 0);
}

#[test]
fn in_out_reason_reads_the_comment_above_a_group() {
    let rule = rule("in-out-reason");
    let count =
        |code: &str| (rule.check)(&Source::new("dome-ui/components/chip/chip.slint", code)).len();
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
fn token_comment_reads_the_globals_of_tokens_only() {
    let rule = rule("token-comment");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    let size = "dome-ui/tokens/size.slint";
    assert_eq!(
        count(size, "global S {\n    out property <length> a: 1px;\n}"),
        1
    );
    assert_eq!(
        count(
            size,
            "global S {\n    // Two sizes.\n    out property <length> a: 1px;\n    out property <length> b: 2px;\n}"
        ),
        0
    );
    assert_eq!(
        count(
            size,
            "global S {\n    // A size.\n\n    out property <length> a: 1px;\n}"
        ),
        1
    );
    assert_eq!(
        count(size, "global S {\n    in-out property <bool> compact;\n}"),
        0
    );
    assert_eq!(
        count(size, "component P {\n    out property <length> v: 1phx;\n}"),
        0
    );
    // An `in-out` switch ends a group: its comment does not explain the token under it.
    assert_eq!(
        count(
            size,
            "global S {\n    // Set by Rust.\n    in-out property <bool> c;\n    out property <length> a: 1px;\n}"
        ),
        1
    );
    // A `//` inside a string is not a comment.
    assert_eq!(
        count(
            "dome-ui/tokens/type.slint",
            "global T {\n    out property <string> u: \"https://x\";\n}"
        ),
        1
    );
    assert_eq!(
        count(
            "dome-ui/tokens/type.slint",
            "global T {\n    out property <string> u: \"https://x\"; // A link.\n}"
        ),
        0
    );
    // A function of a token global is a token too, with its own comment.
    let function = "dome-ui/tokens/type.slint";
    assert_eq!(
        count(
            function,
            "global T {\n    public pure function f(a: int) -> int {\n        return a;\n    }\n}"
        ),
        1
    );
    assert_eq!(
        count(
            function,
            "global T {\n    // A step's size.\n    public pure function f(a: int) -> int {\n        return a;\n    }\n}"
        ),
        0
    );
    assert_eq!(
        count(
            "dome-ui/components/chip/chip.slint",
            "global S {\n    out property <length> a: 1px;\n}"
        ),
        0
    );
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
    for path in ["kit/kit.slint", "dome-ui/components/label/label.slint"] {
        assert!(!Source::new(path, "").is_screen(), "{path}");
    }
}

#[test]
fn pointer_cursor_wants_the_shared_hand_on_a_clickable_area() {
    let rule = rule("pointer-cursor");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    let row = "dome-ui/components/row/row.slint";
    assert_eq!(
        count(row, "TouchArea { pointer-event(e) => { } }"),
        1,
        "a pointer handler with the arrow"
    );
    assert_eq!(
        count(
            row,
            "component R inherits TouchArea { double-clicked => { } }"
        ),
        1,
        "an inherited area"
    );
    assert_eq!(
        count(
            row,
            "TouchArea { mouse-cursor: Cursor.clickable; clicked => { } }"
        ),
        0
    );
    assert_eq!(
        count(row, "TouchArea { changed has-hover => { } }"),
        0,
        "an area that only watches the hover"
    );
    assert_eq!(
        count(row, "TouchArea { mouse-cursor: MouseCursor.pointer; }"),
        1,
        "the hand named outside its owner"
    );
    assert_eq!(
        count(
            "dome-ui/primitives/cursor.slint",
            "global C { out property <MouseCursor> c: MouseCursor.pointer; }"
        ),
        0
    );
    assert_eq!(
        count("kit/kit.slint", "TouchArea { clicked => { } }"),
        0,
        "the Kit"
    );
}

#[test]
fn raw_element_holds_dome_ui_to_its_owners() {
    let rule = rule("raw-element");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    assert_eq!(count("dome-ui/components/chip/chip.slint", "Text { }"), 1);
    assert_eq!(
        count("dome-ui/components/chip/chip.slint", "t := TextInput { }"),
        1
    );
    assert_eq!(
        count("dome-ui/components/chip/chip.slint", "TouchArea { }"),
        1
    );
    assert_eq!(count("dome-ui/components/label/label.slint", "Text { }"), 0);
    assert_eq!(
        count("dome-ui/primitives/pressable.slint", "TouchArea { }"),
        0
    );
    assert_eq!(count("dome-ui/components/icon/icon.slint", "Image { }"), 0);
    assert_eq!(
        count("dome-ui/components/icon/icon.slint", "FocusScope { }"),
        1
    );
    // A popup and a scrolled content are built on `AnchoredPopup` and `ScrollArea`.
    assert_eq!(
        count("dome-ui/components/select/select.slint", "PopupWindow { }"),
        1
    );
    assert_eq!(
        count(
            "dome-ui/components/menu/anchored-popup.slint",
            "popup := PopupWindow { }"
        ),
        0
    );
    assert_eq!(
        count("dome-ui/components/dialog/dialog.slint", "Flickable { }"),
        1
    );
    assert_eq!(
        count(
            "dome-ui/components/scroll-area/scroll-area.slint",
            "flick := Flickable { }"
        ),
        0
    );
    assert_eq!(count("kit/kit-parts.slint", "Text { }"), 0);
}

#[test]
fn the_rules_own_lists_are_sorted() {
    let file_lists: Vec<&str> = SORTED_FILE_LISTS.iter().map(|(path, _)| *path).collect();
    let lists: [&[&str]; 11] = [
        TEXT_OWNERS,
        IMAGE_OWNERS,
        POINTER_OWNERS,
        FOCUS_OWNERS,
        POPUP_OWNERS,
        FLICKABLE_OWNERS,
        TIMER_OWNERS,
        MENU_KEY_OWNERS,
        CURSOR_OWNERS,
        SORTED_EXPORTS,
        &file_lists,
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

#[test]
fn input_helper_lets_the_owners_and_the_kit_test_by_hand() {
    let rule = rule("input-helper");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    let tab = "if (event.text == Key.Backtab) { }";
    let letter = "if (MenuNav.printable(event.text)) { }";
    let drag = "if (abs(dx) >= Size.drag-start) { }";
    let either = "if (event.text == Key.Tab || FocusKeys.backwards(event)) { }";
    assert_eq!(count("dome-ui/primitives/focus-keys.slint", tab), 0);
    assert_eq!(count("dome-ui/components/menu/menu-types.slint", letter), 0);
    assert_eq!(count("dome-ui/primitives/pointer-drag.slint", drag), 0);
    // Each owner writes only its own test.
    assert_eq!(count("dome-ui/primitives/focus-keys.slint", drag), 1);
    assert_eq!(count("kit/kit-tokens.slint", drag), 0);
    // Every pattern finds its copy, so a broken one fails here.
    assert_eq!(count("screens/main/main.slint", tab), 1);
    assert_eq!(count("screens/main/main.slint", either), 1);
    assert_eq!(count("screens/main/main.slint", letter), 1);
    assert_eq!(count("screens/main/main.slint", drag), 1);
    assert_eq!(
        (rule.check)(&fixture("bad_input-helper.slint")).len(),
        INPUT_HELPERS.len()
    );
}

#[test]
fn kit_states_lets_a_section_read_kit_data() {
    let rule = rule("kit-states");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    // A section that reads `KitData`, and a struct with one more field: no break.
    let section = r#"import { KitData } from "kit-data.slint";
struct KitRowState { name: string, state: KitState, enabled: bool, wide: bool }
export component S { for state in KitData.states: Rectangle {} }"#;
    assert_eq!(count("kit/kit-sample-section.slint", section), 0);
    // `KitData`'s own declarations, and the same struct outside the Kit, are not checked.
    let own = "struct KitTone { name: string, tone: InkTone }";
    assert_eq!(count(KIT_DATA, own), 0);
    assert_eq!(count("screens/main/main.slint", own), 0);
    assert_eq!(count("kit/kit-sample-section.slint", own), 1);
}

#[test]
fn an_allowed_break_is_counted() {
    let once = vec!["a: rule `x {`".to_owned()];
    let twice = vec![once[0].clone(), once[0].clone()];
    assert!(against_allowed(&once, &once).is_empty());
    assert_eq!(against_allowed(&twice, &once), once);
    assert_eq!(against_allowed(&[], &once).len(), 1);
}

#[test]
fn a_string_holding_two_slashes_is_not_a_comment() {
    let source = Source::new(
        "screens/main/main.slint",
        "Label { text: @tr(\"See https://x\"); } // a comment\nText { }\n/* a\nblock */ Image { }",
    );
    assert!(source.code.contains("\"See https://x\""));
    assert!(!source.code.contains("a comment") && !source.code.contains("block"));
    assert_eq!(source.code.lines().count(), source.text.lines().count());
    assert_eq!(
        (rule("raw-element").check)(&source),
        vec!["Text {", "Image {"]
    );
}

#[test]
fn variant_type_reads_alignments_and_struct_fields() {
    let rule = rule("variant-type");
    let count =
        |code: &str| (rule.check)(&Source::new("dome-ui/components/chip/chip.slint", code)).len();
    assert_eq!(count("in property <string> h-alignment;"), 1);
    assert_eq!(count("struct Row { alignment: string }"), 1);
    assert_eq!(count("struct Row { kind: string, }"), 1);
    assert_eq!(count("struct Row { total-size: string }"), 0);
    assert_eq!(count("in property <TextHorizontalAlignment> alignment;"), 0);
}

#[test]
fn sorted_lists_reads_the_registered_files() {
    let rule = rule("sorted-lists");
    assert_eq!(
        (rule.check)(&fixture("bad_sorted-lists-files.slint")),
        vec!["components/button/button after components/menu/menu"]
    );
    // A registry whose files moved out of its listed folder is not silently unchecked.
    let moved = Source::new(
        "dome-ui/index.slint",
        "export { Menu } from \"families/menu.slint\";",
    );
    assert_eq!((rule.check)(&moved).len(), 1);
}

#[test]
fn library_components_follow_whole_reexports() {
    let sources = [
        Source::new(
            "dome-ui/index.slint",
            "export * from \"components/menu/index.slint\";",
        ),
        Source::new(
            "dome-ui/components/menu/index.slint",
            "export { Menu } from \"menu.slint\";",
        ),
        Source::new(
            "dome-ui/components/menu/menu.slint",
            "export component Menu {} export component MenuPart {}",
        ),
    ];
    assert_eq!(library_components(&sources), vec!["Menu"]);
}

#[test]
#[should_panic(expected = "no component exported")]
fn library_components_fail_when_the_index_exports_none() {
    library_components(&[
        Source::new(
            "dome-ui/index.slint",
            "export { Menu } from \"moved/menu.slint\";",
        ),
        Source::new("dome-ui/moved/menu.slint", "export component Menu {}"),
    ]);
}

/// One allowed pair, as `duplicate_blocks` names it.
fn allowed_pair((first, second, _): &(&str, &str, &str)) -> String {
    format!("{first} | {second}")
}

#[test]
fn slint_blocks_are_written_once() {
    // Dome UI and the app; the test windows place one component each and are left out.
    let sources: Vec<Source> = slint_sources()
        .into_iter()
        .filter(|s| !s.path.starts_with(HARNESS))
        .collect();
    let found = duplicate_blocks(&sources);
    let pairs: Vec<String> = found.keys().cloned().collect();
    let allowed: Vec<String> = ALLOWED_DUPLICATES.iter().map(allowed_pair).collect();
    let differ: Vec<String> = against_allowed(&pairs, &allowed)
        .into_iter()
        .map(|pair| match found.get(&pair) {
            Some(block) => format!("{pair}:\n{block}"),
            None => pair,
        })
        .collect();
    assert!(
        differ.is_empty(),
        "dup-block: code written twice (extract it, or list the pair in ALLOWED_DUPLICATES with why):\n\n{}",
        differ.join("\n\n")
    );
    assert_eq!(out_of_order(&allowed), Vec::<String>::new());
    for (first, second, reason) in ALLOWED_DUPLICATES {
        assert!(first <= second && !reason.is_empty(), "{first} | {second}");
    }
}

#[test]
fn dup_block_reads_code_lines_only() {
    let block = "a: 1;\nb: 2;\nc: 3;\nd: 4;\ne: 5;\n";
    let sixth = "f: 6;\n";
    // Imports, a comment, a blank line and brackets alone between the lines do not hide the copy.
    let first = Source::new(
        "components/one.slint",
        &format!("import {{ X }} from \"x.slint\";\nA {{\n{block}// why\n\n{sixth}}}\n"),
    );
    let second = Source::new(
        "components/two.slint",
        &format!("B {{\n    {block}    }}\n    {sixth}"),
    );
    let pairs: Vec<String> = duplicate_blocks(&[second, first]).into_keys().collect();
    assert_eq!(pairs, ["components/one.slint | components/two.slint"]);
    // Five lines are no copy.
    let five = |path: &str| Source::new(path, block);
    assert!(
        duplicate_blocks(&[five("components/one.slint"), five("components/two.slint")]).is_empty()
    );
    // A repeat inside one file pairs the file with itself.
    let twice = Source::new(
        "components/one.slint",
        &format!("{block}{sixth}g: 7;\n{block}{sixth}"),
    );
    let pairs: Vec<String> = duplicate_blocks(&[twice]).into_keys().collect();
    assert_eq!(pairs, ["components/one.slint | components/one.slint"]);
    // A multi-line import list is skipped whole.
    let listed = Source::new(
        "components/one.slint",
        "import {\n    Button,\n    Label,\n} from \"@dome-ui\";\nx: 1;\n",
    );
    assert_eq!(block_lines(&listed), ["x: 1;"]);
}

// Card 111, the components' look: the helpers and tests of `variant-look`, `state-ladder`, `density-prop` and
// `control-label`.

/// The one file that writes the filled controls' state ladders and the disabled fade (rules `state-ladder`,
/// `disabled-fade`).
const STATE_LOOK: &str = "dome-ui/primitives/state-look.slint";

/// The Kit's token page, which shows every token's value (rule `disabled-fade`).
const KIT_TOKENS: &str = "kit/kit-tokens.slint";

/// The properties a look is drawn with (rule `variant-look`).
const LOOK_PROPERTY: &str = r"^\s*(?:background|border-color|border-width|border-radius|color|colorize|tone|step|stroke)\s*:";

/// `variant-look`: the look of each variant comes from one pure `*Look` global in the component's file
/// (`docs/slint.md` › Layers and files), not from ternaries over the elements. Outside a `global …Look`, in Dome UI and
/// the screens, no ternary decided by a comparison with a value of an enum named `…Variant` or `…Size`, nor with one
/// of an enum the file declares when the ternary is bound to a look property (`LOOK_PROPERTY`; the file's own enums
/// also say widths, modes and behaviour, which are not looks). Blind spots: a variant first copied into a `bool`
/// property (`property <bool> link: variant == …`); a comparison followed by more conditions before the `?`; an `if`
/// statement in a function.
fn variant_look(s: &Source) -> Vec<String> {
    if s.in_tokens() || !s.ships() {
        return vec![];
    }
    let own: Vec<String> = Regex::new(r"\benum\s+([\w-]+)")
        .expect("test data is valid")
        .captures_iter(&s.bare)
        .map(|c| c[1].to_owned())
        .collect();
    let looks: Vec<(usize, usize)> = Regex::new(r"\bglobal\s+[\w-]*Look\s*\{")
        .expect("test data is valid")
        .find_iter(&s.bare)
        .map(|m| (m.end(), m.end() + block_after(&s.bare, m.end()).len()))
        .collect();
    let look_property = Regex::new(LOOK_PROPERTY).expect("test data is valid");
    Regex::new(r"[=!]=\s*([A-Z][\w-]*)\.[\w-]+\s*\)?\s*\?")
        .expect("test data is valid")
        .captures_iter(&s.bare)
        .filter_map(|c| {
            let hit = c.get(0)?;
            if looks
                .iter()
                .any(|(start, end)| (*start..*end).contains(&hit.start()))
            {
                return None;
            }
            let name = &c[1];
            // `Size` alone is the token global, not a variant.
            let variant = ["Variant", "Size"]
                .iter()
                .any(|end| name.strip_suffix(*end).is_some_and(|rest| !rest.is_empty()));
            let statement = s.bare[..hit.start()]
                .rsplit([';', '{', '}'])
                .next()
                .unwrap_or_default();
            let own_look = own.iter().any(|e| e == name) && look_property.is_match(statement);
            (variant || own_look).then(|| hit.as_str().to_owned())
        })
        .collect()
}

#[test]
fn variant_look_reads_variants_and_look_properties() {
    let rule = rule("variant-look");
    let count =
        |code: &str| (rule.check)(&Source::new("dome-ui/components/chip/chip.slint", code)).len();
    // A variant or a size, on any property, outside a Look global.
    assert_eq!(
        count("export component C { x: root.size == ChipSize.small ? 1 : 2; }"),
        1
    );
    assert_eq!(
        count(
            "global ChipLook { function f(v: ChipVariant) -> int { return v == ChipVariant.a ? 1 : 2; } }"
        ),
        0
    );
    // Only a `…Look` global holds the looks.
    assert_eq!(
        count(
            "global ChipNav { function f(v: ChipVariant) -> int { return v == ChipVariant.a ? 1 : 2; } }"
        ),
        1
    );
    // The file's own enum, on a look property only.
    let own = "enum ChipMode { a, b }\nexport component C { ";
    assert_eq!(
        count(&format!(
            "{own}background: root.mode == ChipMode.a ? Theme.a : Theme.b; }}"
        )),
        1
    );
    assert_eq!(
        count(&format!(
            "{own}max-width: root.mode == ChipMode.a ? Size.a : Size.b; }}"
        )),
        0
    );
    // `Size`, the token global, is no variant; the Kit and the test windows are not read.
    assert_eq!(
        count("export component C { x: root.w == Size.row ? 1 : 2; }"),
        0
    );
    let kit = Source::new(
        "kit/kit-chip-section.slint",
        "export component C { x: root.size == ChipSize.small ? 1 : 2; }",
    );
    assert!((rule.check)(&kit).is_empty());
}

#[test]
fn state_ladder_spares_state_look_only() {
    let rule = rule("state-ladder");
    let ladder =
        "return pressed ? Theme.accent-pressed : hovered ? Theme.accent-hover : Theme.accent;";
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    assert_eq!(count("dome-ui/components/chip/chip.slint", ladder), 1);
    assert_eq!(count("kit/kit-chip-section.slint", ladder), 1);
    assert_eq!(count(STATE_LOOK, ladder), 0);
    // The veil is not a filled control's ladder.
    let veil = "return pressed ? Theme.state-press : hovered ? Theme.state-hover : transparent;";
    assert_eq!(count("dome-ui/components/chip/chip.slint", veil), 0);
    assert!(slint_sources().iter().any(|s| s.path == STATE_LOOK));
}

#[test]
fn density_prop_reads_bool_names_only() {
    let rule = rule("density-prop");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    let chip = "dome-ui/components/chip/chip.slint";
    assert_eq!(count(chip, "in property <bool> compact;"), 1);
    assert_eq!(count(chip, "in property <bool> row-dense: false;"), 1);
    assert_eq!(
        count("screens/main/main.slint", "property <bool> small;"),
        1
    );
    assert_eq!(
        count(chip, "in property <ControlSize> size: ControlSize.small;"),
        0
    );
    assert_eq!(count(chip, "in property <bool> small-print;"), 0);
    // The switch itself lives in the tokens.
    assert_eq!(
        count(
            "dome-ui/tokens/size.slint",
            "in-out property <bool> compact: false;"
        ),
        0
    );
}

#[test]
fn control_label_reads_each_component() {
    let rule = rule("control-label");
    let count = |path: &str, code: &str| (rule.check)(&Source::new(path, code)).len();
    let chip = "dome-ui/components/chip/chip.slint";
    assert_eq!(
        count(
            chip,
            "export component C { accessible-role: button; Pressable { } }"
        ),
        1
    );
    assert_eq!(
        count(
            chip,
            "export component C {\n    accessible-label: root.text;\n    Pressable { }\n}"
        ),
        0
    );
    // A label on another component does not name this one.
    assert_eq!(
        count(
            chip,
            "component Item {\n    FocusTarget { }\n}\nexport component C {\n    accessible-label: root.text;\n    Item { }\n}"
        ),
        1
    );
    assert_eq!(count(chip, "export component C { Label { } }"), 0);
    assert_eq!(
        count(
            "kit/kit-chip-section.slint",
            "export component C { Pressable { } }"
        ),
        0
    );
}

/// The root properties that make Slint 1.19 copy a component's whole code into every place using it, instead of
/// building it once and sharing it (`i-slint-compiler-1.19.1/passes/inlining.rs`, `component_requires_inlining`):
/// `width` and `height` count only with a `%` value, `animate` only on a property the component does not declare as
/// private or `out` (rule `inlined-root`).
const INLINING_ROOT_PROPERTY: &str = r"(?:^|[;{}])\s*(opacity|visible|drop-shadow-[\w-]+|inner-shadow-[\w-]+|backdrop-blur|cache-rendering-hint)\s*(?::|<=>)";

/// `inlined-root`: no component of Dome UI's `components/` or of the app's puts on its root one of the properties of
/// `INLINING_ROOT_PROPERTY`, a `%` `width` or `height`, an `animate` of a property that is not its own private or `out`
/// one, or a `Flickable` base: Slint would copy its whole code into every use, and the Kit's generated Rust grew past
/// what rustc builds in 16 GB. A disabled fade goes in a `Faded` holding the rest, another such property on a child
/// at 100 %; a size that fills the parent comes from a `Rectangle` base. Blind spots: a state (`states [ … ]`)
/// setting one of them on the root; a component inheriting one that breaks the rule (the base is reported); the
/// primitives, the Kit and the test windows; what the use site does (children, `clip`, a popup), which copies the
/// component too.
fn inlined_root(s: &Source) -> Vec<String> {
    if !(s.path.starts_with(DOME_UI_COMPONENTS) || s.path.starts_with(APP_COMPONENTS)) {
        return vec![];
    }
    let property = Regex::new(INLINING_ROOT_PROPERTY).expect("test data is valid");
    let percent =
        Regex::new(r"(?:^|[;{}])\s*(width|height)\s*:[^;]*%").expect("test data is valid");
    let animate = Regex::new(r"(?:^|[;{}])\s*animate\s+([\w-]+(?:\s*,\s*[\w-]+)*)\s*\{")
        .expect("test data is valid");
    Regex::new(r"(?m)^\s*(?:export\s+)?component\s+([\w-]+)(?:\s+inherits\s+([\w-]+))?\s*\{")
        .expect("test data is valid")
        .captures_iter(&s.bare)
        .flat_map(|c| {
            let end = c.get(0).map_or(0, |m| m.end());
            let root = root_level(block_after(&s.bare, end));
            let mut found: Vec<String> = property
                .captures_iter(&root)
                .map(|p| p[1].to_owned())
                .chain(percent.captures_iter(&root).map(|p| format!("{} %", &p[1])))
                .collect();
            for a in animate.captures_iter(&root) {
                found.extend(
                    a[1].split(',')
                        .map(str::trim)
                        .filter(|name| !declared_private(&root, name))
                        .map(|name| format!("animate {name}")),
                );
            }
            if c.get(2).is_some_and(|base| base.as_str() == "Flickable") {
                found.push("inherits Flickable".to_owned());
            }
            let name = c[1].to_owned();
            found.into_iter().map(move |hit| format!("{name}: {hit}"))
        })
        .collect()
}

/// A component body with what its child elements and blocks hold left out: only its root's own statements, the
/// braces kept.
fn root_level(body: &str) -> String {
    let mut depth = 0usize;
    body.chars()
        .filter(|c| {
            let keep = depth == 0 || (depth == 1 && *c == '}');
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            keep
        })
        .collect()
}

/// Whether the root statements `root` declare `name` as a private or `out` property, the ones Slint may animate on a
/// root without copying it.
fn declared_private(root: &str, name: &str) -> bool {
    Regex::new(&format!(
        r"(?:^|[;{{}}])\s*(?:out\s+)?property\s*<[^;]*?>\s*{}\s*[;:]",
        regex::escape(name)
    ))
    .expect("test data is valid")
    .is_match(root)
}

#[test]
fn inlined_root_reads_the_root_only() {
    let rule = rule("inlined-root");
    let found = |path: &str, code: &str| (rule.check)(&Source::new(path, code));
    let button = "dome-ui/components/button/button.slint";
    assert_eq!(
        found(
            button,
            "export component B {\n    opacity: 0.5;\n    width: 100%;\n    visible: true;\n    Rectangle { }\n}"
        ),
        ["B: opacity", "B: visible", "B: width %"]
    );
    // On a child, in a ternary or under another name, they copy nothing.
    assert!(
        found(
            button,
            "export component B {\n    min-width: 100%;\n    x: c ? a.opacity : 1;\n    Rectangle {\n        opacity: 0.5;\n        width: 100%;\n    }\n}"
        )
        .is_empty()
    );
    // A private or `out` property may be animated; a built-in one or an input may not.
    assert!(
        found(
            button,
            "export component B {\n    property <float> shown: 1;\n    out property <length> at;\n    animate shown, at { duration: Motion.fast; }\n}"
        )
        .is_empty()
    );
    assert_eq!(
        found(
            button,
            "export component B {\n    in property <float> shown;\n    animate shown { duration: Motion.fast; }\n    animate background { duration: Motion.fast; }\n}"
        ),
        ["B: animate shown", "B: animate background"]
    );
    assert_eq!(
        found(
            "components/drive-card.slint",
            "component Inner inherits Flickable { }\nexport component D { visible: false; }"
        ),
        ["Inner: inherits Flickable", "D: visible"]
    );
    assert!(
        found(
            "dome-ui/primitives/pressable.slint",
            "export component P { width: 100%; }"
        )
        .is_empty()
    );
    assert!(
        found(
            "screens/main/main.slint",
            "export component M { opacity: 0.5; }"
        )
        .is_empty()
    );
}
