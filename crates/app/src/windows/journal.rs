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
    fs::create_dir_all(&dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join(name))?;
    Ok((dir, lock))
}

// Callers hold their journal's exclusive lock across the transaction.
pub(super) fn write_verified(path: &Path, bytes: &[u8]) -> io::Result<()> {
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
    if fs::read(path)? != bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Mốc khôi phục đọc lại không khớp",
        ));
    }
    Ok(())
}
