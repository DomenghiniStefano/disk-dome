//! The shell commands (`docs/screens.md` § 6.3 group 1, § 6.19 Help and Report a problem): open an item with its
//! program, show items in File Explorer, Windows' Properties, a terminal in a folder, a web page, and Windows' version.
//! Each runs with the user's own rights through the shell's `open` verb, never `runas` (rule 4).

use std::path::{Path, PathBuf};

/// Why a shell command or the clipboard did not do what it was asked (§ 6.14): a code the interface words, never a
/// sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellCause {
    /// The item is gone: moved or deleted since the scan.
    NotFound,
    /// No program opens this type of file.
    NoProgram,
    AccessDenied,
    /// Another program holds the clipboard.
    ClipboardBusy,
    /// The user said no: a UAC prompt declined, or Windows' own dialog cancelled. A choice, not a failure.
    Cancelled,
    Other,
}

/// A shell command's or the clipboard's failure: its cause, and Windows' own error for the details and the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellError {
    pub cause: ShellCause,
    /// Windows' error code (a Win32 error or an `HRESULT`); 0 when Windows gave none.
    pub os_code: u32,
}

impl ShellError {
    /// Windows' own message for the error, for the details and the log only, never inside a sentence of the interface;
    /// empty without a code.
    pub fn message(&self) -> String {
        if self.os_code == 0 {
            return String::new();
        }
        // An `HRESULT` keeps its bits: Windows' message table knows both kinds.
        let code = self.os_code as i32;
        let text = std::io::Error::from_raw_os_error(code).to_string();
        // std adds « (os error N)» after Windows' words: the details show Windows' words alone.
        match text.strip_suffix(&format!(" (os error {code})")) {
            Some(words) => words.to_owned(),
            None => text,
        }
    }
}

/// What a shell command returns where there is no shell: nothing to tell but that it did not run.
#[cfg(not(windows))]
pub(crate) const UNSUPPORTED: ShellError = ShellError {
    cause: ShellCause::Other,
    os_code: 0,
};

/// Windows' error `code` as a shell command's failure.
#[cfg(windows)]
pub(crate) fn shell_error(code: u32) -> ShellError {
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_DIRECTORY, ERROR_FILE_NOT_FOUND,
        ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND,
    };

    let cause = match code {
        // A terminal's folder that is gone answers «not a directory».
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_DIRECTORY => ShellCause::NotFound,
        ERROR_NO_ASSOCIATION => ShellCause::NoProgram,
        ERROR_ACCESS_DENIED => ShellCause::AccessDenied,
        // An installer's UAC prompt declined, or Windows' own «Open with» closed.
        ERROR_CANCELLED => ShellCause::Cancelled,
        _ => ShellCause::Other,
    };
    ShellError {
        cause,
        os_code: code,
    }
}

/// Windows' version, for «Report a problem» and About (§ 6.19): numbers only, the interface words them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowsVersion {
    /// 10 for Windows 10 and 11 alike: Windows 11 kept the number ([`WindowsVersion::product`] tells them apart).
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    /// The update revision (UBR): the `2605` of `26100.2605`.
    pub revision: u32,
    /// The feature update's name, `24H2`; empty when Windows does not say.
    pub release: String,
    pub arch: Arch,
}

/// The processor architecture of Windows itself, not of DiskDome's binary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
    X86,
    #[default]
    Unknown,
}

/// Windows 11 still reports itself as 10.0: its builds start here.
const FIRST_WINDOWS_11_BUILD: u32 = 22_000;

impl WindowsVersion {
    /// The number in the product's name: 11 from build 22000 on, else the major version.
    pub fn product(&self) -> u32 {
        if self.major == 10 && self.build >= FIRST_WINDOWS_11_BUILD {
            11
        } else {
            self.major
        }
    }
}

/// Windows Terminal's command, found on `PATH` when it is installed (an app execution alias).
#[cfg(any(windows, test))]
const TERMINAL: &str = "wt.exe";
/// Windows Terminal's arguments: a new window in the folder it was started in.
#[cfg(windows)]
const TERMINAL_HERE: &str = "-d .";
/// The terminal every Windows has, when Windows Terminal is missing; it starts in the folder it was started in.
#[cfg(windows)]
const POWERSHELL: &str = "powershell.exe";

/// The schemes [`open_url`] passes to the browser: anything else could start a program.
#[cfg(any(windows, test))]
const WEB_SCHEMES: [&str; 2] = ["https://", "http://"];

/// A web address the browser can take whole: a web scheme, no space or quote (percent-encode them).
#[cfg(any(windows, test))]
fn is_web_url(url: &str) -> bool {
    WEB_SCHEMES.iter().any(|scheme| url.starts_with(scheme))
        && !url.chars().any(|c| c.is_whitespace() || c == '"')
}

/// The items grouped by their folder, in the order first seen: one File Explorer window per folder, every item of
/// that folder selected in it. A drive root has no folder: it opens itself, nothing selected.
#[cfg(any(windows, test))]
fn by_parent(paths: &[PathBuf]) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for path in paths {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        let folder = parent.unwrap_or(path);
        let index = match groups.iter().position(|(f, _)| f == folder) {
            Some(index) => index,
            None => {
                groups.push((folder.to_path_buf(), Vec::new()));
                groups.len() - 1
            }
        };
        if parent.is_some() {
            groups[index].1.push(path.clone());
        }
    }
    groups
}

/// The first folder of the `PATH` list `path_list` that holds `program`. Looked at without following links: Windows
/// Terminal's `wt.exe` is an app execution alias, which cannot be opened as a file.
#[cfg(any(windows, test))]
fn find_on_path(program: &str, path_list: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path_list)
        .map(|folder| folder.join(program))
        .find(|candidate| candidate.symlink_metadata().is_ok())
}

/// Opens `path` with its program, as a double click in File Explorer does (a folder opens in File Explorer). Paths over
/// 260 characters are refused as Windows refuses a name too long: the shell cannot open them (§ 6.14).
#[cfg(windows)]
pub fn open(path: &Path) -> Result<(), ShellError> {
    use windows_sys::Win32::Foundation::ERROR_FILENAME_EXCED_RANGE;

    use crate::file_ops::win::plain_units;

    let plain = plain_units(path);
    if plain.len() >= win::MAX_PATH_UNITS {
        return Err(shell_error(ERROR_FILENAME_EXCED_RANGE));
    }
    win::execute(&plain, "", None).map_err(shell_error)
}

/// Opens an item: there is no shell on this platform yet.
#[cfg(not(windows))]
pub fn open(_path: &Path) -> Result<(), ShellError> {
    Err(UNSUPPORTED)
}

/// Shows the items in File Explorer, selected: one window per folder. Every folder is tried; the first failure is
/// returned.
#[cfg(windows)]
pub fn show_in_explorer(paths: &[PathBuf]) -> Result<(), ShellError> {
    let _com = crate::com::Com::join();
    by_parent(paths)
        .iter()
        .map(|(folder, items)| win::select_in_folder(folder, items))
        .fold(Ok(()), Result::and)
}

/// Shows items in File Explorer: there is none on this platform.
#[cfg(not(windows))]
pub fn show_in_explorer(_paths: &[PathBuf]) -> Result<(), ShellError> {
    Err(UNSUPPORTED)
}

/// Opens Windows' Properties of `path` (Alt+Enter). The window is the shell's: it stays open on its own.
#[cfg(windows)]
pub fn properties(path: &Path) -> Result<(), ShellError> {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};

    use crate::file_ops::win::{last_error, plain_units};
    use crate::wide::nul_terminated;

    let _com = crate::com::Com::join();
    let wide = nul_terminated(&plain_units(path));
    // SAFETY: `wide` is NUL-terminated and outlives the call; no owner window and no page name are passed.
    if unsafe { SHObjectProperties(null_mut(), SHOP_FILEPATH as u32, wide.as_ptr(), null()) } != 0 {
        return Ok(());
    }
    // Read before anything else can overwrite it.
    let code = last_error();
    // The shell does not always say why: an item that is gone is told by looking.
    Err(if path.symlink_metadata().is_err() {
        shell_error(ERROR_FILE_NOT_FOUND)
    } else {
        shell_error(code)
    })
}

/// Opens Windows' Properties: there are none on this platform.
#[cfg(not(windows))]
pub fn properties(_path: &Path) -> Result<(), ShellError> {
    Err(UNSUPPORTED)
}

/// Opens a terminal in `folder`: Windows Terminal when it is installed, else PowerShell.
#[cfg(windows)]
pub fn open_terminal(folder: &Path) -> Result<(), ShellError> {
    use std::os::windows::ffi::OsStrExt;

    let path_list = std::env::var_os("PATH").unwrap_or_default();
    let (program, parameters): (Vec<u16>, &str) = match find_on_path(TERMINAL, &path_list) {
        Some(terminal) => (terminal.as_os_str().encode_wide().collect(), TERMINAL_HERE),
        None => (POWERSHELL.encode_utf16().collect(), ""),
    };
    win::execute(&program, parameters, Some(folder)).map_err(shell_error)
}

/// Opens a terminal: not on this platform yet.
#[cfg(not(windows))]
pub fn open_terminal(_folder: &Path) -> Result<(), ShellError> {
    Err(UNSUPPORTED)
}

/// Opens a web page in the user's browser. Only `https://` and `http://` addresses, percent-encoded: anything else is
/// refused (`false`), so no text can start a program.
#[cfg(windows)]
pub fn open_url(url: &str) -> bool {
    is_web_url(url) && win::execute(&url.encode_utf16().collect::<Vec<_>>(), "", None).is_ok()
}

/// Opens a web page: not on this platform yet.
#[cfg(not(windows))]
pub fn open_url(_url: &str) -> bool {
    false
}

/// Windows' version and architecture, as Windows records them for its own «About Windows».
#[cfg(windows)]
pub fn windows_version() -> WindowsVersion {
    WindowsVersion {
        major: win::version_number("CurrentMajorVersionNumber").unwrap_or(0),
        minor: win::version_number("CurrentMinorVersionNumber").unwrap_or(0),
        build: win::version_text("CurrentBuildNumber")
            .and_then(|build| build.parse().ok())
            .unwrap_or(0),
        revision: win::version_number("UBR").unwrap_or(0),
        release: win::version_text("DisplayVersion")
            .or_else(|| win::version_text("ReleaseId"))
            .unwrap_or_default(),
        arch: win::native_arch(),
    }
}

/// Windows' version: none on this platform.
#[cfg(not(windows))]
pub fn windows_version() -> WindowsVersion {
    WindowsVersion::default()
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, MAX_PATH};
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows_sys::Win32::System::SystemInformation::{
        GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64,
        PROCESSOR_ARCHITECTURE_INTEL, SYSTEM_INFO,
    };
    use windows_sys::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows_sys::Win32::UI::Shell::{
        ILCreateFromPathW, ILFree, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHOpenFolderAndSelectItems,
        ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    use super::{Arch, ShellCause, ShellError, shell_error};
    use crate::file_ops::win::{last_error, plain_units};
    use crate::wide::{from_wide_nul, nul_terminated, wide};

    /// The longest path the shell opens, its NUL included.
    pub(super) const MAX_PATH_UNITS: usize = MAX_PATH as usize;

    /// Where Windows records its version.
    const VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

    /// Runs `file` (UTF-16, no NUL) with the shell's `open` verb and the user's own rights, in `directory` when given.
    /// A program that asks for administrator rights shows its own UAC prompt: DiskDome never asks (rule 4). Windows'
    /// error code when the shell refuses.
    pub(crate) fn execute(
        file: &[u16],
        parameters: &str,
        directory: Option<&Path>,
    ) -> Result<(), u32> {
        let _com = crate::com::Com::join();
        let (verb, file, parameters) = (wide("open"), nul_terminated(file), wide(parameters));
        let directory = directory.map(|folder| nul_terminated(&plain_units(folder)));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // The call returns once the program is started: the calling thread may end right after.
            fMask: SEE_MASK_NOASYNC,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: parameters.as_ptr(),
            lpDirectory: directory.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        // SAFETY: `info` has its size set; every string is NUL-terminated and outlives the call.
        if unsafe { ShellExecuteExW(&mut info) } != 0 {
            Ok(())
        } else {
            Err(last_error())
        }
    }

    /// An item's shell identifier, freed when dropped.
    struct Pidl(*mut ITEMIDLIST);

    impl Pidl {
        fn of(path: &Path) -> Option<Self> {
            let wide = nul_terminated(&plain_units(path));
            // SAFETY: `wide` is NUL-terminated and outlives the call; the result is freed by `Drop`.
            let pidl = unsafe { ILCreateFromPathW(wide.as_ptr()) };
            (!pidl.is_null()).then_some(Self(pidl))
        }
    }

    impl Drop for Pidl {
        fn drop(&mut self) {
            // SAFETY: allocated by ILCreateFromPathW, freed once.
            unsafe { ILFree(self.0) };
        }
    }

    /// Opens `folder` in File Explorer with `items` selected; an item that is gone is left out and said as not found.
    pub(super) fn select_in_folder(folder: &Path, items: &[PathBuf]) -> Result<(), ShellError> {
        let not_found = || shell_error(ERROR_FILE_NOT_FOUND);
        let folder = Pidl::of(folder).ok_or_else(not_found)?;
        let found: Vec<Pidl> = items.iter().filter_map(|item| Pidl::of(item)).collect();
        let raw: Vec<*const ITEMIDLIST> = found.iter().map(|pidl| pidl.0.cast_const()).collect();
        let count = u32::try_from(raw.len()).unwrap_or(u32::MAX);
        // SAFETY: full identifiers of the folder and of items inside it, alive until the end of this function; `count`
        // is the array's length. COM is joined by the caller.
        let result = unsafe { SHOpenFolderAndSelectItems(folder.0, count, raw.as_ptr(), 0) };
        if result < 0 {
            // The `HRESULT`'s bits, as Windows' message table reads them.
            return Err(ShellError {
                cause: ShellCause::Other,
                os_code: result as u32,
            });
        }
        if found.len() == items.len() {
            Ok(())
        } else {
            Err(not_found())
        }
    }

    /// A number Windows records for its version.
    pub(super) fn version_number(name: &str) -> Option<u32> {
        let (key, name) = (wide(VERSION_KEY), wide(name));
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: NUL-terminated strings; `value` and `size` are local and `size` is `value`'s size.
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&raw mut value).cast(),
                &mut size,
            )
        };
        (result == ERROR_SUCCESS).then_some(value)
    }

    /// A text Windows records for its version.
    pub(super) fn version_text(name: &str) -> Option<String> {
        let (key, name) = (wide(VERSION_KEY), wide(name));
        let read = |buffer: *mut u16, size: &mut u32| {
            // SAFETY: NUL-terminated strings; `buffer` is null (asking the size) or holds `size` bytes.
            unsafe {
                RegGetValueW(
                    HKEY_LOCAL_MACHINE,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    buffer.cast(),
                    size,
                )
            }
        };
        let mut size = 0u32;
        if read(null_mut(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        let mut text = vec![0u16; (size as usize).div_ceil(size_of::<u16>())];
        if read(text.as_mut_ptr(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        Some(from_wide_nul(&text))
    }

    /// The processor architecture Windows runs on, also from an x86 build under emulation.
    pub(super) fn native_arch() -> Arch {
        let mut info = SYSTEM_INFO::default();
        // SAFETY: `info` is a SYSTEM_INFO to fill.
        unsafe { GetNativeSystemInfo(&mut info) };
        // SAFETY: GetNativeSystemInfo fills the architecture's side of the union.
        match unsafe { info.Anonymous.Anonymous.wProcessorArchitecture } {
            PROCESSOR_ARCHITECTURE_AMD64 => Arch::X64,
            PROCESSOR_ARCHITECTURE_ARM64 => Arch::Arm64,
            PROCESSOR_ARCHITECTURE_INTEL => Arch::X86,
            _ => Arch::Unknown,
        }
    }
}

#[cfg(windows)]
pub(crate) use win::execute;

#[cfg(test)]
mod tests {
    use std::path::{MAIN_SEPARATOR_STR, PathBuf};

    use super::{ShellCause, ShellError, WindowsVersion, by_parent, find_on_path, is_web_url};

    /// § 6.14: Windows' codes become the causes the interface words; any other is «other», its code kept for the details.
    #[cfg(windows)]
    #[test]
    fn windows_errors_become_causes() {
        use windows_sys::Win32::Foundation::{
            ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION,
        };

        use super::shell_error;

        assert_eq!(
            shell_error(ERROR_FILE_NOT_FOUND).cause,
            ShellCause::NotFound
        );
        assert_eq!(
            shell_error(ERROR_NO_ASSOCIATION).cause,
            ShellCause::NoProgram
        );
        assert_eq!(
            shell_error(ERROR_ACCESS_DENIED).cause,
            ShellCause::AccessDenied
        );
        assert_eq!(
            shell_error(1_234),
            ShellError {
                cause: ShellCause::Other,
                os_code: 1_234
            }
        );
    }

    /// A UAC prompt declined or Windows' own dialog cancelled is the user's choice: its own cause, never «other».
    #[cfg(windows)]
    #[test]
    fn a_cancel_is_its_own_cause() {
        use windows_sys::Win32::Foundation::ERROR_CANCELLED;

        assert_eq!(
            super::shell_error(ERROR_CANCELLED).cause,
            ShellCause::Cancelled
        );
    }

    /// Windows' message comes without std's « (os error N)»: the details show Windows' words alone.
    #[test]
    fn the_message_has_no_os_error_suffix() {
        let error = ShellError {
            cause: ShellCause::Other,
            os_code: 5,
        };
        assert!(!error.message().contains("os error"), "{}", error.message());
        assert!(!error.message().is_empty());
    }

    /// Without a code there is no message: the details never say «The operation completed successfully».
    #[test]
    fn no_code_has_no_message() {
        let error = ShellError {
            cause: ShellCause::ClipboardBusy,
            os_code: 0,
        };
        assert_eq!(error.message(), "");
    }

    /// § 6.3 Show in Explorer: one window per folder, every item of that folder selected in it, folders in the order
    /// of the selection.
    #[test]
    fn items_are_grouped_by_their_folder() {
        let (a, b) = (PathBuf::from("a"), PathBuf::from("b"));
        let paths = [a.join("1"), b.join("2"), a.join("3")];
        assert_eq!(
            by_parent(&paths),
            vec![
                (a.clone(), vec![a.join("1"), a.join("3")]),
                (b.clone(), vec![b.join("2")]),
            ]
        );
    }

    /// A drive root has no folder above it: it opens itself once, nothing selected.
    #[test]
    fn a_root_opens_itself() {
        let root = PathBuf::from(MAIN_SEPARATOR_STR);
        let item = root.join("x");
        assert_eq!(
            by_parent(&[root.clone(), item.clone(), root.clone()]),
            vec![(root, vec![item])]
        );
    }

    /// Windows Terminal is found on `PATH` without following its alias; a `PATH` without it finds nothing.
    #[test]
    fn the_terminal_is_found_on_the_path() {
        let base = std::env::temp_dir().join(format!("diskdome-shell-path-{}", std::process::id()));
        let (empty, with) = (base.join("empty"), base.join("with"));
        std::fs::create_dir_all(&empty).expect("make the empty folder");
        std::fs::create_dir_all(&with).expect("make the folder");
        std::fs::write(with.join(super::TERMINAL), b"").expect("make the program");
        let list = std::env::join_paths([&empty, &with]).expect("a PATH list");
        let found = find_on_path(super::TERMINAL, &list);
        let missing = find_on_path(
            super::TERMINAL,
            &std::env::join_paths([&empty]).expect("a PATH list"),
        );
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(found, Some(with.join(super::TERMINAL)));
        assert_eq!(missing, None);
    }

    /// Help and Report a problem open web pages only: no file, no program, no address the shell would split.
    #[test]
    fn only_web_addresses_open() {
        assert!(is_web_url(
            "https://github.com/x/y/issues/new?body=Windows%2011"
        ));
        assert!(is_web_url("http://example.com"));
        assert!(!is_web_url(r"C:\Windows\System32\cmd.exe"));
        assert!(!is_web_url("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_web_url("https://example.com/a b"));
        assert!(!is_web_url("https://example.com/\"--flag"), "a quote alone");
    }

    /// Windows 11 reports 10.0: its builds from 22000 on are named 11.
    #[test]
    fn windows_11_is_told_by_its_build() {
        let version = |build| WindowsVersion {
            major: 10,
            build,
            ..WindowsVersion::default()
        };
        assert_eq!(version(19_045).product(), 10);
        assert_eq!(version(22_000).product(), 11);
        assert_eq!(version(26_100).product(), 11);
    }
}
