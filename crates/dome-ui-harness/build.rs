//! Compiles the components' test windows alone (`ui/harness.slint`): a component's off-screen test builds them, not
//! the app or the Kit.

use std::path::Path;

/// The `.slint` entry: every test window, and the globals `design_system::install` wires.
const ENTRY: &str = "ui/harness.slint";

/// The app's translations, one folder per language: the test windows run in the language the app would pick on the
/// same machine.
const APP_LANG: &str = "../ui/lang";

/// The app's `.po` file in each language folder.
const APP_PO: &str = "LC_MESSAGES/diskdome-ui.po";

/// Where slint-build looks for this package's `.po` file in each language folder: it names it after the package.
const OWN_PO: &str = "LC_MESSAGES/dome-ui-harness.po";

/// The design system's Slint library, imported as `@dome-ui`.
const DOME_UI: &str = "../dome-ui/ui/slint-project.json";

/// Copies the app's `.po` files into `out` under this package's name, a build artefact: the repository keeps one `.po`
/// per language.
fn copy_translations(manifest: &Path, out: &Path) {
    let app_lang = manifest.join(APP_LANG);
    // A new language folder reruns the build too.
    println!("cargo:rerun-if-changed={}", app_lang.display());
    for entry in std::fs::read_dir(&app_lang).expect("the app's lang folder is readable") {
        let language = entry.expect("the app's lang folder is readable").path();
        let source = language.join(APP_PO);
        if !source.is_file() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", source.display());
        let target = out
            .join(language.file_name().expect("a language folder has a name"))
            .join(OWN_PO);
        std::fs::create_dir_all(target.parent().expect("the .po path has a folder"))
            .expect("the build folder is writable");
        std::fs::copy(&source, &target).expect("the .po copies into the build folder");
    }
}

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lang = Path::new(&std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("lang");
    copy_translations(manifest, &lang);
    let config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations(lang)
        // Slint's test API (`ElementHandle`) needs it to find elements; this crate only holds test windows.
        .with_debug_info(true)
        .with_library_paths(std::collections::HashMap::from([(
            "dome-ui".to_owned(),
            manifest.join(DOME_UI),
        )]));
    slint_build::compile_with_config(ENTRY, config).expect("the test windows must compile");
}
