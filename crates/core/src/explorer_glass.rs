//! Contract between the application and the DLL that draws glass inside
//! Explorer. Both sides are built from the same workspace, the version in the
//! message name keeps an older DLL that Explorer still holds from answering.
use crate::glass::TINTS;

pub const DLL: &str = "customize_explorer_glass.dll";
pub const EXPORT: &std::ffi::CStr = c"ExplorerGlassHook";
pub const MESSAGE: &str = "CustomizeWindows.ExplorerGlass.v1";
/// Second parameter of every message. Anything else is ignored.
pub const MAGIC: isize = 0x4357_4547;
/// Saved material of a frame, stored as `BACKDROP_BASE + original` on its HWND.
pub const BACKDROP_BASE: usize = 0x43574000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Attach to the frame, or change the tint of an attached one.
    Attach {
        tint: u8,
        owner: u32,
    },
    Query,
    Detach,
    /// Internal: look for new, moved or removed panes.
    Scan,
    /// Internal: the application ended without detaching.
    OwnerLost {
        owner: u32,
    },
}

impl Command {
    pub fn encode(self) -> usize {
        let (id, tint, owner) = match self {
            Self::Attach { tint, owner } => (1, tint, owner),
            Self::Query => (2, 0, 0),
            Self::Detach => (3, 0, 0),
            Self::Scan => (4, 0, 0),
            Self::OwnerLost { owner } => (5, 0, owner),
        };
        id | usize::from(tint) << 8 | (owner as usize) << 32
    }

    pub fn decode(word: usize) -> Option<Self> {
        let [id, tint, 0, 0, owner @ ..] = (word as u64).to_le_bytes() else {
            return None;
        };
        let owner = u32::from_le_bytes(owner);
        let command = match id {
            1 if TINTS.contains(&tint) && owner != 0 => Self::Attach { tint, owner },
            2 => Self::Query,
            3 => Self::Detach,
            4 => Self::Scan,
            5 if owner != 0 => Self::OwnerLost { owner },
            _ => return None,
        };
        (command.encode() == word).then_some(command)
    }
}

/// Answer to every command an attached frame handles. Zero means that nothing
/// is attached, which is also what Explorer answers to an unknown message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub lists: u8,
    pub trees: u8,
    /// At least one paint was replaced before it reached the window.
    pub captured: bool,
    /// At least one paint had to be corrected on the window afterwards.
    pub corrected: bool,
    /// At least one pane had no recognizable background and stayed opaque.
    pub opaque: bool,
}

const ANSWER: u64 = 0x4743 << 48;

impl Status {
    pub fn encode(self) -> usize {
        (ANSWER
            | u64::from(self.lists)
            | u64::from(self.trees) << 8
            | u64::from(self.captured) << 16
            | u64::from(self.corrected) << 17
            | u64::from(self.opaque) << 18) as usize
    }

    pub fn decode(word: usize) -> Option<Self> {
        let word64 = word as u64;
        let status = Self {
            lists: word64 as u8,
            trees: (word64 >> 8) as u8,
            captured: word64 >> 16 & 1 != 0,
            corrected: word64 >> 17 & 1 != 0,
            opaque: word64 >> 18 & 1 != 0,
        };
        (status.encode() == word).then_some(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_answers_round_trip_and_reject_noise() {
        for command in [
            Command::Attach {
                tint: 50,
                owner: 4242,
            },
            Command::Attach {
                tint: 0,
                owner: u32::MAX,
            },
            Command::Query,
            Command::Detach,
            Command::Scan,
            Command::OwnerLost { owner: 7 },
        ] {
            assert_eq!(Command::decode(command.encode()), Some(command));
            assert_eq!(Command::decode(command.encode() | 1 << 16), None);
        }
        for word in [0, 6, 1, 1 | 51 << 8 | 1 << 32, 2 | 1 << 32, 5] {
            assert_eq!(Command::decode(word), None);
        }
        let status = Status {
            lists: 2,
            trees: 1,
            captured: true,
            corrected: false,
            opaque: true,
        };
        assert_eq!(Status::decode(status.encode()), Some(status));
        assert_eq!(
            Status::decode(Status::default().encode()),
            Some(Status::default())
        );
        for word in [0, 1, usize::MAX] {
            assert_eq!(Status::decode(word), None);
        }
    }
}
