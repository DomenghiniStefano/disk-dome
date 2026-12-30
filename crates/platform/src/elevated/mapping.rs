//! Named shared memory that only this user can open (`docs/architecture.md` › Administrator rights): the control
//! block and the tree's mapping of the elevated scan. Each side opens the other's mapping only if this user owns it,
//! and the interface takes a tree only from a mapping labelled high integrity.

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
    /// The mapping should carry a high-integrity label and does not: an elevated process did not create it.
    NotElevated,
    /// Another OS call failed.
    Os,
    /// No shared memory on this platform.
    Unsupported,
}

/// The mandatory integrity label a new mapping carries, and the one an opened mapping must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    /// None: the creator's own level, so the interface (medium) can write the control block it creates. Opening asks
    /// for no label.
    Unlabelled,
    /// Processes below high integrity, the interface included, may only read it: the elevated scanner's tree. Opening
    /// asks for a label of high integrity or above, which only an elevated creator can set.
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
/// This process's user, also for the Recycle Bin's own folder (`file_ops`).
#[cfg(windows)]
pub(crate) use imp::User;

#[cfg(not(windows))]
pub use stub::Mapping;

#[cfg(windows)]
mod imp {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{
        ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
    };
    use windows_sys::Win32::Security::{
        ACL, EqualSid, GetAce, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
        INHERIT_ONLY_ACE, IsValidSid, LABEL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SYSTEM_MANDATORY_LABEL_ACE, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::READ_CONTROL;
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEM_COMMIT, MEMORY_BASIC_INFORMATION,
        MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
        UnmapViewOfFile, VirtualQuery,
    };
    use windows_sys::Win32::System::SystemServices::{
        SECURITY_MANDATORY_HIGH_RID, SYSTEM_MANDATORY_LABEL_ACE_TYPE,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::{Access, Label, MapError, descriptor};
    use crate::wide::wide;

    /// A mapped view of a named mapping, unmapped and closed on drop.
    pub struct Mapping {
        /// Held only so the mapping closes when it drops, after `Drop::drop` has unmapped the view.
        _handle: OwnedHandle,
        view: *mut u8,
        len: usize,
    }

    fn rights(access: Access) -> u32 {
        match access {
            Access::Read => FILE_MAP_READ,
            Access::ReadWrite => FILE_MAP_READ | FILE_MAP_WRITE,
        }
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
    pub(crate) struct User {
        buf: Vec<u64>,
    }

    impl User {
        pub(crate) fn current() -> Result<Self, MapError> {
            let mut raw: HANDLE = null_mut();
            // SAFETY: the pseudo-handle of the current process; `raw` receives a handle owned below.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
                return Err(MapError::Os);
            }
            // SAFETY: the token handle came from OpenProcessToken, is open, and is closed once, on drop.
            let token = unsafe { OwnedHandle::from_raw_handle(raw) };
            let mut needed = 0u32;
            // SAFETY: a size query: no buffer, `needed` receives the size.
            unsafe {
                GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut needed)
            };
            let mut buf = vec![0u64; (needed as usize).div_ceil(size_of::<u64>()).max(1)];
            let len = u32::try_from(buf.len() * size_of::<u64>()).unwrap_or(u32::MAX);
            // SAFETY: `buf` holds `len` bytes, aligned for `TOKEN_USER`.
            let ok = unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    buf.as_mut_ptr().cast(),
                    len,
                    &mut needed,
                )
            };
            drop(token);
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
        pub(crate) fn sid_string(&self) -> Result<String, MapError> {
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
            let sddl = wide(descriptor(&sid, label));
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
            let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            // SAFETY: the handle came from CreateFileMappingW, is open, and is closed once, on drop.
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            if existed {
                return Err(MapError::Exists);
            }
            Self::map(handle, Access::ReadWrite)
        }

        /// Opens the mapping named `name`, only if this user owns it and it carries `label`.
        pub fn open_owned(name: &str, access: Access, label: Label) -> Result<Self, MapError> {
            let wname = wide(name);
            // SAFETY: `wname` is NUL-terminated.
            let handle =
                unsafe { OpenFileMappingW(rights(access) | READ_CONTROL, 0, wname.as_ptr()) };
            if handle.is_null() {
                return Err(MapError::NotFound);
            }
            // SAFETY: the handle came from OpenFileMappingW, is open, and is closed once, on drop.
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            opened_as_expected(handle.as_raw_handle(), label)?;
            Self::map(handle, access)
        }

        /// Maps the whole of `handle`'s mapping, taking the handle (closed on failure).
        fn map(handle: OwnedHandle, access: Access) -> Result<Self, MapError> {
            // SAFETY: a mapping handle; 0 bytes maps all of it.
            let view = unsafe { MapViewOfFile(handle.as_raw_handle(), rights(access), 0, 0, 0) };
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
                _handle: handle,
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
            // The handle is closed after this, when its field drops.
        }
    }

    /// An opened mapping is this user's and carries `label`. The owner alone proves little: any process of the user
    /// passes it, and could create the tree's mapping under its name before the scanner does.
    fn opened_as_expected(handle: HANDLE, label: Label) -> Result<(), MapError> {
        if !owned_by_this_user(handle).unwrap_or(false) {
            return Err(MapError::NotOwner);
        }
        match label {
            Label::Unlabelled => Ok(()),
            Label::ReadOnlyBelowHigh => {
                if created_elevated(label_level(handle)?) {
                    Ok(())
                } else {
                    Err(MapError::NotElevated)
                }
            }
        }
    }

    /// The lowest label level that proves an elevated creator: a process can set no label above its own level, so a
    /// medium one cannot label a mapping high.
    const ELEVATED: u32 = SECURITY_MANDATORY_HIGH_RID as u32;

    /// The mapping's label (`level`, the RID of its `S-1-16-…` SID; `None` without one) shows an elevated creator.
    fn created_elevated(level: Option<u32>) -> bool {
        level.is_some_and(|rid| rid >= ELEVATED)
    }

    /// The integrity level of the mapping's mandatory label, `None` when it has none.
    fn label_level(handle: HANDLE) -> Result<Option<u32>, MapError> {
        let mut sacl: *mut ACL = null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: a handle opened with READ_CONTROL, which is enough to read the label; `sacl` points into `sd`,
        // freed by `Local`.
        let error = unsafe {
            GetSecurityInfo(
                handle,
                SE_KERNEL_OBJECT,
                LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut sacl,
                &mut sd,
            )
        };
        if error != 0 {
            return Err(MapError::Os);
        }
        let _free = Local(sd);
        if sacl.is_null() {
            return Ok(None);
        }
        // SAFETY: a non-null ACL inside `sd`, alive until the end of this function.
        let count = unsafe { (*sacl).AceCount };
        Ok((0..u32::from(count)).find_map(|index| {
            let mut ace = null_mut();
            // SAFETY: the ACL above and an index below its count; `ace` receives a pointer into the ACL.
            if unsafe { GetAce(sacl, index, &mut ace) } == 0 || ace.is_null() {
                return None;
            }
            let ace = ace.cast::<SYSTEM_MANDATORY_LABEL_ACE>();
            // SAFETY: every ACE starts with its header, and the kernel aligns ACEs on 4 bytes.
            let header = unsafe { (*ace).Header };
            // An inherit-only label is for objects created inside this one, not for it.
            let applies = u32::from(header.AceType) == SYSTEM_MANDATORY_LABEL_ACE_TYPE
                && u32::from(header.AceFlags) & INHERIT_ONLY_ACE == 0;
            if !applies {
                return None;
            }
            // SAFETY: a mandatory label ACE, whose SID starts at `SidStart`, inside the ACE.
            let sid: PSID = unsafe { &raw const (*ace).SidStart }.cast_mut().cast();
            // SAFETY: the SID of an ACE the kernel returned, checked before its sub-authorities are read.
            if unsafe { IsValidSid(sid) } == 0 {
                return None;
            }
            // SAFETY: a valid SID; its sub-authority count lies inside it.
            let last = u32::from(unsafe { *GetSidSubAuthorityCount(sid) }).checked_sub(1)?;
            // SAFETY: a valid SID and an index below its sub-authority count: the level is the last one.
            Some(unsafe { *GetSidSubAuthority(sid, last) })
        }))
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

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::System::SystemServices::{
            SECURITY_MANDATORY_HIGH_RID, SECURITY_MANDATORY_LOW_RID,
            SECURITY_MANDATORY_MEDIUM_PLUS_RID, SECURITY_MANDATORY_MEDIUM_RID,
            SECURITY_MANDATORY_SYSTEM_RID,
        };

        use super::created_elevated;

        #[test]
        fn only_a_label_of_high_integrity_or_above_shows_an_elevated_creator() {
            for level in [SECURITY_MANDATORY_HIGH_RID, SECURITY_MANDATORY_SYSTEM_RID] {
                assert!(created_elevated(Some(level as u32)), "{level:#x}");
            }
            // What the user's own processes can set, and no label at all (implicitly medium).
            for level in [
                SECURITY_MANDATORY_LOW_RID as u32,
                SECURITY_MANDATORY_MEDIUM_RID as u32,
                SECURITY_MANDATORY_MEDIUM_PLUS_RID,
            ] {
                assert!(!created_elevated(Some(level)), "{level:#x}");
            }
            assert!(!created_elevated(None));
        }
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

        pub fn open_owned(_name: &str, _access: Access, _label: Label) -> Result<Self, MapError> {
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
