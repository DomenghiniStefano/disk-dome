//! `AnchoredPopup`'s click outside handed on to the window under it
//! (`crates/dome-ui/ui/components/menu/anchored-popup.slint`, `passes-outside-click`), which Slint cannot do: past a
//! popup that is not one of its own menus, a press reaches no item (`i-slint-core` 1.19.1, `window.rs`,
//! `process_mouse_input`). `popup_press!` wires an app's `PopupPress` global.

/// Writes `pub fn install_popup_press(window)` in the calling module: it wires a window's `PopupPress` global
/// (`crates/dome-ui/ui/components/menu/anchored-popup.slint`), sending the click it hands over to the window again.
#[macro_export]
macro_rules! popup_press {
    ($press:ident) => {
        /// Wires the window's `PopupPress` global: the click outside a popup reaches what is under it.
        pub fn install_popup_press<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle + 'static,
            $press<'a>: slint::Global<'a, T>,
        {
            let weak = window.as_weak();
            window.global::<$press>().on_pass_requested(
                move |button, press_x, press_y, release_x, release_y| {
                    let weak = weak.clone();
                    // Once the window's handling of this release has ended: an event sent from inside it is undone
                    // by it (`process_mouse_input` takes the pointer's state at its start and puts it back at its
                    // end).
                    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                        let Some(window) = weak.upgrade() else {
                            return;
                        };
                        let window = window.window();
                        window.dispatch_event(slint::platform::WindowEvent::PointerPressed {
                            position: slint::LogicalPosition::new(press_x, press_y),
                            button,
                        });
                        window.dispatch_event(slint::platform::WindowEvent::PointerReleased {
                            position: slint::LogicalPosition::new(release_x, release_y),
                            button,
                        });
                    });
                },
            );
        }
    };
}
