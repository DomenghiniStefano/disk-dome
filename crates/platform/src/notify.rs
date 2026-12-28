//! Windows' own notification (`docs/screens.md` § 6.17: a scan that ends while DiskDome is not in front says so):
//! a balloon of the notification area, which Windows 10 and 11 show as a toast. The icon it needs is added for the
//! notification and removed `KEPT` later or when the window closes ([`clear`]); nothing stays in the notification
//! area. The words come from the interface.

use crate::elevated::Owner;

/// How long the notification area keeps DiskDome's icon after a notification: past the toast's time on screen
/// (5 s by default, up to Windows' accessibility setting), so removing the icon never cuts it short.
#[cfg(windows)]
const KEPT: std::time::Duration = std::time::Duration::from_secs(30);

/// DiskDome's one icon in the notification area, numbered for its window.
#[cfg(windows)]
const ICON_ID: u32 = 1;

/// Raised by every notification and by [`clear`]: the removal waiting for an older one leaves the icon to the newer.
#[cfg(windows)]
static SHOWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The window whose icon is in the notification area, 0 when none is: [`clear`] removes it by its window and number.
#[cfg(windows)]
static ICON_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Shows `title` and `text` as a Windows notification from `owner`'s window, with its icon; nothing without a window
/// (the tests, another platform). Returns at once: Windows shows it on its own, and respects «Do not disturb».
#[cfg(windows)]
pub fn notify(owner: Option<Owner>, title: &str, text: &str) {
    use std::sync::atomic::Ordering;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_MODIFY,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };

    let Some(owner) = owner else {
        return;
    };
    let hwnd = owner.0 as HWND;
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        uFlags: NIF_ICON | NIF_TIP | NIF_INFO,
        hIcon: window_icon(hwnd),
        dwInfoFlags: NIIF_INFO | NIIF_RESPECT_QUIET_TIME,
        ..Default::default()
    };
    copy_text(&mut data.szTip, title);
    copy_text(&mut data.szInfoTitle, title);
    copy_text(&mut data.szInfo, text);
    // SAFETY: `data` is a filled NOTIFYICONDATAW of the size it says; the call copies it.
    let shown = unsafe {
        Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0
    };
    if !shown {
        eprintln!("notify: Windows did not take the notification");
        return;
    }
    ICON_WINDOW.store(owner.0, Ordering::SeqCst);
    let ticket = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(KEPT);
        if SHOWN.load(Ordering::SeqCst) == ticket {
            clear();
        }
    });
}

/// No notification on this platform yet.
#[cfg(not(windows))]
pub fn notify(_owner: Option<Owner>, _title: &str, _text: &str) {}

/// Removes DiskDome's icon from the notification area now, if a notification left it there: `KEPT` after it, and when
/// the window closes (an icon whose window is gone would stay until the pointer passes over it).
#[cfg(windows)]
pub fn clear() {
    use std::sync::atomic::Ordering;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Shell::{NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};

    SHOWN.fetch_add(1, Ordering::SeqCst);
    let window = ICON_WINDOW.swap(0, Ordering::SeqCst);
    if window == 0 {
        return;
    }
    let gone = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window as HWND,
        uID: ICON_ID,
        ..Default::default()
    };
    // SAFETY: names the icon `notify` added by its window and number; one already gone makes it fail, harmlessly.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &gone) };
}

/// No notification area on this platform yet.
#[cfg(not(windows))]
pub fn clear() {}

/// The window's own small icon, or Windows' application icon when it has none.
#[cfg(windows)]
fn window_icon(
    hwnd: windows_sys::Win32::Foundation::HWND,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    use std::ptr::null_mut;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HICON, ICON_SMALL2, IDI_APPLICATION, LoadIconW, SendMessageW, WM_GETICON,
    };

    // SAFETY: WM_GETICON only reads the window's icon handle; the window is the app's own.
    let own = unsafe { SendMessageW(hwnd, WM_GETICON, ICON_SMALL2 as usize, 0) } as HICON;
    if own.is_null() {
        // SAFETY: a system icon by its id, no module.
        unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    } else {
        own
    }
}

/// Copies `text` into a fixed field of the notification, cut to leave room for its closing NUL.
#[cfg(windows)]
fn copy_text(field: &mut [u16], text: &str) {
    let room = field.len().saturating_sub(1);
    for (slot, unit) in field.iter_mut().zip(text.encode_utf16().take(room)) {
        *slot = unit;
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::copy_text;

    #[test]
    fn a_text_too_long_is_cut_before_the_closing_nul() {
        let mut field = [0u16; 4];
        copy_text(&mut field, "abcdef");
        assert_eq!(field, [97, 98, 99, 0]);
    }
}
