use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::null;
use std::sync::mpsc::{self, Receiver};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::windows::desktop::LIVE_EVENT;

pub(super) fn executable() -> io::Result<std::path::PathBuf> {
    let path = std::env::current_exe()?.with_file_name("customize-wallpaper-renderer.exe");
    if path.is_file() {
        return Ok(path);
    }
    Err(io::Error::other(
        "Thiếu customize-wallpaper-renderer.exe. Build cả workspace và đặt hai EXE cùng thư mục.",
    ))
}

pub(super) enum Event {
    Ready(usize),
    Exited(String),
}

struct Job(HANDLE);

impl Job {
    fn create() -> io::Result<Self> {
        // SAFETY: This unnamed job has no caller-owned security attributes.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Self(handle);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The configured structure and advertised byte length match.
        if unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: This is the sole owned handle. Closing it terminates the renderer.
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) struct Renderer {
    job: Option<Job>,
    pub(super) pid: u32,
    pub(super) events: Receiver<Event>,
    pub(super) starting: bool,
}

impl Renderer {
    pub(super) fn start(window: HWND, path: &Path) -> io::Result<Self> {
        let job = Job::create()?;
        let mut child = Command::new(executable()?)
            .arg("--play")
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        // SAFETY: Both handles stay owned in this scope. The renderer is
        // still waiting on its stdin gate and cannot attach before assignment.
        if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } == 0 {
            let error = io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        let mut gate = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("Thiếu đường điều khiển renderer."))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("Thiếu đường trạng thái renderer."))?;
        let pid = child.id();
        let (send, events) = mpsc::channel();
        let target = window as usize;
        std::thread::Builder::new().spawn(move || {
            let mut detail = String::new();
            let notify = |event| {
                if send.send(event).is_ok() {
                    // SAFETY: The owning app keeps the HWND alive until the exit event is received.
                    unsafe { PostMessageW(target as HWND, LIVE_EVENT, 0, 0) };
                }
            };
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(ready) = line.strip_prefix("ready ").and_then(|id| id.parse().ok()) {
                    notify(Event::Ready(ready));
                } else if let Some(error) = line.strip_prefix("error ") {
                    detail = error.to_owned();
                }
            }
            let _ = child.wait();
            if detail.is_empty() {
                detail = "Tiến trình kết xuất đã dừng.".into();
            }
            notify(Event::Exited(detail));
        })?;
        gate.write_all(b"CWLP1\n")?;
        Ok(Self {
            job: Some(job),
            pid,
            events,
            starting: true,
        })
    }

    pub(super) fn stop(&mut self) {
        self.job = None;
    }
    pub(super) fn stopping(&self) -> bool {
        self.job.is_none()
    }
}
