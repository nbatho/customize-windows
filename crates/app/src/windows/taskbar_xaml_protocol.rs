use windows_sys::core::GUID;

pub const CLSID: GUID = GUID::from_u128(0x61d61a23_7903_48e1_a837_e69446a9ea42);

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
