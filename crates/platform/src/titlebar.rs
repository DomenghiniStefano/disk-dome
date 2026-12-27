//! DiskDome's own title bar on Windows (card 4.T1; `docs/screens.md` § 2.1, § 12 test 1).
//!
//! The window keeps its native frame styles (caption, thick frame, system menu), so Windows still gives it Aero Snap,
//! Snap Layouts, the Alt+Space menu, the minimise / maximise animations and the resize borders; only the caption is
//! taken away (`WM_NCCALCSIZE`) and the interface draws its own bar in that space. `WM_NCHITTEST` then tells Windows
//! which parts of that bar are the caption (drag, double-click, right-click menu), which are the maximise button
//! (Snap Layouts on Windows 11) and which belong to the interface (tabs, minimise, close).
//!
//! On other systems [`install`] does nothing and returns `false`: the window keeps its native title bar.

use raw_window_handle::RawWindowHandle;

/// The title bar's regions, in logical pixels from the window's top-left corner.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Regions {
    /// Height of the bar.
    pub height: f32,
    /// Horizontal spans inside the bar that the interface handles (tabs, «+», minimise, close).
    pub interactive: Vec<(f32, f32)>,
    /// Horizontal span of the maximise button, handled by Windows so Snap Layouts appears on it.
    pub maximize: (f32, f32),
}

/// What happens to the parts Windows handles, for the interface to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    MaximizeHover(bool),
    MaximizePressed(bool),
    Maximized(bool),
    /// The window became the active one (`true`) or another window took over (`false`): an inactive window dims
    /// its caption, as Windows 11 does.
    Active(bool),
    /// The pointer is no longer the window's and its release will never come: the window lost the mouse capture with
    /// a button held (Alt+Tab in the middle of a drag) or another window took over. A drag in progress ends here.
    PointerLost,
}

/// Takes over the title bar of the window. Returns `false` where there is nothing to do (not Windows, not a
/// Win32 window).
pub fn install(handle: RawWindowHandle, on_event: Box<dyn Fn(Event)>) -> bool {
    imp::install(handle, on_event)
}

/// Sets the regions [`install`] hit-tests against. Call it whenever the layout of the bar changes.
pub fn set_regions(regions: Regions) {
    imp::set_regions(regions);
}

#[cfg(not(windows))]
mod imp {
    use super::{Event, RawWindowHandle, Regions};

    pub fn install(_: RawWindowHandle, _: Box<dyn Fn(Event)>) -> bool {
        false
    }

    pub fn set_regions(_: Regions) {}
}

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmDefWindowProc, DwmExtendFrameIntoClientArea};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, TME_HOVER, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
        VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetForegroundWindow, HTCAPTION, HTCLIENT, HTMAXBUTTON, HTTOP, HTTOPLEFT,
        HTTOPRIGHT, IsZoomed, MINMAXINFO, NCCALCSIZE_PARAMS, SIZE_MAXIMIZED, SM_CXPADDEDBORDER,
        SM_CYCAPTION, SM_CYSIZEFRAME, SW_MAXIMIZE, SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE,
        WM_CAPTURECHANGED, WM_GETMINMAXINFO, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
        WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSEHOVER, WM_NCMOUSELEAVE,
        WM_NCMOUSEMOVE, WM_SETCURSOR, WM_SIZE, WM_SYSCOMMAND,
    };

    use super::{Event, RawWindowHandle, Regions};

    const SUBCLASS_ID: usize = 0x4444_5442; // "DDTB"
    /// The system hover time (`HOVER_DEFAULT`).
    const HOVER_DEFAULT: u32 = 0xFFFF_FFFF;

    struct State {
        regions: Regions,
        on_event: Box<dyn Fn(Event)>,
        hovered: bool,
        pressed: bool,
    }

    thread_local! {
        // The window procedure runs on the thread that created the window, which is the one that installs.
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    fn emit(event: Event) {
        STATE.with_borrow(|s| {
            if let Some(s) = s {
                (s.on_event)(event);
            }
        });
    }

    fn set_hover(hovered: bool) {
        let changed = STATE.with_borrow_mut(|s| match s {
            Some(s) if s.hovered != hovered => {
                s.hovered = hovered;
                if !hovered {
                    s.pressed = false;
                }
                true
            }
            Some(_) | None => false,
        });
        if changed {
            emit(Event::MaximizeHover(hovered));
            if !hovered {
                emit(Event::MaximizePressed(false));
            }
        }
    }

    pub fn install(handle: RawWindowHandle, on_event: Box<dyn Fn(Event)>) -> bool {
        let RawWindowHandle::Win32(win32) = handle else {
            return false;
        };
        let hwnd = win32.hwnd.get() as HWND;
        STATE.set(Some(State {
            regions: Regions::default(),
            on_event,
            hovered: false,
            pressed: false,
        }));
        // SAFETY: `hwnd` is the live window Slint just handed us, used on its own thread.
        unsafe {
            if SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) == 0 {
                STATE.set(None);
                return false;
            }
            // One pixel of the DWM frame under the client area keeps the shadow and the top edge on Windows 10.
            let margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 1,
                cyBottomHeight: 0,
            };
            DwmExtendFrameIntoClientArea(hwnd, &margins);
            // Recompute the frame now, without the caption.
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            emit(Event::Maximized(IsZoomed(hwnd) != 0));
            // The window was activated before the subclass existed: say where it stands now.
            emit(Event::Active(GetForegroundWindow() == hwnd));
        }
        true
    }

    /// What a message says about the window's activation: `WM_ACTIVATE`'s low word is `WA_INACTIVE` when another
    /// window takes over, `WA_ACTIVE` or `WA_CLICKACTIVE` when this one becomes active (its high word, minimised, is
    /// left aside). Any other message says nothing.
    fn activation(msg: u32, wparam: WPARAM) -> Option<Event> {
        (msg == WM_ACTIVATE).then_some(Event::Active((wparam & 0xffff) as u32 != WA_INACTIVE))
    }

    /// Whether a message takes the pointer away from the window for good, so that a drag in progress never gets its
    /// release: the window lost the mouse capture while a button was `held` (Alt+Tab in the middle of a drag; the
    /// release goes to the window Windows switched to), or another window became the active one. A capture given up
    /// by a release (nothing held) leaves the pointer where it is.
    fn pointer_lost(msg: u32, wparam: WPARAM, held: bool) -> bool {
        match msg {
            WM_CAPTURECHANGED => held,
            WM_ACTIVATE => activation(msg, wparam) == Some(Event::Active(false)),
            _ => false,
        }
    }

    /// A mouse button is down now: the physical state, since the release of a lost capture never reaches this
    /// window's queue.
    fn button_held() -> bool {
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(|button| {
            // SAFETY: a plain query of the mouse state. The high bit (a negative value) says the button is down.
            unsafe { GetAsyncKeyState(i32::from(button)) } < 0
        })
    }

    pub fn set_regions(regions: Regions) {
        STATE.with_borrow_mut(|s| {
            if let Some(s) = s {
                s.regions = regions;
            }
        });
    }

    /// The height of the resize border at the window's DPI, in physical pixels.
    fn frame_thickness(hwnd: HWND) -> i32 {
        // SAFETY: plain queries on a live window.
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
        }
    }

    fn hit_test(hwnd: HWND, lparam: LPARAM) -> Option<u32> {
        let mut point = POINT {
            x: i32::from((lparam & 0xffff) as u16 as i16),
            y: i32::from(((lparam >> 16) & 0xffff) as u16 as i16),
        };
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: plain queries on a live window, into local values.
        let (dpi, zoomed) = unsafe {
            ScreenToClient(hwnd, &mut point);
            GetClientRect(hwnd, &mut client);
            (GetDpiForWindow(hwnd), IsZoomed(hwnd) != 0)
        };
        let scale = dpi as f32 / 96.0;
        let frame = frame_thickness(hwnd);
        if !zoomed && point.y < frame {
            return Some(if point.x < frame * 2 {
                HTTOPLEFT
            } else if point.x >= client.right - frame * 2 {
                HTTOPRIGHT
            } else {
                HTTOP
            });
        }
        STATE.with_borrow(|s| {
            let r = &s.as_ref()?.regions;
            let (x, y) = (point.x as f32 / scale, point.y as f32 / scale);
            if y >= r.height {
                return None;
            }
            if x >= r.maximize.0 && x < r.maximize.1 {
                return Some(HTMAXBUTTON);
            }
            if r.interactive.iter().any(|&(a, b)| x >= a && x < b) {
                return None;
            }
            Some(HTCAPTION)
        })
    }

    fn is_max(wparam: WPARAM) -> bool {
        wparam == HTMAXBUTTON as WPARAM
    }

    /// `DISKDOME_TITLEBAR_LOG=1` prints the title bar's mouse messages and hit-test answers, for diagnostics.
    fn logging() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("DISKDOME_TITLEBAR_LOG").is_some())
    }

    fn log(msg: u32, wparam: WPARAM, result: LRESULT) {
        thread_local! {
            static LAST: std::cell::Cell<(u32, WPARAM, LRESULT)> = const { std::cell::Cell::new((0, 0, 0)) };
        }
        let name = match msg {
            WM_NCHITTEST => "WM_NCHITTEST",
            WM_NCMOUSEMOVE => "WM_NCMOUSEMOVE",
            WM_NCMOUSEHOVER => "WM_NCMOUSEHOVER",
            WM_NCMOUSELEAVE => "WM_NCMOUSELEAVE",
            WM_MOUSELEAVE => "WM_MOUSELEAVE",
            WM_NCLBUTTONDOWN => "WM_NCLBUTTONDOWN",
            WM_NCLBUTTONUP => "WM_NCLBUTTONUP",
            WM_SYSCOMMAND => "WM_SYSCOMMAND",
            WM_SETCURSOR => "WM_SETCURSOR",
            _ => return,
        };
        // Repeats of the same message with the same values are printed once.
        if LAST.replace((msg, wparam, result)) != (msg, wparam, result) {
            eprintln!("titlebar: {name} wparam={wparam:#x} result={result}");
        }
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        // SAFETY: forwarded unchanged from Windows.
        let result = unsafe { handle(hwnd, msg, wparam, lparam, id, data) };
        if logging() {
            log(
                msg,
                if msg == WM_SETCURSOR {
                    lparam as usize
                } else {
                    wparam
                },
                result,
            );
        }
        result
    }

    unsafe fn handle(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        // SAFETY: called by Windows for our live window with the arguments of the message.
        unsafe {
            // Only heard, never answered: the message goes on to DWM and Windows as before.
            if let Some(event) = activation(msg, wparam) {
                emit(event);
            }
            if pointer_lost(msg, wparam, msg == WM_CAPTURECHANGED && button_held()) {
                emit(Event::PointerLost);
            }
            // DWM gets the first look at every message of a window with a custom frame (Microsoft, «Custom Window
            // Frame Using DWM»).
            let mut dwm: LRESULT = 0;
            if DwmDefWindowProc(hwnd, msg, wparam, lparam, &mut dwm) != 0 {
                return dwm;
            }
            match msg {
                WM_NCCALCSIZE if wparam != 0 => {
                    let params = lparam as *mut NCCALCSIZE_PARAMS;
                    let top = (*params).rgrc[0].top;
                    let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                    if result != 0 {
                        return result;
                    }
                    // Keep the side and bottom borders Windows computed; take the caption away. Maximised, the
                    // window overhangs the screen by the frame, so the client starts one frame lower.
                    (*params).rgrc[0].top = top
                        + if IsZoomed(hwnd) != 0 {
                            frame_thickness(hwnd)
                        } else {
                            0
                        };
                    0
                }
                WM_GETMINMAXINFO => {
                    let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                    // winit sizes the minimum as if the caption were there; it is not, so the client
                    // would be a caption taller than the minimum the interface asked for.
                    let info = lparam as *mut MINMAXINFO;
                    let caption = GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(hwnd));
                    if (*info).ptMinTrackSize.y > caption {
                        (*info).ptMinTrackSize.y -= caption;
                    }
                    result
                }
                WM_NCHITTEST => {
                    let native = DefSubclassProc(hwnd, msg, wparam, lparam);
                    if native != HTCLIENT as LRESULT {
                        return native;
                    }
                    hit_test(hwnd, lparam).map_or(native, |hit| hit as LRESULT)
                }
                WM_NCMOUSEMOVE => {
                    let entering = is_max(wparam)
                        && !STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.hovered));
                    if entering {
                        // Ask once, on entering, for the non-client hover that Windows 11 answers with Snap Layouts.
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_HOVER | TME_LEAVE | TME_NONCLIENT,
                            hwndTrack: hwnd,
                            dwHoverTime: HOVER_DEFAULT,
                        };
                        TrackMouseEvent(&mut track);
                    }
                    set_hover(is_max(wparam));
                    DefSubclassProc(hwnd, msg, wparam, lparam)
                }
                WM_NCMOUSELEAVE | WM_MOUSEMOVE => {
                    set_hover(false);
                    DefSubclassProc(hwnd, msg, wparam, lparam)
                }
                WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if is_max(wparam) => {
                    STATE.with_borrow_mut(|s| {
                        if let Some(s) = s {
                            s.pressed = true;
                        }
                    });
                    emit(Event::MaximizePressed(true));
                    0
                }
                WM_NCLBUTTONUP if is_max(wparam) => {
                    let was_pressed = STATE.with_borrow_mut(|s| {
                        s.as_mut()
                            .is_some_and(|s| std::mem::replace(&mut s.pressed, false))
                    });
                    emit(Event::MaximizePressed(false));
                    if was_pressed {
                        ShowWindow(
                            hwnd,
                            if IsZoomed(hwnd) != 0 {
                                SW_RESTORE
                            } else {
                                SW_MAXIMIZE
                            },
                        );
                    }
                    0
                }
                WM_SIZE => {
                    emit(Event::Maximized(wparam == SIZE_MAXIMIZED as WPARAM));
                    DefSubclassProc(hwnd, msg, wparam, lparam)
                }
                WM_NCDESTROY => {
                    RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
                    STATE.set(None);
                    DefSubclassProc(hwnd, msg, wparam, lparam)
                }
                _ => DefSubclassProc(hwnd, msg, wparam, lparam),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::Foundation::WPARAM;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            WA_ACTIVE, WA_CLICKACTIVE, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_LBUTTONUP,
            WM_NCACTIVATE, WM_SIZE,
        };

        use super::{Event, activation, pointer_lost};

        /// `WM_ACTIVATE`'s high word: the window is minimised.
        const MINIMIZED: WPARAM = 1 << 16;

        #[test]
        fn wm_activate_says_whether_the_window_is_active() {
            assert_eq!(
                activation(WM_ACTIVATE, WA_ACTIVE as WPARAM),
                Some(Event::Active(true))
            );
            assert_eq!(
                activation(WM_ACTIVATE, WA_CLICKACTIVE as WPARAM),
                Some(Event::Active(true)),
                "activated by a click"
            );
            assert_eq!(
                activation(WM_ACTIVATE, WA_INACTIVE as WPARAM),
                Some(Event::Active(false))
            );
            assert_eq!(
                activation(WM_ACTIVATE, WA_INACTIVE as WPARAM | MINIMIZED),
                Some(Event::Active(false)),
                "minimised: the low word still says inactive"
            );
            assert_eq!(
                activation(WM_ACTIVATE, WA_ACTIVE as WPARAM | MINIMIZED),
                Some(Event::Active(true)),
                "the high word is left aside"
            );
        }

        #[test]
        fn other_messages_say_nothing_about_activation() {
            assert_eq!(activation(WM_SIZE, WA_ACTIVE as WPARAM), None);
            assert_eq!(activation(WM_NCACTIVATE, 1), None);
        }

        #[test]
        fn a_capture_lost_with_a_button_held_loses_the_pointer() {
            assert!(
                pointer_lost(WM_CAPTURECHANGED, 0, true),
                "Alt+Tab in the middle of a drag"
            );
            assert!(
                !pointer_lost(WM_CAPTURECHANGED, 0, false),
                "a capture given up by a release keeps the pointer"
            );
        }

        #[test]
        fn another_window_taking_over_loses_the_pointer() {
            assert!(pointer_lost(WM_ACTIVATE, WA_INACTIVE as WPARAM, false));
            assert!(
                pointer_lost(WM_ACTIVATE, WA_INACTIVE as WPARAM | MINIMIZED, false),
                "minimised: the low word still says inactive"
            );
            assert!(
                !pointer_lost(WM_ACTIVATE, WA_ACTIVE as WPARAM, false),
                "becoming active keeps it"
            );
            assert!(!pointer_lost(WM_ACTIVATE, WA_CLICKACTIVE as WPARAM, true));
        }

        #[test]
        fn other_messages_keep_the_pointer() {
            assert!(!pointer_lost(WM_LBUTTONUP, 0, true));
            assert!(!pointer_lost(WM_NCACTIVATE, 0, true));
        }
    }
}
