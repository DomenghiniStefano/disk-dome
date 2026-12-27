//! DiskDome's own title bar on Windows (card 4.T1; `docs/screens.md` § 2.1, § 12 test 1).
//!
//! The window keeps its native frame styles (caption, thick frame, system menu), so Windows still gives it Aero Snap,
//! Snap Layouts, the minimise / maximise animations and the resize borders; only the caption is taken away
//! (`WM_NCCALCSIZE`) and the interface draws its own bar in that space. `WM_NCHITTEST` then tells Windows which parts
//! of that bar are the caption (drag, double-click, right-click menu), which are the maximise button (Snap Layouts on
//! Windows 11) and which belong to the interface (tabs, minimise, close). Alt+Space and a right click on the caption
//! open the interface's own window menu instead of Windows' (`docs/decisions.md`, 2026-11-25), which hands Move and
//! Size back to Windows ([`run_native`]), so moving and sizing with the arrows stay Windows' own.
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
    /// The window menu is wanted (Alt+Space, a right click on the caption), where [`MenuPlace`] says.
    WindowMenu(MenuPlace),
}

/// Where the window menu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPlace {
    /// At the pointer (a right click on the caption), in physical pixels from the client area's top-left corner.
    Pointer { x: i32, y: i32 },
    /// Under the app mark (Alt+Space), where Windows opens its own menu under the window's icon.
    Mark,
}

/// A command of the window menu that Windows runs itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCommand {
    Move,
    Size,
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

/// Hands `command` to Windows (`WM_SYSCOMMAND`), which then moves or sizes the window with the arrows, as from its
/// own menu. Does nothing where [`install`] did not take the title bar over.
pub fn run_native(command: NativeCommand) {
    imp::run_native(command);
}

#[cfg(not(windows))]
mod imp {
    use super::{Event, NativeCommand, RawWindowHandle, Regions};

    pub fn install(_: RawWindowHandle, _: Box<dyn Fn(Event)>) -> bool {
        false
    }

    pub fn set_regions(_: Regions) {}

    pub fn run_native(_: NativeCommand) {}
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
        HTTOPRIGHT, IsZoomed, MINMAXINFO, NCCALCSIZE_PARAMS, PostMessageW, SC_KEYMENU, SC_MOVE,
        SC_SIZE, SIZE_MAXIMIZED, SM_CXPADDEDBORDER, SM_CYCAPTION, SM_CYSIZEFRAME, SW_MAXIMIZE,
        SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_GETMINMAXINFO,
        WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
        WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSEHOVER, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
        WM_NCRBUTTONDOWN, WM_NCRBUTTONUP, WM_SETCURSOR, WM_SIZE, WM_SYSCOMMAND,
    };

    use super::{Event, MenuPlace, NativeCommand, RawWindowHandle, Regions};

    const SUBCLASS_ID: usize = 0x4444_5442; // "DDTB"
    /// The system hover time (`HOVER_DEFAULT`).
    const HOVER_DEFAULT: u32 = 0xFFFF_FFFF;
    /// The bits of `WM_SYSCOMMAND`'s `wParam` that name the command: Windows keeps the low four for itself.
    const SC_MASK: WPARAM = 0xFFF0;

    struct State {
        hwnd: HWND,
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
            hwnd,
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
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
            .into_iter()
            .any(|button| {
                // SAFETY: a plain query of the mouse state.
                let state = unsafe { GetAsyncKeyState(i32::from(button)) };
                // The high bit, a negative value, says the button is down.
                state < 0
            })
    }

    /// What a message asks of the window menu.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum MenuRequest {
        /// Alt+Space.
        Keys,
        /// A right button released on the caption, at this screen point.
        Pointer((i32, i32)),
    }

    /// Alt+Space arrives as `SC_KEYMENU` with the space in `lParam`; Alt alone (0) and Alt with a letter (that letter)
    /// are left to Windows. A right click on the caption arrives as `WM_NCRBUTTONUP` on `HTCAPTION`.
    fn menu_request(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<MenuRequest> {
        match msg {
            WM_SYSCOMMAND
                if wparam & SC_MASK == SC_KEYMENU as WPARAM && lparam == LPARAM::from(b' ') =>
            {
                Some(MenuRequest::Keys)
            }
            WM_NCRBUTTONUP if wparam == HTCAPTION as WPARAM => {
                Some(MenuRequest::Pointer(screen_point(lparam)))
            }
            _ => None,
        }
    }

    /// Where the menu a request asks for opens.
    fn menu_place(hwnd: HWND, request: MenuRequest) -> MenuPlace {
        match request {
            MenuRequest::Keys => MenuPlace::Mark,
            MenuRequest::Pointer(at) => {
                let point = client_point(hwnd, at);
                MenuPlace::Pointer {
                    x: point.x,
                    y: point.y,
                }
            }
        }
    }

    /// The screen point a mouse message carries in `lParam` (Windows' `GET_X_LPARAM`, `GET_Y_LPARAM`: signed, a
    /// monitor left of or above the main one has negative coordinates).
    fn screen_point(lparam: LPARAM) -> (i32, i32) {
        (
            i32::from((lparam & 0xffff) as u16 as i16),
            i32::from(((lparam >> 16) & 0xffff) as u16 as i16),
        )
    }

    /// A screen point in the window's client coordinates, in physical pixels.
    fn client_point(hwnd: HWND, (x, y): (i32, i32)) -> POINT {
        let mut point = POINT { x, y };
        // SAFETY: a plain query on a live window, into a local value.
        unsafe {
            ScreenToClient(hwnd, &mut point);
        }
        point
    }

    pub fn run_native(command: NativeCommand) {
        let Some(hwnd) = STATE.with_borrow(|s| s.as_ref().map(|s| s.hwnd)) else {
            return;
        };
        let code = match command {
            NativeCommand::Move => SC_MOVE,
            NativeCommand::Size => SC_SIZE,
        };
        // Posted, not sent: Windows' move and size loop runs until the user ends it, and the menu's handler that asks
        // for it must return to the event loop first.
        // SAFETY: a message posted to the live window the state belongs to, on its own thread.
        if unsafe { PostMessageW(hwnd, WM_SYSCOMMAND, code as WPARAM, 0) } == 0 {
            eprintln!("title bar: could not hand {command:?} to Windows");
        }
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
        let point = client_point(hwnd, screen_point(lparam));
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: plain queries on a live window, into local values.
        let (dpi, zoomed) = unsafe {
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
            // Answered: Windows would open its own menu, which does not take the interface's theme.
            if let Some(request) = menu_request(msg, wparam, lparam) {
                emit(Event::WindowMenu(menu_place(hwnd, request)));
                return 0;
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
                // Windows' own answer to a right press on the caption waits for the release itself and opens its
                // menu (`SC_MOUSEMENU`): kept from it, the release arrives as `WM_NCRBUTTONUP` (`menu_request`).
                WM_NCRBUTTONDOWN if wparam == HTCAPTION as WPARAM => 0,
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
        use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HTCAPTION, HTCLIENT, SC_CLOSE, SC_KEYMENU, WA_ACTIVE, WA_CLICKACTIVE, WA_INACTIVE,
            WM_ACTIVATE, WM_CAPTURECHANGED, WM_LBUTTONUP, WM_NCACTIVATE, WM_NCRBUTTONUP, WM_SIZE,
            WM_SYSCOMMAND,
        };

        use super::{Event, MenuRequest, activation, menu_request, pointer_lost};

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

        /// `SC_KEYMENU` as Windows sends it, with one of the low bits it keeps for itself set.
        const KEYMENU: WPARAM = SC_KEYMENU as WPARAM | 0x2;

        #[test]
        fn alt_space_asks_for_the_window_menu() {
            assert_eq!(
                menu_request(WM_SYSCOMMAND, SC_KEYMENU as WPARAM, LPARAM::from(b' ')),
                Some(MenuRequest::Keys)
            );
            assert_eq!(
                menu_request(WM_SYSCOMMAND, KEYMENU, LPARAM::from(b' ')),
                Some(MenuRequest::Keys),
                "the low four bits are Windows' own"
            );
        }

        #[test]
        fn alt_alone_or_with_a_letter_is_left_to_windows() {
            assert_eq!(menu_request(WM_SYSCOMMAND, KEYMENU, 0), None, "Alt alone");
            assert_eq!(
                menu_request(WM_SYSCOMMAND, KEYMENU, LPARAM::from(b'f')),
                None,
                "Alt+F"
            );
            assert_eq!(
                menu_request(WM_SYSCOMMAND, SC_CLOSE as WPARAM, LPARAM::from(b' ')),
                None,
                "another command"
            );
        }

        #[test]
        fn a_right_click_on_the_caption_asks_for_the_window_menu_at_its_point() {
            // x = -20 (a monitor left of the main one), y = 300.
            let lparam: LPARAM = (300 << 16) | 0xffec;
            assert_eq!(
                menu_request(WM_NCRBUTTONUP, HTCAPTION as WPARAM, lparam),
                Some(MenuRequest::Pointer((-20, 300)))
            );
            assert_eq!(
                menu_request(WM_NCRBUTTONUP, HTCLIENT as WPARAM, lparam),
                None,
                "not on the caption"
            );
        }
    }
}
