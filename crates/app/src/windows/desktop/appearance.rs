use std::{fs, io};

use super::super::taskbar_settings::directory;
use super::MIN_OPACITY;

const FILE: &str = "appearance-v1.bin";

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Theme {
    Light,
    Dark,
    Windows,
}

impl Theme {
    pub(super) fn dark(self) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::Windows => super::super::theme::apps_dark(),
        }
    }
}

pub(super) fn load() -> (u8, Theme) {
    let data = directory()
        .ok()
        .and_then(|dir| fs::read(dir.join(FILE)).ok());
    match data.as_deref() {
        Some([opacity @ MIN_OPACITY..=100, 0]) => (*opacity, Theme::Light),
        Some([opacity @ MIN_OPACITY..=100, 1]) => (*opacity, Theme::Dark),
        Some([opacity @ MIN_OPACITY..=100, 2]) => (*opacity, Theme::Windows),
        _ => (82, Theme::Light),
    }
}

pub(super) fn save(opacity: u8, theme: Theme) -> io::Result<()> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let temporary = dir.join(format!("appearance-{}.tmp", std::process::id()));
    fs::write(&temporary, [opacity, theme as u8])?;
    fs::rename(temporary, dir.join(FILE))
}
