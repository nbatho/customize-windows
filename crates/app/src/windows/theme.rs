mod registry;
mod store;

use std::cell::Cell;
use std::io;

use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::theme::{self, Choice, Error, Records, Setting, Transaction, Value};
use windows_sys::w;

use crate::windows::shell::notify_shell;

pub(super) use registry::{
    accent_ramp, apps_dark, available, high_contrast, read as read_setting, write as write_setting,
};

pub(super) struct Row {
    pub value: Option<Value>,
    pub unavailable: Option<String>,
    pub restore: bool,
    pub pending: bool,
    pub conflict: bool,
}

pub(super) struct View {
    pub rows: [Row; Setting::ALL.len()],
    pub effective_color: Option<u32>,
}

pub(super) enum Job {
    Read,
    Apply(Setting, Value, Choice),
    ApplyConfirmed(Setting, Value, Choice),
    Restore(Setting),
    RestoreConfirmed(Setting, Value),
}

#[derive(Clone, Copy)]
pub(super) enum Conflict {
    Apply {
        setting: Setting,
        observed: Value,
        choice: Choice,
    },
    Restore {
        setting: Setting,
        observed: Value,
    },
}

pub(super) struct Outcome {
    pub view: Option<View>,
    pub message: String,
    pub failed: bool,
    pub conflict: Option<Conflict>,
}

pub(super) fn supported(build: Option<WindowsBuild>) -> bool {
    build.is_some_and(|build| matches!(build.build, 26200 | 26300))
        && super::native_x64().unwrap_or(false)
}

struct Locked {
    store: store::Store,
    wrote: Cell<bool>,
}

impl Transaction for Locked {
    fn read(&self, setting: Setting) -> io::Result<Value> {
        registry::read(setting)
    }

    fn write(&self, setting: Setting, current: Value, value: Value) -> io::Result<()> {
        registry::write(setting, current, value, &self.wrote)
    }

    fn save(&self, records: &Records) -> io::Result<()> {
        self.store.save(records).map_err(|error| {
            io::Error::other(format!("Không lưu và đọc lại được mốc chủ đề. {error}"))
        })
    }
}

pub(super) fn execute(job: Job) -> Outcome {
    let run = || -> io::Result<Outcome> {
        let locked = Locked {
            store: store::Store::open()?,
            wrote: Cell::new(false),
        };
        let mut records = locked.store.load()?;
        let mut conflict = None;
        let result: Result<&'static str, Error> = match job {
            Job::Read => Ok(""),
            Job::Apply(setting, shown, choice) => registry::available(setting)
                .map_err(Error::from)
                .and_then(|()| theme::apply(&locked, &mut records, setting, shown, choice))
                .map(|()| "Đã lưu và đọc lại cài đặt.")
                .map_err(|error| {
                    if let Error::Conflict(observed) = error {
                        conflict = Some(Conflict::Apply {
                            setting,
                            observed,
                            choice,
                        });
                    }
                    error
                }),
            Job::ApplyConfirmed(setting, expected, choice) => registry::available(setting)
                .map_err(Error::from)
                .and_then(|()| {
                    theme::apply_confirmed(&locked, &mut records, setting, expected, choice)
                })
                .map(|()| "Đã lưu và đọc lại cài đặt.")
                .map_err(|error| {
                    if let Error::Conflict(observed) = error {
                        conflict = Some(Conflict::Apply {
                            setting,
                            observed,
                            choice,
                        });
                    }
                    error
                }),
            Job::Restore(setting) => registry::available(setting)
                .map_err(Error::from)
                .and_then(|()| theme::restore(&locked, &mut records, setting))
                .map(|()| "Đã khôi phục và đọc lại cài đặt.")
                .map_err(|error| {
                    if let Error::Conflict(observed) = error {
                        conflict = Some(Conflict::Restore { setting, observed });
                    }
                    error
                }),
            Job::RestoreConfirmed(setting, expected) => registry::available(setting)
                .map_err(Error::from)
                .and_then(|()| theme::restore_confirmed(&locked, &mut records, setting, expected))
                .map(|()| "Đã khôi phục và đọc lại cài đặt.")
                .map_err(|error| {
                    if let Error::Conflict(observed) = error {
                        conflict = Some(Conflict::Restore { setting, observed });
                    }
                    error
                }),
        };
        if locked.wrote.get() {
            notify_shell(w!("ImmersiveColorSet"));
        }
        let records = locked.store.load()?;
        let view = View {
            effective_color: registry::effective_color(),
            rows: Setting::ALL.map(|setting| {
                let checked = registry::available(setting);
                let snapshot = locked.read(setting);
                let value = snapshot.as_ref().ok().copied();
                let record = records[setting as usize];
                Row {
                    value,
                    unavailable: checked
                        .err()
                        .or_else(|| snapshot.err())
                        .map(|error| error.to_string()),
                    restore: record.is_some(),
                    pending: record.is_some_and(|record| record.pending),
                    conflict: record
                        .zip(value)
                        .is_some_and(|(record, value)| record.conflicts(value)),
                }
            }),
        };
        let failed = result.is_err();
        let message = result
            .map(str::to_string)
            .unwrap_or_else(|error| error.to_string());
        Ok(Outcome {
            view: Some(view),
            message,
            failed,
            conflict,
        })
    };
    run().unwrap_or_else(|error| Outcome {
        view: None,
        message: format!("Không đọc được trạng thái chủ đề. {error}"),
        failed: true,
        conflict: None,
    })
}
