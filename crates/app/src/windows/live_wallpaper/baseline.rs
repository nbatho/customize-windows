use std::ffi::{OsString, c_void};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::ptr::{NonNull, null, null_mut};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows_sys::Win32::UI::Shell::DesktopWallpaper;
use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

const IID_DESKTOP_WALLPAPER: GUID = GUID::from_u128(0xb92b56a9_8b55_4e14_9a89_0199bbb6f93b);
pub(super) fn hr(result: HRESULT) -> io::Result<()> {
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    Ok(())
}

pub(in crate::windows) struct Apartment;

impl Apartment {
    pub(super) fn open() -> io::Result<Self> {
        // SAFETY: COM initialization and cleanup happen on this calling thread.
        hr(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) })?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: This balances a successful CoInitializeEx on the same thread.
        unsafe { CoUninitialize() };
    }
}

#[repr(C)]
struct Unknown {
    // IUnknown::QueryInterface and AddRef precede Release in every COM vtable.
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct Wallpaper {
    base: Unknown,
    set_wallpaper: unsafe extern "system" fn(*mut c_void, PCWSTR, PCWSTR) -> HRESULT,
    get_wallpaper: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut PWSTR) -> HRESULT,
    get_monitor: unsafe extern "system" fn(*mut c_void, u32, *mut PWSTR) -> HRESULT,
    get_monitor_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    get_monitor_rect: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut RECT) -> HRESULT,
    set_color: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    get_color: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    set_position: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
    get_position: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    set_slideshow: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_slideshow: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    set_slideshow_options: unsafe extern "system" fn(*mut c_void, i32, u32) -> HRESULT,
    get_slideshow_options: unsafe extern "system" fn(*mut c_void, *mut i32, *mut u32) -> HRESULT,
    _advance_slideshow: usize,
    get_status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    enable: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
}

struct Interface<T>(NonNull<*const T>);

impl<T> Interface<T> {
    // SAFETY: Caller must provide an owned reference of the interface matching T.
    unsafe fn from_raw(raw: *mut c_void) -> io::Result<Self> {
        NonNull::new(raw.cast())
            .map(Self)
            .ok_or_else(|| io::Error::other("COM không trả về giao diện hình nền."))
    }

    fn raw(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }

    fn table(&self) -> &T {
        // SAFETY: The first pointer of the live COM interface is its vtable.
        unsafe { &**self.0.as_ptr() }
    }
}

impl<T> Drop for Interface<T> {
    fn drop(&mut self) {
        // SAFETY: Every vtable used here begins with IUnknown and this wrapper
        // owns one COM reference, on the apartment that acquired it.
        unsafe {
            let table = &*(*self.0.as_ptr()).cast::<Unknown>();
            (table.release)(self.raw());
        }
    }
}

pub(in crate::windows) struct TaskMem<T>(pub(in crate::windows) *mut T);

impl<T> Drop for TaskMem<T> {
    fn drop(&mut self) {
        // SAFETY: All pointers here are shell COM outputs allocated by the task
        // allocator. CoTaskMemFree also accepts null for failed calls.
        unsafe { CoTaskMemFree(self.0.cast()) };
    }
}

impl TaskMem<u16> {
    fn text(&self) -> io::Result<OsString> {
        if self.0.is_null() {
            return Err(io::Error::other("Windows không trả về đường dẫn hình nền."));
        }
        // SAFETY: The successful COM getter returned a NUL-terminated PWSTR.
        unsafe {
            let mut length = 0;
            while *self.0.add(length) != 0 {
                length += 1;
            }
            Ok(OsString::from_wide(std::slice::from_raw_parts(
                self.0, length,
            )))
        }
    }
}

pub(super) struct Desktop {
    object: Interface<Wallpaper>,
    // Field order releases the interface before uninitializing COM.
    _apartment: Apartment,
}

impl Desktop {
    pub(super) fn open() -> io::Result<Self> {
        let apartment = Apartment::open()?;
        let mut raw = null_mut();
        // SAFETY: The CLSID and IID pair requests IDesktopWallpaper. The COM
        // apartment is initialized and raw is a writable output pointer.
        hr(unsafe {
            CoCreateInstance(
                &DesktopWallpaper,
                null_mut(),
                CLSCTX_ALL,
                &IID_DESKTOP_WALLPAPER,
                &mut raw,
            )
        })?;
        Ok(Self {
            // SAFETY: Successful activation gave us the requested reference.
            object: unsafe { Interface::from_raw(raw) }?,
            _apartment: apartment,
        })
    }
}

pub(super) fn snapshot() -> io::Result<String> {
    let desktop = Desktop::open()?;
    let (object, table) = (desktop.object.raw(), desktop.object.table());
    let mut count = 0;
    let mut color = 0;
    let mut position = 0;
    let mut status = 0;
    // SAFETY: All getters target the live COM interface and written arguments
    // have storage for the documented outputs.
    unsafe {
        hr((table.get_monitor_count)(object, &mut count))?;
        hr((table.get_position)(object, &mut position))?;
        hr((table.get_color)(object, &mut color))?;
        hr((table.get_status)(object, &mut status))?;
    }
    if count == 0 || count > 64 {
        return Err(io::Error::other("Không đọc được số màn hình để lưu mốc."));
    }
    let mut result = format!("position={position} color={color} status={status}\n");
    let mut attached = 0;
    for index in 0..count {
        let mut id = TaskMem(null_mut());
        let mut bounds = RECT::default();
        let mut wallpaper = TaskMem(null_mut());
        // SAFETY: This COM-owned monitor identifier is terminated and remains
        // alive while Windows fills the rect and the wallpaper path.
        unsafe {
            hr((table.get_monitor)(object, index, &mut id.0))?;
            if id.0.is_null() {
                return Err(io::Error::other("Thiếu ID màn hình."));
            }
            let attached_result = (table.get_monitor_rect)(object, id.0, &mut bounds);
            hr(attached_result)?;
            if attached_result != 0 {
                continue;
            }
            hr((table.get_wallpaper)(object, id.0, &mut wallpaper.0))?;
        }
        attached += 1;
        result.push_str(&format!(
            "monitor={:?} wallpaper={:?}\n",
            id.text()?,
            wallpaper.text()?
        ));
    }
    if attached == 0 {
        return Err(io::Error::other("Windows chưa báo màn hình đang kết nối."));
    }
    Ok(result)
}
