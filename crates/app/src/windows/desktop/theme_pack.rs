use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::thread::{self, JoinHandle};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW, PostMessageW,
};
use windows_sys::w;

use crate::windows::theme_pack::{self, Job, Outcome, RestoreConflict, View};

use super::{THEME_PACK_FINISHED, wide};

pub(super) const PICK_FILE: usize = 250;
pub(super) const APPLY: usize = 251;
pub(super) const RESTORE: usize = 252;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = PICK_FILE..=RESTORE;

pub(super) struct Panel {
    pub supported: bool,
    pub view: Option<View>,
    pub selected_file: Option<PathBuf>,
    pub message: String,
    pub failed: bool,
    operation: Option<JoinHandle<Outcome>>,
}

impl Panel {
    pub(super) fn new(supported: bool) -> Self {
        Self {
            supported,
            view: None,
            selected_file: None,
            message: String::new(),
            failed: false,
            operation: None,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn active(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.active_name.is_some() || view.pending)
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, Job::Read)
    }

    fn start(&mut self, window: HWND, job: Job) -> bool {
        if !self.supported || self.busy() {
            return false;
        }
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = theme_pack::execute(job);
            // SAFETY: The desktop window stays live until the worker completes.
            unsafe { PostMessageW(owner as HWND, THEME_PACK_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.operation = Some(worker),
            Err(error) => {
                self.message = error.to_string();
                self.failed = true;
            }
        }
        true
    }

    pub(super) fn finish(&mut self) -> Option<RestoreConflict> {
        let worker = self.operation.take()?;
        match worker.join() {
            Ok(result) => {
                self.view = result.view;
                if !result.message.is_empty() {
                    self.message = result.message;
                    self.failed = result.failed;
                }
                if !result.failed {
                    self.selected_file = None;
                }
                result.conflict
            }
            Err(_) => {
                self.message =
                    "Thao tác gói chủ đề .theme bị gián đoạn. Làm mới để kiểm tra mốc.".into();
                self.failed = true;
                None
            }
        }
    }

    pub(super) fn continue_conflict(&mut self, window: HWND, conflict: RestoreConflict) -> bool {
        self.start(window, Job::RestoreConfirmed(conflict.observed))
    }

    pub(super) fn apply_file(&mut self, window: HWND, path: PathBuf) -> bool {
        self.start(window, Job::ApplyFile(path))
    }

    pub(super) fn apply_current(&mut self, window: HWND, accent_rgb: Option<u32>) -> bool {
        self.start(
            window,
            Job::ApplyCurrent {
                display_name: "CustomizeWindows".into(),
                apps_light: None,
                system_light: None,
                accent_rgb,
            },
        )
    }

    pub(super) fn restore(&mut self, window: HWND) -> bool {
        self.start(window, Job::Restore)
    }

    pub(super) fn pick_file(&mut self, window: HWND) {
        match pick_theme_file(window) {
            Ok(Some(path)) => {
                self.selected_file = Some(path);
                if self.failed {
                    self.message.clear();
                    self.failed = false;
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.message = error.to_string();
                self.failed = true;
            }
        }
    }

    pub(super) fn status_line(&self) -> String {
        if self.busy() {
            return "Đang áp dụng hoặc khôi phục gói chủ đề .theme…".into();
        }
        if let Some(view) = &self.view {
            if let Some(name) = &view.active_name {
                return if view.conflict {
                    format!("Gói \"{name}\" có thành phần đổi bên ngoài · Đang khóa sửa lẻ.")
                } else {
                    format!("Đang áp dụng gói \"{name}\" · Đang khóa Hình nền, Màu và Con trỏ.")
                };
            }
        }
        if let Some(path) = &self.selected_file {
            let name = path
                .file_name()
                .map(|file| file.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            return format!("Đã chọn tệp: {name}");
        }
        "Áp dụng đồng thời hình nền, màu sắc và con trỏ chuột (không đổi âm thanh).".into()
    }
}

pub(super) fn confirm_apply_scope(window: HWND, source_name: &str) -> bool {
    let body = format!(
        "Áp dụng gói chủ đề \"{source_name}\" sẽ thay đổi đồng thời Hình nền, Chế độ sáng/tối, Màu nhấn và Con trỏ chuột (âm thanh hệ thống được giữ nguyên).\n\nTrong khi gói đang bật, các trang Hình nền, Màu và Con trỏ sẽ bị khóa sửa lẻ cho đến khi bạn bấm Khôi phục gói. Bạn có muốn tiếp tục không?"
    );
    let text = wide(&body);
    // SAFETY: UTF-16 text and static title stay live until MessageBoxW returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            w!("Xác nhận áp dụng gói chủ đề .theme"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

pub(super) fn confirm_restore_conflict(window: HWND) -> bool {
    let text = wide(
        "Một thành phần trong gói chủ đề .theme đã thay đổi bên ngoài kể từ lúc áp dụng. Bạn có muốn ghi đè để khôi phục chủ đề gốc và các giá trị còn lệch không?",
    );
    // SAFETY: UTF-16 text and static title stay live until MessageBoxW returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            w!("Xác nhận khôi phục gói chủ đề .theme"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

fn pick_theme_file(owner: HWND) -> io::Result<Option<PathBuf>> {
    let mut path = vec![0u16; 32_768];
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Gói chủ đề Windows (*.theme)\0*.theme\0"),
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: The owner HWND, static filter, and writable UTF-16 buffer stay live for GetOpenFileNameW.
    if unsafe { GetOpenFileNameW(&mut options) } != 0 {
        let end = path
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(path.len());
        return Ok(Some(PathBuf::from(OsString::from_wide(&path[..end]))));
    }
    // SAFETY: Reads the owning thread's common dialog error code.
    let error = unsafe { CommDlgExtendedError() };
    if error != 0 {
        return Err(io::Error::other(format!(
            "Không mở được hộp chọn tệp .theme ({error:#x})."
        )));
    }
    Ok(None)
}
