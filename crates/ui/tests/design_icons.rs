//! The icon set (`docs/slint.md` › Icons): every SVG in `crates/dome-ui/ui/icons/` has its property in
//! `global Icons` and is shown in the Kit (`kit/kit-icon-section.slint`), and the pinned Lucide version is the one
//! `THIRD_PARTY.md` lists.

mod conventions;

use std::collections::BTreeSet;
use std::path::PathBuf;

use conventions::{crates_dir, files, read_file};
use regex::Regex;

fn icons_dir() -> PathBuf {
    crates_dir().join("dome-ui/ui/icons")
}

fn svg_names() -> BTreeSet<String> {
    let mut svgs = vec![];
    files(&icons_dir(), "svg", &mut svgs);
    svgs.into_iter()
        .map(|path| {
            path.file_stem()
                .expect("test data is valid")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// `out property <image> folder: @image-url("folder.svg");` → `folder`, checked against its file name.
fn icon_properties() -> BTreeSet<String> {
    let source = read_file(&icons_dir().join("icons.slint"));
    let property = Regex::new(r#"out property <image> ([\w-]+): @image-url\("([\w-]+)\.svg"\);"#)
        .expect("test data is valid");
    property
        .captures_iter(&source)
        .map(|c| {
            assert_eq!(&c[1], &c[2], "an icon is named as its file");
            c[1].to_owned()
        })
        .collect()
}

fn lucide_version(text: &str) -> Option<String> {
    // `lucide-static 1.71.0` in our files, `lucide-static v1.71.0` in the SVGs' own header.
    Regex::new(r"lucide-static v?(\d+\.\d+\.\d+)")
        .expect("test data is valid")
        .captures(text)
        .map(|c| c[1].to_owned())
}

#[test]
fn every_svg_has_its_property_and_every_property_its_svg() {
    assert_eq!(svg_names(), icon_properties());
}

#[test]
fn the_kit_shows_every_icon() {
    let kit = read_file(&crates_dir().join("ui/ui/kit/kit-icon-section.slint"));
    let missing: Vec<String> = icon_properties()
        .into_iter()
        .filter(|name| !kit.contains(&format!("Icons.{name} ")))
        .collect();
    assert!(missing.is_empty(), "missing from the Kit: {missing:?}");
}

#[test]
fn the_pinned_lucide_version_is_the_listed_one() {
    let pinned = lucide_version(&read_file(&icons_dir().join("icons.slint")));
    let listed = lucide_version(&read_file(&crates_dir().join("../THIRD_PARTY.md")));
    assert!(
        pinned.is_some(),
        "icons.slint names its lucide-static version"
    );
    assert_eq!(pinned, listed);
    for name in svg_names() {
        let svg = read_file(&icons_dir().join(format!("{name}.svg")));
        assert_eq!(
            lucide_version(&svg),
            pinned,
            "{name}.svg comes from another version"
        );
    }
}
