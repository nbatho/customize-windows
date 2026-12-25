//! Loads the drawing DLL into the thread of a folder window. Falls back to
//! painting from outside whenever Windows, a policy or Explorer refuses it.
use super::*;
use customize_windows_core::explorer_glass::{Command, DLL, EXPORT, MAGIC, MESSAGE, Status};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE, STILL_ACTIVE};
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::*;

const ATTACHED: *const u16 = w!("CustomizeWindows.ExplorerGlass.v1");
const LAB: &str = "CUSTOMIZE_WINDOWS_EXPLORER_GLASS_LAB";
const LAB_MODE: &str = "CUSTOMIZE_WINDOWS_EXPLORER_GLASS_LAB_MODE";

// Each entry requires GL-15 on the exact build. Until then only a build named
// in the lab variable is allowed, never by default.
const VERIFIED: &[WindowsBuild] = &[];

pub(in crate::windows) fn supported(build: Option<WindowsBuild>) -> bool {
    explorer_supported(build)
        && build.is_some_and(|build| {
            VERIFIED.contains(&build)
                || std::env::var(LAB)
                    .ok()
                    .and_then(|value| WindowsBuild::parse(&value))
                    == Some(build)
        })
}

/// Set together with the lab variable after GL-16 has passed on this build.
pub(in crate::windows) fn lab_bar(build: Option<WindowsBuild>) -> bool {
    supported(build) && std::env::var(LAB_MODE).as_deref() == Ok("bar")
}

pub(super) fn attached(frame: HWND) -> bool {
    // SAFETY: A scalar that the DLL keeps on the frame while it is attached.
    !unsafe { GetPropW(frame, ATTACHED) }.is_null()
}

fn message() -> u32 {
    let name: Vec<u16> = MESSAGE.encode_utf16().chain([0]).collect();
    // SAFETY: The terminated name outlives the call. Repeated registrations
    // return the same value.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

pub(super) fn send(frame: HWND, command: Command) -> Option<Status> {
    let mut answer = 0;
    // SAFETY: Scalars only. A hung Explorer can't hold up the interface.
    let sent = unsafe {
        SendMessageTimeoutW(
            frame,
            message(),
            command.encode(),
            MAGIC,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            2000,
            &mut answer,
        )
    };
    (sent != 0).then(|| Status::decode(answer)).flatten()
}

struct Library {
    module: HMODULE,
    hook: HOOKPROC,
}

impl Library {
    fn load() -> Option<Self> {
        let path = std::env::current_exe().ok()?.with_file_name(DLL);
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: An absolute path next to this executable. Dependencies come
        // from the system directory only. The export has the hook signature.
        unsafe {
            let module = LoadLibraryExW(path.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module.is_null() {
                return None;
            }
            let Some(export) = GetProcAddress(module, EXPORT.as_ptr().cast()) else {
                FreeLibrary(module);
                return None;
            };
            Some(Self {
                module,
                hook: std::mem::transmute::<unsafe extern "system" fn() -> isize, HOOKPROC>(export),
            })
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: Our own reference. Explorer pins its copy separately.
        unsafe { FreeLibrary(self.module) };
    }
}

#[derive(Default)]
pub(super) struct Native {
    library: Option<Library>,
    // Explorer processes that received the DLL during this run.
    hosts: Vec<(u32, OwnedHandle)>,
    crashed: bool,
}

impl Native {
    /// An Explorer that ended with an exception after it got our DLL. Stop
    /// using it, or every restart would open the next window into the same crash.
    pub fn crashed(&mut self) -> bool {
        let mut failed = false;
        self.hosts.retain(|(_, process)| {
            let mut code = 0;
            // SAFETY: Query access was requested for this open handle.
            let known = unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) } != 0;
            // An NTSTATUS error. A restart from Task Manager uses small codes.
            failed |= known && code >= 0xc000_0000;
            known && code == STILL_ACTIVE as u32
        });
        self.crashed |= failed;
        self.crashed
    }

    fn remember(&mut self, pid: u32) {
        if self.hosts.iter().any(|(id, _)| *id == pid) {
            return;
        }
        // SAFETY: A new handle limited to the exit code, owned by the list.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !process.is_null() {
                self.hosts
                    .push((pid, OwnedHandle::from_raw_handle(process)));
            }
        }
    }

    pub fn attach(&mut self, frame: HWND, tint: u8, bar: bool) -> Option<Status> {
        if self.crashed() {
            return None;
        }
        // SAFETY: No parameters.
        let owner = unsafe { GetCurrentProcessId() };
        let command = Command::Attach { tint, owner, bar };
        if attached(frame) {
            return send(frame, command);
        }
        if self.library.is_none() {
            self.library = Library::load();
        }
        let library = self.library.as_ref()?;
        let mut pid = 0;
        // SAFETY: The hook is limited to the thread of this one frame and only
        // exists for a single message. That message makes Windows load the DLL
        // there. The DLL pins itself before it keeps any pointer.
        let status = unsafe {
            let thread = GetWindowThreadProcessId(frame, &mut pid);
            if thread == 0 {
                return None;
            }
            let hook = SetWindowsHookExW(WH_CALLWNDPROC, library.hook, library.module, thread);
            if hook.is_null() {
                return None;
            }
            send(frame, command);
            UnhookWindowsHookEx(hook);
            // Only the attached DLL answers this, not Explorer.
            send(frame, Command::Query)
        };
        if status.is_some() {
            self.remember(pid);
        }
        status.filter(|_| attached(frame))
    }
}

/// Explorer draws the frame natively again before this returns.
pub(super) fn detach(frame: HWND) -> bool {
    if attached(frame) {
        send(frame, Command::Detach);
    }
    !attached(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(code: &str) -> (u32, OwnedHandle) {
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "exit", code])
            .spawn()
            .unwrap();
        child.wait().unwrap();
        (child.id(), child.into())
    }

    #[test]
    fn only_an_exception_in_explorer_retires_the_dll() {
        let mut native = Native::default();
        assert!(!native.crashed());
        // A sign-out and a restart from Task Manager.
        native.hosts = vec![ended("0"), ended("1")];
        assert!(!native.crashed() && native.hosts.is_empty());
        // STATUS_ACCESS_VIOLATION. Stays off after the process list is empty.
        native.hosts = vec![ended("-1073741819")];
        assert!(native.crashed() && native.hosts.is_empty());
        assert!(native.crashed());
    }

    #[test]
    fn a_build_needs_evidence_or_the_lab_variable() {
        let build = WindowsBuild {
            build: 26300,
            revision: 9974,
        };
        assert!(explorer_supported(Some(build)));
        assert_eq!(
            supported(Some(build)),
            VERIFIED.contains(&build) || std::env::var(LAB).as_deref() == Ok("26300.9974")
        );
        assert!(!supported(None));
    }
}
