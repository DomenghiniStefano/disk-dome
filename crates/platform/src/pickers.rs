//! Windows' own pickers, the dialogs of File Explorer: the folder picker (`docs/screens.md` § 6.5 Move to… «Browse…»,
//! § 6.16 «Choose a folder…», § 6.17 «Browse the network…») and Save As (§ 6.18 «Save in» «Browse…»). Each is modal
//! over its owner window and blocks until the user closes it: call it on a worker thread, as
//! [`crate::elevated::scan_volume`] is.

use std::path::{Path, PathBuf};

use crate::elevated::Owner;

/// Where the folder picker opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderStart<'a> {
    /// Where the user last picked a folder: Windows remembers it.
    Remembered,
    /// In this folder; where Windows remembers when it is gone.
    Folder(&'a Path),
    /// On Network, for «Browse the network…».
    Network,
}

/// The file a Save As is for (§ 6.18's formats): the dialog offers its type and adds its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveKind {
    Csv,
    Json,
    Html,
    Png,
}

impl SaveKind {
    /// The type the dialog lists, named by its format (the same word in every language), and its extension.
    #[cfg(any(windows, test))]
    fn file_type(self) -> (&'static str, &'static str) {
        match self {
            SaveKind::Csv => ("CSV (*.csv)", "csv"),
            SaveKind::Json => ("JSON (*.json)", "json"),
            SaveKind::Html => ("HTML (*.html)", "html"),
            SaveKind::Png => ("PNG (*.png)", "png"),
        }
    }
}

/// Windows' folder picker over `owner`: the folder chosen, `None` when the user cancels. Only folders of the file
/// system (a drive, a folder, a network share), never a virtual place such as This PC.
#[cfg(windows)]
pub fn pick_folder(owner: Option<Owner>, start: FolderStart<'_>) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
    };

    let _com = crate::com::Com::join();
    let dialog = win::Dialog::new(&FileOpenDialog, &win::IID_FILE_OPEN_DIALOG)?;
    dialog
        .add_options(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR)?;
    let folder = match start {
        FolderStart::Remembered => None,
        FolderStart::Folder(folder) => win::item_at(folder),
        FolderStart::Network => win::network(),
    };
    if let Some(folder) = folder {
        dialog.set_folder(&folder);
    }
    dialog.show(owner)
}

/// Windows' folder picker: none on this platform yet.
#[cfg(not(windows))]
pub fn pick_folder(_owner: Option<Owner>, _start: FolderStart<'_>) -> Option<PathBuf> {
    None
}

/// Windows' Save As over `owner`, opened on `suggested`'s folder with its name filled in, for a file of `kind`: the
/// path chosen (its extension added when the user left it out; replacing a file was confirmed in the dialog), `None`
/// when the user cancels.
#[cfg(windows)]
pub fn pick_save_path(owner: Option<Owner>, suggested: &Path, kind: SaveKind) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
        FileSaveDialog,
    };

    let _com = crate::com::Com::join();
    let dialog = win::Dialog::new(&FileSaveDialog, &win::IID_FILE_SAVE_DIALOG)?;
    dialog.add_options(
        FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR,
    )?;
    let (name, extension) = kind.file_type();
    dialog.set_file_type(name, extension)?;
    if let Some(folder) = suggested.parent().and_then(win::item_at) {
        dialog.set_folder(&folder);
    }
    if let Some(file) = suggested.file_name() {
        dialog.set_file_name(file);
    }
    dialog.show(owner)
}

/// Windows' Save As: none on this platform yet.
#[cfg(not(windows))]
pub fn pick_save_path(
    _owner: Option<Owner>,
    _suggested: &Path,
    _kind: SaveKind,
) -> Option<PathBuf> {
    None
}

/// The shell's file dialogs and items, through their COM function tables: `windows-sys` has the functions and
/// constants but not the interfaces, so the few entries used are declared here, in the order of `shobjidl_core.h`.
#[cfg(windows)]
mod win {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr::{NonNull, null_mut};

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows_sys::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_NetworkFolder, KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderItem,
        SIGDN, SIGDN_FILESYSPATH,
    };
    use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

    use crate::elevated::Owner;
    use crate::file_ops::win::nul_terminated;

    pub(super) const IID_FILE_OPEN_DIALOG: GUID =
        GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
    pub(super) const IID_FILE_SAVE_DIALOG: GUID =
        GUID::from_u128(0x84bccd23_5fde_4cdb_aea4_af64b83d78ab);
    const IID_SHELL_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);

    type This = *mut c_void;

    /// `IUnknown`: only `Release` is called.
    #[repr(C)]
    struct UnknownTable {
        _query_interface_add_ref: [usize; 2],
        release: unsafe extern "system" fn(This) -> u32,
    }

    /// `IFileDialog` (with `IModalWindow` before it), shared by the open and save dialogs.
    #[repr(C)]
    struct FileDialogTable {
        _unknown: UnknownTable,
        show: unsafe extern "system" fn(This, HWND) -> HRESULT,
        set_file_types: unsafe extern "system" fn(This, u32, *const COMDLG_FILTERSPEC) -> HRESULT,
        /// `SetFileTypeIndex`, `GetFileTypeIndex`, `Advise`, `Unadvise`.
        _types_and_events: [usize; 4],
        set_options: unsafe extern "system" fn(This, u32) -> HRESULT,
        get_options: unsafe extern "system" fn(This, *mut u32) -> HRESULT,
        _set_default_folder: usize,
        set_folder: unsafe extern "system" fn(This, This) -> HRESULT,
        /// `GetFolder`, `GetCurrentSelection`.
        _folder_and_selection: [usize; 2],
        set_file_name: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
        /// `GetFileName`, `SetTitle`, `SetOkButtonLabel`, `SetFileNameLabel`.
        _name_and_labels: [usize; 4],
        get_result: unsafe extern "system" fn(This, *mut This) -> HRESULT,
        _add_place: usize,
        set_default_extension: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
    }

    /// `IShellItem`.
    #[repr(C)]
    struct ShellItemTable {
        _unknown: UnknownTable,
        /// `BindToHandler`, `GetParent`.
        _handler_and_parent: [usize; 2],
        get_display_name: unsafe extern "system" fn(This, SIGDN, *mut PWSTR) -> HRESULT,
    }

    /// One reference to a COM object whose function table starts as `T`, released when dropped.
    struct Object<T>(NonNull<*const T>);

    impl<T> Object<T> {
        /// Takes over the reference a creating call wrote into `raw`; `None` for a null pointer.
        ///
        /// # Safety
        /// `raw` is null or an object whose table starts as `T`, and the caller owns that reference.
        unsafe fn take(raw: This) -> Option<Self> {
            NonNull::new(raw.cast()).map(Self)
        }

        fn this(&self) -> This {
            self.0.as_ptr().cast()
        }

        fn table(&self) -> &T {
            // SAFETY: a live object (`take`) points to its table, which lives as long as the object.
            unsafe { &**self.0.as_ptr() }
        }
    }

    impl<T> Drop for Object<T> {
        fn drop(&mut self) {
            let unknown = self.0.as_ptr().cast::<*const UnknownTable>();
            // SAFETY: every COM table starts with IUnknown's; the reference is ours and released once.
            unsafe { ((**unknown).release)(self.this()) };
        }
    }

    fn succeeded(result: HRESULT) -> Option<()> {
        (result >= 0).then_some(())
    }

    fn wide(text: &OsStr) -> Vec<u16> {
        nul_terminated(&text.encode_wide().collect::<Vec<_>>())
    }

    /// A shell item: a place in File Explorer.
    pub(super) struct Item(Object<ShellItemTable>);

    /// The shell item of a folder on disk; `None` when it does not exist.
    pub(super) fn item_at(path: &Path) -> Option<Item> {
        let path = wide(path.as_os_str());
        let mut raw = null_mut();
        // SAFETY: `path` is NUL-terminated; on success `raw` receives an IShellItem reference that `take` owns.
        unsafe {
            succeeded(SHCreateItemFromParsingName(
                path.as_ptr(),
                null_mut(),
                &IID_SHELL_ITEM,
                &mut raw,
            ))?;
            Object::take(raw).map(Item)
        }
    }

    /// Network, File Explorer's place for the computers and shares around.
    pub(super) fn network() -> Option<Item> {
        let mut raw = null_mut();
        // SAFETY: a known folder id, no user token; on success `raw` receives an IShellItem reference that `take` owns.
        unsafe {
            succeeded(SHGetKnownFolderItem(
                &FOLDERID_NetworkFolder,
                KF_FLAG_DEFAULT,
                null_mut(),
                &IID_SHELL_ITEM,
                &mut raw,
            ))?;
            Object::take(raw).map(Item)
        }
    }

    impl Item {
        /// The item's path on disk; `None` for a place that is not in the file system.
        fn path(&self) -> Option<PathBuf> {
            let mut name: PWSTR = null_mut();
            // SAFETY: a live item; on success `name` receives a NUL-terminated string freed below.
            let result = unsafe {
                (self.0.table().get_display_name)(self.0.this(), SIGDN_FILESYSPATH, &mut name)
            };
            // SAFETY: null or the string the shell allocated for the caller, taken once.
            let path = unsafe { crate::take_co_task_path(name) };
            path.filter(|_| result >= 0)
        }
    }

    /// A file dialog, open or save.
    pub(super) struct Dialog(Object<FileDialogTable>);

    impl Dialog {
        /// The dialog of `class`, through its interface `interface` (both start with `IFileDialog`).
        pub(super) fn new(class: &GUID, interface: &GUID) -> Option<Self> {
            let mut raw = null_mut();
            // SAFETY: a class and the interface it implements; on success `raw` receives a reference `take` owns.
            unsafe {
                succeeded(CoCreateInstance(
                    class,
                    null_mut(),
                    CLSCTX_INPROC_SERVER,
                    interface,
                    &mut raw,
                ))?;
                Object::take(raw).map(Self)
            }
        }

        /// Adds `options` (`FOS_*`) to the dialog's own.
        pub(super) fn add_options(&self, options: u32) -> Option<()> {
            let (table, this) = (self.0.table(), self.0.this());
            let mut current = 0;
            // SAFETY: a live dialog; `current` is a local to fill.
            succeeded(unsafe { (table.get_options)(this, &mut current) })?;
            // SAFETY: a live dialog.
            succeeded(unsafe { (table.set_options)(this, current | options) })
        }

        /// Offers one file type, `name` for files of `extension`, and adds the extension when the user leaves it out.
        pub(super) fn set_file_type(&self, name: &str, extension: &str) -> Option<()> {
            let (table, this) = (self.0.table(), self.0.this());
            let name = wide(OsStr::new(name));
            let pattern = wide(OsStr::new(&format!("*.{extension}")));
            let extension = wide(OsStr::new(extension));
            let spec = COMDLG_FILTERSPEC {
                pszName: name.as_ptr(),
                pszSpec: pattern.as_ptr(),
            };
            // SAFETY: a live dialog; one filter whose strings are NUL-terminated and outlive the calls (the dialog
            // copies them).
            unsafe {
                succeeded((table.set_file_types)(this, 1, &spec))?;
                succeeded((table.set_default_extension)(this, extension.as_ptr()))
            }
        }

        /// Opens the dialog in `folder`. A folder the dialog refuses leaves it where Windows remembers.
        pub(super) fn set_folder(&self, folder: &Item) {
            // SAFETY: a live dialog and a live item; the dialog takes its own reference.
            unsafe { (self.0.table().set_folder)(self.0.this(), folder.0.this()) };
        }

        /// Fills in the file name. A name the dialog refuses leaves the field empty.
        pub(super) fn set_file_name(&self, name: &OsStr) {
            let name = wide(name);
            // SAFETY: a live dialog; `name` is NUL-terminated and copied by the dialog.
            unsafe { (self.0.table().set_file_name)(self.0.this(), name.as_ptr()) };
        }

        /// Shows the dialog over `owner` until the user closes it: the path chosen, `None` when cancelled.
        pub(super) fn show(&self, owner: Option<Owner>) -> Option<PathBuf> {
            let (table, this) = (self.0.table(), self.0.this());
            let hwnd: HWND = owner.map_or(null_mut(), |owner| owner.0 as HWND);
            // SAFETY: a live dialog; `hwnd` is the app's window or none. Cancel answers an error code.
            succeeded(unsafe { (table.show)(this, hwnd) })?;
            let mut raw = null_mut();
            // SAFETY: a live dialog, closed with a choice; on success `raw` receives an IShellItem reference.
            let item = unsafe {
                succeeded((table.get_result)(this, &mut raw))?;
                Object::take(raw).map(Item)?
            };
            item.path()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SaveKind;

    /// § 6.18: each format offers its own type, named with the extension the dialog adds.
    #[test]
    fn each_format_offers_its_own_type() {
        let kinds = [SaveKind::Csv, SaveKind::Json, SaveKind::Html, SaveKind::Png];
        for (i, kind) in kinds.iter().enumerate() {
            let (name, extension) = kind.file_type();
            assert!(name.contains(&format!("*.{extension}")), "{kind:?}: {name}");
            for other in &kinds[i + 1..] {
                assert_ne!(
                    kind.file_type().1,
                    other.file_type().1,
                    "{kind:?} and {other:?}"
                );
            }
        }
    }
}
