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

pub(super) fn opacity_at(offset: i32) -> u8 {
    let width = super::SLIDER_WIDTH;
    let span = i32::from(100 - MIN_OPACITY);
    MIN_OPACITY + ((offset.clamp(0, width) * span + width / 2) / width) as u8
}

pub(super) fn slider_offset(opacity: u8) -> i32 {
    let span = i32::from(100 - MIN_OPACITY);
    (i32::from(opacity.clamp(MIN_OPACITY, 100) - MIN_OPACITY) * super::SLIDER_WIDTH + span / 2)
        / span
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_uses_the_full_supported_range() {
        assert_eq!(opacity_at(-10), MIN_OPACITY);
        assert_eq!(opacity_at(super::super::SLIDER_WIDTH / 2), 60);
        assert_eq!(opacity_at(super::super::SLIDER_WIDTH + 10), 100);
        assert_eq!(slider_offset(MIN_OPACITY), 0);
        for opacity in MIN_OPACITY..=100 {
            assert_eq!(opacity_at(slider_offset(opacity)), opacity);
        }
    }
}
