//! Shared checkpoint-first transaction policy for Registry/AppBar setting modules.
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Value {
    Off,
    On,
    Missing,
    Number(u32),
}

impl Value {
    pub fn enabled(self) -> bool {
        self == Self::On
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Record {
    pub original: Value,
    pub previous: Value,
    pub intended: Value,
    pub pending: bool,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Conflict(Value),
    Verification,
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub trait SettingSpec: Copy + Eq {
    fn index(self) -> usize;
    fn accepts(self, value: Value) -> bool;
    fn invalid_message() -> &'static str;
}

pub trait Backend<S: SettingSpec, const N: usize> {
    fn read(&self, setting: S) -> io::Result<Value>;
    fn write(&self, setting: S, value: Value) -> io::Result<()>;
    fn save(&self, records: &[Option<Record>; N]) -> io::Result<()>;
}

fn persist<S: SettingSpec, const N: usize>(
    backend: &impl Backend<S, N>,
    records: &mut [Option<Record>; N],
    setting: S,
    record: Option<Record>,
) -> Result<(), Error> {
    let mut updated = *records;
    updated[setting.index()] = record;
    backend.save(&updated)?;
    *records = updated;
    Ok(())
}

pub fn conflicts(record: Record, current: Value) -> bool {
    current != record.intended && (!record.pending || current != record.previous)
}

pub fn apply<S: SettingSpec, const N: usize>(
    backend: &impl Backend<S, N>,
    records: &mut [Option<Record>; N],
    setting: S,
    expected: Value,
    desired: Value,
    confirmed: bool,
) -> Result<(), Error> {
    if !setting.accepts(desired) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, S::invalid_message()).into());
    }
    let current = backend.read(setting)?;
    let prior = records[setting.index()];
    if confirmed {
        if current != expected {
            return Err(Error::Conflict(current));
        }
    } else if (current != expected && current != desired)
        || prior.is_some_and(|record| conflicts(record, current))
    {
        return Err(Error::Conflict(current));
    }
    if current != desired {
        let pending = Record {
            original: prior.map_or(current, |record| record.original),
            previous: current,
            intended: desired,
            pending: true,
        };
        persist(backend, records, setting, Some(pending))?;
        let recheck = backend.read(setting)?;
        if recheck != current {
            let _ = persist(backend, records, setting, prior);
            return Err(Error::Conflict(recheck));
        }
        backend.write(setting, desired)?;
        if backend.read(setting)? != desired {
            return Err(Error::Verification);
        }
    }
    if let Some(mut record) = records[setting.index()] {
        record.pending = false;
        record.previous = desired;
        record.intended = desired;
        if desired == record.original {
            persist(backend, records, setting, None)?;
        } else {
            persist(backend, records, setting, Some(record))?;
        }
    }
    Ok(())
}

pub fn restore<S: SettingSpec, const N: usize>(
    backend: &impl Backend<S, N>,
    records: &mut [Option<Record>; N],
    setting: S,
    confirmed: Option<Value>,
) -> Result<(), Error> {
    let Some(record) = records[setting.index()] else {
        return Ok(());
    };
    let current = backend.read(setting)?;
    if current == record.original {
        return persist(backend, records, setting, None);
    }
    if let Some(expected) = confirmed {
        if current != expected {
            return Err(Error::Conflict(current));
        }
    } else if conflicts(record, current) {
        return Err(Error::Conflict(current));
    }
    persist(
        backend,
        records,
        setting,
        Some(Record {
            original: record.original,
            previous: current,
            intended: record.original,
            pending: true,
        }),
    )?;
    let recheck = backend.read(setting)?;
    if recheck != current {
        let _ = persist(backend, records, setting, Some(record));
        return Err(Error::Conflict(recheck));
    }
    backend.write(setting, record.original)?;
    if backend.read(setting)? != record.original {
        return Err(Error::Verification);
    }
    persist(backend, records, setting, None)
}
