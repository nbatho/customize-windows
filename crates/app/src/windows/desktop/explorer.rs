//! Restore controls for checkpoints created by the former File Explorer page.

use std::thread::{self, JoinHandle};

use customize_windows_core::explorer_settings::{SETTING_COUNT, Setting};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_sys::w;

use crate::windows::explorer_settings::{self, Conflict, Job, Outcome, Row};

use super::EXPLORER_FINISHED;
use super::registry_panel::{confirm_warning, show_details};

pub(super) const RESTORE: usize = 266;
pub(super) const DETAILS: usize = 267;

pub(super) struct Panel {
    build: Option<WindowsBuild>,
    rows: [Option<Row>; SETTING_COUNT],
    operation: Option<JoinHandle<Outcome>>,
    pub(super) message: String,
}

impl Panel {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self {
            build,
            rows: [const { None }; SETTING_COUNT],
            operation: None,
            message: String::new(),
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn row(&self, setting: Setting) -> Option<&Row> {
        self.rows[setting as usize].as_ref()
    }

    pub(super) fn saved_count(&self) -> usize {
        self.rows.iter().flatten().count()
    }

    pub(super) fn can_restore(&self) -> bool {
        self.saved_count() > 0 && explorer_settings::supported(self.build)
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, Job::Read)
    }

    pub(super) fn restore_saved(&mut self, window: HWND) -> bool {
        self.can_restore() && self.start(window, Job::Restore)
    }

    pub(super) fn continue_conflict(&mut self, window: HWND, conflict: Conflict) -> bool {
        self.can_restore() && self.start(window, Job::RestoreConfirmed(conflict))
    }

    pub(super) fn show_details(&self, window: HWND) {
        if !self.message.is_empty() {
            show_details(
                window,
                w!("Chi tiết khôi phục mốc Explorer cũ"),
                &self.message,
            );
        }
    }

    fn start(&mut self, window: HWND, job: Job) -> bool {
        if self.busy() {
            return false;
        }
        let build = self.build;
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = explorer_settings::execute(build, job);
            // SAFETY: The desktop keeps the HWND live while the worker is active.
            unsafe { PostMessageW(owner as HWND, EXPLORER_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.operation = Some(worker),
            Err(error) => self.message = error.to_string(),
        }
        true
    }

    pub(super) fn finish(&mut self) -> Option<Conflict> {
        match self.operation.take()?.join() {
            Ok(outcome) => {
                self.rows = outcome.rows;
                self.message = outcome.message;
                outcome.conflict
            }
            Err(_) => {
                self.message = "Khôi phục Explorer bị gián đoạn. Hãy kiểm tra lại mốc.".into();
                None
            }
        }
    }
}

pub(super) fn confirm_conflict(window: HWND, conflict: &Conflict) -> bool {
    confirm_warning(
        window,
        w!("Xác nhận khôi phục mốc Explorer cũ"),
        &format!(
            "{} đã thay đổi bên ngoài. Bạn có muốn ghi đè giá trị hiện tại để đưa về mốc gốc không?",
            conflict.setting.label()
        ),
    )
}
