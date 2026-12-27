// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> Result<(), slint::PlatformError> {
    // The design system's Kit window (card 4.2, `docs/slint.md` › The Kit): `diskdome --kit`, with the `kit` feature
    // only.
    #[cfg(feature = "kit")]
    if std::env::args().any(|a| a == diskdome_ui::kit::FLAG) {
        return diskdome_ui::kit::run();
    }
    // The main window (`docs/screens.md` § 2.1): this PC's drives, Start and the call to action.
    diskdome_ui::main_window::run()
}
