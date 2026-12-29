//! The third-party notice About shows (`third-party.txt`, `scripts/third-party.ps1`) accounts for exactly the packages
//! `Cargo.lock` takes from a registry, by name and version (shown, or marked as not built), gives every package shown a
//! licence text with a real copyright notice, and is generated under the licences `deny.toml` allows. No tool needed:
//! run the script when it fails.

mod conventions;

use std::collections::BTreeSet;

use conventions::{crates_dir, read_file};
use diskdome_ui::about::generated;

/// `name version` of every package of `Cargo.lock` with a `source` (the workspace's own crates have none).
fn locked() -> BTreeSet<String> {
    let lock = read_file(&crates_dir().join("../Cargo.lock"));
    let mut packages = BTreeSet::new();
    for block in lock.split("[[package]]").skip(1) {
        let field = |key: &str| {
            block
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix(" = \""))
                .map(|value| value.trim_end_matches('"'))
        };
        if field("source").is_some() {
            let name = field("name").expect("a package has a name");
            let version = field("version").expect("a package has a version");
            packages.insert(format!("{name} {version}"));
        }
    }
    packages
}

#[test]
fn the_third_party_notice_lists_the_locked_packages() {
    let file = read_file(&crates_dir().join("ui/third-party.txt"));
    let unused = file
        .lines()
        .filter_map(|line| line.strip_prefix("@@ unused "))
        .map(str::to_owned);
    let listed: BTreeSet<String> = generated(&file)
        .packages
        .iter()
        .map(|package| format!("{} {}", package.name, package.version))
        .chain(unused)
        .collect();
    let locked = locked();
    let missing: Vec<&String> = locked.difference(&listed).collect();
    let gone: Vec<&String> = listed.difference(&locked).collect();
    assert!(
        missing.is_empty() && gone.is_empty(),
        "run ./scripts/third-party.ps1\nmissing: {missing:?}\ngone: {gone:?}"
    );
}

#[test]
fn every_package_shown_has_a_licence_text() {
    let file = read_file(&crates_dir().join("ui/third-party.txt"));
    let read = generated(&file);
    let covered: BTreeSet<(&str, &str)> = read
        .licences
        .iter()
        .flat_map(|licence| licence.used_by.iter().copied())
        .collect();
    let without: Vec<String> = read
        .packages
        .iter()
        .filter(|package| !covered.contains(&(package.name, package.version)))
        .map(|package| format!("{} {}", package.name, package.version))
        .collect();
    assert!(!read.packages.is_empty(), "run ./scripts/third-party.ps1");
    assert!(without.is_empty(), "no licence text: {without:?}");
}

/// The bare SPDX template names nobody: MIT asks the real notice to travel with the copy.
#[test]
fn no_licence_text_is_a_template_without_its_holder() {
    let file = read_file(&crates_dir().join("ui/third-party.txt"));
    let without: Vec<String> = generated(&file)
        .licences
        .iter()
        .filter(|licence| licence.text.contains("<copyright holders>"))
        .map(|licence| format!("{:?}", licence.used_by))
        .collect();
    assert!(without.is_empty(), "no copyright holder: {without:?}");
}

/// The quoted entries of the list `key = [ … ]` in a TOML file of the repository.
fn toml_list(path: &str, key: &str) -> BTreeSet<String> {
    let file = read_file(&crates_dir().join("..").join(path));
    let start = format!("\n{key} = [");
    let (_, list) = file.split_once(&start).expect("the list is there");
    let (list, _) = list.split_once(']').expect("the list ends");
    list.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_notice_accepts_the_licences_deny_allows() {
    assert_eq!(
        toml_list("scripts/third-party.toml", "accepted"),
        toml_list("deny.toml", "allow")
    );
}
