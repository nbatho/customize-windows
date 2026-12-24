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

    pub(super) fn selected(&self) -> bool {
        self.pending.unwrap_or_else(|| self.running())
    }

    pub(super) fn toggle(&mut self) {
        let next = !self.selected();
        self.pending = (next != self.running()).then_some(next);
    }

    pub(super) fn discard(&mut self) {
        self.pending = None;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::switch_event::SwitchEvent;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE,
    };
    use windows_sys::w;

    struct Window(HWND);

    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: The creating test thread owns this message-only window.
            unsafe { DestroyWindow(self.0) };
        }
    }

    #[test]
    fn unsupported_build_cannot_register_mouse() {
        let mut fast = FastReveal::new(None);
        assert!(!fast.available(true));
        fast.toggle();
        assert!(fast.apply(null_mut(), true).is_err());
        assert!(!fast.running());
    }

    #[test]
    fn raw_input_is_released_on_apply_restore_and_exit() -> io::Result<()> {
        // SAFETY: STATIC is built in and HWND_MESSAGE creates an invisible
        // receiver on this thread. No Explorer messages or AppBar writes.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        let window = Window(hwnd);
        assert_eq!(reveal::mouse_target()?, None);
        let mut fast = FastReveal::new(None);
        // Exercise only the subscription lifecycle, without simulating mouse input.
        fast.supported = true;
        assert!(!fast.available(false));
        fast.toggle();
        assert!(fast.apply(window.0, false).is_err());
        assert_eq!(reveal::mouse_target()?, None);
        fast.discard();
        assert_eq!(reveal::after_switch(window.0)?, Attempt::NoContact);
        let switch = SwitchEvent::start(window.0)?;
        for cycle in 0..20 {
            fast.toggle();
            fast.apply(window.0, true)?;
            assert_eq!(reveal::mouse_target()?, Some(window.0));
            assert!(Reveal::start(window.0).is_err());
            if cycle % 2 == 0 {
                fast.toggle();
                fast.apply(window.0, true)?;
            } else {
                fast.stop()?;
            }
            assert_eq!(reveal::mouse_target()?, None);
            assert!(!fast.can_restore());
            assert!(!fast.pending());
        }
        assert!(SwitchEvent::start(window.0).is_err());
        fast.toggle();
        fast.apply(window.0, true)?;
        drop(switch);
        assert_eq!(reveal::mouse_target()?, Some(window.0));
        drop(fast);
        assert_eq!(reveal::mouse_target()?, None);
        Ok(())
    }
}
