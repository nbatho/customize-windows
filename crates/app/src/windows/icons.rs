mod backend;
mod com;
mod store;
pub(super) mod system;

use std::io;
use std::path::{Path, PathBuf};

use customize_windows_core::icons::{Kind, Record, RestoreReport, SystemIcon};
use windows_sys::Win32::UI::Shell::Common::ITEMIDLIST;
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use self::backend::{extension, read, refresh, requested, target, validate_icon, write};
use self::com::Apartment;
use self::store::{Journal, Records};
pub(super) use self::system::{SystemEntry, SystemStatus};
use customize_windows_core::taskbar::WindowsBuild;

pub(super) fn pick_folder_apartment() -> io::Result<(Apartment, com::TaskMem<ITEMIDLIST>)> {
    Ok((Apartment::open()?, com::TaskMem(std::ptr::null_mut())))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub path: PathBuf,
    pub kind: Kind,
}

impl Item {
    fn verify(mut self) -> io::Result<Self> {
        self.path = target(&self.path, self.kind)?;
        Ok(self)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Applied,
    Reapply,
    Pending,
    Conflict,
    Missing,
}

pub(super) struct Entry {
    pub item: Item,
    pub icon: PathBuf,
    pub status: Status,
    pub icon_missing: bool,
}

pub(super) enum Job {
    Read,
    Select(Item),
    Import(PathBuf),
    Apply {
        item: Item,
        icon: PathBuf,
        reapply: bool,
    },
    Restore(Item),
    RestoreAll,
    Refresh(Item),
    ApplySystem {
        icon: SystemIcon,
        ico_path: PathBuf,
    },
    RestoreSystem(SystemIcon),
    RestoreAllSystem,
    RefreshSystem,
}

#[derive(Default)]
pub(super) struct Outcome {
    pub rows: Option<Vec<Entry>>,
    pub system_rows: Option<Vec<SystemEntry>>,
    pub selected: Option<Item>,
    pub imports: Option<Vec<PathBuf>>,
    pub detail: String,
    pub failed: bool,
}

pub(super) fn supported(build: Option<WindowsBuild>) -> bool {
    build.is_some_and(|build| matches!(build.build, 26200 | 26300))
        && super::native_x64().unwrap_or(false)
}

pub(super) fn execute(job: Job) -> Outcome {
    let mut output = Outcome::default();
    if let Err(error) = run(job, &mut output) {
        output.detail = error.to_string();
        output.failed = true;
    }
    output
}

fn run(job: Job, output: &mut Outcome) -> io::Result<()> {
    let _apartment = Apartment::open()?;
    if let Job::Import(folder) = job {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_file() && extension(&entry.path(), "ico") {
                if entries.len() == 256 {
                    return Err(io::Error::other("Mỗi thư mục nhập tối đa 256 tệp ICO."));
                }
                entries.push(entry.path());
            }
        }
        if entries.is_empty() {
            return Err(io::Error::other("Thư mục chưa có tệp ICO."));
        }
        entries.sort();
        output.detail = format!("Đã tìm thấy {} tệp ICO.", entries.len());
        output.imports = Some(entries);
        return Ok(());
    }
    let journal = Journal::open()?;
    let mut records = journal.read()?;
    let operation = match job {
        Job::Read => Ok(()),
        Job::Select(item) => {
            let item = item.verify()?;
            read(&item.path, item.kind)?;
            output.selected = Some(item);
            Ok(())
        }
        Job::Apply {
            item,
            icon,
            reapply,
        } => apply(&journal, &mut records, &item.verify()?, &icon, reapply)
            .map(|message| output.detail = message.into()),
        Job::Restore(item) => restore(&journal, &mut records, &item.verify()?)
            .map(|()| output.detail = "Đã khôi phục và đọc lại biểu tượng gốc.".into()),
        Job::RestoreAll => {
            let (report, first_failed) = restore_all(&journal, &mut records);
            output.detail = report.details();
            output.failed = !report.failures.is_empty();
            output.selected = first_failed;
            Ok(())
        }
        Job::Refresh(item) => {
            let path = target(&item.path, item.kind)?;
            refresh(&path)?;
            // SAFETY: SHCNE_ASSOCCHANGED with SHCNF_IDLIST requires two null
            // parameters and notifies the Shell to invalidate its icon cache.
            unsafe {
                SHChangeNotify(
                    SHCNE_ASSOCCHANGED as i32,
                    SHCNF_IDLIST,
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
            output.detail = "Đã yêu cầu Explorer làm mới. Start có thể cập nhật chậm.".into();
            Ok(())
        }
        Job::ApplySystem { icon, ico_path } => {
            let (entries, detail) = system::apply(icon, &ico_path)?;
            output.system_rows = Some(entries);
            output.detail = detail;
            return Ok(());
        }
        Job::RestoreSystem(icon) => {
            let (entries, detail) = system::restore(icon)?;
            output.system_rows = Some(entries);
            output.detail = detail;
            return Ok(());
        }
        Job::RestoreAllSystem => {
            let (entries, detail, failed) = system::restore_all()?;
            output.system_rows = Some(entries);
            output.detail = detail;
            output.failed = failed;
            return Ok(());
        }
        Job::RefreshSystem => {
            system::notify_icons_changed();
            output.system_rows = system::read_entries().ok();
            output.detail = "Đã yêu cầu Explorer làm mới bộ đệm biểu tượng hệ thống.".into();
            return Ok(());
        }
        Job::Import(_) => unreachable!(),
    };
    // The on-disk record is authoritative after a failed write or commit.
    output.rows = Some(rows(&journal.read()?));
    output.system_rows = system::read_entries().ok();
    operation
}

fn rows(records: &Records) -> Vec<Entry> {
    records
        .values()
        .map(|record| {
            let kind = record.expected.kind();
            let current = target(&record.path, kind).and_then(|path| read(&path, kind));
            let status = match current {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Status::Missing,
                Err(_) => Status::Conflict,
                Ok(current) if record.previous.is_some() && record.can_restore(&current) => {
                    Status::Pending
                }
                Ok(_) if record.previous.is_some() => Status::Conflict,
                Ok(current) if record.needs_reapply(&current) => Status::Reapply,
                Ok(current) if current == record.expected => Status::Applied,
                Ok(_) => Status::Conflict,
            };
            Entry {
                item: Item {
                    path: record.path.clone(),
                    kind,
                },
                icon: record.icon.clone(),
                status,
                icon_missing: !record.icon.is_file(),
            }
        })
        .collect()
}

fn apply(
    journal: &Journal,
    records: &mut Records,
    item: &Item,
    icon: &Path,
    reapply: bool,
) -> io::Result<&'static str> {
    let path = &item.path;
    let current = read(path, item.kind)?;
    let saved = records.get(path);
    let icon = if reapply {
        let saved = saved
            .filter(|record| record.needs_reapply(&current))
            .ok_or_else(|| io::Error::other("Shortcut không còn ở trạng thái cần áp dụng lại."))?;
        saved.icon.as_path()
    } else {
        if saved.is_some_and(|record| record.previous.is_some() || record.expected != current) {
            return Err(io::Error::other(
                "Mục đã đổi bên ngoài hoặc có lần ghi dở dang. Hãy làm mới danh sách rồi khôi phục hoặc áp dụng lại.",
            ));
        }
        icon
    };
    let icon = validate_icon(icon)?;
    let expected = requested(&current, &icon)?;
    if current == expected {
        return Ok("Mục đã dùng biểu tượng này.");
    }
    let original = saved
        .filter(|_| !reapply)
        .map_or_else(|| current.clone(), |record| record.original.clone());
    let has_record = Record {
        path: path.clone(),
        icon,
        original,
        expected,
        previous: Some(current),
    };
    change(journal, records, has_record, false)?;
    Ok("Đã áp dụng và đọc lại biểu tượng. Nếu hiển thị chậm, dùng Làm mới biểu tượng.")
}

fn restore(journal: &Journal, records: &mut Records, item: &Item) -> io::Result<()> {
    let path = &item.path;
    let current = read(path, item.kind)?;
    let record = records
        .get(path)
        .ok_or_else(|| io::Error::other("Mục chưa có mốc khôi phục."))?;
    if !record.can_restore(&current) {
        return Err(io::Error::other(
            "Mục đã đổi bên ngoài hoặc có xung đột. Mốc được giữ để kiểm tra lại.",
        ));
    }
    if current == record.original {
        records.remove(path);
        return journal.save(records);
    }
    let pending = Record {
        expected: record.original.clone(),
        previous: Some(current),
        ..record.clone()
    };
    change(journal, records, pending, true)
}

fn restore_all(journal: &Journal, records: &mut Records) -> (RestoreReport, Option<Item>) {
    let items: Vec<Item> = records
        .values()
        .map(|record| Item {
            path: record.path.clone(),
            kind: record.expected.kind(),
        })
        .collect();
    let mut report = RestoreReport {
        attempted: items.len(),
        restored: 0,
        failures: Vec::new(),
    };
    let mut first_failed = None;
    for item in items {
        let result = item
            .clone()
            .verify()
            .and_then(|verified| restore(journal, records, &verified));
        match result {
            Ok(()) => report.restored += 1,
            Err(error) => {
                if first_failed.is_none() {
                    first_failed = Some(item.clone());
                }
                report.failures.push((item.path, error.to_string()));
            }
        }
    }
    (report, first_failed)
}

fn change(
    journal: &Journal,
    records: &mut Records,
    mut record: Record,
    restoring: bool,
) -> io::Result<()> {
    let path = record.path.clone();
    let kind = record.expected.kind();
    let before = record
        .previous
        .as_ref()
        .ok_or_else(|| io::Error::other("Thiếu trạng thái trước thao tác."))?;
    let prior = records.get(&path).cloned();
    records.insert(path.clone(), record.clone());
    journal
        .save(records)
        .map_err(|error| io::Error::other(format!("Không lưu và đọc lại được mốc. {error}")))?;
    if read(&path, kind)? != *before {
        if let Some(prior) = prior {
            records.insert(path, prior);
        } else {
            records.remove(&path);
        }
        let _ = journal.save(records);
        return Err(io::Error::other(
            "Mục đã thay đổi trước khi ghi. Mốc vẫn còn.",
        ));
    }
    write(&path, before, &record.expected)
        .map_err(|error| io::Error::other(format!("Không ghi được mục. Mốc vẫn còn. {error}")))?;
    if read(&path, kind)? != record.expected {
        return Err(io::Error::other(
            "Đọc lại biểu tượng không khớp. Mốc vẫn còn.",
        ));
    }
    if restoring {
        records.remove(&path);
    } else {
        record.previous = None;
        records.insert(path.clone(), record);
    }
    journal.save(records)?;
    refresh(&path)
}
