//! The window's own title bar (`diskdome_platform::titlebar`, decision of 2026-11-25, `docs/screens.md` § 2.1): takes
//! Windows' caption away once the native window exists and passes on what Windows does to the parts it keeps. Shared by
//! the main window (`main_window.rs`) and the title bar spike (`spike.rs`).

use std::time::Duration;

use diskdome_platform::titlebar::{self, Event, Regions};
use raw_window_handle::HasWindowHandle;
use slint::ComponentHandle;

/// Between two tries while the native window does not exist yet (it is created when the event loop starts).
const RETRY: Duration = Duration::from_millis(50);
/// How many times to try before keeping Windows' own caption.
const TRIES: u32 = 20;

/// Takes over the caption of `window` once it exists: `regions` says where the bar's own controls are (read again
/// through `titlebar::set_regions` whenever they move), `on_event` hears what Windows does to the parts it keeps.
pub fn take_over<C: ComponentHandle + 'static>(
    window: slint::Weak<C>,
    regions: fn(&C) -> Regions,
    on_event: fn(&C, Event),
) {
    try_now(window, regions, on_event, 0);
}

fn try_now<C: ComponentHandle + 'static>(
    weak: slint::Weak<C>,
    regions: fn(&C) -> Regions,
    on_event: fn(&C, Event),
    attempt: u32,
) {
    let wait = if attempt == 0 { Duration::ZERO } else { RETRY };
    slint::Timer::single_shot(wait, move || {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let handle = window.window().window_handle();
        let Ok(raw) = handle.window_handle().map(|handle| handle.as_raw()) else {
            if attempt < TRIES {
                try_now(weak, regions, on_event, attempt + 1);
            }
            return;
        };
        let events = weak.clone();
        let installed = titlebar::install(
            raw,
            Box::new(move |event| {
                let events = events.clone();
                // Windows calls back from inside its window procedure: apply on the next turn of the event loop.
                let applied = slint::invoke_from_event_loop(move || {
                    if let Some(window) = events.upgrade() {
                        on_event(&window, event);
                    }
                });
                if let Err(error) = applied {
                    eprintln!("title bar: event dropped, the event loop has ended: {error}");
                }
            }),
        );
        if installed {
            titlebar::set_regions(regions(&window));
        }
    });
}
