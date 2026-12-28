//! The installer's script against the workspace (`docs/architecture.md` › Installer): it ships every binary, the
//! scanner beside the app, writes only the user's hive and takes back every key it adds. Nothing runs the installer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The repository's root, two levels above this crate.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    std::fs::read_to_string(repo().join(relative)).expect(relative)
}

/// The first quoted string after `key = ` on `line`, if the line sets that key.
fn toml_string(line: &str, key: &str) -> Option<String> {
    let rest = line
        .trim()
        .strip_prefix(key)?
        .trim_start()
        .strip_prefix('=')?;
    Some(rest.trim().trim_matches('"').to_owned())
}

/// Every executable the workspace builds: each `[[bin]]`'s name, or the package's name for a `src/main.rs` with no
/// `[[bin]]`. shortcut: `src/bin/*.rs` targets are not looked for; none exist, add them when one does.
fn workspace_binaries() -> BTreeSet<String> {
    let mut binaries = BTreeSet::new();
    for crate_dir in std::fs::read_dir(repo().join("crates")).expect("crates") {
        let crate_dir = crate_dir.expect("crate").path();
        let Ok(manifest) = std::fs::read_to_string(crate_dir.join("Cargo.toml")) else {
            continue;
        };
        let mut section = String::new();
        let mut package = None;
        let mut declared = false;
        for line in manifest.lines() {
            if line.starts_with('[') {
                section = line.trim().to_owned();
                declared |= section == "[[bin]]";
            } else if let Some(name) = toml_string(line, "name") {
                match section.as_str() {
                    "[package]" => package = Some(name),
                    "[[bin]]" => {
                        binaries.insert(format!("{name}.exe"));
                    }
                    _ => {}
                }
            }
        }
        if !declared && crate_dir.join("src/main.rs").exists() {
            binaries.insert(format!("{}.exe", package.expect("package name")));
        }
    }
    binaries
}

/// One entry of an Inno Setup section: its `Key: "value"` parameters, quotes undone (`""` is one `"`).
type Entry = Vec<(String, String)>;

/// Ends the parameter gathered in `current` (`Key: value`) and adds it to `entry`.
fn finish(current: &mut String, entry: &mut Entry) {
    if let Some((key, value)) = current.split_once(':') {
        entry.push((key.trim().to_owned(), value.trim().to_owned()));
    }
    current.clear();
}

/// Splits an entry line on the `;` that separate its parameters, outside quotes.
fn parameters(line: &str) -> Entry {
    let mut entry = Entry::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                current.push('"');
            }
            '"' => quoted = !quoted,
            ';' if !quoted => finish(&mut current, &mut entry),
            _ => current.push(c),
        }
    }
    finish(&mut current, &mut entry);
    entry
}

/// The entries of `[name]` in the installer's script; comments and blank lines skipped.
fn section(name: &str) -> Vec<Entry> {
    let script = read("installer/diskdome.iss");
    let header = format!("[{name}]");
    script
        .lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with(';'))
        .map(parameters)
        .collect()
}

/// The `[Code]` section's text.
fn code() -> String {
    let script = read("installer/diskdome.iss");
    let start = script.find("\n[Code]").expect("[Code]");
    script[start..].to_owned()
}

fn value<'a>(entry: &'a Entry, key: &str) -> Option<&'a str> {
    entry
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// The release binaries the installer ships, by file name (`{#BinDir}\<name>`).
fn shipped_binaries() -> BTreeSet<String> {
    section("Files")
        .iter()
        .filter_map(|entry| value(entry, "Source")?.strip_prefix("{#BinDir}\\"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn ships_every_workspace_binary() {
    assert_eq!(shipped_binaries(), workspace_binaries());
}

#[test]
fn script_signs_every_shipped_binary() {
    let script = read("scripts/installer.ps1");
    let line = script
        .lines()
        .find(|line| line.trim_start().starts_with("$binaries = "))
        .expect("the script's list of binaries");
    let listed: BTreeSet<String> = line
        .split('\'')
        .filter(|part| part.ends_with(".exe"))
        .map(str::to_owned)
        .collect();
    assert_eq!(listed, workspace_binaries());
}

#[test]
fn scanner_ships_beside_the_app() {
    let destination = |name: &str| {
        let source = format!("{{#BinDir}}\\{name}");
        section("Files")
            .iter()
            .find(|entry| value(entry, "Source") == Some(source.as_str()))
            .and_then(|entry| value(entry, "DestDir").map(str::to_owned))
            .expect(name)
    };
    assert_eq!(destination("diskdome-scanner.exe"), "{app}");
    assert_eq!(destination("diskdome.exe"), "{app}");
}

#[test]
fn registry_writes_only_the_users_hive() {
    for entry in section("Registry") {
        assert_eq!(value(&entry, "Root"), Some("HKCU"), "{entry:?}");
    }
    let code = code();
    for other in [
        "HKEY_LOCAL_MACHINE",
        "HKEY_CLASSES_ROOT",
        "HKEY_USERS",
        "HKLM",
        "HKCR",
        "HKA",
    ] {
        assert!(!code.contains(other), "[Code] names {other}");
    }
}

#[test]
fn uninstall_removes_every_key_it_adds() {
    let entries = section("Registry");
    let removed: Vec<&str> = entries
        .iter()
        .filter(|entry| value(entry, "Flags").is_some_and(|flags| flags.contains("uninsdeletekey")))
        .filter_map(|entry| value(entry, "Subkey"))
        .collect();
    for entry in &entries {
        let key = value(entry, "Subkey").expect("Subkey");
        assert!(
            removed
                .iter()
                .any(|top| key == *top || key.starts_with(&format!("{top}\\"))),
            "{key} stays after uninstall"
        );
    }
}
