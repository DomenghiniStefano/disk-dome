//! What the design-rule tests share (`docs/slint.md` › Automatic checks): the `.slint` sources read as text, with their
//! comments and strings blanked, the fixtures of `tests/fixtures/conventions/`, and the allow lists' arithmetic.
//!
//! Paths: the app's files relative to `crates/ui/ui`; the design system's (Dome UI) as `dome-ui/` plus their path in
//! `crates/dome-ui/ui`; the components' test windows as `dome-ui-harness/` plus their path in
//! `crates/dome-ui-harness/ui`.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

// Where each part of the sources sits, as `Source::path` writes it. A folder that moves is renamed here once.
pub const DOME_UI: &str = "dome-ui/";
pub const DOME_UI_COMPONENTS: &str = "dome-ui/components/";
pub const TOKENS: &str = "dome-ui/tokens/";
pub const INDEX: &str = "dome-ui/index.slint";
pub const HARNESS: &str = "dome-ui-harness/";
pub const KIT: &str = "kit/";
pub const SCREENS: &str = "screens/";
pub const APP_COMPONENTS: &str = "components/";

pub struct Source {
    /// `crates/ui/ui/<path>`, or `dome-ui/<path in crates/dome-ui/ui>` for the design system, or
    /// `dome-ui-harness/<path in crates/dome-ui-harness/ui>` for the test windows, with `/`.
    pub path: String,
    /// The text as written.
    pub text: String,
    /// The text with comments blanked out, line for line.
    pub code: String,
    /// `code` with the contents of string literals blanked out too.
    pub bare: String,
}

impl Source {
    pub fn new(path: &str, text: &str) -> Source {
        // One pass from the left, so a `//` inside a string (`"https://…"`) is not a comment, and a string never runs
        // past its line.
        let token = Regex::new(r#""(?:[^"\\\n]|\\.)*"|//[^\n]*|/\*(?s:.*?)\*/"#)
            .expect("test data is valid");
        let (mut code, mut bare, mut last) = (String::new(), String::new(), 0);
        for m in token.find_iter(text) {
            code.push_str(&text[last..m.start()]);
            bare.push_str(&text[last..m.start()]);
            if m.as_str().starts_with('"') {
                code.push_str(m.as_str());
                bare.push_str("\"\"");
            } else {
                let blank: String = m
                    .as_str()
                    .chars()
                    .map(|c| if c == '\n' { '\n' } else { ' ' })
                    .collect();
                code.push_str(&blank);
                bare.push_str(&blank);
            }
            last = m.end();
        }
        code.push_str(&text[last..]);
        bare.push_str(&text[last..]);
        Source {
            path: path.to_owned(),
            text: text.to_owned(),
            code,
            bare,
        }
    }
    pub fn in_tokens(&self) -> bool {
        self.path.starts_with(TOKENS)
    }
    /// The app's screens: `screens/`, the app's own components and the `.slint` files at the root of `crates/ui/ui`.
    pub fn is_screen(&self) -> bool {
        self.path.starts_with(SCREENS)
            || self.path.starts_with(APP_COMPONENTS)
            || !self.path.contains('/')
    }
    /// What reaches the app: Dome UI and the screens, not the Kit or the test windows.
    pub fn ships(&self) -> bool {
        self.path.starts_with(DOME_UI) || self.is_screen()
    }
}

pub fn hits(re: &str, text: &str) -> Vec<String> {
    Regex::new(re)
        .expect("test data is valid")
        .find_iter(text)
        .map(|m| m.as_str().to_owned())
        .collect()
}

/// The text of the `{ … }` block that opens just before `start`.
pub fn block_after(text: &str, start: usize) -> &str {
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

/// The components `source` exports (`export component <Name>`).
pub fn exported_components(source: &Source) -> Vec<String> {
    Regex::new(r"export\s+component\s+([A-Za-z][\w-]*)")
        .expect("test data is valid")
        .captures_iter(&source.code)
        .map(|c| c[1].to_owned())
        .collect()
}

/// `path` with `rel` read from its folder (`dome-ui/index.slint` + `components/menu/menu.slint`), `..` resolved.
fn beside(path: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    for part in rel.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// The code of `path` and of every file it re-exports whole (`export * from "…"`), at any depth.
fn exported_code(sources: &[Source], path: &str, out: &mut String) {
    let Some(source) = sources.iter().find(|s| s.path == path) else {
        return;
    };
    out.push_str(&source.code);
    for c in Regex::new(r#"export\s*\*\s*from\s*"([^"]+)""#)
        .expect("test data is valid")
        .captures_iter(&source.code)
    {
        exported_code(sources, &beside(path, &c[1]), out);
    }
}

/// The components Dome UI exports from `components/` through `index.slint`, named there or in a file it re-exports
/// whole (with no `index.slint` among the sources, every one). One the library keeps to itself (`ButtonContent`)
/// shows through the components built on it. Never empty: a folder that moved would otherwise leave the rules that
/// read it with nothing to check.
pub fn library_components(sources: &[Source]) -> Vec<String> {
    let mut index = String::new();
    exported_code(sources, INDEX, &mut index);
    let has_index = sources.iter().any(|s| s.path == INDEX);
    let found: Vec<String> = sources
        .iter()
        .filter(|s| s.path.starts_with(DOME_UI_COMPONENTS))
        .flat_map(exported_components)
        .filter(|name| !has_index || names(&index, name))
        .collect();
    assert!(
        !found.is_empty(),
        "no component exported from {DOME_UI_COMPONENTS} through {INDEX}"
    );
    found
}

/// Whether `name` stands as a whole word in `text` (`Button`, not `ButtonVariant`).
pub fn names(text: &str, name: &str) -> bool {
    Regex::new(&format!(r"\b{name}\b"))
        .expect("test data is valid")
        .is_match(text)
}

/// Each item of `items` that does not come after the one before it, as `<item> after <previous>`. Byte order:
/// capitals before lowercase, `TabNav` before `TableNav`.
pub fn out_of_order(items: &[String]) -> Vec<String> {
    items
        .windows(2)
        .filter(|pair| pair[0] >= pair[1])
        .map(|pair| format!("{} after {}", pair[1], pair[0]))
        .collect()
}

/// What differs between the breaks `found` and the breaks an allow list keeps (`allowed`, each as many times as it
/// may occur): every break not allowed, and every allowed one no longer found, so an allow list only shrinks.
pub fn against_allowed(found: &[String], allowed: &[String]) -> Vec<String> {
    let mut left: Vec<&String> = allowed.iter().collect();
    let mut differ = vec![];
    for break_ in found {
        match left.iter().position(|a| *a == break_) {
            Some(at) => {
                left.remove(at);
            }
            None => differ.push(break_.clone()),
        }
    }
    differ.extend(
        left.into_iter()
            .map(|a| format!("{a}: allowed, but no longer found: remove it from the allow list")),
    );
    differ
}

/// `crates/`.
pub fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The text of the file at `path`; a panic names the path.
pub fn read_file(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The files under `dir` with the extension `ext`, at any depth.
pub fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .path();
        if path.is_dir() {
            files(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

/// `path` under `crates/`, with `/`.
pub fn crate_path(path: &Path) -> String {
    path.strip_prefix(crates_dir())
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every `.slint` source of the app, Dome UI and the test windows, with its path as `Source::path` says.
pub fn slint_sources() -> Vec<Source> {
    let crates = crates_dir();
    let mut sources = vec![];
    for (root, prefix) in [
        (crates.join("ui/ui"), ""),
        (crates.join("dome-ui/ui"), DOME_UI),
        (crates.join("dome-ui-harness/ui"), HARNESS),
    ] {
        let mut found = vec![];
        files(&root, "slint", &mut found);
        for file in found {
            let rel = format!(
                "{prefix}{}",
                file.strip_prefix(&root)
                    .unwrap_or_else(|e| panic!("{}: {e}", file.display()))
                    .to_string_lossy()
                    .replace('\\', "/")
            );
            sources.push(Source::new(&rel, &read_file(&file)));
        }
    }
    sources
}

/// A fixture of `tests/fixtures/conventions/`, checked as if it sat at the path written in its first line
/// (`// as: <path>`), so the rules' «where» is tested too. That line is not part of the source.
pub fn fixture(name: &str) -> Source {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/conventions")
        .join(name);
    let text = read_file(&path);
    let (first, rest) = text
        .split_once('\n')
        .unwrap_or_else(|| panic!("{}: one line only", path.display()));
    let as_path = first
        .strip_prefix("// as: ")
        .unwrap_or_else(|| panic!("{}: starts with `// as: <path>`", path.display()));
    Source::new(as_path.trim(), rest)
}
