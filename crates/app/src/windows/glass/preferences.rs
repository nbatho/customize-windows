//! User preferences are independent of the live HWND recovery marks.
use crate::windows::journal;
use customize_windows_core::glass::Preferences;
use std::io::{self, Read};
use std::path::Path;

const FILE: &str = "glass-v1.bin";

fn read(path: &Path) -> io::Result<Preferences> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Err(e) => return Err(e),
    };
    let mut data = Vec::new();
    file.take(11).read_to_end(&mut data)?;
    Preferences::decode(&data)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Cấu hình kính mờ không hợp lệ."))
}

pub(in crate::windows) fn load() -> io::Result<Preferences> {
    read(&journal::directory()?.join(FILE))
}

pub(in crate::windows) fn save(prefs: Preferences) -> io::Result<()> {
    let (dir, _lock) = journal::open_lock("glass.lock")?;
    let data = prefs.encode();
    if Preferences::decode(&data) != Some(prefs) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    journal::write_verified(&dir.join(FILE), &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use customize_windows_core::glass::ExplorerMode;

    #[test]
    fn missing_preferences_are_off_and_corruption_never_enables_effects() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cw-glass-test-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let file = dir.join(FILE);
        assert_eq!(read(&file)?, Preferences::default());
        let saved = Preferences {
            explorer: ExplorerMode::Panes,
            notifications: true,
            radius: 24,
            ..Default::default()
        };
        // Isolated directory, only this test owns the file.
        journal::write_verified(&file, &saved.encode())?;
        assert_eq!(read(&file)?, saved);
        let off = Preferences {
            notifications: false,
            ..saved
        };
        journal::write_verified(&file, &off.encode())?;
        assert_eq!(read(&file)?, off);
        std::fs::write(&file, [0xff; 100])?;
        assert_eq!(read(&file).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::remove_file(file)?;
        std::fs::remove_dir(dir)
    }
}
