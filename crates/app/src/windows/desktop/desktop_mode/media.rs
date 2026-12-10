use std::ffi::c_void;
use std::io;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows_sys::core::{GUID, HRESULT};
use windows_sys::w;

use super::audio::{Interface, Unknown, check};

type HString = *mut c_void;
type GetObject = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;

#[link(name = "combase", kind = "raw-dylib")]
unsafe extern "system" {
    fn RoInitialize(kind: i32) -> HRESULT;
    fn RoUninitialize();
    fn RoGetActivationFactory(class: HString, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    fn WindowsCreateString(text: *const u16, length: u32, string: *mut HString) -> HRESULT;
    fn WindowsGetStringRawBuffer(string: HString, length: *mut u32) -> *const u16;
    fn WindowsDeleteString(string: HString) -> HRESULT;
}

const MANAGER_CLASS: &str =
    "Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager";
const IID_MANAGER_STATICS: GUID = GUID::from_u128(0x2050c4ee_11a0_57de_aed7_c97c70338245);
const IID_ASYNC_INFO: GUID = GUID::from_u128(0x00000036_0000_0000_c000_000000000046);

#[repr(C)]
struct Inspectable {
    base: Unknown,
    metadata: [usize; 3],
}

#[repr(C)]
struct Factory {
    base: Inspectable,
    request_async: GetObject,
}

#[repr(C)]
struct AsyncOperation<T> {
    base: Inspectable,
    completion: [usize; 2],
    results: unsafe extern "system" fn(*mut c_void, *mut T) -> HRESULT,
}

#[repr(C)]
struct AsyncInfo {
    base: Inspectable,
    id: usize,
    status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    error: usize,
    cancel: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

#[repr(C)]
struct Manager {
    base: Inspectable,
    current_session: GetObject,
}

// Leading slots of the published Windows.Media.Control WinRT interfaces.
#[repr(C)]
struct Session {
    base: Inspectable,
    source_app: usize,
    properties_async: GetObject,
    timeline: usize,
    playback: GetObject,
    other_actions: [usize; 6],
    next: GetObject,
    previous: GetObject,
    channel_actions: [usize; 2],
    toggle: GetObject,
}

#[repr(C)]
struct Properties {
    base: Inspectable,
    title: GetObject,
    subtitle: usize,
    album_artist: usize,
    artist: GetObject,
}

#[repr(C)]
struct Playback {
    base: Inspectable,
    controls: GetObject,
    status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
}

type GetFlag = unsafe extern "system" fn(*mut c_void, *mut u8) -> HRESULT;

#[repr(C)]
struct Controls {
    base: Inspectable,
    other_controls: [usize; 6],
    next: GetFlag,
    previous: GetFlag,
    channel_controls: [usize; 2],
    toggle: GetFlag,
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Previous,
    Toggle,
    Next,
}

pub(super) struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
}

struct StringHandle(HString);

impl StringHandle {
    fn text(&self) -> String {
        let mut len = 0;
        // SAFETY: WinRT returns a buffer covering len UTF-16 units until this handle is dropped.
        unsafe {
            let ptr = WindowsGetStringRawBuffer(self.0, &mut len);
            if len == 0 {
                String::new()
            } else {
                String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len as usize))
            }
        }
    }
}

impl Drop for StringHandle {
    fn drop(&mut self) {
        // SAFETY: The handle is owned by this wrapper. Null is the empty string.
        unsafe { WindowsDeleteString(self.0) };
    }
}

pub(super) struct Apartment;

impl Apartment {
    pub fn open() -> io::Result<Self> {
        // SAFETY: This runs on the worker thread, which has no other apartment.
        check(unsafe { RoInitialize(1) })?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: This balances initialization on the same worker thread.
        unsafe { RoUninitialize() };
    }
}

fn await_result<T>(operation: &Interface<AsyncOperation<T>>, out: *mut T) -> io::Result<()> {
    // SAFETY: IAsyncOperation implements IAsyncInfo via QueryInterface. The worker
    // is MTA and the output remains live while the correctly typed operation completes.
    unsafe {
        let info = Interface::<AsyncInfo>::get(|info| {
            (operation.table().base.base.query)(operation.raw(), &IID_ASYNC_INFO, info)
        })?;
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let mut status = 0;
            check((info.table().status)(info.raw(), &mut status))?;
            if status != 0 {
                return check((operation.table().results)(operation.raw(), out));
            }
            if Instant::now() >= deadline {
                (info.table().cancel)(info.raw());
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

pub(super) struct Player(Interface<Manager>);

impl Player {
    pub fn open() -> io::Result<Self> {
        let mut class = StringHandle(null_mut());
        // SAFETY: The class name is ASCII, its UTF-16 literal has that many units,
        // and the activation factory IID and async result use their documented vtables.
        unsafe {
            check(WindowsCreateString(
                w!("Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager"),
                MANAGER_CLASS.len() as u32,
                &mut class.0,
            ))?;
            let factory = Interface::<Factory>::get(|out| {
                RoGetActivationFactory(class.0, &IID_MANAGER_STATICS, out)
            })?;
            let operation = Interface::<AsyncOperation<*mut c_void>>::get(|out| {
                (factory.table().request_async)(factory.raw(), out)
            })?;
            Interface::<Manager>::get_result(|out| await_result(&operation, out)).map(Self)
        }
    }

    pub fn read(&self, action: Option<Action>) -> io::Result<Option<Track>> {
        // SAFETY: All calls stay in the worker apartment. Each successful object
        // result has the vtable specified by its WinRT method and one owned reference.
        unsafe {
            let session = match Interface::<Session>::get(|out| {
                (self.0.table().current_session)(self.0.raw(), out)
            }) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                result => result?,
            };
            let table = session.table();
            if let Some(action) = action {
                let command = match action {
                    Action::Previous => table.previous,
                    Action::Toggle => table.toggle,
                    Action::Next => table.next,
                };
                let operation =
                    Interface::<AsyncOperation<u8>>::get(|out| command(session.raw(), out))?;
                let mut executed = 0;
                await_result(&operation, &mut executed)?;
                if executed == 0 {
                    return Err(io::Error::other("Trình phát từ chối lệnh."));
                }
            }
            let playback = Interface::<Playback>::get(|out| (table.playback)(session.raw(), out))?;
            let controls =
                Interface::<Controls>::get(|out| (playback.table().controls)(playback.raw(), out))?;
            let mut status = 0;
            check((playback.table().status)(playback.raw(), &mut status))?;
            let enabled = |method: GetFlag| {
                let mut flag = 0;
                (method(controls.raw(), &mut flag)) >= 0 && flag != 0
            };
            let mut track = Track {
                title: String::new(),
                artist: String::new(),
                playing: status == 4,
                previous: enabled(controls.table().previous),
                toggle: enabled(controls.table().toggle),
                next: enabled(controls.table().next),
            };
            let properties = Interface::<AsyncOperation<*mut c_void>>::get(|out| {
                (table.properties_async)(session.raw(), out)
            })
            .and_then(|operation| {
                Interface::<Properties>::get_result(|out| await_result(&operation, out))
            });
            if let Ok(properties) = properties {
                let text = |method: GetObject| {
                    let mut value = StringHandle(null_mut());
                    check(method(properties.raw(), &mut value.0))
                        .map(|()| value.text())
                        .unwrap_or_default()
                };
                track.title = text(properties.table().title);
                track.artist = text(properties.table().artist);
            }
            Ok(Some(track))
        }
    }
}
