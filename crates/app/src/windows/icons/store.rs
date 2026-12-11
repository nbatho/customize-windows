use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

use customize_windows_core::icons::{Image, Ini, Location, MAX_INI_BYTES, Record};
use windows_sys::Win32::Foundation::MAX_PATH;

use super::backend::{INI_FLAGS, read_limited};
use crate::windows::journal::{directory, write_verified};

const MAX_RECORDS: u32 = 256;
const MAX_BYTES: usize = 16 * 1024 * 1024;

pub(super) struct Journal {
    path: PathBuf,
    _lock: File,
}

pub(super) type Records = BTreeMap<PathBuf, Record>;

impl Journal {
    pub(super) fn open() -> io::Result<Self> {
        Self::at(directory()?)
    }

    pub(super) fn at(directory: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        // An exclusive file share mode protects the read/write/verify sequence.
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(directory.join("icons.lock"))?;
        Ok(Self {
            path: directory.join("icons.bin"),
            _lock: lock,
        })
    }

    pub(super) fn read(&self) -> io::Result<Records> {
        match read_limited(&self.path, MAX_BYTES) {
            Ok(bytes) => decode(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error),
        }
    }

    pub(super) fn save(&self, records: &Records) -> io::Result<()> {
        let bytes = encode(records);
        if bytes.len() > MAX_BYTES || decode(&bytes)? != *records {
            return Err(invalid());
        }
        write_verified(&self.path, &bytes)
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục biểu tượng không hợp lệ.",
    )
}

fn number(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_le_bytes());
}

fn text(bytes: &mut Vec<u8>, value: &[u16]) {
    number(bytes, value.len() as u32);
    bytes.extend(value.iter().flat_map(|unit| unit.to_le_bytes()));
}

fn path(bytes: &mut Vec<u8>, path: &OsStr) {
    text(bytes, &path.encode_wide().collect::<Vec<_>>());
}

fn state(bytes: &mut Vec<u8>, image: &Image) {
    match image {
        Image::Shortcut(icon) => {
            bytes.push(0);
            text(bytes, &icon.path);
            bytes.extend(icon.index.to_le_bytes());
        }
        Image::Folder { ini, read_only } => {
            bytes.extend([1, u8::from(*read_only), u8::from(ini.is_some())]);
            if let Some(ini) = ini {
                number(bytes, ini.attributes);
                number(bytes, ini.bytes.len() as u32);
                bytes.extend_from_slice(&ini.bytes);
            }
        }
    }
}

fn encode(records: &Records) -> Vec<u8> {
    let mut bytes = b"CWI1".to_vec();
    number(&mut bytes, records.len() as u32);
    for record in records.values() {
        path(&mut bytes, record.path.as_os_str());
        path(&mut bytes, record.icon.as_os_str());
        state(&mut bytes, &record.original);
        state(&mut bytes, &record.expected);
        bytes.push(u8::from(record.previous.is_some()));
        if let Some(previous) = &record.previous {
            state(&mut bytes, previous);
        }
    }
    bytes
}

struct Reader<'a>(Cursor<&'a [u8]>);

impl Reader<'_> {
    fn fixed<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut data = [0; N];
        self.0.read_exact(&mut data).map_err(|_| invalid())?;
        Ok(data)
    }

    fn number(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.fixed()?))
    }

    fn flag(&mut self) -> io::Result<bool> {
        match self.fixed()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(invalid()),
        }
    }

    fn text(&mut self) -> io::Result<Vec<u16>> {
        let len = self.number()?;
        if len >= MAX_PATH {
            return Err(invalid());
        }
        let result: Vec<_> = (0..len)
            .map(|_| self.fixed().map(u16::from_le_bytes))
            .collect::<io::Result<_>>()?;
        if result.contains(&0) {
            return Err(invalid());
        }
        Ok(result)
    }

    fn path(&mut self) -> io::Result<PathBuf> {
        let path = PathBuf::from(OsString::from_wide(&self.text()?));
        if !path.is_absolute() {
            return Err(invalid());
        }
        Ok(path)
    }

    fn state(&mut self) -> io::Result<Image> {
        if !self.flag()? {
            return Ok(Image::Shortcut(Location {
                path: self.text()?,
                index: i32::from_le_bytes(self.fixed()?),
            }));
        }
        let read_only = self.flag()?;
        let ini = if self.flag()? {
            let attributes = self.number()?;
            let length = self.number()? as usize;
            if length > MAX_INI_BYTES || attributes & !INI_FLAGS != 0 {
                return Err(invalid());
            }
            let mut bytes = vec![0; length];
            self.0.read_exact(&mut bytes).map_err(|_| invalid())?;
            Some(Ini { bytes, attributes })
        } else {
            None
        };
        Ok(Image::Folder { ini, read_only })
    }
}

fn decode(bytes: &[u8]) -> io::Result<Records> {
    let mut reader = Reader(Cursor::new(bytes));
    if &reader.fixed::<4>()? != b"CWI1" {
        return Err(invalid());
    }
    let count = reader.number()?;
    if count > MAX_RECORDS {
        return Err(invalid());
    }
    let mut records = BTreeMap::new();
    for _ in 0..count {
        let path = reader.path()?;
        let icon = reader.path()?;
        let original = reader.state()?;
        let expected = reader.state()?;
        let previous = if reader.flag()? {
            Some(reader.state()?)
        } else {
            None
        };
        if expected.kind() != original.kind()
            || previous
                .as_ref()
                .is_some_and(|image| image.kind() != original.kind())
            || records
                .insert(
                    path.clone(),
                    Record {
                        path,
                        icon,
                        original,
                        expected,
                        previous,
                    },
                )
                .is_some()
        {
            return Err(invalid());
        }
    }
    if reader.0.position() != bytes.len() as u64 {
        return Err(invalid());
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_locks_exclusively_round_trips_pending_records_and_rejects_corruption()
    -> io::Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "customize-windows-icons-store-{}-{nonce}",
            std::process::id()
        ));
        let journal = Journal::at(dir.clone())?;
        assert!(Journal::at(dir.clone()).is_err());

        let folder = PathBuf::from(r"C:\Users\demo\Documents\Project");
        let icon = PathBuf::from(r"C:\Users\demo\Icons\custom.ico");
        let original = Image::Folder {
            ini: None,
            read_only: false,
        };
        let expected = Image::Folder {
            ini: Some(Ini {
                bytes:
                    b"[.ShellClassInfo]\r\nIconResource=C:\\Users\\demo\\Icons\\custom.ico,0\r\n"
                        .to_vec(),
                attributes: INI_FLAGS,
            }),
            read_only: true,
        };
        let mut records = BTreeMap::new();
        records.insert(
            folder.clone(),
            Record {
                path: folder,
                icon,
                original: original.clone(),
                expected,
                previous: Some(original),
            },
        );
        journal.save(&records)?;
        assert_eq!(journal.read()?, records);

        fs::write(dir.join("icons.bin"), b"CORRUPT")?;
        assert!(journal.read().is_err());

        drop(journal);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
