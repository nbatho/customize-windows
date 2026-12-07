use std::io;

use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::HWND;

use crate::windows::reveal::{self, Attempt, Reveal};

pub(super) struct FastReveal {
    supported: bool,
    subscription: Option<Reveal>,
    stopping: bool,
    pending: Option<bool>,
}

impl FastReveal {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self {
            supported: build.is_some_and(reveal::verified_desktop_build)
                && super::super::native_x64().unwrap_or(false),
            subscription: None,
            stopping: false,
            pending: None,
        }
    }

    pub(super) fn running(&self) -> bool {
        self.subscription.is_some() && !self.stopping
    }

    pub(super) fn supported(&self) -> bool {
        self.supported
    }

    pub(super) fn can_restore(&self) -> bool {
        self.subscription.is_some()
    }

    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn available(&self, auto_hide_selected: bool) -> bool {
        self.supported && (auto_hide_selected || self.can_restore() || self.pending())
    }

    pub(super) fn label(&self) -> &'static str {
        if self.stopping {
            return "Hiện nhanh: Đang xử lý…";
        }
        match (self.running(), self.pending) {
            (_, Some(true)) => "Hiện nhanh: Tắt → Bật",
            (_, Some(false)) => "Hiện nhanh: Bật → Tắt",
            (true, None) => "Hiện nhanh: Bật",
            (false, None) => "Hiện nhanh: Tắt",
        }
    }

    pub(super) fn status(&self, auto_hide_selected: bool) -> &'static str {
        if self.stopping {
            return "Đang xử lý…";
        }
        if !self.supported {
            return "Bản dựng chưa hỗ trợ";
        }
        if !self.available(auto_hide_selected) {
            return "Cần bật tự ẩn Taskbar";
        }
        match (self.running(), self.pending) {
            (_, Some(true)) => "Tắt → Bật",
            (_, Some(false)) => "Bật → Tắt",
            (true, None) => "Bật",
            (false, None) => "Tắt",
        }
    }

    pub(super) fn selected(&self) -> bool {
        self.pending.unwrap_or_else(|| self.running())
    }

    pub(super) fn toggle(&mut self) {
        let next = !self.selected();
        self.pending = (next != self.running()).then_some(next);
    }

    pub(super) fn apply(&mut self, window: HWND, auto_hide: bool) -> io::Result<&'static str> {
        match self.pending {
            Some(true) if self.supported && auto_hide => {
                if self.stopping {
                    self.release()?;
                }
                if !self.running() {
                    self.subscription = Some(Reveal::start(window)?);
                }
                self.pending = None;
                Ok("Đã bật Hiện nhanh.")
            }
            Some(true) => Err(io::Error::other(
                "Bật tự ẩn Taskbar trước khi áp dụng Hiện nhanh.",
            )),
            Some(false) => {
                self.stop()?;
                Ok("Đã tắt Hiện nhanh. Taskbar dùng cơ chế kích hoạt của Windows.")
            }
            None => Ok(""),
        }
    }

    pub(super) fn stop(&mut self) -> io::Result<()> {
        self.pending = None;
        self.release()
    }

    fn release(&mut self) -> io::Result<()> {
        if let Some(subscription) = self.subscription.as_mut() {
            self.stopping = true;
            subscription.stop()?;
            self.subscription = None;
            self.stopping = false;
        }
        Ok(())
    }

    pub(super) fn reset_contact(&mut self) {
        if let Some(subscription) = self.subscription.as_mut() {
            subscription.reset_contact();
        }
    }

    pub(super) fn mouse(&mut self) -> io::Result<Attempt> {
        if self.stopping {
            return Ok(Attempt::NoContact);
        }
        self.subscription
            .as_mut()
            .map_or(Ok(Attempt::NoContact), Reveal::on_mouse)
    }
}
