use std::io;
use std::path::PathBuf;

pub const MAX_ICON_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_INI_BYTES: usize = 256 * 1024;
pub const MAX_SHELL_PATH_UNITS: usize = 259;

pub fn check_shell_path_len(len: usize) -> io::Result<()> {
    if len > MAX_SHELL_PATH_UNITS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Đường dẫn vượt quá giới hạn 259 ký tự của Windows Shell.",
        ));
    }
    Ok(())
}

pub fn classify_shortcut_extension(extension: Option<&str>) -> Result<(), &'static str> {
    match extension {
        Some(ext) if ext.eq_ignore_ascii_case("lnk") => Ok(()),
        Some(ext)
            if [
                "exe",
                "dll",
                "msi",
                "msix",
                "appx",
                "appxbundle",
                "msixbundle",
            ]
            .iter()
            .any(|blocked| ext.eq_ignore_ascii_case(blocked)) =>
        {
            Err(
                "Không sửa biểu tượng bên trong tệp thực thi hoặc gói ứng dụng Store/MSIX. Hãy chọn hoặc tạo shortcut .lnk riêng của tài khoản.",
            )
        }
        _ => Err("Chọn tệp shortcut .lnk. Ứng dụng và gói MSIX có thể dùng shortcut riêng."),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub attempted: usize,
    pub restored: usize,
    pub failures: Vec<(PathBuf, String)>,
}

impl RestoreReport {
    pub fn summary(&self) -> String {
        if self.attempted == 0 {
            return "Chưa có mục nào có thể khôi phục.".into();
        }
        if self.failures.is_empty() {
            return format!(
                "Đã khôi phục tất cả {} mục về biểu tượng gốc.",
                self.restored
            );
        }
        format!(
            "Đã khôi phục {}/{} mục. {} mục lỗi (bấm Chi tiết để xem và thử lại).",
            self.restored,
            self.attempted,
            self.failures.len()
        )
    }

    pub fn details(&self) -> String {
        let mut lines = vec![self.summary()];
        for (path, reason) in &self.failures {
            lines.push(format!("- {}: {reason}", path.display()));
        }
        lines.join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shortcut,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: Vec<u16>,
    pub index: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ini {
    pub bytes: Vec<u8>,
    pub attributes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Image {
    Shortcut(Location),
    Folder { ini: Option<Ini>, read_only: bool },
}

impl Image {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Shortcut(_) => Kind::Shortcut,
            Self::Folder { .. } => Kind::Folder,
        }
    }

    fn between(&self, before: &Self, after: &Self) -> bool {
        match (self, before, after) {
            (
                Self::Folder {
                    ini: actual,
                    read_only,
                },
                Self::Folder {
                    ini: old,
                    read_only: old_flag,
                },
                Self::Folder {
                    ini: new,
                    read_only: new_flag,
                },
            ) => {
                if read_only != old_flag && read_only != new_flag {
                    return false;
                }
                match (actual, old, new) {
                    (Some(actual), Some(old), Some(new)) => {
                        (actual.bytes == old.bytes || actual.bytes == new.bytes)
                            && (actual.attributes == old.attributes
                                || actual.attributes == new.attributes)
                    }
                    _ => actual == old || actual == new,
                }
            }
            _ => self == before || self == after,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub path: PathBuf,
    pub icon: PathBuf,
    pub original: Image,
    pub expected: Image,
    pub previous: Option<Image>,
}

impl Record {
    pub fn can_restore(&self, current: &Image) -> bool {
        current == &self.original
            || self
                .previous
                .as_ref()
                .map_or(current == &self.expected, |before| {
                    current.between(before, &self.expected)
                })
    }

    pub fn needs_reapply(&self, current: &Image) -> bool {
        self.previous.is_none()
            && self.expected.kind() == Kind::Shortcut
            && current.kind() == Kind::Shortcut
            && current != &self.expected
    }
}

pub fn is_ico(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_ICON_BYTES || !bytes.starts_with(&[0, 0, 1, 0]) {
        return false;
    }
    let Some(count) = bytes.get(4..6) else {
        return false;
    };
    let count = u16::from_le_bytes([count[0], count[1]]) as usize;
    let directory_end = 6 + 16 * count;
    if !(1..=256).contains(&count) || directory_end > bytes.len() {
        return false;
    }
    bytes[6..directory_end].chunks_exact(16).all(|entry| {
        let number = |start| {
            u32::from_le_bytes([
                entry[start],
                entry[start + 1],
                entry[start + 2],
                entry[start + 3],
            ]) as usize
        };
        let length = number(8);
        let offset = number(12);
        if length == 0 || offset < directory_end {
            return false;
        }
        let Some(end) = offset.checked_add(length) else {
            return false;
        };
        let Some(payload) = bytes.get(offset..end) else {
            return false;
        };
        let is_png = payload.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        let is_dib = payload.len() >= 40
            && matches!(
                u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
                40 | 52 | 56 | 108 | 124
            );
        is_png || is_dib
    })
}

pub fn update_ini(input: &str, icon_path: &str) -> io::Result<String> {
    if input.contains('\0') || icon_path.contains(['\0', '\n', '\r', ',', '%']) {
        return Err(io::Error::other(
            "Đường dẫn hoặc nội dung desktop.ini không phù hợp.",
        ));
    }
    let mut output = String::new();
    let mut in_info = false;
    let mut found_info = false;
    let add_icon = |target: &mut String| {
        if !target.is_empty() && !target.ends_with('\n') {
            target.push_str("\r\n");
        }
        target.push_str("IconResource=");
        target.push_str(icon_path);
        target.push_str(",0\r\n");
    };
    for line in input.split_inclusive('\n') {
        let text = line.trim();
        if text.starts_with('[') && text.ends_with(']') {
            if in_info {
                add_icon(&mut output);
            }
            in_info = text.eq_ignore_ascii_case("[.ShellClassInfo]");
            if in_info && found_info {
                return Err(io::Error::other(
                    "desktop.ini chứa nhiều mục .ShellClassInfo.",
                ));
            }
            found_info |= in_info;
        }
        if in_info
            && text.split_once('=').is_some_and(|(key, _)| {
                ["IconResource", "IconFile", "IconIndex"]
                    .iter()
                    .any(|name| key.trim().eq_ignore_ascii_case(name))
            })
        {
            continue;
        }
        output.push_str(line);
    }
    if !found_info {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str("\r\n");
        }
        output.push_str("[.ShellClassInfo]\r\n");
    }
    if in_info || !found_info {
        add_icon(&mut output);
    }
    Ok(output)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SystemIcon {
    ThisPc,
    UserFiles,
    Network,
    RecycleBinEmpty,
    RecycleBinFull,
}

pub const SYSTEM_ICON_COUNT: usize = SystemIcon::ALL.len();

impl SystemIcon {
    pub const ALL: [Self; 5] = [
        Self::ThisPc,
        Self::UserFiles,
        Self::Network,
        Self::RecycleBinEmpty,
        Self::RecycleBinFull,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ThisPc => "This PC",
            Self::UserFiles => "Thư mục người dùng",
            Self::Network => "Mạng",
            Self::RecycleBinEmpty => "Thùng rác (trống)",
            Self::RecycleBinFull => "Thùng rác (đầy)",
        }
    }

    pub const fn clsid(self) -> &'static str {
        match self {
            Self::ThisPc => "{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            Self::UserFiles => "{59031A47-3F72-44A7-89C5-5595FE6B30EE}",
            Self::Network => "{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
            Self::RecycleBinEmpty | Self::RecycleBinFull => {
                "{645FF040-5081-101B-9F08-00AA002F954E}"
            }
        }
    }

    pub const fn value_name(self) -> &'static str {
        match self {
            Self::RecycleBinEmpty => "empty",
            Self::RecycleBinFull => "full",
            Self::ThisPc | Self::UserFiles | Self::Network => "",
        }
    }

    pub const fn subkey_path(self) -> &'static str {
        match self {
            Self::ThisPc => {
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID\\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\DefaultIcon"
            }
            Self::UserFiles => {
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID\\{59031A47-3F72-44A7-89C5-5595FE6B30EE}\\DefaultIcon"
            }
            Self::Network => {
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID\\{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}\\DefaultIcon"
            }
            Self::RecycleBinEmpty | Self::RecycleBinFull => {
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID\\{645FF040-5081-101B-9F08-00AA002F954E}\\DefaultIcon"
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegIconValue {
    pub expanded: bool,
    pub value: String,
}

pub type SystemIconValue = Option<RegIconValue>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemIconRecord {
    pub original: SystemIconValue,
    pub previous: SystemIconValue,
    pub intended: SystemIconValue,
    pub pending: bool,
}

pub type SystemIconRecords = [Option<SystemIconRecord>; SYSTEM_ICON_COUNT];

#[derive(Debug)]
pub enum SystemIconError {
    Io(io::Error),
    Conflict,
    Verification,
}

impl From<io::Error> for SystemIconError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub trait SystemIconTransaction {
    fn read(&self, icon: SystemIcon) -> io::Result<SystemIconValue>;
    fn write(&self, icon: SystemIcon, value: &SystemIconValue) -> io::Result<()>;
    fn save(&self, records: &SystemIconRecords) -> io::Result<()>;
}

pub fn system_icon_conflicts(record: &SystemIconRecord, current: &SystemIconValue) -> bool {
    *current != record.intended && (!record.pending || *current != record.previous)
}

fn persist_system_icon(
    backend: &impl SystemIconTransaction,
    records: &mut SystemIconRecords,
    icon: SystemIcon,
    record: Option<SystemIconRecord>,
) -> Result<(), SystemIconError> {
    let mut updated = records.clone();
    updated[icon as usize] = record;
    backend.save(&updated)?;
    *records = updated;
    Ok(())
}

pub fn apply_system_icon(
    backend: &impl SystemIconTransaction,
    records: &mut SystemIconRecords,
    icon: SystemIcon,
    desired_path: &str,
) -> Result<(), SystemIconError> {
    if desired_path.is_empty() || desired_path.contains(['\0', '\n', '\r', ',']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Đường dẫn tệp ICO không hợp lệ cho biểu tượng hệ thống.",
        )
        .into());
    }
    let desired = Some(RegIconValue {
        expanded: false,
        value: format!("{desired_path},0"),
    });
    let current = backend.read(icon)?;
    let prior = records[icon as usize].clone();
    if let Some(ref record) = prior {
        if system_icon_conflicts(record, &current) {
            return Err(SystemIconError::Conflict);
        }
    }
    if current != desired {
        let pending = SystemIconRecord {
            original: prior
                .as_ref()
                .map_or_else(|| current.clone(), |r| r.original.clone()),
            previous: current.clone(),
            intended: desired.clone(),
            pending: true,
        };
        persist_system_icon(backend, records, icon, Some(pending))?;
        let recheck = backend.read(icon)?;
        if recheck != current {
            let _ = persist_system_icon(backend, records, icon, prior);
            return Err(SystemIconError::Conflict);
        }
        backend.write(icon, &desired)?;
        if backend.read(icon)? != desired {
            return Err(SystemIconError::Verification);
        }
    }
    if let Some(mut record) = records[icon as usize].clone() {
        record.pending = false;
        record.previous = desired.clone();
        record.intended = desired.clone();
        if desired == record.original {
            persist_system_icon(backend, records, icon, None)?;
        } else {
            persist_system_icon(backend, records, icon, Some(record))?;
        }
    }
    Ok(())
}

pub fn restore_system_icon(
    backend: &impl SystemIconTransaction,
    records: &mut SystemIconRecords,
    icon: SystemIcon,
    force: bool,
) -> Result<(), SystemIconError> {
    let Some(record) = records[icon as usize].clone() else {
        return Ok(());
    };
    let current = backend.read(icon)?;
    if current == record.original {
        return persist_system_icon(backend, records, icon, None);
    }
    if !force && system_icon_conflicts(&record, &current) {
        return Err(SystemIconError::Conflict);
    }
    persist_system_icon(
        backend,
        records,
        icon,
        Some(SystemIconRecord {
            original: record.original.clone(),
            previous: current.clone(),
            intended: record.original.clone(),
            pending: true,
        }),
    )?;
    let recheck = backend.read(icon)?;
    if recheck != current {
        let _ = persist_system_icon(backend, records, icon, Some(record));
        return Err(SystemIconError::Conflict);
    }
    backend.write(icon, &record.original)?;
    if backend.read(icon)? != record.original {
        return Err(SystemIconError::Verification);
    }
    persist_system_icon(backend, records, icon, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_icon_keys_in_shell_class_info() {
        let ini = "; ghi chú\r\n[.shellclassinfo]\r\nInfoTip=Nhạc\r\nIconFile=old.ico\r\nIconIndex=4\r\n[ViewState]\r\nIconFile=keep\r\n";
        let result = update_ini(ini, "C:\\Ảnh\\nhạc.ico").unwrap();
        assert_eq!(
            result,
            "; ghi chú\r\n[.shellclassinfo]\r\nInfoTip=Nhạc\r\nIconResource=C:\\Ảnh\\nhạc.ico,0\r\n[ViewState]\r\nIconFile=keep\r\n"
        );
    }

    #[test]
    fn interrupted_folder_restore_accepts_only_its_own_old_and_new_values() {
        let folder = |value: u8, attributes: u32, read_only| Image::Folder {
            ini: Some(Ini {
                bytes: vec![value],
                attributes,
            }),
            read_only,
        };
        let old = folder(1, 0, false);
        let new = folder(2, 6, true);
        assert!(folder(2, 0, false).between(&old, &new));
        assert!(!folder(3, 6, true).between(&old, &new));
    }

    #[test]
    fn rejects_ico_entries_that_exceed_the_file() {
        let mut bytes = vec![0; 22 + 40];
        bytes[2] = 1;
        bytes[4] = 1;
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&22u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&40u32.to_le_bytes());
        assert!(is_ico(&bytes));
        bytes[14..18].copy_from_slice(&41u32.to_le_bytes());
        assert!(!is_ico(&bytes));
    }

    #[test]
    fn accepts_multi_size_dib_and_png_ico_and_rejects_corrupt_payloads() {
        let mut bytes = Vec::new();
        // ICONDIR: 2 entries (16x16 DIB + 256x256 PNG)
        bytes.extend_from_slice(&[0, 0, 1, 0, 2, 0]);
        let dib_offset = 6u32 + 16 * 2;
        let dib_len = 40u32;
        let png_offset = dib_offset + dib_len;
        let png_payload = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0];
        // Entry 1: 16x16 DIB
        bytes.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        bytes.extend_from_slice(&dib_len.to_le_bytes());
        bytes.extend_from_slice(&dib_offset.to_le_bytes());
        // Entry 2: 256x256 PNG (width=0, height=0)
        bytes.extend_from_slice(&[0, 0, 0, 0, 1, 0, 32, 0]);
        bytes.extend_from_slice(&(png_payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&png_offset.to_le_bytes());
        // Payloads
        let mut dib = vec![0u8; 40];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        bytes.extend_from_slice(&dib);
        bytes.extend_from_slice(&png_payload);
        assert!(is_ico(&bytes));

        // Corrupt PNG payload signature -> rejected
        let last_png = png_offset as usize;
        bytes[last_png] = b'X';
        assert!(!is_ico(&bytes));
    }

    #[test]
    fn blocks_executables_and_packages_and_enforces_shell_path_limit() {
        assert!(classify_shortcut_extension(Some("lnk")).is_ok());
        assert!(classify_shortcut_extension(Some("LNK")).is_ok());
        for blocked in ["exe", "DLL", "msix", "appx", "msi"] {
            assert!(
                classify_shortcut_extension(Some(blocked))
                    .unwrap_err()
                    .contains("shortcut .lnk")
            );
        }
        assert!(check_shell_path_len(MAX_SHELL_PATH_UNITS).is_ok());
        assert!(check_shell_path_len(MAX_SHELL_PATH_UNITS + 1).is_err());
    }

    #[test]
    fn restore_report_summarizes_partial_failures_for_retry() {
        let report = RestoreReport {
            attempted: 3,
            restored: 2,
            failures: vec![(
                PathBuf::from(r"C:\Users\demo\Desktop\locked.lnk"),
                "Shortcut ở chế độ chỉ đọc.".into(),
            )],
        };
        assert!(report.summary().contains("2/3"));
        assert!(report.summary().contains("1 mục lỗi"));
        let details = report.details();
        assert!(details.contains("locked.lnk"));
        assert!(details.contains("chỉ đọc"));
    }

    #[test]
    fn system_icon_transaction_preserves_missing_and_expand_sz_and_detects_conflicts() {
        use std::cell::RefCell;

        struct FakeSys {
            values: RefCell<[SystemIconValue; SYSTEM_ICON_COUNT]>,
            saved: RefCell<SystemIconRecords>,
            ignore_write: RefCell<bool>,
        }

        impl SystemIconTransaction for FakeSys {
            fn read(&self, icon: SystemIcon) -> io::Result<SystemIconValue> {
                Ok(self.values.borrow()[icon as usize].clone())
            }
            fn write(&self, icon: SystemIcon, value: &SystemIconValue) -> io::Result<()> {
                assert!(self.saved.borrow()[icon as usize].as_ref().unwrap().pending);
                if !*self.ignore_write.borrow() {
                    self.values.borrow_mut()[icon as usize] = value.clone();
                }
                Ok(())
            }
            fn save(&self, records: &SystemIconRecords) -> io::Result<()> {
                *self.saved.borrow_mut() = records.clone();
                Ok(())
            }
        }

        let initial_expand = Some(RegIconValue {
            expanded: true,
            value: "%SystemRoot%\\System32\\imageres.dll,-109".into(),
        });
        let fake = FakeSys {
            values: RefCell::new([None, initial_expand.clone(), None, None, None]),
            saved: RefCell::new(std::array::from_fn(|_| None)),
            ignore_write: RefCell::new(false),
        };
        let mut records = fake.saved.borrow().clone();

        // Missing -> custom -> second custom -> restore back to Missing
        apply_system_icon(&fake, &mut records, SystemIcon::ThisPc, r"C:\Icons\pc1.ico").unwrap();
        apply_system_icon(&fake, &mut records, SystemIcon::ThisPc, r"C:\Icons\pc2.ico").unwrap();
        assert_eq!(
            records[SystemIcon::ThisPc as usize]
                .as_ref()
                .unwrap()
                .original,
            None
        );
        restore_system_icon(&fake, &mut records, SystemIcon::ThisPc, false).unwrap();
        assert_eq!(fake.read(SystemIcon::ThisPc).unwrap(), None);
        assert!(records[SystemIcon::ThisPc as usize].is_none());

        // REG_EXPAND_SZ -> custom -> external edit -> conflict -> forced restore back to REG_EXPAND_SZ
        apply_system_icon(
            &fake,
            &mut records,
            SystemIcon::UserFiles,
            r"C:\Icons\user.ico",
        )
        .unwrap();
        fake.values.borrow_mut()[SystemIcon::UserFiles as usize] = Some(RegIconValue {
            expanded: false,
            value: r"C:\Other\ext.ico,0".into(),
        });
        assert!(matches!(
            restore_system_icon(&fake, &mut records, SystemIcon::UserFiles, false),
            Err(SystemIconError::Conflict)
        ));
        restore_system_icon(&fake, &mut records, SystemIcon::UserFiles, true).unwrap();
        assert_eq!(fake.read(SystemIcon::UserFiles).unwrap(), initial_expand);

        // Verification failure leaves pending record recoverable
        *fake.ignore_write.borrow_mut() = true;
        assert!(matches!(
            apply_system_icon(
                &fake,
                &mut records,
                SystemIcon::RecycleBinEmpty,
                r"C:\Icons\empty.ico"
            ),
            Err(SystemIconError::Verification)
        ));
        assert!(
            records[SystemIcon::RecycleBinEmpty as usize]
                .as_ref()
                .unwrap()
                .pending
        );
        *fake.ignore_write.borrow_mut() = false;
        restore_system_icon(&fake, &mut records, SystemIcon::RecycleBinEmpty, false).unwrap();
        assert_eq!(fake.read(SystemIcon::RecycleBinEmpty).unwrap(), None);
    }
}
