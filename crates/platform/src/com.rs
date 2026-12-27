//! COM on the calling thread, for the shell functions that ask for it (`SHGetFileInfoW`, `ShellExecuteExW`,
//! `SHFileOperationW`): DiskDome calls them from worker threads that have none.

use std::marker::PhantomData;
use std::ptr::null;

use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};

/// COM joined on this thread for as long as the value lives, if this call is the one that joined it. A thread
/// already in another mode is left as it was.
pub(crate) struct Com {
    joined: bool,
    /// Not `Send`: CoUninitialize must run on the thread that joined.
    _thread: PhantomData<*const ()>,
}

impl Com {
    pub(crate) fn join() -> Self {
        // SAFETY: no reserved pointer; an apartment, as the shell's functions expect. A thread that runs COM already
        // in another mode answers an error, kept as is.
        let result = unsafe {
            CoInitializeEx(
                null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        // S_OK and S_FALSE (already joined the same way) both ask for one CoUninitialize.
        Self {
            joined: result >= 0,
            _thread: PhantomData,
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: pairs the successful CoInitializeEx of `join`, on the same thread: `Com` is not `Send`, so it
            // drops where it was made.
            unsafe { CoUninitialize() };
        }
    }
}
