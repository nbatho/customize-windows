use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

use customize_windows_core::theme::{Accent, Record, Records, Setting, Value};

use crate::windows::journal::{directory, write_verified};

pub(super) struct Store {
    path: PathBuf,
    _lock: File,
}

const MAX_BYTES: u64 = 1024;

impl Store {
    pub(super) fn open() -> io::Result<Self> {
        Self::open_in(directory()?)
    }

    fn open_in(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        // The exclusive lock covers reading, writing, verifying and saving.
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(dir.join("theme.lock"))?;
        Ok(Self {
            path: dir.join("theme.bin"),
            _lock: lock,
        })
    }

    pub(super) fn load(&self) -> io::Result<Records> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok([None; Setting::ALL.len()]);
            }
            Err(error) => return Err(error),
        };
        let mut data = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_BYTES {
            return Err(invalid());
        }
        decode(&data)
    }

    pub(super) fn save(&self, records: &Records) -> io::Result<()> {
        let mut data = b"CWH2".to_vec();
        for record in records {
            data.push(match record {
                None => 0,
                Some(record) if record.pending => 2,
                Some(_) => 1,
            });
            if let Some(record) = record {
                for value in [record.original, record.previous, record.intended] {
                    encode_value(&mut data, value);
                }
            }
        }
        if decode(&data)? != *records {
            return Err(invalid());
        }
        write_verified(&self.path, &data)
    }
}

fn encode_optional<const N: usize>(data: &mut Vec<u8>, value: Option<[u8; N]>) {
    if let Some(value) = value {
        data.push(1);
        data.extend(value);
    } else {
        data.push(0);
    }
}

fn encode_value(data: &mut Vec<u8>, value: Value) {
    match value {
        Value::Mode(mode) => encode_optional(data, mode.map(u32::to_le_bytes)),
        Value::Accent(accent) => {
            for word in accent.words() {
                encode_optional(data, word.map(u32::to_le_bytes));
            }
            encode_optional(data, accent.palette);
        }
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục chủ đề không hợp lệ.",
    )
}

fn flags(input: &mut &[u8]) -> io::Result<u8> {
    let (&flag, rest) = input.split_first().ok_or_else(invalid)?;
    *input = rest;
    Ok(flag)
}

fn optional<const N: usize>(input: &mut &[u8]) -> io::Result<Option<[u8; N]>> {
    match flags(input)? {
        0 => Ok(None),
        1 => {
            let (value, rest) = input.split_first_chunk().ok_or_else(invalid)?;
            *input = rest;
            Ok(Some(*value))
        }
        _ => Err(invalid()),
    }
}

fn value(input: &mut &[u8], setting: Setting) -> io::Result<Value> {
    if setting == Setting::Accent {
        let mut words = [None; 6];
        for word in &mut words {
            *word = optional(input)?.map(u32::from_le_bytes);
        }
        if !matches!(words[0], None | Some(0 | 1)) {
            return Err(invalid());
        }
        Ok(Value::Accent(Accent::from_words(words, optional(input)?)))
    } else {
        let mode = optional(input)?.map(u32::from_le_bytes);
        if !matches!(mode, None | Some(0 | 1)) {
            return Err(invalid());
        }
        Ok(Value::Mode(mode))
    }
}

fn decode(data: &[u8]) -> io::Result<Records> {
    let (mut input, count) = if let Some(rest) = data.strip_prefix(b"CWH2") {
        (rest, Setting::ALL.len())
    } else if let Some(rest) = data.strip_prefix(b"CWH1") {
        (rest, 3)
    } else {
        return Err(invalid());
    };
    let mut records = [None; Setting::ALL.len()];
    for (record, setting) in records.iter_mut().zip(Setting::ALL).take(count) {
        let flag = flags(&mut input)?;
        if !matches!(flag, 0..=2) {
            return Err(invalid());
        }
        if flag != 0 {
            *record = Some(Record {
                original: value(&mut input, setting)?,
                previous: value(&mut input, setting)?,
                intended: value(&mut input, setting)?,
                pending: flag == 2,
            });
        }
    }
    if !input.is_empty() {
        return Err(invalid());
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_readback_preserves_missing_keys_and_binary_palette() {
        let original = Value::Accent(Accent::from_words(
            [Some(1), None, Some(9), None, None, None],
            None,
        ));
        let intended = Value::Accent(Accent::from_words([Some(0); 6], Some([202; 32])));
        let mut bytes = b"CWH1".to_vec();
        bytes.extend([0, 0, 2]);
        for value in [original, original, intended] {
            encode_value(&mut bytes, value);
        }
        let decoded = decode(&bytes).unwrap();
        assert_eq!(
            decoded,
            [
                None,
                None,
                Some(Record {
                    original,
                    previous: original,
                    intended,
                    pending: true
                }),
                None,
            ]
        );
        bytes.pop();
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn store_locks_exclusively_and_rejects_corrupted_checkpoint() -> io::Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "customize-windows-theme-store-{}-{nonce}",
            std::process::id()
        ));
        let store = Store::open_in(dir.clone())?;
        assert!(Store::open_in(dir.clone()).is_err());
        let records = [
            Some(Record {
                original: Value::Mode(None),
                previous: Value::Mode(None),
                intended: Value::Mode(Some(0)),
                pending: true,
            }),
            None,
            None,
            Some(Record {
                original: Value::Mode(Some(0)),
                previous: Value::Mode(Some(0)),
                intended: Value::Mode(Some(1)),
                pending: false,
            }),
        ];
        store.save(&records)?;
        assert_eq!(store.load()?, records);
        fs::write(dir.join("theme.bin"), b"BROKEN")?;
        assert!(store.load().is_err());
        drop(store);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
