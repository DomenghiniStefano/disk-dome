//! What Windows says about how the user wants things to look (`docs/screens.md` § 6.10): the apps' theme, «Animation
//! effects» (`Motion.reduced` when off) and the regional list separator exported CSV files use. Read with the user's own
//! rights, each time asked: the theme and the animations can change while DiskDome runs.

/// The theme Windows gives apps (Settings › Personalization › Colors › «Choose your app mode»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemTheme {
    Dark,
    Light,
}

/// The list separator when Windows does not say: Excel's default outside the countries writing a decimal comma.
const DEFAULT_SEPARATOR: char = ',';

/// The apps' theme; light when Windows does not say, as Windows itself starts.
#[cfg(windows)]
pub fn system_theme() -> SystemTheme {
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    match registry::dword(PERSONALIZE, "AppsUseLightTheme") {
        Some(0) => SystemTheme::Dark,
        Some(_) | None => SystemTheme::Light,
    }
}

/// The apps' theme: not read on this platform yet, dark (DiskDome's own default).
#[cfg(not(windows))]
pub fn system_theme() -> SystemTheme {
    SystemTheme::Dark
}

/// The regional list separator (Region › Additional settings › «List separator»): what Excel splits a CSV file on when
/// it is opened with a double click.
#[cfg(windows)]
pub fn list_separator() -> char {
    registry::text(r"Control Panel\International", "sList")
        .and_then(|text| text.chars().next())
        .unwrap_or(DEFAULT_SEPARATOR)
}

/// The regional list separator: not read on this platform yet.
#[cfg(not(windows))]
pub fn list_separator() -> char {
    DEFAULT_SEPARATOR
}

/// Whether Windows' «Animation effects» are on (Accessibility › Visual effects); on when Windows does not say.
#[cfg(windows)]
pub fn animations_on() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };

    let mut on: windows_sys::core::BOOL = 1;
    // SAFETY: this action writes one BOOL into the local `on`; nothing else is read or written.
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    ok == 0 || on != 0
}

/// Whether animations are on: not read on this platform yet.
#[cfg(not(windows))]
pub fn animations_on() -> bool {
    true
}

/// Values of the current user's registry, read only.
#[cfg(windows)]
mod registry {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };

    /// The longest text value read, in UTF-16 units with its NUL: a separator is at most 3 characters.
    const TEXT_UNITS: usize = 16;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A `REG_DWORD` under `HKEY_CURRENT_USER\key`.
    pub fn dword(key: &str, value: &str) -> Option<u32> {
        let (key, value) = (wide(key), wide(value));
        let mut data = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: NUL-terminated names that outlive the call; `data` is a local `u32` of the size passed in `size`.
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut data).cast(),
                &mut size,
            )
        };
        (result == ERROR_SUCCESS).then_some(data)
    }

    /// A short `REG_SZ` under `HKEY_CURRENT_USER\key`; `None` when missing or longer than `TEXT_UNITS`.
    pub fn text(key: &str, value: &str) -> Option<String> {
        let (key, value) = (wide(key), wide(value));
        let mut data = [0u16; TEXT_UNITS];
        let mut size = size_of_val(&data) as u32;
        // SAFETY: NUL-terminated names that outlive the call; `data` is a local buffer of the size passed in `size`,
        // which the call NUL-terminates.
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                data.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if result != ERROR_SUCCESS {
            return None;
        }
        let len = data
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(data.len());
        String::from_utf16(&data[..len]).ok()
    }
}

#[cfg(test)]
mod tests {
    /// Whatever this PC's choice, the separator is a mark (or a tab), never a letter, a digit or a space, which would
    /// break every CSV line.
    #[test]
    fn the_list_separator_is_a_mark() {
        let separator = super::list_separator();
        assert!(
            separator == '\t' || (!separator.is_alphanumeric() && !separator.is_whitespace()),
            "{separator:?}"
        );
    }
}
