use std::{fs, io};

use super::super::taskbar_settings::directory;
use super::MIN_OPACITY;

const FILE: &str = "appearance-v1.bin";

pub(super) fn load() -> (u8, bool) {
    let data = directory()
        .ok()
        .and_then(|dir| fs::read(dir.join(FILE)).ok());
    match data.as_deref() {
        Some([opacity @ MIN_OPACITY..=100, dark @ 0..=1]) => (*opacity, *dark != 0),
        _ => (82, false),
    }
}

pub(super) fn save(opacity: u8, dark: bool) -> io::Result<()> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let temporary = dir.join(format!("appearance-{}.tmp", std::process::id()));
    fs::write(&temporary, [opacity, u8::from(dark)])?;
    fs::rename(temporary, dir.join(FILE))
}
