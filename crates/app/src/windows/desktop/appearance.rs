use std::{fs, io};

use super::super::journal::directory;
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
            Self::Windows => super::super::registry::apps_dark(),
        }
    }
}

pub(super) fn load() -> (u8, Theme, bool) {
    let data = directory()
        .ok()
        .and_then(|dir| fs::read(dir.join(FILE)).ok());
    match data.as_deref() {
        Some([opacity @ MIN_OPACITY..=100, 0]) => (*opacity, Theme::Light, true),
        Some([opacity @ MIN_OPACITY..=100, 1]) => (*opacity, Theme::Dark, true),
        Some([opacity @ MIN_OPACITY..=100, 2]) => (*opacity, Theme::Windows, true),
        Some([opacity @ MIN_OPACITY..=100, 0, close]) => (*opacity, Theme::Light, *close != 0),
        Some([opacity @ MIN_OPACITY..=100, 1, close]) => (*opacity, Theme::Dark, *close != 0),
        Some([opacity @ MIN_OPACITY..=100, 2, close]) => (*opacity, Theme::Windows, *close != 0),
        _ => (100, Theme::Dark, true),
    }
}

pub(super) fn save(opacity: u8, theme: Theme, close_to_tray: bool) -> io::Result<()> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let temporary = dir.join(format!("appearance-{}.tmp", std::process::id()));
    fs::write(&temporary, [opacity, theme as u8, u8::from(close_to_tray)])?;
    fs::rename(temporary, dir.join(FILE))
}
