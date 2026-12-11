use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

use customize_windows_core::wallpaper::{
    Checkpoint, Layout, Position, Scope, Slideshow, Source, State,
};

use super::com::MAX_ITEMS;
use crate::windows::journal::{directory, write_verified};

const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub(super) struct Journal {
    path: PathBuf,
    // The file is shared across processes in this user profile, including
    // different desktop sessions. Windows releases the lock on process exit.
    _lock: File,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Record {
    pub fallback: bool,
    pub checkpoint: Checkpoint,
}

impl Journal {
    pub(super) fn open() -> io::Result<Self> {
        Self::open_in(directory()?)
    }

    fn open_in(directory: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&directory)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(directory.join("wallpaper.lock"))?;
        Ok(Self {
            path: directory.join("wallpaper.bin"),
            _lock: lock,
        })
    }

    pub(super) fn read(&self) -> io::Result<Option<Record>> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid());
        }
        Record::decode(&bytes).map(Some)
    }

    pub(super) fn save(&self, record: &Record) -> io::Result<()> {
        let bytes = record.encode();
        if bytes.len() as u64 > MAX_BYTES || Record::decode(&bytes)? != *record {
            return Err(invalid());
        }
        write_verified(&self.path, &bytes)
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        fs::remove_file(&self.path)
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục hình nền không hợp lệ.",
    )
}

fn push_number(bytes: &mut Vec<u8>, number: u32) {
    bytes.extend(number.to_le_bytes());
}

fn push_text(bytes: &mut Vec<u8>, text: Option<&[u16]>) {
    let Some(text) = text else {
        push_number(bytes, u32::MAX);
        return;
    };
    push_number(bytes, text.len() as u32);
    for unit in text {
        bytes.extend(unit.to_le_bytes());
    }
}

fn push_state(bytes: &mut Vec<u8>, state: &State) {
    bytes.push(state.layout.position as u8);
    push_number(bytes, state.color);
    push_text(bytes, state.layout.style.as_deref());
    push_text(bytes, state.layout.tile.as_deref());
    match &state.source {
        Source::Solid => bytes.push(0),
        Source::Pictures(pictures) => {
            bytes.push(1);
            push_number(bytes, pictures.len() as u32);
            for (id, path) in pictures {
                push_text(bytes, Some(&id.encode_wide().collect::<Vec<_>>()));
                push_text(
                    bytes,
                    Some(&path.as_os_str().encode_wide().collect::<Vec<_>>()),
                );
            }
        }
        Source::Slideshow(slide) => {
            bytes.push(2);
            push_number(bytes, slide.interval);
            bytes.push(u8::from(slide.shuffle));
            push_number(bytes, slide.items.len() as u32);
            for path in &slide.items {
                push_text(
                    bytes,
                    Some(&path.as_os_str().encode_wide().collect::<Vec<_>>()),
                );
            }
        }
    }
}

struct Reader<'a>(Cursor<&'a [u8]>);

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut value = [0; N];
        self.0.read_exact(&mut value).map_err(|_| invalid())?;
        Ok(value)
    }

    fn byte(&mut self) -> io::Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn number(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn text(&mut self) -> io::Result<Option<Vec<u16>>> {
        match self.number()? {
            u32::MAX => Ok(None),
            n if n < 32768 => {
                let value: Vec<_> = (0..n)
                    .map(|_| self.array().map(u16::from_le_bytes))
                    .collect::<io::Result<_>>()?;
                if value.contains(&0) {
                    return Err(invalid());
                }
                Ok(Some(value))
            }
            _ => Err(invalid()),
        }
    }

    fn string(&mut self) -> io::Result<OsString> {
        Ok(OsString::from_wide(
            &self.text()?.filter(|s| !s.is_empty()).ok_or_else(invalid)?,
        ))
    }

    fn count(&mut self) -> io::Result<usize> {
        let count = self.number()? as usize;
        if (1..=MAX_ITEMS).contains(&count) {
            return Ok(count);
        }
        Err(invalid())
    }

    fn state(&mut self) -> io::Result<State> {
        let position = *Position::ALL
            .get(self.byte()? as usize)
            .ok_or_else(invalid)?;
        let color = self.number()?;
        let style = self.text()?;
        let tile = self.text()?;
        let source = match self.byte()? {
            0 => Source::Solid,
            1 => {
                let mut pictures = BTreeMap::new();
                for _ in 0..self.count()? {
                    if pictures
                        .insert(self.string()?, self.string()?.into())
                        .is_some()
                    {
                        return Err(invalid());
                    }
                }
                Source::Pictures(pictures)
            }
            2 => {
                let interval = self.number()?;
                let shuffle = match self.byte()? {
                    0 => false,
                    1 => true,
                    _ => return Err(invalid()),
                };
                let mut items = Vec::new();
                for _ in 0..self.count()? {
                    items.push(PathBuf::from(self.string()?));
                }
                Source::Slideshow(Slideshow {
                    items,
                    interval,
                    shuffle,
                })
            }
            _ => return Err(invalid()),
        };
        if color > 0x00ff_ffff {
            return Err(invalid());
        }
        Ok(State {
            source,
            color,
            layout: Layout {
                position,
                style,
                tile,
            },
        })
    }
}

impl Record {
    fn encode(&self) -> Vec<u8> {
        let mut bytes = b"CWW1".to_vec();
        let record = &self.checkpoint;
        bytes.push(
            u8::from(record.scope.source)
                | (u8::from(record.scope.layout) << 1)
                | (u8::from(record.scope.color) << 2)
                | (u8::from(record.pending) << 3)
                | (u8::from(self.fallback) << 4),
        );
        push_state(&mut bytes, &record.original);
        push_state(&mut bytes, &record.last);
        push_number(
            &mut bytes,
            record
                .picture_targets
                .as_ref()
                .map_or(0, |ids| ids.len() as u32),
        );
        if let Some(ids) = &record.picture_targets {
            for id in ids {
                push_text(&mut bytes, Some(&id.encode_wide().collect::<Vec<_>>()));
            }
        }
        bytes
    }

    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut reader = Reader(Cursor::new(bytes));
        if &reader.array::<4>()? != b"CWW1" {
            return Err(invalid());
        }
        let flags = reader.byte()?;
        if flags & !31 != 0 || flags & 7 == 0 {
            return Err(invalid());
        }
        let original = reader.state()?;
        let last = reader.state()?;
        let count = reader.number()? as usize;
        let picture_targets = if count == 0 {
            None
        } else {
            if count > MAX_ITEMS || flags & 1 == 0 {
                return Err(invalid());
            }
            let mut ids = BTreeSet::new();
            for _ in 0..count {
                if !ids.insert(reader.string()?) {
                    return Err(invalid());
                }
            }
            if !matches!((&original.source, &last.source),
                (Source::Pictures(original), Source::Pictures(last))
                    if ids.iter().all(|id| original.contains_key(id) && last.contains_key(id)))
            {
                return Err(invalid());
            }
            Some(ids)
        };
        if reader.0.position() != bytes.len() as u64 {
            return Err(invalid());
        }
        Ok(Self {
            fallback: flags & 16 != 0,
            checkpoint: Checkpoint {
                original,
                last,
                picture_targets,
                scope: Scope {
                    source: flags & 1 != 0,
                    layout: flags & 2 != 0,
                    color: flags & 4 != 0,
                },
                pending: flags & 8 != 0,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_missing_layout_values_and_non_unicode_paths() {
        let original = State {
            source: Source::Pictures(BTreeMap::from([(
                "display".into(),
                PathBuf::from(OsString::from_wide(&[0xd800])),
            )])),
            color: 42,
            layout: Layout {
                position: Position::Fill,
                style: None,
                tile: Some(Vec::new()),
            },
        };
        let mut last = original.clone();
        last.source = Source::Slideshow(Slideshow {
            items: vec!["C:/ảnh".into()],
            interval: 60000,
            shuffle: true,
        });
        let record = Record {
            fallback: false,
            checkpoint: Checkpoint {
                original,
                last,
                pending: true,
                picture_targets: None,
                scope: Scope {
                    source: true,
                    layout: true,
                    color: true,
                },
            },
        };
        let bytes = record.encode();
        assert_eq!(Record::decode(&bytes).unwrap(), record);
        assert!(Record::decode(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn journal_locks_exclusively_and_rejects_corrupted_checkpoint() -> io::Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "customize-windows-wallpaper-store-{}-{nonce}",
            std::process::id()
        ));
        let journal = Journal::open_in(dir.clone())?;
        assert!(Journal::open_in(dir.clone()).is_err());
        let state = State {
            source: Source::Pictures(BTreeMap::from([(
                "display".into(),
                PathBuf::from(r"C:\wall.bmp"),
            )])),
            color: 0x0011_2233,
            layout: Layout {
                position: Position::Fill,
                style: None,
                tile: None,
            },
        };
        let record = Record {
            fallback: true,
            checkpoint: Checkpoint {
                original: state.clone(),
                last: state,
                pending: true,
                picture_targets: Some(BTreeSet::from(["display".into()])),
                scope: Scope {
                    source: true,
                    layout: false,
                    color: false,
                },
            },
        };
        journal.save(&record)?;
        assert_eq!(journal.read()?, Some(record));
        fs::write(dir.join("wallpaper.bin"), b"CORRUPT")?;
        assert!(journal.read().is_err());
        journal.clear()?;
        assert_eq!(journal.read()?, None);
        drop(journal);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
