use std::ffi::{OsStr, OsString, c_void};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null, null_mut};

use customize_windows_core::wallpaper::{Monitor, Position, Slideshow};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{
    Common::ITEMIDLIST, DesktopWallpaper, SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
    SIGDN_FILESYSPATH,
};
use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

const IID_DESKTOP_WALLPAPER: GUID = GUID::from_u128(0xb92b56a9_8b55_4e14_9a89_0199bbb6f93b);
pub(super) const MAX_ITEMS: usize = 256;

pub(super) fn wide(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut text: Vec<_> = value.encode_wide().collect();
    if text.contains(&0) || text.len() >= 32768 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Đường dẫn Windows không hợp lệ.",
        ));
    }
    text.push(0);
    Ok(text)
}

pub(super) fn hr(result: HRESULT) -> io::Result<()> {
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    Ok(())
}

pub(super) struct Apartment;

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
    advance_slideshow: usize,
    get_status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    enable: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
}

#[repr(C)]
struct ItemArray {
    base: Unknown,
    bind_to_handler: usize,
    get_property_store: usize,
    get_property_description_list: usize,
    get_attributes: usize,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    get_item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct Item {
    base: Unknown,
    bind_to_handler: usize,
    get_parent: usize,
    get_display_name: unsafe extern "system" fn(*mut c_void, i32, *mut PWSTR) -> HRESULT,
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

pub(super) struct TaskMem<T>(pub(super) *mut T);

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

    pub(super) fn monitors(&self) -> io::Result<Vec<Monitor>> {
        let (table, object) = (self.object.table(), self.object.raw());
        let mut count = 0;
        // SAFETY: All calls use this live interface and writable output buffers.
        hr(unsafe { (table.get_monitor_count)(object, &mut count) })?;
        if count as usize > MAX_ITEMS {
            return Err(io::Error::other("Windows báo quá nhiều màn hình."));
        }
        let mut monitors = Vec::new();
        for index in 0..count {
            let mut id = TaskMem(null_mut());
            // SAFETY: id is valid output storage for a task-allocated string.
            hr(unsafe { (table.get_monitor)(object, index, &mut id.0) })?;
            let id_text = id.text()?;
            let mut rect = RECT::default();
            // SAFETY: id owns the terminated monitor identifier until this call returns.
            let result = unsafe { (table.get_monitor_rect)(object, id.0, &mut rect) };
            hr(result)?;
            if result == 0 {
                monitors.push(Monitor {
                    id: id_text,
                    bounds: [rect.left, rect.top, rect.right, rect.bottom],
                });
            }
        }
        Ok(monitors)
    }

    pub(super) fn picture(&self, id: &OsStr) -> io::Result<PathBuf> {
        let id = wide(id)?;
        let mut path = TaskMem(null_mut());
        // SAFETY: The ID is terminated and path is writable task-memory output.
        hr(unsafe {
            (self.object.table().get_wallpaper)(self.object.raw(), id.as_ptr(), &mut path.0)
        })?;
        Ok(path.text()?.into())
    }

    pub(super) fn status(&self) -> io::Result<i32> {
        let mut value = 0;
        // SAFETY: The live interface writes a slideshow status into value.
        hr(unsafe { (self.object.table().get_status)(self.object.raw(), &mut value) })?;
        Ok(value)
    }

    pub(super) fn position(&self) -> io::Result<Position> {
        let mut value = 0;
        // SAFETY: The live interface writes an enum value into value.
        hr(unsafe { (self.object.table().get_position)(self.object.raw(), &mut value) })?;
        Position::ALL
            .get(value as usize)
            .copied()
            .ok_or_else(|| io::Error::other("Kiểu khớp ảnh của Windows chưa được nhận diện."))
    }

    pub(super) fn color(&self) -> io::Result<u32> {
        let mut value = 0;
        // SAFETY: The live interface writes a COLORREF into value.
        hr(unsafe { (self.object.table().get_color)(self.object.raw(), &mut value) })?;
        Ok(value)
    }

    pub(super) fn slideshow(&self) -> io::Result<Slideshow> {
        let (table, object) = (self.object.table(), self.object.raw());
        let mut raw = null_mut();
        let mut flags = 0;
        let mut interval = 0;
        // SAFETY: The live interface writes into correctly typed local outputs.
        hr(unsafe { (table.get_slideshow)(object, &mut raw) })?;
        // SAFETY: GetSlideshow returns an owned reference to IShellItemArray.
        let array = unsafe { Interface::<ItemArray>::from_raw(raw) }?;
        hr(unsafe { (table.get_slideshow_options)(object, &mut flags, &mut interval) })?;
        let mut count = 0;
        // SAFETY: The live IShellItemArray writes into count, then into each item slot.
        hr(unsafe { (array.table().get_count)(array.raw(), &mut count) })?;
        if count == 0 || count as usize > MAX_ITEMS || !matches!(flags, 0 | 1) {
            return Err(io::Error::other(
                "Không lưu được cấu hình trình chiếu hiện tại.",
            ));
        }
        let mut items = Vec::new();
        for index in 0..count {
            let mut raw = null_mut();
            // SAFETY: index is in range and GetItemAt returns an IShellItem reference.
            hr(unsafe { (array.table().get_item)(array.raw(), index, &mut raw) })?;
            let item = unsafe { Interface::<Item>::from_raw(raw) }?;
            let mut path = TaskMem(null_mut());
            // SAFETY: IShellItem allocates a terminated path in the task allocator.
            hr(unsafe {
                (item.table().get_display_name)(item.raw(), SIGDN_FILESYSPATH, &mut path.0)
            })?;
            items.push(path.text()?.into());
        }
        Ok(Slideshow {
            items,
            interval,
            shuffle: flags != 0,
        })
    }

    pub(super) fn set_picture(&self, id: Option<&OsStr>, path: &Path) -> io::Result<()> {
        let id = id.map(wide).transpose()?;
        let path = wide(path.as_os_str())?;
        // SAFETY: Both strings are terminated for the length of the call.
        // A null monitor intentionally targets a shared picture.
        hr(unsafe {
            (self.object.table().set_wallpaper)(
                self.object.raw(),
                id.as_ref().map_or(null(), |id| id.as_ptr()),
                path.as_ptr(),
            )
        })
    }

    pub(super) fn set_slideshow(&self, slideshow: &Slideshow) -> io::Result<()> {
        let mut item_lists = Vec::new();
        for item in &slideshow.items {
            let path = wide(item.as_os_str())?;
            let mut list = TaskMem::<ITEMIDLIST>(null_mut());
            // SAFETY: path is terminated and list is writable task-memory output.
            hr(unsafe {
                SHParseDisplayName(path.as_ptr(), null_mut(), &mut list.0, 0, null_mut())
            })?;
            if list.0.is_null() {
                return Err(io::Error::other("Không mở được nguồn trình chiếu."));
            }
            item_lists.push(list);
        }
        let pointers: Vec<_> = item_lists.iter().map(|list| list.0.cast_const()).collect();
        let mut raw = null_mut();
        // SAFETY: Every PIDL remains live through this synchronous call.
        hr(unsafe {
            SHCreateShellItemArrayFromIDLists(pointers.len() as u32, pointers.as_ptr(), &mut raw)
        })?;
        // SAFETY: The shell returned an IShellItemArray owned by this caller.
        let array = unsafe { Interface::<ItemArray>::from_raw(raw) }?;
        let (table, object) = (self.object.table(), self.object.raw());
        // SAFETY: Both interfaces belong to the current COM apartment.
        hr(unsafe { (table.set_slideshow)(object, array.raw()) })?;
        hr(unsafe {
            (table.set_slideshow_options)(object, i32::from(slideshow.shuffle), slideshow.interval)
        })
    }

    pub(super) fn set_slideshow_options(&self, slideshow: &Slideshow) -> io::Result<()> {
        // SAFETY: Boolean flag and interval have the documented Win32 types.
        hr(unsafe {
            (self.object.table().set_slideshow_options)(
                self.object.raw(),
                i32::from(slideshow.shuffle),
                slideshow.interval,
            )
        })
    }

    pub(super) fn set_position(&self, position: Position) -> io::Result<()> {
        // SAFETY: Position discriminants match DESKTOP_WALLPAPER_POSITION.
        hr(unsafe { (self.object.table().set_position)(self.object.raw(), position as i32) })
    }

    pub(super) fn set_color(&self, color: u32) -> io::Result<()> {
        // SAFETY: color is a COLORREF and the COM interface is live.
        hr(unsafe { (self.object.table().set_color)(self.object.raw(), color) })
    }

    pub(super) fn disable_picture(&self) -> io::Result<()> {
        // SAFETY: This passes the BOOL value FALSE to a live COM interface.
        hr(unsafe { (self.object.table().enable)(self.object.raw(), 0) })
    }
}
