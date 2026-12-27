//! Links the elevated scanner so the DLLs it imports load from System32 only, never from its own folder
//! (`docs/architecture.md` › Administrator rights): a DLL planted next to it cannot run with the rights the user
//! grants at the UAC prompt.

/// `LOAD_LIBRARY_SEARCH_SYSTEM32`, the value the MSVC linker's `/DEPENDENTLOADFLAG` takes.
const SEARCH_SYSTEM32: &str = "0x800";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:{SEARCH_SYSTEM32}");
    }
}
