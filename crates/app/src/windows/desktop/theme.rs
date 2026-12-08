use std::io;
use std::mem::size_of;
use std::ptr::null;
use std::thread::{self, JoinHandle};

use customize_windows_core::theme::{Accent, Choice, Setting, Value};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW, CommDlgExtendedError,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONINFORMATION, MB_OK, MessageBoxW, PostMessageW, SW_SHOWNORMAL,
};
use windows_sys::w;

use crate::windows::theme::{self, Job, Outcome, Row, View};

use super::{THEME_FINISHED, wide};

pub(super) const APPS_LIGHT: usize = 170;
pub(super) const APPS_DARK: usize = 171;
pub(super) const APPS_RESTORE: usize = 172;
pub(super) const SYSTEM_LIGHT: usize = 173;
pub(super) const SYSTEM_DARK: usize = 174;
pub(super) const SYSTEM_RESTORE: usize = 175;
pub(super) const COLOR: usize = 176;
pub(super) const COLOR_APPLY: usize = 177;
pub(super) const COLOR_RESTORE: usize = 178;
pub(super) const REFRESH: usize = 179;
pub(super) const SETTINGS: usize = 180;
pub(super) const DETAILS: usize = 181;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = APPS_LIGHT..=DETAILS;

pub(super) struct Panel {
    pub supported: bool,
    pub view: Option<View>,
    pub draft: Option<u32>,
    pub message: String,
    pub failed: bool,
    operation: Option<(bool, JoinHandle<Outcome>)>,
}

impl Panel {
    pub(super) fn new(supported: bool) -> Self {
        Self {
            supported,
            view: None,
            draft: None,
            failed: false,
            operation: None,
            message: if supported {
                String::new()
            } else {
                "Chủ đề Windows yêu cầu Windows 11 25H2 hoặc 26H2 x64.".into()
            },
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn row(&self, setting: Setting) -> Option<&Row> {
        self.view.as_ref().map(|view| &view.rows[setting as usize])
    }

    pub(super) fn current(&self, setting: Setting) -> Option<Value> {
        self.row(setting)?.value
    }

    pub(super) fn accent(&self) -> Option<Accent> {
        match self.current(Setting::Accent)? {
            Value::Accent(accent) => Some(accent),
            Value::Mode(_) => None,
        }
    }

    pub(super) fn editable(&self, setting: Setting) -> bool {
        !self.busy()
            && self
                .row(setting)
                .is_some_and(|row| row.unavailable.is_none())
    }

    pub(super) fn applies_color(&self) -> bool {
        self.editable(Setting::Accent)
            && self.draft.is_some_and(|rgb| {
                self.accent().is_some_and(|accent| {
                    accent.automatic != Some(0) || accent.selected_rgb() != Some(rgb)
                })
            })
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, Job::Read)
    }

    fn start(&mut self, window: HWND, job: Job) -> bool {
        if !self.supported || self.busy() {
            return false;
        }
        let reset = matches!(
            &job,
            Job::Apply(Setting::Accent, ..) | Job::Restore(Setting::Accent)
        );
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = theme::execute(job);
            // SAFETY: The owning window remains alive until the worker completes.
            unsafe { PostMessageW(owner as HWND, THEME_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.operation = Some((reset, worker)),
            Err(error) => self.error(error),
        }
        true
    }

    pub(super) fn finish(&mut self) {
        let Some((reset, worker)) = self.operation.take() else {
            return;
        };
        match worker.join() {
            Ok(result) => {
                self.view = result.view;
                if !result.message.is_empty() {
                    self.message = result.message;
                    self.failed = result.failed;
                }
                if reset && !result.failed {
                    self.draft = None;
                }
            }
            Err(_) => {
                self.view = None;
                self.error(io::Error::other(
                    "Thao tác bị gián đoạn. Làm mới để kiểm tra mốc.",
                ));
            }
        }
    }

    fn error(&mut self, error: io::Error) {
        self.message = error.to_string();
        self.failed = true;
    }

    fn set_mode(&mut self, window: HWND, setting: Setting, light: bool) {
        if let Some(current) = self.current(setting) {
            self.start(window, Job::Apply(setting, current, Choice::Light(light)));
        }
    }

    pub(super) fn command(&mut self, window: HWND, id: usize) {
        match id {
            APPS_LIGHT | APPS_DARK => self.set_mode(window, Setting::Apps, id == APPS_LIGHT),
            SYSTEM_LIGHT | SYSTEM_DARK => {
                self.set_mode(window, Setting::System, id == SYSTEM_LIGHT)
            }
            APPS_RESTORE | SYSTEM_RESTORE | COLOR_RESTORE => {
                let setting = match id {
                    APPS_RESTORE => Setting::Apps,
                    SYSTEM_RESTORE => Setting::System,
                    _ => Setting::Accent,
                };
                self.start(window, Job::Restore(setting));
            }
            COLOR => {
                let initial = self
                    .draft
                    .or_else(|| self.accent().and_then(Accent::selected_rgb))
                    .or_else(|| self.view.as_ref()?.effective_color)
                    .unwrap_or(0x0078d4);
                match pick(window, initial) {
                    Ok(Some(color)) => self.draft = Some(color),
                    Ok(None) => {}
                    Err(error) => self.error(error),
                }
            }
            COLOR_APPLY => {
                if let (Some(rgb), Some(accent)) = (self.draft, self.accent()) {
                    self.start(
                        window,
                        Job::Apply(Setting::Accent, Value::Accent(accent), Choice::Rgb(rgb)),
                    );
                }
            }
            REFRESH => {
                self.refresh(window);
            }
            SETTINGS => {
                // SAFETY: The URI and verb are static strings; the Shell borrows the live HWND.
                let result = unsafe {
                    ShellExecuteW(
                        window,
                        w!("open"),
                        w!("ms-settings:colors"),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    )
                };
                if result as isize <= 32 {
                    self.error(io::Error::other("Không mở được cài đặt Màu của Windows."));
                }
            }
            DETAILS => {
                let text = wide(&self.message);
                // SAFETY: The caller owns this window and the strings outlive the modal dialog.
                unsafe {
                    MessageBoxW(
                        window,
                        text.as_ptr(),
                        w!("Chi tiết chủ đề Windows"),
                        MB_OK | MB_ICONINFORMATION,
                    )
                };
            }
            _ => {}
        }
    }
}

fn swap_red_blue(rgb: u32) -> u32 {
    ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff)
}

fn pick(window: HWND, initial: u32) -> io::Result<Option<u32>> {
    let mut colors = [0; 16];
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: window,
        rgbResult: swap_red_blue(initial),
        lpCustColors: colors.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..CHOOSECOLORW::default()
    };
    // SAFETY: The structure, 16 COLORREF slots and owner are live until the modal call returns.
    if unsafe { ChooseColorW(&mut dialog) } != 0 {
        return Ok(Some(swap_red_blue(dialog.rgbResult)));
    }
    // SAFETY: This reads the common-dialog error status on this thread.
    let error = unsafe { CommDlgExtendedError() };
    if error == 0 {
        Ok(None)
    } else {
        Err(io::Error::other(format!(
            "Hộp chọn màu gặp lỗi Windows {error:#x}."
        )))
    }
}
