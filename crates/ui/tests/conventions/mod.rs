//! What the design-rule tests share (`docs/design-system.md` § 10): the `.slint` sources read as text, with their
//! comments and strings blanked, and the fixtures of `tests/fixtures/conventions/`.
//!
//! Paths: the app's files relative to `crates/ui/ui`; the design system's (Dome UI) as `dome-ui/` plus their path in
//! `crates/dome-ui/ui`; the components' test windows as `dome-ui-harness/` plus their path in
//! `crates/dome-ui-harness/ui`.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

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
        let code = strip_comments(text);
        let bare = Regex::new(r#""(?:[^"\\]|\\.)*""#)
            .expect("test data is valid")
            .replace_all(&code, "\"\"")
            .into_owned();
        Source {
            path: path.to_owned(),
            text: text.to_owned(),
            code,
            bare,
        }
    }
    pub fn in_tokens(&self) -> bool {
        self.path.starts_with("dome-ui/tokens/")
    }
    /// The app's screens: `screens/`, the app's own components and the `.slint` files at the root of `crates/ui/ui`.
    pub fn is_screen(&self) -> bool {
        self.path.starts_with("screens/")
            || self.path.starts_with("components/")
            || !self.path.contains('/')
    }
    /// What reaches the app: Dome UI and the screens, not the Kit or the test windows.
    pub fn ships(&self) -> bool {
        self.path.starts_with("dome-ui/") || self.is_screen()
    }
}

pub fn strip_comments(text: &str) -> String {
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

/// The components Dome UI exports from `components/` through `index.slint` (with no `index.slint` among the sources,
/// every one). One the library keeps to itself (`ButtonContent`) shows through the components built on it.
pub fn library_components(sources: &[Source]) -> Vec<String> {
    let index = sources.iter().find(|s| s.path == "dome-ui/index.slint");
    sources
        .iter()
        .filter(|s| s.path.starts_with("dome-ui/components/"))
        .flat_map(exported_components)
        .filter(|name| index.is_none_or(|i| names(&i.code, name)))
        .collect()
}

/// Whether `name` stands as a whole word in `text` (`Button`, not `ButtonVariant`).
pub fn names(text: &str, name: &str) -> bool {
    Regex::new(&format!(r"\b{name}\b"))
        .expect("test data is valid")
        .is_match(text)
}

/// `crates/`.
pub fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The files under `dir` with the extension `ext`, at any depth.
pub fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("test data is valid") {
        let path = entry.expect("test data is valid").path();
        if path.is_dir() {
            files(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

/// Every `.slint` source of the app, Dome UI and the test windows, with its path as `Source::path` says.
pub fn slint_sources() -> Vec<Source> {
    let crates = crates_dir();
    let mut sources = vec![];
    for (root, prefix) in [
        (crates.join("ui/ui"), ""),
        (crates.join("dome-ui/ui"), "dome-ui/"),
        (crates.join("dome-ui-harness/ui"), "dome-ui-harness/"),
    ] {
        let mut found = vec![];
        files(&root, "slint", &mut found);
        for file in found {
            let rel = format!(
                "{prefix}{}",
                file.strip_prefix(&root)
                    .expect("test data is valid")
                    .to_string_lossy()
                    .replace('\\', "/")
            );
            sources.push(Source::new(
                &rel,
                &fs::read_to_string(&file).expect("test data is valid"),
            ));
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
    let text = fs::read_to_string(&path).expect("test data is valid");
    let (first, rest) = text.split_once('\n').expect("test data is valid");
    let as_path = first
        .strip_prefix("// as: ")
        .expect("a fixture starts with `// as: <path>`");
    Source::new(as_path.trim(), rest)
}
