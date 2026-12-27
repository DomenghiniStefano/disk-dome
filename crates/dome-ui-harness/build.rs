//! Compiles each component's test window (`ui/kit-<name>-harness.slint`) on its own, into `OUT_DIR/<file stem>.rs`,
//! which only that window's test includes (`dome_ui_harness::test_window!`): no rustc run holds every window at once.

use std::path::{Path, PathBuf};

/// The test windows' folder, and the prefix and suffix of a window's file name.
const UI: &str = "ui";
const WINDOW_PREFIX: &str = "kit-";
const WINDOW_SUFFIX: &str = "-harness.slint";

/// What every window's build exports besides the window: the globals `dome_ui::install!` wires and the run-time
/// switches the tests set.
const GLOBALS: &str = "ui/globals.slint";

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

/// The test windows' files.
fn windows(manifest: &Path) -> Vec<PathBuf> {
    let ui = manifest.join(UI);
    // A new window reruns the build too.
    println!("cargo:rerun-if-changed={}", ui.display());
    std::fs::read_dir(&ui)
        .expect("the test windows' folder is readable")
        .map(|entry| entry.expect("the test windows' folder is readable").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with(WINDOW_PREFIX) && name.ends_with(WINDOW_SUFFIX)
                })
        })
        .collect()
}

/// Compiles one window with the globals into `out/<file stem>.rs`, through an entry written into `out`.
fn compile_window(
    window: &Path,
    globals: &str,
    out: &Path,
    config: slint_build::CompilerConfiguration,
) {
    let stem = window
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("a window's file name is UTF-8");
    let entry = out.join(format!("{stem}.slint"));
    // Slint allows one `export *` per file: the window's, which carries its probes too.
    let source = format!(
        "{globals}\nexport * from \"{}\";\n",
        window.display().to_string().replace('\\', "/")
    );
    std::fs::write(&entry, source).expect("the build folder is writable");
    let dependencies =
        slint_build::compile_with_output_path(&entry, out.join(format!("{stem}.rs")), config)
            .unwrap_or_else(|error| panic!("the test window {stem} must compile: {error}"));
    for dependency in dependencies
        .iter()
        .filter(|dependency| !dependency.starts_with(out))
    {
        println!("cargo:rerun-if-changed={}", dependency.display());
    }
}

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let lang = out.join("lang");
    copy_translations(manifest, &lang);
    let globals_path = manifest.join(GLOBALS);
    println!("cargo:rerun-if-changed={}", globals_path.display());
    let globals = std::fs::read_to_string(&globals_path).expect("the globals' file is readable");
    let config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations(lang)
        // Slint's test API (`ElementHandle`) needs it to find elements; this crate only holds test windows.
        .with_debug_info(true)
        .with_library_paths(std::collections::HashMap::from([(
            "dome-ui".to_owned(),
            manifest.join(DOME_UI),
        )]));
    for window in windows(manifest) {
        compile_window(&window, &globals, &out, config.clone());
    }
}
