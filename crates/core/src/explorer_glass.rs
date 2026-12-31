//! Contract between the application and the DLL that draws glass inside
//! Explorer. Both sides are built from the same workspace, the version in the
//! message name keeps an older DLL that Explorer still holds from answering.
use crate::glass::TINTS;
use std::cell::Cell;
use std::rc::{Rc, Weak};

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
    /// Home or Gallery shows glass.
    pub page: bool,
    /// WinUI keeps every element it has reported, and with it the memory of
    /// closed windows, because this version has no way to let go of them.
    pub held: bool,
    /// Explorer has painted at least one pane in the other theme. That one
    /// stays solid until it is painted again.
    pub mixed: bool,
    /// Which `BarPart` were changed, one bit each. For the test output.
    pub parts: u8,
    /// How often Explorer was reminded of a pane in the other theme, and how
    /// often all panes had the same theme again afterwards.
    pub reminders: u8,
    pub repairs: u8,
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
            | u64::from(self.bar) << 20
            | u64::from(self.page) << 21
            | u64::from(self.held) << 22
            | u64::from(self.mixed) << 23
            | u64::from(self.parts) << 24
            | u64::from(self.reminders) << 32
            | u64::from(self.repairs) << 40) as usize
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
            page: word64 >> 21 & 1 != 0,
            held: word64 >> 22 & 1 != 0,
            mixed: word64 >> 23 & 1 != 0,
            parts: (word64 >> 24) as u8,
            reminders: (word64 >> 32) as u8,
            repairs: (word64 >> 40) as u8,
        };
        (status.encode() == word).then_some(status)
    }
}

/// A stopped frame must not paint again while a failed rollback awaits retry.
pub struct BarSession(Cell<BarState>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum BarState {
    Off,
    Enabled,
    Restoring,
    Pending,
}

impl BarSession {
    pub fn new(enabled: bool) -> Self {
        Self(Cell::new(if enabled {
            BarState::Enabled
        } else {
            BarState::Off
        }))
    }

    pub fn enabled(&self) -> bool {
        self.0.get() == BarState::Enabled
    }

    pub fn enable(&self) {
        self.0.set(BarState::Enabled);
    }

    /// Hide this frame from the other users of the same XAML thread before
    /// checking whether any of them still needs the bar. COM can re-enter.
    pub fn stop(&self, restore_if_last: impl FnOnce() -> bool) -> bool {
        match self.0.get() {
            BarState::Off => return true,
            BarState::Restoring => return false,
            BarState::Enabled | BarState::Pending => {}
        }
        self.0.set(BarState::Restoring);
        let done = restore_if_last();
        self.0.set(if done {
            BarState::Off
        } else {
            BarState::Pending
        });
        done
    }
}

/// WinUI elements that give a part of the window its solid background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPart {
    /// The grid behind the command bar.
    Root,
    /// A toolbar on top of it.
    Commands,
    /// The grid behind Home, in place of a file list.
    Home,
    /// The same for Gallery, which has two of them, one around the other.
    GalleryFrame,
    Gallery,
}

impl BarPart {
    pub fn page(self) -> bool {
        matches!(self, Self::Home | Self::GalleryFrame | Self::Gallery)
    }
}

/// One registration per live XAML handle on the owner thread. Based on
/// m417z's File Explorer Styler element IDs (GPLv3), adapted 2026-12-31.
/// See THIRD_PARTY_NOTICES.md. A new Add after Remove must never revive an
/// old registration, even if Explorer reuses the address during a scan.
#[derive(Default)]
pub struct BarTree {
    // Only the handful of backgrounds and their enclosing controls.
    live: Vec<(u64, Rc<()>)>,
    grids: Vec<(u64, u64)>,
}

pub struct Registration(Weak<()>);

impl Registration {
    pub fn active(&self) -> bool {
        self.0.strong_count() != 0
    }
}

impl BarTree {
    pub fn register(&mut self, id: u64) -> Registration {
        if let Some((_, entry)) = self.live.iter().find(|entry| entry.0 == id) {
            return Registration(Rc::downgrade(entry));
        }
        let entry = Rc::new(());
        let registration = Registration(Rc::downgrade(&entry));
        self.live.push((id, entry));
        registration
    }

    pub fn wait_for_parent(&mut self, grid: u64, parent: u64) {
        self.grids.push((grid, parent));
    }

    pub fn child(&self, parent: u64) -> Option<u64> {
        self.grids
            .iter()
            .find(|entry| entry.1 == parent)
            .map(|entry| entry.0)
    }

    /// Only removal of a tracked element needs a new scan.
    pub fn remove(&mut self, id: u64) -> bool {
        self.grids
            .retain(|&(grid, parent)| grid != id && parent != id);
        let Some(index) = self.live.iter().position(|entry| entry.0 == id) else {
            return false;
        };
        self.live.swap_remove(index);
        true
    }

    pub fn finish_batch(&mut self) {
        self.grids.clear();
        self.live.retain(|(_, entry)| Rc::weak_count(entry) != 0);
    }
}

fn is(units: &[u16], text: &str) -> bool {
    // Called for every element Explorer creates. Most differ in length.
    units.len() == text.len() && units.iter().copied().eq(text.bytes().map(u16::from))
}

/// A control whose only child is one of these grids.
pub fn bar_control(kind: &[u16]) -> Option<BarPart> {
    [
        ("FileExplorerExtensions.CommandBarControl", BarPart::Root),
        (
            "FileExplorerExtensions.CommandBarControl_Wave1",
            BarPart::Root,
        ),
        (
            "FileExplorerExtensions.GalleryViewControl",
            BarPart::GalleryFrame,
        ),
    ]
    .iter()
    .find_map(|(name, part)| is(kind, name).then_some(*part))
}

/// `inside` is what `bar_control` said about the parent.
pub fn bar_part(kind: &[u16], name: &[u16], inside: Option<BarPart>) -> Option<BarPart> {
    if is(kind, "Microsoft.UI.Xaml.Controls.Grid") {
        if name.is_empty() {
            return inside;
        }
        [
            ("CommandBarControlRootGrid", BarPart::Root),
            ("HomeViewRootGrid", BarPart::Home),
            ("GalleryRootGrid", BarPart::Gallery),
        ]
        .iter()
        .find_map(|(text, part)| is(name, text).then_some(*part))
    } else if is(kind, "Microsoft.UI.Xaml.Controls.CommandBar") {
        ["FileExplorerCommandBar", "FileExplorerSecondaryCommandBar"]
            .iter()
            .any(|text| is(name, text))
            .then_some(BarPart::Commands)
    } else {
        None
    }
}

/// Whether a background belongs to the light theme.
pub fn light(ground: u32) -> bool {
    ground as u8 >= 128
}

/// Whether a known background still belongs to the theme shown now.
pub fn same_theme(a: u32, b: u32) -> bool {
    light(a) == light(b)
}

/// The theme of the window and of the material below it. After a change,
/// Explorer can leave single panes in the old theme for as long as the window
/// is open, so what a pane shows doesn't decide. Only if the list and the tree
/// agree with each other and with the window frame, something other than the
/// setting has chosen the theme.
pub fn window_light(
    setting: Option<bool>,
    list: Option<u32>,
    tree: Option<u32>,
    frame: Option<bool>,
) -> Option<bool> {
    let panes = match (list, tree) {
        (Some(list), Some(tree)) => same_theme(list, tree).then(|| light(list)),
        _ => None,
    };
    match setting {
        Some(setting) if panes.is_some() && panes == frame => panes.or(Some(setting)),
        Some(setting) => Some(setting),
        None => panes.or(frame).or(tree.or(list).map(light)),
    }
}

/// Background of a pane that has not been painted in this theme yet.
pub fn plain(light: bool) -> u32 {
    if light { 0x00ffffff } else { 0x00191919 }
}

/// The glass of the panes as a Windows.UI.Color: A, R, G, B in memory and not
/// premultiplied. `ground` is the pane's own background.
pub fn bar_color(ground: u32, tint: u8) -> u32 {
    let gray = ground as u8;
    let alpha = (crate::glass_mask::strength(gray, tint) * 255 / 100) as u8;
    u32::from_le_bytes([alpha, gray, gray, gray])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_bar_restore_can_be_retried_without_reapplying_glass() {
        let bar = BarSession::new(true);
        let brush = Cell::new(77);
        assert!(bar.enabled());
        assert!(!bar.stop(|| {
            assert!(!bar.enabled());
            assert!(!bar.stop(|| panic!("re-entrant restore")));
            false
        }));
        assert!(!bar.enabled());
        assert_eq!(brush.get(), 77);
        assert!(bar.stop(|| {
            brush.set(44);
            true
        }));
        assert_eq!(brush.get(), 44);
        assert!(bar.stop(|| panic!("already restored")));
    }

    #[test]
    fn removal_invalidates_all_reports_even_during_a_scan() {
        let mut tree = BarTree::default();
        let original = tree.register(7);
        let moved = tree.register(7);
        let other = tree.register(9);
        tree.finish_batch();
        assert!(original.active() && moved.active());
        assert!(tree.remove(7));
        assert!(!tree.remove(7));
        let replacement = tree.register(7);
        assert!(!original.active() && !moved.active());
        assert!(replacement.active() && other.active());
        drop(other);
        tree.finish_batch();
        assert!(!tree.remove(9));
        assert!(replacement.active());
    }

    #[test]
    fn only_the_backgrounds_of_the_command_bar_are_selected() {
        let utf16 = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let part = |kind: &str, name: &str, inside| bar_part(&utf16(kind), &utf16(name), inside);
        let grid = "Microsoft.UI.Xaml.Controls.Grid";
        let bar = "Microsoft.UI.Xaml.Controls.CommandBar";
        let root = Some(BarPart::Root);
        let outer = Some(BarPart::GalleryFrame);
        assert_eq!(part(grid, "CommandBarControlRootGrid", None), root);
        assert_eq!(part(grid, "", root), root);
        assert_eq!(part(grid, "HomeViewRootGrid", None), Some(BarPart::Home));
        assert_eq!(part(grid, "", outer), outer);
        for inside in [None, outer] {
            // One element may be both the only child and the named grid.
            let named = part(grid, "GalleryRootGrid", inside);
            assert_eq!(named, Some(BarPart::Gallery));
        }
        assert_eq!(
            part(bar, "FileExplorerCommandBar", None),
            Some(BarPart::Commands)
        );
        for (kind, name, inside) in [
            (grid, "", None),
            (grid, "NavigationBarControlGrid", None),
            (grid, "CommandBarControlRootGrid2", None),
            (grid, "UnrelatedLayout", outer),
            (grid, "UnrelatedLayout", root),
            (bar, "", root),
            ("Microsoft.UI.Xaml.Controls.Border", "", outer),
            (
                "Windows.UI.Xaml.Controls.Grid",
                "CommandBarControlRootGrid",
                root,
            ),
        ] {
            assert_eq!(part(kind, name, inside), None, "{kind}#{name}");
        }
        for (kind, inside) in [
            ("CommandBarControl_Wave1", root),
            ("GalleryViewControl", outer),
            ("NavigationBarControl", None),
        ] {
            let kind = format!("FileExplorerExtensions.{kind}");
            assert_eq!(bar_control(&utf16(&kind)), inside);
        }
        assert!(same_theme(0xffffff, 0xf3f3f3) && same_theme(0x191919, 0x202020));
        assert!(!same_theme(0x191919, 0xffffff));
    }

    #[test]
    fn a_pane_left_in_the_old_theme_does_not_decide_for_the_window() {
        let (white, dark) = (Some(0xffffff), Some(0x191919));
        for (setting, list, tree, frame, expected) in [
            // Reported on 26300.9974 after a change to dark, and back.
            (Some(false), white, dark, None, false),
            (Some(true), dark, white, None, true),
            (Some(true), dark, white, Some(false), true),
            // Everything is late, or nothing is painted yet.
            (Some(false), white, white, None, false),
            (Some(false), white, white, Some(false), false),
            (Some(false), None, None, None, false),
            // Another program keeps Explorer dark.
            (Some(true), dark, dark, Some(false), false),
            // The setting can't be read.
            (None, dark, dark, None, false),
            (None, white, dark, Some(false), false),
            (None, None, white, None, true),
        ] {
            assert_eq!(
                window_light(setting, list, tree, frame),
                Some(expected),
                "{setting:?} {list:x?} {tree:x?} {frame:?}"
            );
        }
        assert_eq!(window_light(None, None, None, None), None);
        assert!(light(plain(true)) && !light(plain(false)));
    }

    #[test]
    fn the_bar_has_the_strength_of_the_panes_below() {
        for tint in TINTS {
            for gray in [25, 255] {
                let [a, r, g, b] = bar_color(gray * 0x010101, tint).to_le_bytes();
                assert_eq!([r, g, b], [gray as u8; 3]);
                let pane = crate::glass_mask::material(gray as u8, tint) >> 24;
                assert!(u32::from(a).abs_diff(pane) <= 1, "{gray} {tint}");
            }
        }
        assert_eq!(bar_color(0x00ffffff, 0).to_le_bytes()[0], 0);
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
            page: true,
            held: true,
            mixed: true,
            parts: 0b10110,
            reminders: 200,
            repairs: 255,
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
