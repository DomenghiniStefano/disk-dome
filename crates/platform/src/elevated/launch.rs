//! Starting the elevated scanner (`docs/architecture.md` › Administrator rights): `diskdome-scanner` next to the
//! executable the protected-folder check resolved, through `ShellExecuteExW` with the `runas` verb (the UAC prompt),
//! and the random bits of the hand-over's name.

#[cfg(windows)]
pub use imp::{Scanner, random_name_bits};

#[cfg(not(windows))]
pub use stub::{Scanner, random_name_bits};

#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Path, PathBuf, Prefix};
    use std::ptr::{null, null_mut};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE, HWND, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    use crate::elevated::ElevatedError;
    use crate::elevated::protected::executable;

    const SCANNER_EXE: &str = "diskdome-scanner.exe";
    const NAME_BITS: usize = 16;
    /// The exit code of a scanner ended by [`Scanner::terminate`]: none of its own.
    const TERMINATED: u32 = 1;

    /// The running scanner's process, closed on drop.
    pub struct Scanner {
        process: HANDLE,
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// The scanner beside the executable the protected-folder check approved: the same resolved value, never a fresh
    /// `current_exe()` a retargeted junction could redirect.
    fn scanner_exe() -> Option<PathBuf> {
        executable().map(scanner_beside)
    }

    /// `diskdome-scanner.exe` in `exe`'s folder, in the plain drive form: `ShellExecuteExW` does not reliably accept
    /// the `\\?\C:\` form `canonicalize` gives. Any other form is kept as it is: a `\\?\UNC\` path is never below
    /// Program Files, so the app never offers mode 1 from there (the CLI may still try, and Windows may refuse it).
    fn scanner_beside(exe: &Path) -> PathBuf {
        let beside = exe.with_file_name(SCANNER_EXE);
        plain_drive_form(&beside).unwrap_or(beside)
    }

    /// `path` without its `\\?\` prefix, when that prefix is a drive's (`\\?\C:\…` → `C:\…`).
    fn plain_drive_form(path: &Path) -> Option<PathBuf> {
        let mut parts = path.components();
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return None;
        };
        let Prefix::VerbatimDisk(letter) = prefix.kind() else {
            return None;
        };
        // `parts` now starts at the root: `\Program Files\…`.
        let mut plain = OsString::from(format!("{}:", char::from(letter)));
        plain.push(parts.as_path());
        Some(PathBuf::from(plain))
    }

    impl Scanner {
        /// Starts the scanner elevated with `parameters`: Windows shows the UAC prompt, in front of the window `owner`
        /// (an `HWND`) when there is one.
        pub fn start(parameters: &str, owner: Option<isize>) -> Result<Self, ElevatedError> {
            let exe = scanner_exe().ok_or(ElevatedError::ScannerMissing)?;
            if !exe.is_file() {
                return Err(ElevatedError::ScannerMissing);
            }
            let file = wide(exe.as_os_str());
            let parameters = wide(parameters.as_ref());
            let verb = wide("runas".as_ref());
            // ShellExecuteExW may hand the verb to a shell extension, which needs COM on this thread (MSDN).
            let _com = Com::init();
            let mut info = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
                // Owned by the app's window, the prompt comes up in front of it, not behind it in the taskbar.
                hwnd: owner.map_or(null_mut(), |hwnd| hwnd as HWND),
                lpVerb: verb.as_ptr(),
                lpFile: file.as_ptr(),
                lpParameters: parameters.as_ptr(),
                nShow: SW_HIDE,
                ..SHELLEXECUTEINFOW::default()
            };
            // SAFETY: `info` is a SHELLEXECUTEINFOW of the size given, its strings NUL-terminated and alive until
            // the call returns (NOASYNC: it returns once the process is started or refused).
            if unsafe { ShellExecuteExW(&mut info) } == 0 {
                // SAFETY: read right after the call that set it.
                let error = unsafe { GetLastError() };
                return Err(if error == ERROR_CANCELLED {
                    ElevatedError::Declined
                } else {
                    ElevatedError::LaunchFailed
                });
            }
            if info.hProcess.is_null() {
                return Err(ElevatedError::LaunchFailed);
            }
            Ok(Self {
                process: info.hProcess,
            })
        }

        /// Waits up to `timeout` for the scanner to exit: `true` once it has (or the wait failed).
        pub fn wait(&self, timeout: Duration) -> bool {
            let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            // SAFETY: a process handle owned by `self`.
            unsafe { WaitForSingleObject(self.process, ms) != WAIT_TIMEOUT }
        }

        /// The scanner's exit code, once it has exited.
        pub fn exit_code(&self) -> Option<u32> {
            let mut code = 0u32;
            // SAFETY: a process handle owned by `self`; `code` receives the exit code.
            (unsafe { GetExitCodeProcess(self.process, &mut code) } != 0).then_some(code)
        }

        /// Ends the scanner now, through the handle `start` got: a stop it could not reach (a read stuck on the drive).
        pub fn terminate(&self) {
            // SAFETY: a process handle owned by `self`; ShellExecuteExW's handle carries the right to end it.
            unsafe { TerminateProcess(self.process, TERMINATED) };
        }
    }

    /// COM initialised on this thread for as long as it lives, if this call is the one that did it.
    struct Com {
        initialised: bool,
    }

    impl Com {
        fn init() -> Self {
            // SAFETY: no reserved pointer; a thread that runs COM already in another mode answers an error, kept as is.
            let result = unsafe {
                CoInitializeEx(
                    null(),
                    (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
                )
            };
            // S_OK and S_FALSE (already initialised the same way) both ask for one CoUninitialize.
            Self {
                initialised: result >= 0,
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.initialised {
                // SAFETY: pairs the successful CoInitializeEx of `init`, on the same thread (`Com` is a local of `start`).
                unsafe { CoUninitialize() };
            }
        }
    }

    impl Drop for Scanner {
        fn drop(&mut self) {
            // SAFETY: the handle came from ShellExecuteExW and is closed once.
            unsafe { CloseHandle(self.process) };
        }
    }

    /// 128 bits from the system's cryptographic generator.
    pub fn random_name_bits() -> Result<[u8; NAME_BITS], ElevatedError> {
        let mut bits = [0u8; NAME_BITS];
        // SAFETY: `bits` holds the length given; no algorithm handle with the system-preferred generator.
        let status = unsafe {
            BCryptGenRandom(
                null_mut(),
                bits.as_mut_ptr(),
                NAME_BITS as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status == 0 {
            Ok(bits)
        } else {
            Err(ElevatedError::LaunchFailed)
        }
    }

    #[cfg(test)]
    mod tests {
        use std::ffi::OsStr;
        use std::path::Path;

        use super::{SCANNER_EXE, executable, scanner_beside, scanner_exe};

        #[test]
        fn the_scanner_is_launched_beside_the_executable_the_check_resolved() {
            let checked = executable().expect("the test binary's path");
            let launched = scanner_exe().expect("the scanner's path");
            assert_eq!(launched, scanner_beside(checked));
            assert_eq!(launched.file_name(), Some(OsStr::new(SCANNER_EXE)));
            // `canonicalize` answers the verbatim form; what reaches ShellExecuteExW is the plain one.
            let verbatim = |path: &Path| path.as_os_str().to_string_lossy().starts_with(r"\\?\");
            assert!(verbatim(checked), "{}", checked.display());
            assert!(!verbatim(&launched), "{}", launched.display());
        }

        #[test]
        fn a_drives_verbatim_prefix_is_dropped_before_the_launch() {
            assert_eq!(
                scanner_beside(Path::new(r"\\?\C:\Program Files\DiskDome\diskdome.exe")),
                Path::new(r"C:\Program Files\DiskDome\diskdome-scanner.exe")
            );
            // Already plain, and a network path, which is never protected: kept as they are.
            assert_eq!(
                scanner_beside(Path::new(r"C:\Program Files\DiskDome\diskdome.exe")),
                Path::new(r"C:\Program Files\DiskDome\diskdome-scanner.exe")
            );
            assert_eq!(
                scanner_beside(Path::new(r"\\?\UNC\server\share\diskdome.exe")),
                Path::new(r"\\?\UNC\server\share\diskdome-scanner.exe")
            );
        }
    }
}

#[cfg(not(windows))]
mod stub {
    use std::time::Duration;

    use crate::elevated::ElevatedError;

    /// No elevated scanner on this platform.
    pub struct Scanner;

    impl Scanner {
        pub fn start(_parameters: &str, _owner: Option<isize>) -> Result<Self, ElevatedError> {
            Err(ElevatedError::Unsupported)
        }

        pub fn wait(&self, _timeout: Duration) -> bool {
            true
        }

        pub fn exit_code(&self) -> Option<u32> {
            None
        }

        pub fn terminate(&self) {}
    }

    pub fn random_name_bits() -> Result<[u8; 16], ElevatedError> {
        Err(ElevatedError::Unsupported)
    }
}
