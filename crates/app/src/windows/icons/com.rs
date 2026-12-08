use std::ffi::{OsString, c_void};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null, null_mut};

use customize_windows_core::icons::Location;
use windows_sys::Win32::Foundation::MAX_PATH;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, STGM_READ,
};
use windows_sys::Win32::UI::Shell::{KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath, ShellLink};
use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

use super::backend::wide;

const IID_SHELL_LINK: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

pub(super) fn check(status: HRESULT) -> io::Result<()> {
    if status < 0 {
        return Err(io::Error::from_raw_os_error(status));
    }
    Ok(())
}

pub(in crate::windows) struct Apartment;

impl Apartment {
    pub(super) fn open() -> io::Result<Self> {
        // SAFETY: Initialized and uninitialized on the same owning thread.
        check(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) })?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Balances the successful initialization on this thread.
        unsafe { CoUninitialize() };
    }
}

pub(in crate::windows) struct TaskMem<T>(pub(in crate::windows) *mut T);

impl<T> Drop for TaskMem<T> {
    fn drop(&mut self) {
        // SAFETY: These pointers are task-allocated Win32 outputs or null.
        unsafe { CoTaskMemFree(self.0.cast()) };
    }
}

pub(super) fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    let mut path = TaskMem(null_mut());
    // SAFETY: id is a known-folder GUID and path is writable COM output memory.
    check(unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut path.0)
    })?;
    if path.0.is_null() {
        return Err(io::Error::other("Windows không trả về đường dẫn thư mục."));
    }
    // SAFETY: The successful Shell call returned a terminated UTF-16 string.
    let text = unsafe {
        let mut len = 0;
        while *path.0.add(len) != 0 {
            len += 1;
        }
        OsString::from_wide(std::slice::from_raw_parts(path.0, len))
    };
    Ok(text.into())
}

#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct ShellLinkTable {
    base: Unknown,
    _through_set_show_cmd: [usize; 13],
    get_icon: unsafe extern "system" fn(*mut c_void, PWSTR, i32, *mut i32) -> HRESULT,
    set_icon: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
    _set_relative_path_and_resolve: [usize; 2],
    _set_path: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
}

#[repr(C)]
struct PersistFile {
    base: Unknown,
    _get_class_id_and_is_dirty: [usize; 2],
    load: unsafe extern "system" fn(*mut c_void, PCWSTR, u32) -> HRESULT,
    save: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
}

struct Interface<T>(NonNull<*const T>);

impl<T> Interface<T> {
    // SAFETY: raw owns an interface reference corresponding to T.
    unsafe fn take(raw: *mut c_void) -> io::Result<Self> {
        NonNull::new(raw.cast())
            .map(Self)
            .ok_or_else(|| io::Error::other("Windows không trả về giao diện shortcut."))
    }

    fn table(&self) -> &T {
        // SAFETY: A live COM reference starts with a pointer to the vtable for T.
        unsafe { &**self.0.as_ptr() }
    }

    fn raw(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }
}

impl<T> Drop for Interface<T> {
    fn drop(&mut self) {
        // SAFETY: The vtable begins with IUnknown and this wrapper owns one
        // reference. The caller keeps the owning COM apartment alive.
        unsafe {
            let base = &*(*self.0.as_ptr()).cast::<Unknown>();
            (base.release)(self.raw());
        }
    }
}

pub(super) struct Link {
    link: Interface<ShellLinkTable>,
    file: Interface<PersistFile>,
}

impl Link {
    fn new() -> io::Result<Self> {
        let mut raw = null_mut();
        // SAFETY: The caller initialized COM. The CLSID and IID request
        // IShellLinkW and raw is writable storage for the interface.
        check(unsafe {
            CoCreateInstance(
                &ShellLink,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_SHELL_LINK,
                &mut raw,
            )
        })?;
        let link = unsafe { Interface::<ShellLinkTable>::take(raw) }?;
        let mut raw = null_mut();
        // SAFETY: This live IShellLinkW provides the inherited QueryInterface.
        check(unsafe { (link.table().base.query)(link.raw(), &IID_PERSIST_FILE, &mut raw) })?;
        let file = unsafe { Interface::<PersistFile>::take(raw) }?;
        Ok(Self { link, file })
    }

    pub(super) fn load(path: &Path) -> io::Result<Self> {
        let path = wide(path.as_os_str())?;
        let object = Self::new()?;
        // SAFETY: path is NUL-terminated by the adapter. Load only opens the
        // selected .lnk in read mode and does not resolve or run its target.
        check(unsafe { (object.file.table().load)(object.file.raw(), path.as_ptr(), STGM_READ) })?;
        Ok(object)
    }

    pub(super) fn icon(&self) -> io::Result<Location> {
        let mut path = [0u16; MAX_PATH as usize + 1];
        let mut index = 0;
        // SAFETY: path has the count of elements passed to the live interface.
        check(unsafe {
            (self.link.table().get_icon)(
                self.link.raw(),
                path.as_mut_ptr(),
                path.len() as i32,
                &mut index,
            )
        })?;
        let end = path
            .iter()
            .position(|unit| *unit == 0)
            .filter(|end| *end < MAX_PATH as usize)
            .ok_or_else(|| io::Error::other("Đường dẫn biểu tượng trong shortcut quá dài."))?;
        Ok(Location {
            path: path[..end].to_vec(),
            index,
        })
    }

    pub(super) fn save_icon(&self, location: &Location, path: &Path) -> io::Result<()> {
        let path = wide(path.as_os_str())?;
        let icon: Vec<_> = location.path.iter().copied().chain([0]).collect();
        // SAFETY: The live interfaces receive terminated icon and filename
        // strings. Save writes to the adapter's temporary file in the same folder.
        check(unsafe {
            (self.link.table().set_icon)(self.link.raw(), icon.as_ptr(), location.index)
        })?;
        check(unsafe { (self.file.table().save)(self.file.raw(), path.as_ptr(), 0) })
    }

    #[cfg(test)]
    pub(super) fn create_fixture(
        path: &Path,
        target: &Path,
        location: &Location,
    ) -> io::Result<()> {
        let object = Self::new()?;
        let target = wide(target.as_os_str())?;
        // SAFETY: The test passes a terminated fixture path to IShellLinkW.
        check(unsafe { (object.link.table()._set_path)(object.link.raw(), target.as_ptr()) })?;
        object.save_icon(location, path)
    }
}
