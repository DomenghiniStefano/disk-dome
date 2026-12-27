//! The settings on the main window off screen (`src/settings.rs`, `docs/screens.md` § 6.10, § 2.1, § 4.1): the saved
//! size comes back, maximised if it was, and the size the window closes at is kept (a maximised window keeps the size it
//! had); the theme is the one chosen, Windows' own under «Like Windows», and a change applies at once with the density;
//! sizes are written in the units saved; a forced Italian or English gives that language's figures. No test saves to
//! a file (`install` with no folder): the file itself is tested in `settings.rs`.

use diskdome_platform::appearance;
use diskdome_ui::generated::{MainWindow, NumberTexts, Size, Theme, ThemeMode, WindowApi};
use diskdome_ui::settings::{self, Language, SavedWindow, Settings, ThemeChoice, Units};
use diskdome_ui::table_cells::size_text;
use dome_ui_headless::Headless;
use slint::{ComponentHandle, LogicalSize, PhysicalSize};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// A size saved by an earlier run, away from the default and from the test's first size.
const SAVED: (f32, f32) = (1500.0, 900.0);

/// The main window off screen, given `saved` and nowhere to save them.
fn open(saved: Settings) -> (Headless, MainWindow) {
    let headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let window = MainWindow::new().expect("the main window compiles");
    settings::install(&window, saved, None);
    (headless, window)
}

#[test]
fn the_saved_size_comes_back() {
    let (_headless, window) = open(Settings {
        window: SavedWindow {
            size: Some(SAVED),
            maximized: false,
        },
        ..Settings::default()
    });
    assert_eq!(window.window().size(), PhysicalSize::new(1500, 900));
    assert!(!window.global::<WindowApi>().get_maximized());
}

#[test]
fn a_window_closed_maximised_opens_maximised() {
    let (_headless, window) = open(Settings {
        window: SavedWindow {
            size: Some(SAVED),
            maximized: true,
        },
        ..Settings::default()
    });
    assert!(window.window().is_maximized());
    assert!(
        window.global::<WindowApi>().get_maximized(),
        "the caption's Restore glyph"
    );
}

#[test]
fn the_size_at_close_is_kept_and_a_maximised_window_keeps_the_last() {
    let (_headless, window) = open(Settings::default());
    window.window().set_size(LogicalSize::new(1400.0, 850.0));
    settings::remember_window(&window);
    assert_eq!(
        settings::current(&window).window,
        SavedWindow {
            size: Some((1400.0, 850.0)),
            maximized: false
        }
    );
    window.window().set_maximized(true);
    settings::remember_window(&window);
    assert_eq!(
        settings::current(&window).window,
        SavedWindow {
            size: Some((1400.0, 850.0)),
            maximized: true
        },
        "the size to restore to, not the maximised one"
    );
}

#[test]
fn the_theme_chosen_applies_at_once_with_the_density() {
    let (_headless, window) = open(Settings {
        theme: ThemeChoice::Light,
        ..Settings::default()
    });
    let theme = window.global::<Theme>();
    assert_eq!(theme.get_mode(), ThemeMode::Light);
    assert!(!window.global::<Size>().get_compact());
    settings::update(&window, |s| {
        s.theme = ThemeChoice::Dark;
        s.compact = true;
    });
    assert_eq!(theme.get_mode(), ThemeMode::Dark);
    assert!(window.global::<Size>().get_compact());
    assert_eq!(settings::current(&window).theme, ThemeChoice::Dark);
}

/// «Like Windows» takes whatever Windows' apps use on this PC.
#[test]
fn like_windows_takes_windows_theme() {
    let (_headless, window) = open(Settings::default());
    assert_eq!(
        window.global::<Theme>().get_mode(),
        settings::theme_mode(ThemeChoice::LikeWindows, appearance::system_theme())
    );
}

#[test]
fn sizes_are_written_in_the_units_saved() {
    let (_headless, window) = open(Settings {
        units: Units::Binary,
        ..Settings::default()
    });
    assert_eq!(size_text(1e12), "931 GiB");
    settings::update(&window, |s| s.units = Units::Decimal);
    assert_eq!(size_text(1e12), "1.00 TB");
}

/// One test for both, since the language is chosen for the whole run.
#[test]
fn a_forced_language_gives_its_figures() {
    let (_headless, window) = open(Settings::default());
    settings::use_language(Language::Italian);
    assert_eq!(window.global::<NumberTexts>().get_decimal(), ",");
    settings::use_language(Language::English);
    assert_eq!(window.global::<NumberTexts>().get_decimal(), ".");
}
