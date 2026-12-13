//! Shared Win32 panel state, worker dispatch, popup menus, and confirmation dialogs
//! for Registry-backed setting pages (Start and File Explorer).
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetWindowRect, IDYES, MB_DEFBUTTON2,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MF_CHECKED, MF_STRING, MessageBoxW,
    PostMessageW, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
};

use super::wide;

pub(super) trait Row<V> {
    fn value(&self) -> Option<V>;
    fn unavailable(&self) -> Option<&str>;
    fn restore(&self) -> bool;
    fn conflict(&self) -> bool;
    fn pending(&self) -> bool;
}

pub(super) struct OutcomeParts<const N: usize, R, C> {
    pub rows: Option<[R; N]>,
    pub message: String,
    pub failed: bool,
    pub conflict: Option<C>,
}

pub(super) trait Spec<const N: usize>: Sized {
    type Setting: Copy + Eq;
    type Value: Copy + Eq;
    type Row: Row<Self::Value> + Send + 'static;
    type Job: Send + 'static;
    type Conflict: Send + 'static;

    const ALL: [Self::Setting; N];
    const FINISHED_MESSAGE: u32;
    const UNSUPPORTED_MESSAGE: &'static str;
    const INTERRUPTED_MESSAGE: &'static str;

    fn index(setting: Self::Setting) -> usize;
    fn label(setting: Self::Setting) -> &'static str;
    fn supported(build: Option<WindowsBuild>) -> bool;
    fn execute(
        build: Option<WindowsBuild>,
        job: Self::Job,
    ) -> OutcomeParts<N, Self::Row, Self::Conflict>;
    fn read_job() -> Self::Job;
    fn apply_job(changes: Vec<(Self::Setting, Self::Value, Self::Value)>) -> Self::Job;
    fn restore_job() -> Self::Job;
    fn conflict_job(conflict: Self::Conflict) -> Self::Job;
}

type Worker<const N: usize, S> =
    JoinHandle<OutcomeParts<N, <S as Spec<N>>::Row, <S as Spec<N>>::Conflict>>;

pub(super) struct PanelState<const N: usize, S: Spec<N>> {
    build: Option<WindowsBuild>,
    pub supported: bool,
    pub rows: Option<[S::Row; N]>,
    pub draft: [Option<S::Value>; N],
    pub message: String,
    pub failed: bool,
    operation: Option<(bool, Worker<N, S>)>,
}

impl<const N: usize, S: Spec<N>> PanelState<N, S> {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        let supported = S::supported(build);
        Self {
            build,
            supported,
            rows: None,
            draft: [None; N],
            message: if supported {
                String::new()
            } else {
                S::UNSUPPORTED_MESSAGE.into()
            },
            failed: false,
            operation: None,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn row(&self, setting: S::Setting) -> Option<&S::Row> {
        self.rows.as_ref().map(|rows| &rows[S::index(setting)])
    }

    pub(super) fn current(&self, setting: S::Setting) -> Option<S::Value> {
        self.row(setting)?.value()
    }

    pub(super) fn shown(&self, setting: S::Setting) -> Option<S::Value> {
        self.draft[S::index(setting)].or_else(|| self.current(setting))
    }

    pub(super) fn editable(&self, setting: S::Setting) -> bool {
        self.supported
            && !self.busy()
            && self
                .row(setting)
                .is_some_and(|row| row.unavailable().is_none() && row.value().is_some())
    }

    pub(super) fn set_draft(&mut self, setting: S::Setting, next: S::Value) {
        let current = self.current(setting);
        self.draft[S::index(setting)] = (Some(next) != current).then_some(next);
        if self.failed {
            self.message.clear();
            self.failed = false;
        }
    }

    pub(super) fn pending_changes(&self) -> Vec<(S::Setting, S::Value, S::Value)> {
        S::ALL
            .into_iter()
            .filter_map(|setting| {
                let desired = self.draft[S::index(setting)]?;
                let current = self.current(setting)?;
                (desired != current).then_some((setting, current, desired))
            })
            .collect()
    }

    pub(super) fn can_apply(&self) -> bool {
        !self.busy() && !self.pending_changes().is_empty()
    }

    pub(super) fn can_restore(&self) -> bool {
        self.supported
            && !self.busy()
            && self
                .rows
                .as_ref()
                .is_some_and(|rows| rows.iter().any(Row::restore))
    }

    pub(super) fn saved_count(&self) -> usize {
        self.rows
            .as_ref()
            .map_or(0, |rows| rows.iter().filter(|row| row.restore()).count())
    }

    pub(super) fn details_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.message.is_empty() {
            lines.push(self.message.clone());
        }
        if let Some(rows) = &self.rows {
            for setting in S::ALL {
                let row = &rows[S::index(setting)];
                if let Some(reason) = row.unavailable() {
                    lines.push(format!("{}: {reason}", S::label(setting)));
                } else if row.conflict() {
                    lines.push(format!(
                        "{}: Đã thay đổi bên ngoài. Mốc vẫn được giữ.",
                        S::label(setting)
                    ));
                } else if row.pending() {
                    lines.push(format!(
                        "{}: Lần ghi trước chưa hoàn tất. Có thể thử khôi phục.",
                        S::label(setting)
                    ));
                }
            }
        }
        lines.join("\n")
    }

    pub(super) fn has_details(&self) -> bool {
        !self.details_text().is_empty()
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, S::read_job(), false)
    }

    pub(super) fn apply_pending(&mut self, window: HWND) -> bool {
        let changes = self.pending_changes();
        if changes.is_empty() {
            return false;
        }
        self.start(window, S::apply_job(changes), true)
    }

    pub(super) fn restore_saved(&mut self, window: HWND) -> bool {
        if !self.can_restore() {
            return false;
        }
        self.start(window, S::restore_job(), true)
    }

    pub(super) fn continue_conflict(&mut self, window: HWND, conflict: S::Conflict) -> bool {
        self.start(window, S::conflict_job(conflict), true)
    }

    fn start(&mut self, window: HWND, job: S::Job, clear_draft_on_ok: bool) -> bool {
        if !self.supported || self.busy() {
            return false;
        }
        let build = self.build;
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = S::execute(build, job);
            // SAFETY: The owning desktop window stays live until the worker completes.
            unsafe { PostMessageW(owner as HWND, S::FINISHED_MESSAGE, 0, 0) };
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

    pub(super) fn finish(&mut self) -> Option<S::Conflict> {
        let (clear_draft, worker) = self.operation.take()?;
        match worker.join() {
            Ok(result) => {
                self.rows = result.rows;
                if !result.message.is_empty() {
                    self.message = result.message;
                    self.failed = result.failed;
                } else if clear_draft {
                    self.message.clear();
                    self.failed = false;
                }
                if clear_draft && !result.failed {
                    self.draft = [None; N];
                }
                result.conflict
            }
            Err(_) => {
                self.rows = None;
                self.message = S::INTERRUPTED_MESSAGE.into();
                self.failed = true;
                None
            }
        }
    }
}

pub(super) fn pick_option<T: Copy + Eq>(
    window: HWND,
    button: HWND,
    options: &[(T, &str)],
    current: Option<T>,
    is_missing: bool,
) -> Option<T> {
    // SAFETY: Temporary popup menu resources are created and destroyed on this UI thread.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (index, &(value, label)) in options.iter().enumerate() {
            let mut flags = MF_STRING;
            if current == Some(value) || (is_missing && index == 0) {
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
        (chosen as usize)
            .checked_sub(1)
            .and_then(|index| options.get(index).map(|&(value, _)| value))
    }
}

pub(super) fn confirm_warning(window: HWND, title: *const u16, body: &str) -> bool {
    let text = wide(body);
    // SAFETY: UTF-16 body buffer and static title stay live until MessageBoxW returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            title,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

pub(super) fn show_details(window: HWND, title: *const u16, body: &str) {
    let text = wide(body);
    // SAFETY: UTF-16 body buffer and static title stay live until MessageBoxW returns.
    unsafe { MessageBoxW(window, text.as_ptr(), title, MB_OK | MB_ICONINFORMATION) };
}
