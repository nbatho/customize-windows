use std::ffi::c_void;
use std::io;
use std::ptr::{NonNull, null, null_mut};

use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows_sys::core::{BOOL, GUID, HRESULT};

const DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const IID_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const IID_ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);

pub(super) fn check(result: HRESULT) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::from_raw_os_error(result))
    } else {
        Ok(())
    }
}

#[repr(C)]
pub(super) struct Unknown {
    pub query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

// COM references stay inside the apartment that acquired them.
pub(super) struct Interface<T>(NonNull<*const T>);

impl<T> Interface<T> {
    // SAFETY: The getter must return an owned COM interface with the exact T vtable.
    pub unsafe fn get(call: impl FnOnce(*mut *mut c_void) -> HRESULT) -> io::Result<Self> {
        // SAFETY: Forwards the getter's owned interface contract unchanged.
        unsafe { Self::get_result(|out| check(call(out))) }
    }

    // SAFETY: The getter must return an owned COM interface with the exact T vtable.
    pub unsafe fn get_result(
        call: impl FnOnce(*mut *mut c_void) -> io::Result<()>,
    ) -> io::Result<Self> {
        let mut object = null_mut();
        call(&mut object)?;
        NonNull::new(object.cast()).map(Self).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Windows không trả về giao diện.")
        })
    }

    pub fn raw(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }

    pub fn table(&self) -> &T {
        // SAFETY: The first word of this live interface points to its immutable vtable.
        unsafe { &**self.0.as_ptr() }
    }
}

impl<T> Drop for Interface<T> {
    fn drop(&mut self) {
        // SAFETY: The exact interface acquired begins with IUnknown and owns one reference.
        unsafe {
            let unknown = &*(*self.0.as_ptr()).cast::<Unknown>();
            (unknown.release)(self.raw());
        }
    }
}

#[repr(C)]
struct Enumerator {
    base: Unknown,
    enum_endpoints: usize,
    default_endpoint: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct Device {
    base: Unknown,
    activate: unsafe extern "system" fn(
        *mut c_void,
        *const GUID,
        u32,
        *const c_void,
        *mut *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
struct EndpointVolume {
    base: Unknown,
    volume_notifications: [usize; 2],
    channel_count: usize,
    set_level_db: usize,
    set_level: unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT,
    get_level_db: usize,
    get_level: unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT,
    channel_levels: [usize; 4],
    set_mute: unsafe extern "system" fn(*mut c_void, BOOL, *const GUID) -> HRESULT,
    get_mute: unsafe extern "system" fn(*mut c_void, *mut BOOL) -> HRESULT,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Volume {
    pub percent: u8,
    pub muted: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Change {
    Step(i32),
    Mute,
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Balance the successful CoInitializeEx on this same UI thread.
        unsafe { CoUninitialize() };
    }
}

pub(super) fn volume(change: Option<Change>) -> io::Result<Volume> {
    // SAFETY: This GUI thread uses STA. Release all interfaces before uninitializing COM.
    check(unsafe {
        CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    })?;
    let _apartment = Apartment;
    // SAFETY: The IIDs match the vtables above;
    // each call receives a writable out pointer and each interface outlives its calls.
    unsafe {
        let enumerator = Interface::<Enumerator>::get(|out| {
            CoCreateInstance(
                &DEVICE_ENUMERATOR,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ENUMERATOR,
                out,
            )
        })?;
        // eRender, eMultimedia
        let device = Interface::<Device>::get(|out| {
            (enumerator.table().default_endpoint)(enumerator.raw(), 0, 1, out)
        })?;
        let endpoint = Interface::<EndpointVolume>::get(|out| {
            (device.table().activate)(
                device.raw(),
                &IID_ENDPOINT_VOLUME,
                CLSCTX_INPROC_SERVER,
                null(),
                out,
            )
        })?;
        let table = endpoint.table();
        let raw = endpoint.raw();
        let read = || -> io::Result<Volume> {
            let mut level = 0.0;
            let mut muted = 0;
            check((table.get_level)(raw, &mut level))?;
            check((table.get_mute)(raw, &mut muted))?;
            Ok(Volume {
                percent: (level * 100.0_f32).round().clamp(0.0, 100.0) as u8,
                muted: muted != 0,
            })
        };
        let before = read()?;
        match change {
            Some(Change::Step(delta)) => {
                let percent = (i32::from(before.percent) + delta).clamp(0, 100);
                check((table.set_level)(raw, percent as f32 / 100.0, null()))?;
            }
            Some(Change::Mute) => check((table.set_mute)(raw, (!before.muted).into(), null()))?,
            None => return Ok(before),
        }
        read()
    }
}
