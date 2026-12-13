use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::cursors::{Role, Snapshot};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetWindowRect, IDYES, MB_DEFBUTTON2,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MF_CHECKED, MF_STRING, MessageBoxW,
    PostMessageW, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
};
use windows_sys::w;

use crate::windows::cursors::{self, Conflict, Job, Outcome, View};

use super::{CURSORS_FINISHED, wide};

pub(super) const PICK_SCHEME: usize = 240;
pub(super) const PICK_ROLE: usize = 241;
pub(super) const PICK_FILE: usize = 242;
pub(super) const CLEAR_ROLE: usize = 243;
pub(super) const APPLY: usize = 244;
pub(super) const RESTORE: usize = 245;
pub(super) const DETAILS: usize = 246;
pub(super) const FEATURED_ROLES: [Role; 6] = [
    Role::Arrow,
    Role::Hand,
    Role::IBeam,
    Role::Wait,
    Role::Crosshair,
    Role::SizeAll,
];
pub(super) const ROLE_CARD_BASE: usize = 292;
pub(super) const ROLE_CARD_LAST: usize = ROLE_CARD_BASE + FEATURED_ROLES.len() - 1;
pub(super) const COMMANDS: &[usize] = &[
    PICK_SCHEME,
    PICK_ROLE,
    PICK_FILE,
    CLEAR_ROLE,
    APPLY,
    RESTORE,
    DETAILS,
    ROLE_CARD_BASE,
    ROLE_CARD_BASE + 1,
    ROLE_CARD_BASE + 2,
    ROLE_CARD_BASE + 3,
    ROLE_CARD_BASE + 4,
    ROLE_CARD_BASE + 5,
];

pub(super) struct Panel {
    pub supported: bool,
    pub view: Option<View>,
    pub selected_role: Role,
    pub draft: Option<Snapshot>,
    pub message: String,
    pub failed: bool,
    operation: Option<(bool, JoinHandle<Outcome>)>,
}

impl Panel {
    pub(super) fn new(supported: bool) -> Self {
        Self {
            supported,
            view: None,
            selected_role: Role::Arrow,
            draft: None,
            message: if supported {
                String::new()
            } else {
                "Trang Con trỏ chuột yêu cầu Windows 11 25H2 hoặc 26H2 x64.".into()
            },
            failed: false,
            operation: None,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn editable(&self, locked_by_pack: bool) -> bool {
        self.supported && !self.busy() && !locked_by_pack && self.view.is_some()
    }

    pub(super) fn shown(&self) -> Option<&Snapshot> {
        self.draft
            .as_ref()
            .or_else(|| self.view.as_ref().map(|view| &view.current))
    }

    pub(super) fn can_apply(&self, locked_by_pack: bool) -> bool {
        if !self.editable(locked_by_pack) {
            return false;
        }
        let (Some(draft), Some(view)) = (&self.draft, &self.view) else {
            return false;
        };
        *draft != view.current || view.pending
    }

    pub(super) fn can_restore(&self, locked_by_pack: bool) -> bool {
        self.editable(locked_by_pack) && self.view.as_ref().is_some_and(|view| view.restore)
    }

    pub(super) fn scheme_label(&self) -> String {
        let Some(snapshot) = self.shown() else {
            return "Đang đọc…".into();
        };
        match snapshot.scheme.as_deref() {
            Some(name) if !name.is_empty() => name.to_string(),
            _ if snapshot.custom_count() == 0 => "Mặc định Windows".into(),
            _ => "Tùy chỉnh".into(),
        }
    }

    pub(super) fn selected_role_path(&self) -> String {
        let Some(snapshot) = self.shown() else {
            return "Đang đọc…".into();
        };
        let path = snapshot.role_path(self.selected_role);
        if path.is_empty() {
            "Mặc định Windows".into()
        } else {
            path.to_string()
        }
    }

    pub(super) fn details_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.message.is_empty() {
            lines.push(self.message.clone());
        }
        if let Some(view) = &self.view {
            if view.conflict {
                lines.push(
                    "Con trỏ chuột đã thay đổi bên ngoài. Mốc khôi phục vẫn được giữ.".into(),
                );
            } else if view.pending {
                lines.push("Lần ghi trước chưa hoàn tất. Có thể thử khôi phục.".into());
            }
        }
        lines.join("\n")
    }

    pub(super) fn has_details(&self) -> bool {
        !self.details_text().is_empty()
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, Job::Read, false)
    }

    fn start(&mut self, window: HWND, job: Job, clear_draft_on_ok: bool) -> bool {
        if !self.supported || self.busy() {
            return false;
        }
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = cursors::execute(job);
            // SAFETY: The owning desktop window stays live until the worker completes.
            unsafe { PostMessageW(owner as HWND, CURSORS_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.operation = Some((clear_draft_on_ok, worker)),
            Err(error) => {
                self.message = error.to_string();
                self.failed = true;
            }
        }
        true
    }

    pub(super) fn finish(&mut self) -> Option<Conflict> {
        let (clear_draft, worker) = self.operation.take()?;
        match worker.join() {
            Ok(result) => {
                self.view = result.view;
                if !result.message.is_empty() {
                    self.message = result.message;
                    self.failed = result.failed;
                } else if clear_draft {
                    self.message.clear();
                    self.failed = false;
                }
                if clear_draft && !result.failed {
                    self.draft = None;
                }
                result.conflict
            }
            Err(_) => {
                self.view = None;
                self.message =
                    "Thao tác con trỏ chuột bị gián đoạn. Làm mới để kiểm tra mốc.".into();
                self.failed = true;
                None
            }
        }
    }

    pub(super) fn continue_conflict(&mut self, window: HWND, conflict: Conflict) -> bool {
        let job = match conflict {
            Conflict::Apply { observed, desired } => Job::ApplyConfirmed(*observed, *desired),
            Conflict::Restore { observed } => Job::RestoreConfirmed(*observed),
        };
        self.start(window, job, true)
    }

    pub(super) fn command(&mut self, window: HWND, button: HWND, id: usize, locked_by_pack: bool) {
        if id == DETAILS {
            let text = wide(&self.details_text());
            // SAFETY: The owner HWND and UTF-16 buffers stay live until MessageBoxW returns.
            unsafe {
                MessageBoxW(
                    window,
                    text.as_ptr(),
                    w!("Chi tiết con trỏ chuột"),
                    MB_OK | MB_ICONINFORMATION,
                )
            };
            return;
        }
        if !self.editable(locked_by_pack) {
            return;
        }
        match id {
            PICK_SCHEME => {
                let Some(view) = &self.view else { return };
                let current_name = self.scheme_label();
                if let Some(index) = pick_menu(
                    window,
                    button,
                    view.schemes
                        .iter()
                        .map(|scheme| (scheme.name.as_str(), scheme.name == current_name)),
                ) {
                    if let Some(scheme) = view.schemes.get(index) {
                        let next = scheme.to_snapshot();
                        self.draft = (next != view.current).then_some(next);
                        if self.failed {
                            self.message.clear();
                            self.failed = false;
                        }
                    }
                }
            }
            ROLE_CARD_BASE..=ROLE_CARD_LAST => {
                if let Some(&role) = FEATURED_ROLES.get(id - ROLE_CARD_BASE) {
                    self.selected_role = role;
                }
            }
            PICK_ROLE => {
                if let Some(index) = pick_menu(
                    window,
                    button,
                    Role::ALL
                        .into_iter()
                        .map(|role| (role.label(), role == self.selected_role)),
                ) {
                    if let Some(&role) = Role::ALL.get(index) {
                        self.selected_role = role;
                    }
                }
            }
            PICK_FILE => match pick_cursor_file(window) {
                Ok(Some(path)) => {
                    if let Some(base) = self.shown().cloned() {
                        let next = base.with_role(self.selected_role, path);
                        self.draft = self
                            .view
                            .as_ref()
                            .filter(|view| view.current != next)
                            .map(|_| next);
                        if self.failed {
                            self.message.clear();
                            self.failed = false;
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    self.message = error.to_string();
                    self.failed = true;
                }
            },
            CLEAR_ROLE => {
                if let Some(base) = self.shown().cloned() {
                    let next = base.with_role(self.selected_role, String::new());
                    self.draft = self
                        .view
                        .as_ref()
                        .filter(|view| view.current != next)
                        .map(|_| next);
                    if self.failed {
                        self.message.clear();
                        self.failed = false;
                    }
                }
            }
            APPLY => {
                if let (Some(view), Some(desired)) = (&self.view, self.draft.clone()) {
                    let shown = view.current.clone();
                    self.start(window, Job::Apply(shown, desired), true);
                }
            }
            RESTORE if self.can_restore(locked_by_pack) => {
                self.start(window, Job::Restore, true);
            }
            _ => {}
        }
    }
}

pub(super) fn confirm_conflict(window: HWND, conflict: &Conflict) -> bool {
    let (title, body) = match conflict {
        Conflict::Apply { .. } => (
            w!("Xác nhận ghi đè con trỏ chuột"),
            "Cài đặt con trỏ chuột đã thay đổi bên ngoài kể từ lần đọc hoặc áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows không?",
        ),
        Conflict::Restore { .. } => (
            w!("Xác nhận khôi phục con trỏ chuột"),
            "Cài đặt con trỏ chuột đã thay đổi bên ngoài kể từ lần áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows để đưa về mốc gốc không?",
        ),
    };
    let text = wide(body);
    // SAFETY: UTF-16 strings stay live until MessageBoxW returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            title,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

fn pick_menu<'a>(
    window: HWND,
    button: HWND,
    items: impl Iterator<Item = (&'a str, bool)>,
) -> Option<usize> {
    // SAFETY: Popup menu is created, tracked, and destroyed on the owning GUI thread.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (index, (label, checked)) in items.enumerate() {
            let mut flags = MF_STRING;
            if checked {
                flags |= MF_CHECKED;
            }
            let text = wide(label);
            AppendMenuW(menu, flags, index + 1, text.as_ptr());
        }
        let mut anchor = RECT::default();
        let chosen = if GetWindowRect(button, &mut anchor) != 0 {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                anchor.left,
                anchor.bottom,
                0,
                window,
                null_mut(),
            )
        } else {
            0
        };
        DestroyMenu(menu);
        (chosen as usize).checked_sub(1)
    }
}

fn pick_cursor_file(owner: HWND) -> io::Result<Option<String>> {
    let mut path = vec![0u16; 32_768];
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Con trỏ Windows (*.cur;*.ani)\0*.cur;*.ani\0"),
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
        return Ok(Some(
            OsString::from_wide(&path[..end])
                .to_string_lossy()
                .into_owned(),
        ));
    }
    // SAFETY: Reads the owning thread's common dialog error code.
    let error = unsafe { CommDlgExtendedError() };
    if error != 0 {
        return Err(io::Error::other(format!(
            "Không mở được hộp chọn tệp con trỏ ({error:#x})."
        )));
    }
    Ok(None)
}
