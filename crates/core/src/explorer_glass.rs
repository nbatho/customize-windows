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
        /// Also show glass below New, Sort and View.
        bar: bool,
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
        let (id, tint, owner, bar) = match self {
            Self::Attach { tint, owner, bar } => (1, tint, owner, bar),
            Self::Query => (2, 0, 0, false),
            Self::Detach => (3, 0, 0, false),
            Self::Scan => (4, 0, 0, false),
            Self::OwnerLost { owner } => (5, 0, owner, false),
        };
        id | usize::from(tint) << 8 | usize::from(bar) << 16 | (owner as usize) << 32
    }

    pub fn decode(word: usize) -> Option<Self> {
        let [id, tint, bar @ 0..=1, 0, owner @ ..] = (word as u64).to_le_bytes() else {
            return None;
        };
        let owner = u32::from_le_bytes(owner);
        let command = match id {
            1 if TINTS.contains(&tint) && owner != 0 => Self::Attach {
                tint,
                owner,
                bar: bar != 0,
            },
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
    /// A pane with pictures arrived without alpha, only its shapes are known.
    pub flat: bool,
    /// The command bar shows glass.
    pub bar: bool,
}

const ANSWER: u64 = 0x4743 << 48;

impl Status {
    pub fn encode(self) -> usize {
        (ANSWER
            | u64::from(self.lists)
            | u64::from(self.trees) << 8
            | u64::from(self.captured) << 16
            | u64::from(self.corrected) << 17
            | u64::from(self.opaque) << 18
            | u64::from(self.flat) << 19
            | u64::from(self.bar) << 20) as usize
    }

    pub fn decode(word: usize) -> Option<Self> {
        let word64 = word as u64;
        let status = Self {
            lists: word64 as u8,
            trees: (word64 >> 8) as u8,
            captured: word64 >> 16 & 1 != 0,
            corrected: word64 >> 17 & 1 != 0,
            opaque: word64 >> 18 & 1 != 0,
            flat: word64 >> 19 & 1 != 0,
            bar: word64 >> 20 & 1 != 0,
        };
        (status.encode() == word).then_some(status)
    }
}

/// Elements that give the command bar its solid background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPart {
    /// The grid behind everything.
    Root,
    /// A toolbar on top of it.
    Commands,
}

fn is(units: &[u16], text: &str) -> bool {
    // Called for every element Explorer creates. Most differ in length.
    units.len() == text.len() && units.iter().copied().eq(text.bytes().map(u16::from))
}

/// The control that contains the grid.
pub fn bar_control(kind: &[u16]) -> bool {
    [
        "FileExplorerExtensions.CommandBarControl",
        "FileExplorerExtensions.CommandBarControl_Wave1",
    ]
    .iter()
    .any(|name| is(kind, name))
}

/// `inside` tells that the parent is a `bar_control`.
pub fn bar_part(kind: &[u16], name: &[u16], inside: bool) -> Option<BarPart> {
    if is(kind, "Microsoft.UI.Xaml.Controls.Grid") {
        (inside || is(name, "CommandBarControlRootGrid")).then_some(BarPart::Root)
    } else if is(kind, "Microsoft.UI.Xaml.Controls.CommandBar") {
        ["FileExplorerCommandBar", "FileExplorerSecondaryCommandBar"]
            .iter()
            .any(|text| is(name, text))
            .then_some(BarPart::Commands)
    } else {
        None
    }
}

/// The glass of the panes as a Windows.UI.Color: A, R, G, B in memory and not
/// premultiplied. `ground` is the pane's own background.
pub fn bar_color(ground: u32, tint: u8) -> u32 {
    let gray = ground as u8;
    let alpha = (u32::from(tint.min(100)) * 255 / 100) as u8;
    u32::from_le_bytes([alpha, gray, gray, gray])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_backgrounds_of_the_command_bar_are_selected() {
        let utf16 = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let part = |kind: &str, name: &str, inside| bar_part(&utf16(kind), &utf16(name), inside);
        let grid = "Microsoft.UI.Xaml.Controls.Grid";
        let bar = "Microsoft.UI.Xaml.Controls.CommandBar";
        assert_eq!(
            part(grid, "CommandBarControlRootGrid", false),
            Some(BarPart::Root)
        );
        assert_eq!(part(grid, "", true), Some(BarPart::Root));
        assert_eq!(
            part(bar, "FileExplorerCommandBar", false),
            Some(BarPart::Commands)
        );
        for (kind, name, inside) in [
            (grid, "", false),
            (grid, "NavigationBarControlGrid", false),
            (grid, "CommandBarControlRootGrid2", false),
            (bar, "", true),
            (
                "Windows.UI.Xaml.Controls.Grid",
                "CommandBarControlRootGrid",
                true,
            ),
        ] {
            assert_eq!(part(kind, name, inside), None, "{kind}#{name}");
        }
        assert!(bar_control(&utf16(
            "FileExplorerExtensions.CommandBarControl_Wave1"
        )));
        assert!(!bar_control(&utf16(
            "FileExplorerExtensions.NavigationBarControl"
        )));
    }

    #[test]
    fn the_bar_has_the_strength_of_the_panes_below() {
        for tint in TINTS {
            let [a, r, g, b] = bar_color(0x00ffffff, tint).to_le_bytes();
            assert_eq!([r, g, b], [255; 3]);
            let pane = crate::glass_mask::material(255, tint) >> 24;
            assert!(u32::from(a).abs_diff(pane) <= 1, "{tint}");
        }
        assert_eq!(bar_color(0x00191919, 0).to_le_bytes()[0], 0);
    }

    #[test]
    fn commands_and_answers_round_trip_and_reject_noise() {
        for command in [
            Command::Attach {
                tint: 50,
                owner: 4242,
                bar: true,
            },
            Command::Attach {
                tint: 0,
                owner: u32::MAX,
                bar: false,
            },
            Command::Query,
            Command::Detach,
            Command::Scan,
            Command::OwnerLost { owner: 7 },
        ] {
            assert_eq!(Command::decode(command.encode()), Some(command));
            assert_eq!(Command::decode(command.encode() | 1 << 17), None);
            assert_eq!(Command::decode(command.encode() | 1 << 24), None);
        }
        for word in [0, 6, 1, 1 | 51 << 8 | 1 << 32, 2 | 1 << 32, 2 | 1 << 16, 5] {
            assert_eq!(Command::decode(word), None);
        }
        let status = Status {
            lists: 2,
            trees: 1,
            captured: true,
            corrected: false,
            opaque: true,
            flat: true,
            bar: true,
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
