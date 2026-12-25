//! The title bar spike (card 4.T1, `docs/screens.md` § 12 test 1): `diskdome --spike-titlebar` opens a
//! window with DiskDome's own title bar and the drive tabs, for the owner to try on Windows 10 and 11.
//! Throwaway: removed once the test decides where the tabs go. It takes the caption over as the main window does
//! (`title_bar.rs`).

use std::rc::Rc;

use diskdome_platform::titlebar::{self, Event, Regions};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::generated::{SpikeTab, TitlebarSpike};
use crate::title_bar;

/// The flag that opens the spike instead of the app.
pub const FLAG: &str = "--spike-titlebar";

pub fn run() -> Result<(), slint::PlatformError> {
    let window = TitlebarSpike::new()?;
    let tabs = [
        ("Start", ""),
        ("C:", "Windows"),
        ("D:", "Data"),
        ("E:", "USB"),
    ]
    .map(|(letter, label)| SpikeTab {
        letter: SharedString::from(letter),
        label: SharedString::from(label),
    });
    window.set_small_min(std::env::var_os("DISKDOME_SPIKE_SMALL_MIN").is_some());
    window.set_tabs(ModelRc::from(Rc::new(VecModel::from(tabs.to_vec()))));

    let weak = window.as_weak();
    window.on_minimize(move || {
        if let Some(w) = weak.upgrade() {
            w.window().set_minimized(true);
        }
    });
    let weak = window.as_weak();
    window.on_toggle_maximize(move || {
        if let Some(w) = weak.upgrade() {
            let maximized = w.window().is_maximized();
            w.window().set_maximized(!maximized);
            w.set_is_maximized(!maximized);
        }
    });
    window.on_close_window(|| {
        // Ends `run_event_loop`, like closing a native window.
        let _ = slint::quit_event_loop();
    });
    let weak = window.as_weak();
    window.on_regions_changed(move || {
        if let Some(w) = weak.upgrade() {
            titlebar::set_regions(regions(&w));
        }
    });

    window.show()?;
    title_bar::take_over(window.as_weak(), regions, |w, event| match event {
        Event::MaximizeHover(on) => w.set_max_hovered(on),
        Event::MaximizePressed(on) => w.set_max_pressed(on),
        Event::Maximized(on) => w.set_is_maximized(on),
    });
    slint::run_event_loop()
}

/// The bar's regions from the Slint layout, in logical pixels.
fn regions(w: &TitlebarSpike) -> Regions {
    let x = w.get_captions_x();
    let cw = w.get_caption_w();
    Regions {
        height: w.get_bar_height(),
        interactive: vec![
            (0.0, w.get_tabs_end()),
            (x, x + cw),
            (x + 2.0 * cw, x + 3.0 * cw),
        ],
        maximize: (x + cw, x + 2.0 * cw),
    }
}
