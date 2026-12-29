//! The third-party notice About shows (`third-party.txt`, `scripts/third-party.ps1`) lists exactly the packages
//! `Cargo.lock` takes from a registry, by name and version. No tool needed: run the script when it fails.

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
    let listed: BTreeSet<String> = generated(&file)
        .packages
        .iter()
        .map(|package| format!("{} {}", package.name, package.version))
        .collect();
    let locked = locked();
    let missing: Vec<&String> = locked.difference(&listed).collect();
    let gone: Vec<&String> = listed.difference(&locked).collect();
    assert!(
        missing.is_empty() && gone.is_empty(),
        "run ./scripts/third-party.ps1\nmissing: {missing:?}\ngone: {gone:?}"
    );
}
