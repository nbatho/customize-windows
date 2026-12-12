//! Transaction policy for the 17 Windows mouse cursor roles in HKCU\Control Panel\Cursors.
use std::array::from_fn;
use std::fmt;
use std::io;

pub const ROLE_COUNT: usize = 17;
pub const MAX_CURSOR_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_PATH_CHARS: usize = 259;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Arrow,
    Help,
    AppStarting,
    Wait,
    Crosshair,
    IBeam,
    NWPen,
    No,
    SizeNS,
    SizeWE,
    SizeNWSE,
    SizeNESW,
    SizeAll,
    UpArrow,
    Hand,
    Pin,
    Person,
}

impl Role {
    pub const ALL: [Self; ROLE_COUNT] = [
        Self::Arrow,
        Self::Help,
        Self::AppStarting,
        Self::Wait,
        Self::Crosshair,
        Self::IBeam,
        Self::NWPen,
        Self::No,
        Self::SizeNS,
        Self::SizeWE,
        Self::SizeNWSE,
        Self::SizeNESW,
        Self::SizeAll,
        Self::UpArrow,
        Self::Hand,
        Self::Pin,
        Self::Person,
    ];

    pub const fn registry_name(self) -> &'static str {
        match self {
            Self::Arrow => "Arrow",
            Self::Help => "Help",
            Self::AppStarting => "AppStarting",
            Self::Wait => "Wait",
            Self::Crosshair => "Crosshair",
            Self::IBeam => "IBeam",
            Self::NWPen => "NWPen",
            Self::No => "No",
            Self::SizeNS => "SizeNS",
            Self::SizeWE => "SizeWE",
            Self::SizeNWSE => "SizeNWSE",
            Self::SizeNESW => "SizeNESW",
            Self::SizeAll => "SizeAll",
            Self::UpArrow => "UpArrow",
            Self::Hand => "Hand",
            Self::Pin => "Pin",
            Self::Person => "Person",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Arrow => "Chọn thường (Arrow)",
            Self::Help => "Trợ giúp (Help)",
            Self::AppStarting => "Chạy nền (AppStarting)",
            Self::Wait => "Đang bận (Wait)",
            Self::Crosshair => "Chọn chính xác (Crosshair)",
            Self::IBeam => "Chọn văn bản (IBeam)",
            Self::NWPen => "Viết tay (NWPen)",
            Self::No => "Không khả dụng (No)",
            Self::SizeNS => "Đổi cỡ dọc (SizeNS)",
            Self::SizeWE => "Đổi cỡ ngang (SizeWE)",
            Self::SizeNWSE => "Đổi cỡ chéo 1 (SizeNWSE)",
            Self::SizeNESW => "Đổi cỡ chéo 2 (SizeNESW)",
            Self::SizeAll => "Di chuyển (SizeAll)",
            Self::UpArrow => "Chọn thay thế (UpArrow)",
            Self::Hand => "Chọn liên kết (Hand)",
            Self::Pin => "Chọn vị trí (Pin)",
            Self::Person => "Chọn người (Person)",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Snapshot {
    pub scheme: Option<String>,
    pub paths: [Option<String>; ROLE_COUNT],
}

impl Snapshot {
    pub fn from_scheme(name: impl Into<String>, paths: [String; ROLE_COUNT]) -> Self {
        Self {
            scheme: Some(name.into()),
            paths: paths.map(Some),
        }
    }

    pub fn windows_default() -> Self {
        Self {
            scheme: Some(String::new()),
            paths: from_fn(|_| Some(String::new())),
        }
    }

    pub fn role_path(&self, role: Role) -> &str {
        self.paths[role as usize].as_deref().unwrap_or("")
    }

    pub fn with_role(&self, role: Role, path: String) -> Self {
        let mut next = self.clone();
        next.scheme = Some(String::new());
        next.paths[role as usize] = Some(path);
        next
    }

    pub fn custom_count(&self) -> usize {
        self.paths
            .iter()
            .filter(|entry| entry.as_deref().is_some_and(|path| !path.is_empty()))
            .count()
    }

    pub fn between(&self, previous: &Self, intended: &Self) -> bool {
        let scheme_ok = self.scheme == previous.scheme || self.scheme == intended.scheme;
        scheme_ok
            && (0..ROLE_COUNT).all(|index| {
                self.paths[index] == previous.paths[index]
                    || self.paths[index] == intended.paths[index]
            })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scheme {
    pub name: String,
    pub paths: [String; ROLE_COUNT],
}

impl Scheme {
    /// Parses a comma-separated cursor scheme list from Windows Registry.
    pub fn parse(name: String, raw: &str) -> Self {
        let mut parts = raw.split(',');
        let paths = from_fn(|_| parts.next().unwrap_or("").trim().to_string());
        Self { name, paths }
    }

    pub fn to_snapshot(&self) -> Snapshot {
        Snapshot::from_scheme(self.name.clone(), self.paths.clone())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub original: Snapshot,
    pub previous: Snapshot,
    pub intended: Snapshot,
    pub pending: bool,
}

impl Record {
    pub fn conflicts(&self, actual: &Snapshot) -> bool {
        if *actual == self.intended {
            return false;
        }
        if !self.pending {
            return true;
        }
        !actual.between(&self.previous, &self.intended)
    }
}

pub trait Transaction {
    fn read(&self) -> io::Result<Snapshot>;
    fn write(&self, target: &Snapshot) -> io::Result<()>;
    fn save(&self, record: Option<&Record>) -> io::Result<()>;
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Conflict(Box<Snapshot>),
    Verification,
    NoRecord,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Conflict(_) => f.write_str(
                "Con trỏ chuột đã thay đổi bên ngoài. Giá trị hiện tại và mốc được giữ.",
            ),
            Self::Verification => {
                f.write_str("Đọc lại không khớp bộ con trỏ vừa ghi. Mốc vẫn còn để thử lại.")
            }
            Self::NoRecord => f.write_str("Chưa có mốc khôi phục cho con trỏ chuột."),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn validate_cursor_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Ok(());
    }
    if path.starts_with("\\\\") {
        return Err("Không dùng tệp con trỏ trên đường dẫn mạng (UNC).".into());
    }
    if path.encode_utf16().count() > MAX_PATH_CHARS {
        return Err("Đường dẫn tệp con trỏ vượt quá giới hạn 259 ký tự của Windows.".into());
    }
    let lower = path.to_ascii_lowercase();
    if !(lower.ends_with(".cur") || lower.ends_with(".ani")) {
        return Err("Chỉ hỗ trợ tệp con trỏ định dạng .cur hoặc .ani.".into());
    }
    Ok(())
}

pub fn validate_cursor_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("Tệp con trỏ rỗng.".into());
    }
    if bytes.len() > MAX_CURSOR_BYTES {
        return Err("Tệp con trỏ vượt quá giới hạn 8 MiB.".into());
    }
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".cur") {
        if bytes.len() < 6 {
            return Err("Tệp .cur không đúng định dạng.".into());
        }
        let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
        let kind = u16::from_le_bytes([bytes[2], bytes[3]]);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]);
        if reserved != 0 || kind != 2 || count == 0 {
            return Err("Đầu tệp .cur không hợp lệ.".into());
        }
        let directory_end = 6usize.saturating_add(usize::from(count).saturating_mul(16));
        if bytes.len() < directory_end {
            return Err("Tệp .cur bị cắt ngắn.".into());
        }
        return Ok(());
    }
    if lower.ends_with(".ani") {
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"ACON" {
            return Err("Đầu tệp .ani không hợp lệ (yêu cầu RIFF/ACON).".into());
        }
        return Ok(());
    }
    Err("Chỉ hỗ trợ tệp con trỏ định dạng .cur hoặc .ani.".into())
}

pub fn apply(
    backend: &impl Transaction,
    record: &mut Option<Record>,
    shown: &Snapshot,
    desired: Snapshot,
) -> Result<(), Error> {
    apply_with(backend, record, shown, desired, None)
}

pub fn apply_confirmed(
    backend: &impl Transaction,
    record: &mut Option<Record>,
    expected: &Snapshot,
    desired: Snapshot,
) -> Result<(), Error> {
    apply_with(backend, record, expected, desired, Some(expected))
}

fn apply_with(
    backend: &impl Transaction,
    record: &mut Option<Record>,
    shown: &Snapshot,
    desired: Snapshot,
    confirmed: Option<&Snapshot>,
) -> Result<(), Error> {
    let current = backend.read()?;
    let prior = record.clone();
    if let Some(expected) = confirmed {
        if current != *expected {
            return Err(Error::Conflict(Box::new(current)));
        }
    } else if current != *shown || prior.as_ref().is_some_and(|item| item.conflicts(&current)) {
        return Err(Error::Conflict(Box::new(current)));
    }
    let original = prior
        .as_ref()
        .map_or_else(|| current.clone(), |item| item.original.clone());
    if current == desired {
        if prior
            .as_ref()
            .is_none_or(|item| !item.pending && !item.conflicts(&current))
        {
            return Ok(());
        }
        let saved = (original != desired).then_some(Record {
            original,
            previous: current.clone(),
            intended: current,
            pending: false,
        });
        backend.save(saved.as_ref())?;
        *record = saved;
        return Ok(());
    }
    let pending = Record {
        original: original.clone(),
        previous: current.clone(),
        intended: desired.clone(),
        pending: true,
    };
    backend.save(Some(&pending))?;
    *record = Some(pending);

    let rechecked = backend.read()?;
    if rechecked != current {
        let _ = backend.save(prior.as_ref());
        *record = prior;
        return Err(Error::Conflict(Box::new(rechecked)));
    }

    backend.write(&desired)?;
    if backend.read()? != desired {
        return Err(Error::Verification);
    }

    let final_record = (desired != original).then_some(Record {
        original,
        previous: desired.clone(),
        intended: desired,
        pending: false,
    });
    backend.save(final_record.as_ref())?;
    *record = final_record;
    Ok(())
}

pub fn restore(backend: &impl Transaction, record: &mut Option<Record>) -> Result<(), Error> {
    restore_with(backend, record, None)
}

pub fn restore_confirmed(
    backend: &impl Transaction,
    record: &mut Option<Record>,
    expected: &Snapshot,
) -> Result<(), Error> {
    restore_with(backend, record, Some(expected))
}

fn restore_with(
    backend: &impl Transaction,
    record: &mut Option<Record>,
    confirmed: Option<&Snapshot>,
) -> Result<(), Error> {
    let Some(prior) = record.clone() else {
        return Err(Error::NoRecord);
    };
    let current = backend.read()?;
    if current == prior.original {
        backend.save(None)?;
        *record = None;
        return Ok(());
    }
    if let Some(expected) = confirmed {
        if current != *expected {
            return Err(Error::Conflict(Box::new(current)));
        }
    } else if prior.conflicts(&current) {
        return Err(Error::Conflict(Box::new(current)));
    }

    let pending = Record {
        original: prior.original.clone(),
        previous: current.clone(),
        intended: prior.original.clone(),
        pending: true,
    };
    backend.save(Some(&pending))?;
    *record = Some(pending);

    let rechecked = backend.read()?;
    if rechecked != current {
        let _ = backend.save(Some(&prior));
        *record = Some(prior);
        return Err(Error::Conflict(Box::new(rechecked)));
    }

    backend.write(&prior.original)?;
    if backend.read()? != prior.original {
        return Err(Error::Verification);
    }
    backend.save(None)?;
    *record = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Fake {
        value: RefCell<Snapshot>,
        saved: RefCell<Option<Record>>,
        ignore_write: Cell<bool>,
        fail_save: Cell<bool>,
        race_after_save: RefCell<Option<Snapshot>>,
    }

    impl Fake {
        fn new(value: Snapshot) -> Self {
            Self {
                value: RefCell::new(value),
                saved: RefCell::new(None),
                ignore_write: Cell::new(false),
                fail_save: Cell::new(false),
                race_after_save: RefCell::new(None),
            }
        }
    }

    impl Transaction for Fake {
        fn read(&self) -> io::Result<Snapshot> {
            Ok(self.value.borrow().clone())
        }

        fn write(&self, target: &Snapshot) -> io::Result<()> {
            assert!(self.saved.borrow().as_ref().unwrap().pending);
            if !self.ignore_write.get() {
                *self.value.borrow_mut() = target.clone();
            }
            Ok(())
        }

        fn save(&self, record: Option<&Record>) -> io::Result<()> {
            if self.fail_save.get() {
                return Err(io::Error::other("disk unavailable"));
            }
            *self.saved.borrow_mut() = record.cloned();
            if let Some(raced) = self.race_after_save.borrow_mut().take() {
                *self.value.borrow_mut() = raced;
            }
            Ok(())
        }
    }

    #[test]
    fn preserves_missing_baseline_across_multiple_applies_and_restores() {
        let initial = Snapshot::default();
        let backend = Fake::new(initial.clone());
        let mut record = None;

        let first = initial.with_role(Role::Arrow, "C:\\Cursors\\a.cur".into());
        apply(&backend, &mut record, &initial, first.clone()).unwrap();
        let second = first.with_role(Role::Hand, "C:\\Cursors\\h.ani".into());
        apply(&backend, &mut record, &first, second.clone()).unwrap();

        assert_eq!(record.as_ref().unwrap().original, initial);
        restore(&backend, &mut record).unwrap();
        assert_eq!(*backend.value.borrow(), initial);
        assert!(record.is_none());
        assert!(backend.saved.borrow().is_none());
    }

    #[test]
    fn detects_external_change_and_allows_confirmed_restore() {
        let initial = Snapshot::windows_default();
        let backend = Fake::new(initial.clone());
        let mut record = None;

        let applied = initial.with_role(Role::Arrow, "C:\\Cursors\\arrow.cur".into());
        apply(&backend, &mut record, &initial, applied.clone()).unwrap();

        let external = applied.with_role(Role::Wait, "C:\\Cursors\\wait.ani".into());
        *backend.value.borrow_mut() = external.clone();

        assert!(matches!(
            restore(&backend, &mut record),
            Err(Error::Conflict(ref seen)) if **seen == external
        ));
        restore_confirmed(&backend, &mut record, &external).unwrap();
        assert_eq!(*backend.value.borrow(), initial);
        assert!(record.is_none());
    }

    #[test]
    fn interrupted_partial_write_remains_recoverable_without_conflict() {
        let initial = Snapshot::windows_default();
        let backend = Fake::new(initial.clone());
        let mut record = None;
        let desired = initial
            .with_role(Role::Arrow, "C:\\Cursors\\a.cur".into())
            .with_role(Role::Hand, "C:\\Cursors\\h.cur".into());
        backend.ignore_write.set(true);
        assert!(matches!(
            apply(&backend, &mut record, &initial, desired.clone()),
            Err(Error::Verification)
        ));
        // Simulate crash after writing only Arrow but not Hand.
        let partial = initial.with_role(Role::Arrow, "C:\\Cursors\\a.cur".into());
        *backend.value.borrow_mut() = partial;
        backend.ignore_write.set(false);
        restore(&backend, &mut record).unwrap();
        assert_eq!(*backend.value.borrow(), initial);
    }

    #[test]
    fn validates_cur_and_ani_headers_and_rejects_unc_and_corrupt_files() {
        assert!(validate_cursor_path("").is_ok());
        assert!(validate_cursor_path("C:\\Cursors\\arrow.cur").is_ok());
        assert!(validate_cursor_path("\\\\server\\share\\arrow.cur").is_err());
        assert!(validate_cursor_path("C:\\Cursors\\arrow.ico").is_err());

        let mut valid_cur = vec![0u8; 22];
        valid_cur[2] = 2; // CUR type
        valid_cur[4] = 1; // 1 image
        assert!(validate_cursor_bytes("a.cur", &valid_cur).is_ok());
        valid_cur[2] = 1; // ICO, not CUR
        assert!(validate_cursor_bytes("a.cur", &valid_cur).is_err());

        let valid_ani = b"RIFF\x24\x00\x00\x00ACONanih";
        assert!(validate_cursor_bytes("b.ani", valid_ani).is_ok());
        assert!(validate_cursor_bytes("b.ani", b"RIFF\x04\x00\x00\x00WAVE").is_err());
    }

    #[test]
    fn parses_windows_cursor_scheme_strings_with_missing_trailing_roles() {
        let scheme = Scheme::parse(
            "Windows Black".into(),
            "%SystemRoot%\\cursors\\arrow_r.cur,%SystemRoot%\\cursors\\help_r.cur",
        );
        assert_eq!(scheme.paths[0], "%SystemRoot%\\cursors\\arrow_r.cur");
        assert_eq!(scheme.paths[1], "%SystemRoot%\\cursors\\help_r.cur");
        assert_eq!(scheme.paths[15], "");
        assert_eq!(scheme.paths[16], "");
    }
}
