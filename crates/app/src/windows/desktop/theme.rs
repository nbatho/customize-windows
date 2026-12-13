use std::io;
use std::mem::size_of;
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::theme::{Accent, Choice, Setting, Value};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW, CommDlgExtendedError,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetWindowRect, IDYES, MB_DEFBUTTON2,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MF_STRING, MessageBoxW, PostMessageW,
    TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
};
use windows_sys::w;

use crate::windows::theme::{self, Conflict, Job, Outcome, Row, View};

use super::{THEME_FINISHED, launch_shell_page, wide};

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
pub(super) const RESTORE_ANY: usize = 182;
pub(super) const PRESET_SWATCHES: &[(u32, &str)] = &[
    (0x8c5cf5, "Tím M3"),
    (0x0078d6, "Xanh Win11"),
    (0x0fa682, "Ngọc lục"),
    (0x1494b8, "Xanh mòng két"),
    (0xeb941f, "Hổ phách"),
    (0xe5527a, "Hồng san hô"),
    (0xd13640, "Đỏ thẫm"),
    (0x6b758a, "Xám đá"),
];
pub(super) const SWATCH_BASE: usize = 183;
pub(super) const SWATCH_LAST: usize = SWATCH_BASE + PRESET_SWATCHES.len() - 1;
pub(super) const TITLE_BAR_ON: usize = 420;
pub(super) const TITLE_BAR_OFF: usize = 421;
pub(super) const TITLE_BAR_RESTORE: usize = 422;
pub(super) const AUTO_ACCENT: usize = 423;

pub(super) fn handles_command(id: usize) -> bool {
    (APPS_LIGHT..=SWATCH_LAST).contains(&id) || (TITLE_BAR_ON..=AUTO_ACCENT).contains(&id)
}

pub(super) struct Panel {
    pub supported: bool,
    pub view: Option<View>,
    pub draft: Option<u32>,
    pub message: String,
    pub failed: bool,
    operation: Option<(bool, bool, JoinHandle<Outcome>)>,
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

    pub(super) fn title_bar_accent_on(&self) -> bool {
        self.current(Setting::TitleBarAccent) == Some(Value::Mode(Some(1)))
    }

    pub(super) fn toggle_title_bar_accent(&mut self, window: HWND) {
        if self.editable(Setting::TitleBarAccent) {
            self.set_mode(window, Setting::TitleBarAccent, !self.title_bar_accent_on());
        }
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

    pub(super) fn restorable_settings(&self) -> Vec<Setting> {
        Setting::ALL
            .into_iter()
            .filter(|&setting| {
                self.editable(setting) && self.row(setting).is_some_and(|row| row.restore)
            })
            .collect()
    }

    pub(super) fn can_restore_any(&self) -> bool {
        !self.restorable_settings().is_empty()
    }

    pub(super) fn applies_color(&self) -> bool {
        self.editable(Setting::Accent)
            && self.draft.is_some_and(|rgb| {
                self.accent().is_some_and(|accent| {
                    accent.automatic != Some(0)
                        || accent.selected_rgb() != Some(rgb)
                        || self.row(Setting::Accent).is_some_and(|row| row.pending)
                })
            })
    }

    pub(super) fn details_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.message.is_empty() {
            lines.push(self.message.clone());
        }
        if let Some(view) = &self.view {
            for setting in Setting::ALL {
                let row = &view.rows[setting as usize];
                if let Some(reason) = &row.unavailable {
                    lines.push(format!("{}: {reason}", setting.label()));
                } else if row.conflict {
                    lines.push(format!(
                        "{}: Đã thay đổi bên ngoài. Mốc vẫn được giữ.",
                        setting.label()
                    ));
                } else if row.pending {
                    lines.push(format!(
                        "{}: Lần ghi trước chưa hoàn tất. Có thể thử khôi phục.",
                        setting.label()
                    ));
                }
            }
        }
        lines.join("\n")
    }

    pub(super) fn has_details(&self) -> bool {
        !self.details_text().is_empty()
    }

    pub(super) fn banner_message(&self) -> (String, bool) {
        if self.busy() {
            return ("Đang đọc hoặc ghi chủ đề Windows…".into(), false);
        }
        if !self.message.is_empty() {
            return (self.message.clone(), self.failed);
        }
        if let Some(view) = &self.view {
            let locked: Vec<(Setting, &str)> = Setting::ALL
                .into_iter()
                .filter_map(|setting| {
                    view.rows[setting as usize]
                        .unavailable
                        .as_deref()
                        .map(|reason| (setting, reason))
                })
                .collect();
            if let Some(&(setting, reason)) = locked.first() {
                if locked.len() == Setting::ALL.len()
                    && locked.iter().all(|(_, item)| *item == reason)
                {
                    return (reason.into(), true);
                }
                return (format!("{}: {reason}", setting.label()), true);
            }
        }
        (String::new(), false)
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, Job::Read, false)
    }

    fn start(&mut self, window: HWND, job: Job, clear_message: bool) -> bool {
        if !self.supported || self.busy() {
            return false;
        }
        let reset = matches!(
            &job,
            Job::Apply(Setting::Accent, ..)
                | Job::ApplyConfirmed(Setting::Accent, ..)
                | Job::Restore(Setting::Accent)
                | Job::RestoreConfirmed(Setting::Accent, ..)
        );
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = theme::execute(job);
            // SAFETY: The owning window remains alive until the worker completes.
            unsafe { PostMessageW(owner as HWND, THEME_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.operation = Some((reset, clear_message, worker)),
            Err(error) => self.error(error),
        }
        true
    }

    pub(super) fn finish(&mut self) -> Option<Conflict> {
        let (reset, clear_message, worker) = self.operation.take()?;
        match worker.join() {
            Ok(result) => {
                self.view = result.view;
                if !result.message.is_empty() {
                    self.message = result.message;
                    self.failed = result.failed;
                } else if clear_message {
                    self.message.clear();
                    self.failed = false;
                }
                if reset && !result.failed {
                    self.draft = None;
                }
                result.conflict
            }
            Err(_) => {
                self.view = None;
                self.error(io::Error::other(
                    "Thao tác bị gián đoạn. Làm mới để kiểm tra mốc.",
                ));
                None
            }
        }
    }

    pub(super) fn continue_conflict(&mut self, window: HWND, conflict: Conflict) -> bool {
        let job = match conflict {
            Conflict::Apply {
                setting,
                observed,
                choice,
            } => Job::ApplyConfirmed(setting, observed, choice),
            Conflict::Restore { setting, observed } => Job::RestoreConfirmed(setting, observed),
        };
        self.start(window, job, true)
    }

    fn error(&mut self, error: io::Error) {
        self.message = error.to_string();
        self.failed = true;
    }

    fn set_mode(&mut self, window: HWND, setting: Setting, light: bool) {
        if let Some(current) = self.current(setting) {
            self.start(
                window,
                Job::Apply(setting, current, Choice::Light(light)),
                true,
            );
        }
    }

    pub(super) fn command(&mut self, window: HWND, button: HWND, id: usize) {
        match id {
            APPS_LIGHT | APPS_DARK => self.set_mode(window, Setting::Apps, id == APPS_LIGHT),
            SYSTEM_LIGHT | SYSTEM_DARK => {
                self.set_mode(window, Setting::System, id == SYSTEM_LIGHT)
            }
            TITLE_BAR_ON | TITLE_BAR_OFF => {
                self.set_mode(window, Setting::TitleBarAccent, id == TITLE_BAR_ON)
            }
            AUTO_ACCENT => {
                if let Some(accent) = self.accent() {
                    let choice = if accent.is_automatic() {
                        let rgb = self
                            .draft
                            .or_else(|| self.view.as_ref().and_then(|v| v.effective_color))
                            .or_else(|| accent.selected_rgb())
                            .unwrap_or(0x0078d4);
                        Choice::Rgb(rgb)
                    } else {
                        self.draft = None;
                        Choice::AutoAccent
                    };
                    self.start(
                        window,
                        Job::Apply(Setting::Accent, Value::Accent(accent), choice),
                        true,
                    );
                }
            }
            APPS_RESTORE | SYSTEM_RESTORE | COLOR_RESTORE | TITLE_BAR_RESTORE => {
                let setting = match id {
                    APPS_RESTORE => Setting::Apps,
                    SYSTEM_RESTORE => Setting::System,
                    TITLE_BAR_RESTORE => Setting::TitleBarAccent,
                    _ => Setting::Accent,
                };
                self.start(window, Job::Restore(setting), true);
            }
            RESTORE_ANY => {
                let restorable = self.restorable_settings();
                if restorable.len() == 1 {
                    self.start(window, Job::Restore(restorable[0]), true);
                } else if restorable.len() > 1 {
                    // SAFETY: Temporary popup menu resources are owned by this UI thread.
                    let chosen = unsafe {
                        let menu = CreatePopupMenu();
                        if menu.is_null() {
                            None
                        } else {
                            for (index, setting) in restorable.iter().enumerate() {
                                let text = wide(&format!("Khôi phục {}", setting.label()));
                                AppendMenuW(menu, MF_STRING, index + 1, text.as_ptr());
                            }
                            let mut anchor = RECT::default();
                            let picked = if GetWindowRect(button, &mut anchor) != 0 {
                                TrackPopupMenu(
                                    menu,
                                    TPM_RETURNCMD | TPM_NONOTIFY,
                                    anchor.left,
                                    anchor.top,
                                    0,
                                    window,
                                    null_mut(),
                                )
                            } else {
                                0
                            };
                            DestroyMenu(menu);
                            (picked as usize)
                                .checked_sub(1)
                                .and_then(|idx| restorable.get(idx).copied())
                        }
                    };
                    if let Some(setting) = chosen {
                        self.start(window, Job::Restore(setting), true);
                    }
                }
            }
            SWATCH_BASE..=SWATCH_LAST => {
                if let Some(&(rgb, _)) = PRESET_SWATCHES.get(id - SWATCH_BASE) {
                    self.draft = Some(rgb);
                    if self.failed {
                        self.message.clear();
                        self.failed = false;
                    }
                }
            }
            COLOR => {
                let initial = self
                    .draft
                    .or_else(|| self.accent().and_then(Accent::selected_rgb))
                    .or_else(|| self.view.as_ref()?.effective_color)
                    .unwrap_or(0x0078d4);
                match pick(window, initial) {
                    Ok(Some(color)) => {
                        self.draft = Some(color);
                        if self.failed {
                            self.message.clear();
                            self.failed = false;
                        }
                    }
                    Ok(None) => {}
                    Err(error) => self.error(error),
                }
            }
            COLOR_APPLY => {
                if let (Some(rgb), Some(accent)) = (self.draft, self.accent()) {
                    self.start(
                        window,
                        Job::Apply(Setting::Accent, Value::Accent(accent), Choice::Rgb(rgb)),
                        true,
                    );
                }
            }
            REFRESH => {
                self.start(window, Job::Read, true);
            }
            SETTINGS => {
                if launch_shell_page(window, "ms-settings:colors").is_err() {
                    self.error(io::Error::other(
                        "Không mở được cài đặt Màu của Windows. Hãy mở Cài đặt > Cá nhân hóa > Màu sắc.",
                    ));
                }
            }
            DETAILS => {
                let text = wide(&self.details_text());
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

pub(super) fn confirm_conflict(window: HWND, conflict: Conflict) -> bool {
    let (title, body) = match conflict {
        Conflict::Apply { setting, .. } => (
            w!("Xác nhận ghi đè chủ đề Windows"),
            format!(
                "{} đã thay đổi bên ngoài kể từ lần áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows không?",
                setting.label()
            ),
        ),
        Conflict::Restore { setting, .. } => (
            w!("Xác nhận khôi phục chủ đề Windows"),
            format!(
                "{} đã thay đổi bên ngoài kể từ lần áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows để đưa về mốc gốc không?",
                setting.label()
            ),
        ),
    };
    let text = wide(&body);
    // SAFETY: The UTF-16 message buffer and static title stay live until the modal dialog returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            title,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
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

#[cfg(test)]
mod tests {
    use super::*;

    fn row(value: Option<Value>, unavailable: Option<&str>, pending: bool) -> Row {
        Row {
            value,
            unavailable: unavailable.map(str::to_string),
            restore: pending,
            pending,
            conflict: false,
        }
    }

    #[test]
    fn policy_locked_rows_disable_edits_and_surface_reasons() {
        let mut panel = Panel::new(true);
        let accent =
            Accent::from_words([Some(0), Some(0xff_b9_32_12), None, None, None, None], None);
        panel.view = Some(View {
            effective_color: Some(0x12_32_b9),
            rows: [
                row(Some(Value::Mode(Some(1))), None, false),
                row(Some(Value::Mode(Some(0))), None, false),
                row(
                    Some(Value::Accent(accent)),
                    Some("Màu nhấn do chính sách Windows kiểm soát."),
                    false,
                ),
                row(
                    Some(Value::Mode(Some(0))),
                    Some("Màu nhấn do chính sách Windows kiểm soát."),
                    false,
                ),
            ],
        });
        assert!(panel.editable(Setting::Apps));
        assert!(panel.editable(Setting::System));
        assert!(!panel.editable(Setting::Accent));
        assert!(panel.has_details());
        let (banner, warning) = panel.banner_message();
        assert!(warning);
        assert!(banner.contains("Màu nhấn Windows"));
        assert!(banner.contains("chính sách Windows"));
    }

    #[test]
    fn pending_accent_allows_retrying_same_color() {
        let mut panel = Panel::new(true);
        let accent = Accent::from_words(
            [
                Some(0),
                Some(0xff_b9_32_12),
                None,
                None,
                Some(0xff_b9_32_12),
                None,
            ],
            None,
        );
        panel.draft = Some(0x12_32_b9);
        panel.view = Some(View {
            effective_color: Some(0x12_32_b9),
            rows: [
                row(Some(Value::Mode(Some(1))), None, false),
                row(Some(Value::Mode(Some(0))), None, false),
                row(Some(Value::Accent(accent)), None, true),
                row(Some(Value::Mode(None)), None, false),
            ],
        });
        assert!(panel.applies_color());
    }
}
