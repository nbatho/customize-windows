use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

pub(super) fn directory() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(path).join("CustomizeWindows"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Không tìm thấy LocalAppData"))
}

pub(super) fn open_lock(name: &str) -> io::Result<(PathBuf, File)> {
    let dir = directory()?;
    let lock = lock_in(&dir, name)?;
    Ok((dir, lock))
}

fn lock_in(dir: &Path, name: &str) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join(name))
}

// Raw Input and WinEvent registrations die with their owner. A leftover
// marker is never an instruction to subscribe again on startup.
pub(super) struct SessionMarker {
    path: PathBuf,
    _lock: File,
}

impl SessionMarker {
    pub(super) fn start<T>(
        feature: &str,
        subscribe: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<(T, Self)> {
        Self::start_in(&directory()?, feature, subscribe)
    }

    fn start_in<T>(
        dir: &Path,
        feature: &str,
        subscribe: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<(T, Self)> {
        let path = dir.join(format!("taskbar-{feature}-v1.txt"));
        let lock = lock_in(dir, &format!("taskbar-{feature}.lock")).map_err(checkpoint_error)?;
        write_verified(&path, format!("CWS1\n{feature}\n").as_bytes()).map_err(checkpoint_error)?;
        let marker = Self { path, _lock: lock };
        Ok((subscribe()?, marker))
    }
}

impl Drop for SessionMarker {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn checkpoint_error(error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("Không lưu hoặc xác minh được mốc khôi phục. {error}"),
    )
}

// Callers hold their journal's exclusive lock across the transaction.
pub(super) fn write_verified(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_and_check(path, bytes, |path| fs::read(path))
}

fn write_and_check(
    path: &Path,
    bytes: &[u8],
    read_back: impl FnOnce(&Path) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    // SAFETY: Both paths are NUL-terminated and remain valid through this
    // synchronous same-directory replacement. The exclusive lock is held.
    if unsafe {
        MoveFileExW(
            wide(&temp).as_ptr(),
            wide(path).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // Mốc phải đọc lại được trước khi ghi thay đổi đầu tiên (ca RV-15).
    if read_back(path)? != bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Mốc khôi phục đọc lại không khớp",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_requires_a_verified_marker_and_owns_its_lock() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cw-sub-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let name = "fast";
        let path = dir.join("taskbar-fast-v1.txt");
        let blocked = path.with_extension("tmp");
        fs::create_dir(&blocked)?;
        let forbidden = || -> io::Result<()> { panic!("subscription started without a marker") };
        assert!(SessionMarker::start_in(&dir, name, forbidden).is_err());
        fs::remove_dir(blocked)?;
        let (_, marker) = SessionMarker::start_in(&dir, name, || {
            assert_eq!(fs::read(&path)?, b"CWS1\nfast\n");
            Ok(())
        })?;
        assert!(SessionMarker::start_in(&dir, name, forbidden).is_err());
        drop(marker);
        assert!(!path.exists());
        assert!(
            SessionMarker::start_in(&dir, name, || Err::<(), _>(io::Error::other("hook"))).is_err()
        );
        assert!(!path.exists());
        fs::remove_file(dir.join("taskbar-fast.lock"))?;
        fs::remove_dir(dir)
    }

    #[test]
    fn unreadable_or_mismatched_checkpoint_fails_verification() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("cw-readback-{}.bin", std::process::id()));
        for result in [Err(io::ErrorKind::PermissionDenied.into()), Ok(vec![0])] {
            assert!(write_and_check(&path, b"pending", |_| result).is_err());
            assert_eq!(fs::read(&path)?, b"pending");
        }
        fs::remove_file(path)
    }
}
