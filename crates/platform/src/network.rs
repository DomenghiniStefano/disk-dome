//! A network path before it is scanned (`docs/screens.md` § 6.17 «Network path…», § 6.14 `NetworkUnreachable`):
//! whether its server answers, and Windows' own dialog for a user name and password when the server asks for one. The
//! password goes from that dialog to Windows only: DiskDome never sees it nor keeps it (rule 4). Both block (a server
//! that does not answer takes Windows' own time-out): call them on a worker thread.

use std::path::Path;

use crate::elevated::Owner;

/// What a network path answers, as a code the interface words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The folder is there and this user may list it.
    Reachable,
    /// The server does not answer, or the path is not a folder on it (`NetworkUnreachable`).
    Unreachable,
    /// The server answers but wants a user name and password this session has not given it.
    NeedsSignIn,
    /// The server let this session's account in and refuses it the path: signing in again would not help.
    Denied,
    /// Windows is already connected to this server with another account (Windows' error 1219).
    OtherAccount,
    /// The user closed Windows' sign-in dialog.
    SignInClosed,
}

/// Whether `path` answers, with the user's own rights and nothing written; no dialog ever opens here.
pub fn reach(path: &Path) -> Reach {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_dir() => Reach::Reachable,
        Ok(_) => Reach::Unreachable,
        Err(error) => refusal(&error, path),
    }
}

/// What an error reading `path` says: a server that wants a sign-in, refuses the account it has, or knows this user
/// under another account; anything else does not answer. Access denied is a refusal only when Windows already holds a
/// connection to the share: otherwise the server has not been given an account yet.
#[cfg(windows)]
fn refusal(error: &std::io::Error, path: &Path) -> Reach {
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INVALID_PASSWORD, ERROR_LOGON_FAILURE, ERROR_NOT_AUTHENTICATED,
        ERROR_SESSION_CREDENTIAL_CONFLICT,
    };

    let Some(code) = error
        .raw_os_error()
        .and_then(|code| u32::try_from(code).ok())
    else {
        return Reach::Unreachable;
    };
    if code == ERROR_SESSION_CREDENTIAL_CONFLICT {
        Reach::OtherAccount
    } else if code == ERROR_ACCESS_DENIED {
        if connected(path) {
            Reach::Denied
        } else {
            Reach::NeedsSignIn
        }
    } else if [
        ERROR_LOGON_FAILURE,
        ERROR_INVALID_PASSWORD,
        ERROR_NOT_AUTHENTICATED,
    ]
    .contains(&code)
    {
        Reach::NeedsSignIn
    } else {
        Reach::Unreachable
    }
}

#[cfg(not(windows))]
fn refusal(error: &std::io::Error, _path: &Path) -> Reach {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        Reach::NeedsSignIn
    } else {
        Reach::Unreachable
    }
}

/// Whether Windows holds a connection to `path`'s share for this session (`WNetGetUserW` names its account).
#[cfg(windows)]
fn connected(path: &Path) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::WNet::WNetGetUserW;

    /// Room for the account's name; a longer one still answers «connected» (`ERROR_MORE_DATA`).
    const NAME_ROOM: usize = 256;

    let Some(share) = share_of(&path.to_string_lossy()) else {
        return false;
    };
    let remote: Vec<u16> = share.encode_utf16().chain(std::iter::once(0)).collect();
    let mut name = [0u16; NAME_ROOM];
    let mut length = u32::try_from(NAME_ROOM).unwrap_or(0);
    // SAFETY: `remote` is NUL-terminated and `name` holds `length` characters; both outlive the call.
    let result = unsafe { WNetGetUserW(remote.as_ptr(), name.as_mut_ptr(), &mut length) };
    result == NO_ERROR || result == ERROR_MORE_DATA
}

/// Connects to `path`'s share through Windows' own dialog over `owner`, which asks for the user name and password
/// (`WNetAddConnection3W`, interactive, for this session only, no drive letter): what the path answers once connected,
/// where a sign-in still asked for means the account given was refused (`Denied`); `SignInClosed` when the user closed
/// the dialog, `OtherAccount` when Windows is connected to the server with another account, `Unreachable` when the
/// server does not answer.
#[cfg(windows)]
pub fn sign_in(owner: Option<Owner>, path: &Path) -> Reach {
    use std::ptr::null;

    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_INVALID_PASSWORD, ERROR_LOGON_FAILURE,
        ERROR_SESSION_CREDENTIAL_CONFLICT, HWND, NO_ERROR,
    };
    use windows_sys::Win32::NetworkManagement::WNet::{
        CONNECT_INTERACTIVE, CONNECT_TEMPORARY, NETRESOURCEW, RESOURCETYPE_DISK,
        WNetAddConnection3W,
    };

    let Some(share) = share_of(&path.to_string_lossy()) else {
        return Reach::Unreachable;
    };
    let mut remote: Vec<u16> = share.encode_utf16().chain(std::iter::once(0)).collect();
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpRemoteName: remote.as_mut_ptr(),
        ..Default::default()
    };
    let hwnd: HWND = owner.map_or(std::ptr::null_mut(), |owner| owner.0 as HWND);
    // SAFETY: `resource` names a NUL-terminated share that outlives the call; no password and no user name are passed,
    // so Windows asks for them in its own dialog when the server wants them.
    let result = unsafe {
        WNetAddConnection3W(
            hwnd,
            &resource,
            null(),
            null(),
            CONNECT_INTERACTIVE | CONNECT_TEMPORARY,
        )
    };
    if result == NO_ERROR {
        signed_in(reach(path))
    } else if result == ERROR_CANCELLED {
        Reach::SignInClosed
    } else if result == ERROR_SESSION_CREDENTIAL_CONFLICT {
        Reach::OtherAccount
    } else if [
        ERROR_ACCESS_DENIED,
        ERROR_LOGON_FAILURE,
        ERROR_INVALID_PASSWORD,
    ]
    .contains(&result)
    {
        Reach::Denied
    } else {
        eprintln!("network: Windows did not connect to the share: error {result}");
        Reach::Unreachable
    }
}

/// No network sign-in on this platform yet: the path answers as it does, a sign-in still asked for a refusal.
#[cfg(not(windows))]
pub fn sign_in(_owner: Option<Owner>, path: &Path) -> Reach {
    signed_in(reach(path))
}

/// What a path answers after a sign-in: one still asked for means the account given was refused, not a new dialog.
pub fn signed_in(answer: Reach) -> Reach {
    match answer {
        Reach::NeedsSignIn => Reach::Denied,
        Reach::Reachable
        | Reach::Unreachable
        | Reach::Denied
        | Reach::OtherAccount
        | Reach::SignInClosed => answer,
    }
}

/// The share a network path is on, `\\server\share`, which is what Windows connects to; `None` for a path that names
/// no share.
pub fn share_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\")?;
    let mut parts = rest.split(['\\', '/']).filter(|part| !part.is_empty());
    let server = parts.next()?;
    let share = parts.next()?;
    Some(format!(r"\\{server}\{share}"))
}

#[cfg(test)]
mod tests {
    use super::{Reach, reach, share_of, signed_in};

    #[test]
    fn the_share_is_the_server_and_its_first_folder() {
        assert_eq!(share_of(r"\\nas\foto\2024").as_deref(), Some(r"\\nas\foto"));
        assert_eq!(share_of(r"\\nas\foto").as_deref(), Some(r"\\nas\foto"));
        assert_eq!(share_of(r"\\nas"), None, "a server alone has no share");
        assert_eq!(share_of(r"D:\foto"), None, "not a network path");
    }

    /// After Windows' sign-in, a server that still asks for one refused the account given: no second dialog.
    #[test]
    fn a_sign_in_still_asked_for_after_signing_in_is_a_refusal() {
        assert_eq!(signed_in(Reach::NeedsSignIn), Reach::Denied);
        assert_eq!(signed_in(Reach::Reachable), Reach::Reachable);
        assert_eq!(signed_in(Reach::OtherAccount), Reach::OtherAccount);
    }

    #[test]
    fn a_folder_that_is_there_answers_and_one_that_is_not_does_not() {
        let here = std::env::temp_dir();
        assert_eq!(reach(&here), Reach::Reachable);
        assert_eq!(
            reach(&here.join("no-such-folder-for-diskdome")),
            Reach::Unreachable
        );
    }
}
