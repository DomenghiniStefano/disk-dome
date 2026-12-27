//! The Kit's Combobox list (`docs/slint.md` › The Kit, `crates/dome-ui/ui/components/combobox/combobox.slint`): two
//! hundred file extensions under their categories' titles, for the search in the Combobox's list to narrow (Dome UI
//! filters it, `dome_ui::select::matches`). Only with the `kit` feature.

use diskdome_core::FileCategory;
use diskdome_core::category::category_of_extension;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::generated::{KitComboboxData, KitWindow, MenuEntry, MenuEntryKind};

/// Extensions found on a Windows drive, in no order: the ones of the categories' table (`docs/slint.md` › Colour) and
/// common others.
const EXTENSIONS: [&str; 200] = [
    "mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "flv", "jpg", "jpeg", "png", "gif",
    "webp", "heic", "avif", "tif", "tiff", "bmp", "psd", "raw", "cr2", "nef", "arw", "dng", "svg",
    "ico", "mp3", "flac", "wav", "aac", "ogg", "opus", "m4a", "wma", "aiff", "pdf", "doc", "docx",
    "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "txt", "md", "rtf", "epub", "csv", "pak",
    "vpk", "bundle", "assets", "uasset", "ucas", "utoc", "bsa", "ba2", "forge", "wad", "exe",
    "dll", "msi", "msix", "appx", "sys", "drv", "ocx", "efi", "so", "dylib", "db", "sqlite", "mdf",
    "ldf", "pst", "ost", "dat", "bin", "log", "dmp", "bak", "tmp", "cache", "etl", "evtx", "js",
    "mjs", "cjs", "ts", "tsx", "jsx", "json", "map", "rs", "py", "c", "cpp", "h", "cs", "java",
    "go", "rb", "php", "css", "scss", "html", "vue", "toml", "yaml", "lock", "o", "obj", "rlib",
    "rmeta", "pdb", "lib", "a", "d", "class", "pyc", "jar", "wasm", "node", "zip", "7z", "rar",
    "tar", "gz", "xz", "zst", "bz2", "cab", "iso", "img", "vhd", "vhdx", "vmdk", "wim", "esd",
    "ini", "cfg", "conf", "xml", "plist", "reg", "lnk", "url", "ttf", "otf", "woff", "woff2",
    "eot", "fon", "torrent", "part", "ics", "vcf", "eml", "msg", "srt", "vtt", "ass", "sub", "cue",
    "m3u", "pls", "nfo", "sfv", "md5", "sig", "asc", "pem", "crt", "key", "pfx", "p12", "der",
    "gpx", "kml", "kmz", "stl", "fbx", "blend", "dwg", "dxf", "skp", "indd", "ai", "eps", "xcf",
    "kra", "sketch", "fig", "bat", "cmd", "ps1", "sh",
];

pub fn install(kit: &KitWindow) {
    kit.global::<KitComboboxData>()
        .set_extensions(ModelRc::new(VecModel::from(entries())));
}

/// Each category that has extensions: its title, then its extensions in alphabetical order, written `.ext`, each found
/// by its category's name too (a hidden keyword: «document» finds .pdf).
fn entries() -> Vec<MenuEntry> {
    let mut sorted = EXTENSIONS;
    sorted.sort_unstable();
    FileCategory::ALL
        .iter()
        .flat_map(|&category| {
            let items: Vec<MenuEntry> = sorted
                .iter()
                .filter(|extension| category_of_extension(extension.as_bytes()) == category)
                .map(|extension| MenuEntry {
                    id: SharedString::from(*extension),
                    label: SharedString::from(format!(".{extension}")),
                    keywords: SharedString::from(category.name()),
                    ..Default::default()
                })
                .collect();
            let title = MenuEntry {
                kind: MenuEntryKind::Section,
                label: SharedString::from(category.name()),
                ..Default::default()
            };
            if items.is_empty() {
                Vec::new()
            } else {
                std::iter::once(title).chain(items).collect()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{EXTENSIONS, MenuEntryKind, entries};

    #[test]
    fn every_extension_once_under_a_title() {
        let unique: BTreeSet<&str> = EXTENSIONS.iter().copied().collect();
        assert_eq!(unique.len(), EXTENSIONS.len(), "no extension twice");
        let entries = entries();
        let items = entries
            .iter()
            .filter(|entry| entry.kind == MenuEntryKind::Item)
            .count();
        assert_eq!(items, EXTENSIONS.len());
        assert_eq!(
            entries.first().map(|entry| entry.kind),
            Some(MenuEntryKind::Section),
            "the list opens on a title"
        );
        assert!(
            entries
                .windows(2)
                .all(|pair| pair[0].kind != MenuEntryKind::Section
                    || pair[1].kind == MenuEntryKind::Item),
            "no title without an item under it"
        );
    }
}
