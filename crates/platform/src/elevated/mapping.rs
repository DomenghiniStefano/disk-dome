//! Named shared memory that only this user can open (`docs/architecture.md` › Administrator rights): the control
//! block and the tree's mapping of the elevated scan. Each side opens the other's mapping only if this user owns it.

use super::control::Control;

/// Why a mapping could not be created or opened. Codes only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "Windows' half never answers `Unsupported`, the other platforms' only answer it"
)]
pub enum MapError {
    /// No mapping has that name.
    NotFound,
    /// The name is taken already: never reused, someone may be waiting on it.
    Exists,
    /// The mapping belongs to another user.
    NotOwner,
    /// Another OS call failed.
    Os,
    /// No shared memory on this platform.
    Unsupported,
}

/// The mandatory integrity label a new mapping carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    /// None: the creator's own level, so the interface (medium) can write the control block it creates.
    Unlabelled,
    /// Processes below high integrity, the interface included, may only read it: the elevated scanner's tree.
    ReadOnlyBelowHigh,
}

/// The security descriptor of a new mapping as SDDL: owned by `sid` (also when the creator is elevated, whose default
/// owner is Administrators), open to `sid` only, nothing inherited, with `label`'s integrity label.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows' half creates mappings")
)]
pub fn descriptor(sid: &str, label: Label) -> String {
    let dacl = format!("O:{sid}D:P(A;;GA;;;{sid})");
    match label {
        Label::Unlabelled => dacl,
        // No write up: a lower-integrity process gets no write right, whatever the DACL grants.
        Label::ReadOnlyBelowHigh => format!("{dacl}S:(ML;;NW;;;HI)"),
    }
}

/// What the opener may do with a mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    ReadWrite,
}

impl Mapping {
    /// The control block at the start of the mapping, if it is large enough.
    pub fn control(&self) -> Option<&Control> {
        let fits = self.len() >= size_of::<Control>()
            && self.ptr().align_offset(align_of::<Control>()) == 0;
        // SAFETY: the view is mapped for as long as `self` lives, large and aligned enough, and `Control` is made of
        // atomics only, so every bit pattern is valid and writes by the other process are atomic.
        fits.then(|| unsafe { &*self.ptr().cast::<Control>() })
    }
}

#[cfg(windows)]
pub use imp::Mapping;

#[cfg(not(windows))]
pub use stub::Mapping;

#[cfg(windows)]
mod imp {
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
        LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
    };
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::READ_CONTROL;
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEM_COMMIT, MEMORY_BASIC_INFORMATION,
        MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
        UnmapViewOfFile, VirtualQuery,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::{Access, Label, MapError, descriptor};

    /// A mapped view of a named mapping, unmapped and closed on drop.
    pub struct Mapping {
        handle: HANDLE,
        view: *mut u8,
        len: usize,
    }

    fn rights(access: Access) -> u32 {
        match access {
            Access::Read => FILE_MAP_READ,
            Access::ReadWrite => FILE_MAP_READ | FILE_MAP_WRITE,
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Memory Windows allocated for us with `LocalAlloc`, freed on drop.
    struct Local(HLOCAL);

    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: the pointer came from a call that asks for `LocalFree`, freed once.
            unsafe { LocalFree(self.0) };
        }
    }

    /// This process's user: its `TOKEN_USER`, in a buffer aligned for it.
    struct User {
        buf: Vec<u64>,
    }

    impl User {
        fn current() -> Result<Self, MapError> {
            let mut token: HANDLE = null_mut();
            // SAFETY: the pseudo-handle of the current process; `token` receives a handle closed below.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
                return Err(MapError::Os);
            }
            let mut needed = 0u32;
            // SAFETY: a size query: no buffer, `needed` receives the size.
            unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut needed) };
            let mut buf = vec![0u64; (needed as usize).div_ceil(size_of::<u64>()).max(1)];
            let len = u32::try_from(buf.len() * size_of::<u64>()).unwrap_or(u32::MAX);
            // SAFETY: `buf` holds `len` bytes, aligned for `TOKEN_USER`.
            let ok = unsafe {
                GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut needed)
            };
            // SAFETY: the token handle came from OpenProcessToken and is closed once.
            unsafe { CloseHandle(token) };
            if ok == 0 || (needed as usize) < size_of::<TOKEN_USER>() {
                return Err(MapError::Os);
            }
            Ok(Self { buf })
        }

        fn sid(&self) -> PSID {
            // SAFETY: `buf` holds a `TOKEN_USER` written by GetTokenInformation (size checked in `current`), whose
            // SID points inside `buf`.
            unsafe { (*self.buf.as_ptr().cast::<TOKEN_USER>()).User.Sid }
        }

        /// The SID as text, `S-1-5-21-…`.
        fn sid_string(&self) -> Result<String, MapError> {
            let mut text: *mut u16 = null_mut();
            // SAFETY: a valid SID; `text` receives a NUL-terminated string freed by `Local`.
            if unsafe { ConvertSidToStringSidW(self.sid(), &mut text) } == 0 {
                return Err(MapError::Os);
            }
            let _free = Local(text.cast());
            // SAFETY: `text` is NUL-terminated.
            let len = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
            // SAFETY: `len` characters before the NUL.
            Ok(String::from_utf16_lossy(unsafe {
                std::slice::from_raw_parts(text, len)
            }))
        }
    }

    impl Mapping {
        /// A new mapping of `len` bytes named `name`, owned by this user, open to this user only, labelled `label`.
        pub fn create(name: &str, len: usize, label: Label) -> Result<Self, MapError> {
            let sid = User::current()?.sid_string()?;
            let sddl = wide(&descriptor(&sid, label));
            let mut sd: PSECURITY_DESCRIPTOR = null_mut();
            // SAFETY: `sddl` is NUL-terminated; `sd` receives a descriptor freed by `Local`.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    null_mut(),
                )
            };
            if ok == 0 {
                return Err(MapError::Os);
            }
            let _free = Local(sd);
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let size = len as u64;
            let wname = wide(name);
            // SAFETY: a mapping backed by the page file; `attributes` and `wname` outlive the call.
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    &attributes,
                    PAGE_READWRITE,
                    (size >> 32) as u32,
                    size as u32,
                    wname.as_ptr(),
                )
            };
            if handle.is_null() {
                return Err(MapError::Os);
            }
            // SAFETY: read right after the call that set it.
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                // SAFETY: the handle came from CreateFileMappingW and is closed once.
                unsafe { CloseHandle(handle) };
                return Err(MapError::Exists);
            }
            Self::map(handle, Access::ReadWrite)
        }

        /// Opens the mapping named `name`, only if this user owns it.
        pub fn open_owned(name: &str, access: Access) -> Result<Self, MapError> {
            let wname = wide(name);
            // SAFETY: `wname` is NUL-terminated.
            let handle =
                unsafe { OpenFileMappingW(rights(access) | READ_CONTROL, 0, wname.as_ptr()) };
            if handle.is_null() {
                return Err(MapError::NotFound);
            }
            match owned_by_this_user(handle) {
                Ok(true) => Self::map(handle, access),
                Ok(false) | Err(_) => {
                    // SAFETY: the handle came from OpenFileMappingW and is closed once.
                    unsafe { CloseHandle(handle) };
                    Err(MapError::NotOwner)
                }
            }
        }

        /// Maps the whole of `handle`'s mapping, taking the handle (closed on failure).
        fn map(handle: HANDLE, access: Access) -> Result<Self, MapError> {
            // SAFETY: a mapping handle; 0 bytes maps all of it.
            let view = unsafe { MapViewOfFile(handle, rights(access), 0, 0, 0) };
            // SAFETY: plain-old-data structure, zero is a valid value.
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: `info` is the structure of the size passed; a null address only fails the query.
            let queried = !view.Value.is_null()
                && unsafe {
                    VirtualQuery(view.Value, &mut info, size_of::<MEMORY_BASIC_INFORMATION>())
                } != 0;
            // Only committed pages may be read: a reserved-only section (`SEC_RESERVE`) would fault on the first read.
            let usable = queried && info.State == MEM_COMMIT;
            let mapping = Self {
                handle,
                view: view.Value.cast(),
                len: if usable { info.RegionSize } else { 0 },
            };
            // A failed map is dropped here: the handle is closed, a view that exists is unmapped.
            if usable {
                Ok(mapping)
            } else {
                Err(MapError::Os)
            }
        }

        pub fn ptr(&self) -> *const u8 {
            self.view
        }

        pub fn len(&self) -> usize {
            self.len
        }

        /// The mapping's bytes. Read them only once the other process is done writing (`Status::Done`), and each value
        /// once: another process of this user may still change them, so values are checked after they are copied.
        pub fn bytes(&self) -> &[u8] {
            // SAFETY: the view holds `len` mapped bytes for as long as `self` lives.
            unsafe { std::slice::from_raw_parts(self.view, self.len) }
        }

        pub fn bytes_mut(&mut self) -> &mut [u8] {
            // SAFETY: as `bytes`, and `&mut self` keeps this the only borrow in this process.
            unsafe { std::slice::from_raw_parts_mut(self.view, self.len) }
        }
    }

    impl Drop for Mapping {
        fn drop(&mut self) {
            if !self.view.is_null() {
                // SAFETY: the view came from MapViewOfFile and is unmapped once.
                unsafe {
                    UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: self.view.cast(),
                    })
                };
            }
            // SAFETY: the handle came from CreateFileMappingW or OpenFileMappingW and is closed once.
            unsafe { CloseHandle(self.handle) };
        }
    }

    /// The mapping's owner is this process's user.
    fn owned_by_this_user(handle: HANDLE) -> Result<bool, MapError> {
        let user = User::current()?;
        let mut owner: PSID = null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: a handle opened with READ_CONTROL; `owner` points into `sd`, freed by `Local`.
        let error = unsafe {
            GetSecurityInfo(
                handle,
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut sd,
            )
        };
        if error != 0 {
            return Err(MapError::Os);
        }
        let _free = Local(sd);
        // SAFETY: two valid SIDs, alive until the end of this function.
        Ok(!owner.is_null() && unsafe { EqualSid(owner, user.sid()) } != 0)
    }
}

#[cfg(not(windows))]
mod stub {
    use super::{Access, Label, MapError};

    /// No shared memory on this platform: every constructor fails.
    pub struct Mapping;

    impl Mapping {
        pub fn create(_name: &str, _len: usize, _label: Label) -> Result<Self, MapError> {
            Err(MapError::Unsupported)
        }

        pub fn open_owned(_name: &str, _access: Access) -> Result<Self, MapError> {
            Err(MapError::Unsupported)
        }

        pub fn ptr(&self) -> *const u8 {
            std::ptr::null()
        }

        pub fn len(&self) -> usize {
            0
        }

        pub fn bytes(&self) -> &[u8] {
            &[]
        }

        pub fn bytes_mut(&mut self) -> &mut [u8] {
            &mut []
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Label, descriptor};

    const SID: &str = "S-1-5-21-1-2-3-1001";

    #[test]
    fn the_tree_is_read_only_below_high_integrity_and_the_control_block_unlabelled() {
        assert_eq!(
            descriptor(SID, Label::ReadOnlyBelowHigh),
            format!("O:{SID}D:P(A;;GA;;;{SID})S:(ML;;NW;;;HI)")
        );
        assert_eq!(
            descriptor(SID, Label::Unlabelled),
            format!("O:{SID}D:P(A;;GA;;;{SID})"),
            "the interface writes the control block it creates"
        );
    }
}
