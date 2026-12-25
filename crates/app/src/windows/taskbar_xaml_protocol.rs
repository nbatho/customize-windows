use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::sync::atomic::AtomicU64;
use windows_sys::Win32::System::Memory::*;
use windows_sys::core::GUID;

// Reject older DLLs pinned in Explorer before interpreting the wider snapshot.
pub const CLSID: GUID = GUID::from_u128(0xc8c14093_e30f_4386_8182_7c45d4ed8d42);
pub const CHANGE: &str = "Change";
pub const GLASS_CONNECTED: &str = "GlassConnected";
pub const LEVELS: &str = "Levels";

// A single atomic snapshot keeps fill and stroke consistent across processes.
// The controller is the only writer. Multiple pending changes collapse to the latest.
pub struct Levels {
    _mapping: OwnedHandle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

// SAFETY: The view is process-wide, accessed only through aligned atomic operations,
// and unmapped once after the last owning Events reference is dropped.
unsafe impl Send for Levels {}
// SAFETY: Shared references expose only the atomic word for the lifetime of this view.
unsafe impl Sync for Levels {}

impl Levels {
    pub fn map(mapping: OwnedHandle) -> Option<Self> {
        // SAFETY: Both peers open the same eight-byte paging-file section with
        // read/write access. Offset zero is aligned for AtomicU64 on x64.
        let view = unsafe { MapViewOfFile(mapping.as_raw_handle(), FILE_MAP_WRITE, 0, 0, 8) };
        (!view.Value.is_null()).then(|| Self {
            _mapping: mapping,
            view,
        })
    }

    pub fn word(&self) -> &AtomicU64 {
        // SAFETY: The mapping is initialized to zero and remains mapped while borrowed.
        unsafe { AtomicU64::from_ptr(self.view.Value.cast()) }
    }
}

impl Drop for Levels {
    fn drop(&mut self) {
        // SAFETY: Only this object owns the view returned from MapViewOfFile.
        unsafe { UnmapViewOfFile(self.view) };
    }
}

pub const STOP: &str = "Stop";
pub const READY: &str = "Ready";
pub const RESTORED: &str = "Restored";
pub const FAILED: &str = "Failed";
pub const WATCH_REJECTED: &str = "WatchRejected";
pub const RESTORE_FAILED: &str = "RestoreFailed";
pub const RETRY: &str = "Retry";

pub fn event_name(session: &str, event: &str) -> Vec<u16> {
    format!("Local\\CustomizeWindows.TaskbarXaml.{session}.{event}")
        .encode_utf16()
        .chain([0])
        .collect()
}
