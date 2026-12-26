//! Only the backing material may change on these shell surfaces.
pub fn background_only(exe: &str) -> bool {
    [
        "explorer.exe",
        "StartMenuExperienceHost.exe",
        "SearchHost.exe",
        "SearchApp.exe",
        "ShellExperienceHost.exe",
        "ShellHost.exe",
        "Widgets.exe",
        "TextInputHost.exe",
        "ShellExperienceHostBroker.exe",
        "SystemSettings.exe",
    ]
    .iter()
    .any(|name| exe.eq_ignore_ascii_case(name))
}

/// Zero selects clear glass over the native backdrop.
pub const TINTS: [u8; 6] = [0, 20, 35, 50, 65, 80];
/// The same for everything inside File Explorer, which never lets more than
/// 80% of the backdrop through.
pub const EXPLORER_TINTS: [u8; 5] = [20, 35, 50, 65, 80];
/// Additional Gaussian kernel radius in DIPs. Zero keeps the native material.
pub const NOTIFICATION_RADII: [u8; 5] = [0, 12, 24, 36, 48];

/// Share of the panel's own brightness, in percent, for the acrylic of Start
/// and quick settings. File Explorer gets its material from DWM, which lets 36%
/// of the background through (measured in GL-15) and never less brightness than
/// that. Without this floor, black text disappears on a dark desktop.
pub fn luminosity(tint: u8) -> u8 {
    let tint = u32::from(tint.min(100));
    (CLEAR + ((100 - CLEAR) * tint + 50) / 100) as u8
}
const CLEAR: u32 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ExplorerMode {
    #[default]
    Off,
    Frame,
    Panes,
    /// Same surfaces as Panes, drawn by our DLL inside Explorer.
    Native,
    /// Native, and the command bar above the panes.
    Bar,
}

impl ExplorerMode {
    pub fn panes(self) -> bool {
        self == Self::Panes || self.native()
    }
    /// Uses the DLL inside Explorer.
    pub fn native(self) -> bool {
        matches!(self, Self::Native | Self::Bar)
    }
}

/// Only committed user choices. Never persist HWNDs or recovery markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub explorer: ExplorerMode,
    pub explorer_tint: u8,
    pub notifications: bool,
    pub notification_tint: u8,
    pub radius: u8,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            explorer: ExplorerMode::Off,
            explorer_tint: 50,
            notifications: false,
            notification_tint: 65,
            radius: 0,
        }
    }
}

impl Preferences {
    pub fn encode(self) -> [u8; 10] {
        let mut data = [
            b'C',
            b'W',
            b'G',
            b'1',
            self.explorer as u8,
            self.explorer_tint,
            self.notifications as u8,
            self.notification_tint,
            self.radius,
            0,
        ];
        // Detect accidental damage, including a flipped enable bit.
        data[9] = data[..9]
            .iter()
            .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        data
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let [
            _,
            _,
            _,
            _,
            mode,
            explorer_tint,
            enabled,
            notification_tint,
            radius,
            _,
        ] = *bytes
        else {
            return None;
        };
        let explorer = match mode {
            0 => ExplorerMode::Off,
            1 => ExplorerMode::Frame,
            2 => ExplorerMode::Panes,
            3 => ExplorerMode::Native,
            4 => ExplorerMode::Bar,
            _ => return None,
        };
        let prefs = Self {
            explorer,
            explorer_tint,
            notifications: enabled == 1,
            notification_tint,
            radius,
        };
        (TINTS.contains(&explorer_tint)
            && TINTS.contains(&notification_tint)
            && NOTIFICATION_RADII.contains(&radius)
            && prefs.encode() == bytes)
            // Earlier versions could save clear glass for File Explorer.
            .then_some(Self {
                explorer_tint: explorer_tint.max(EXPLORER_TINTS[0]),
                ..prefs
            })
    }
}

pub fn notification_sigma(radius: u8, dpi: u32) -> Option<f32> {
    // Desktop composition visuals are sized in physical pixels. Direct2D's
    // Gaussian kernel extends three standard deviations on each side.
    (radius != 0 && NOTIFICATION_RADII.contains(&radius) && dpi != 0)
        .then(|| f32::from(radius) * dpi as f32 / (3.0 * 96.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Surface {
    Start,
    Quick,
    Notifications,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Border,
    Panel,
    ClearBorder,
    ClearPanel,
    ClearScroll,
}

impl Brush {
    pub fn acrylic(self) -> bool {
        matches!(self, Self::Border | Self::Panel)
    }
}

impl Surface {
    pub const ALL: [Self; 3] = [Self::Start, Self::Quick, Self::Notifications];

    pub fn uses_xaml(self) -> bool {
        // Win+N uses a separate backing window, never a diagnostic session.
        matches!(self, Self::Start | Self::Quick)
    }

    pub fn image(self) -> &'static str {
        match self {
            Self::Start => {
                r"SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"
            }
            Self::Quick => r"System32\ShellHost.exe",
            Self::Notifications => {
                r"SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe"
            }
        }
    }

    pub fn brush(self, kind: &str, name: &str) -> Option<Brush> {
        let class = kind.strip_prefix("Windows.UI.Xaml.Controls.")?;
        match (self, class, name) {
            (Self::Start, "Border", "AcrylicBorder") => Some(Brush::Border),
            (Self::Start, "Border", "AcrylicOverlay") => Some(Brush::ClearBorder),
            (Self::Quick, "Grid", "ControlCenterRegion" | "MediaTransportControlsRegion") => {
                Some(Brush::Panel)
            }
            (Self::Quick, "Grid", "MediaTransportControlsRoot") => Some(Brush::ClearPanel),
            (Self::Notifications, "Grid", "NotificationCenterGrid" | "CalendarCenterGrid") => {
                Some(Brush::Panel)
            }
            (Self::Notifications, "Grid", "FocusGrid") => Some(Brush::ClearPanel),
            (Self::Notifications, "ScrollViewer", "CalendarControlScrollViewer") => {
                Some(Brush::ClearScroll)
            }
            (Self::Notifications, "Border", "CalendarHeaderMinimizedOverlay") => {
                Some(Brush::ClearBorder)
            }
            _ => None,
        }
    }

    /// The element that carries the surface's own background. Everything else
    /// matched by `brush` only changes while this one is confirmed.
    pub fn is_main(self, name: &str) -> bool {
        match self {
            Self::Start => name == "AcrylicBorder",
            Self::Quick => name == "ControlCenterRegion",
            Self::Notifications => matches!(name, "NotificationCenterGrid" | "CalendarCenterGrid"),
        }
    }

    // Disjoint from TaskbarLayout, including invalid or old peers.
    pub fn encode(self, tint: u8) -> u64 {
        u64::from_le_bytes([self as u8, tint, b'G', b'L', b'A', b'S', b'S', 254])
    }

    pub fn decode(word: u64) -> Option<(Self, u8)> {
        let [i, tint, ..] = word.to_le_bytes();
        let target = *Self::ALL.get(usize::from(i))?;
        (TINTS.contains(&tint) && target.encode(tint) == word).then_some((target, tint))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_preferences_round_trip_modes_and_independent_levels() {
        let defaults = Preferences::default();
        assert_eq!(defaults.explorer, ExplorerMode::Off);
        assert!(!defaults.notifications);
        for explorer in [
            ExplorerMode::Off,
            ExplorerMode::Frame,
            ExplorerMode::Panes,
            ExplorerMode::Native,
            ExplorerMode::Bar,
        ] {
            assert_eq!(
                explorer.panes(),
                !matches!(explorer, ExplorerMode::Off | ExplorerMode::Frame)
            );
            for notifications in [false, true] {
                for explorer_tint in TINTS {
                    for notification_tint in TINTS {
                        for radius in NOTIFICATION_RADII {
                            let prefs = Preferences {
                                explorer,
                                explorer_tint,
                                notifications,
                                notification_tint,
                                radius,
                            };
                            let expected = Preferences {
                                explorer_tint: explorer_tint.max(20),
                                ..prefs
                            };
                            assert!(EXPLORER_TINTS.contains(&expected.explorer_tint));
                            assert_eq!(Preferences::decode(&prefs.encode()), Some(expected));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn panel_text_stays_readable_on_any_desktop() {
        // WCAG contrast of two grays, 0 to 255.
        let contrast = |a: f64, b: f64| {
            let linear = |v: f64| {
                let v = v / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            let (a, b) = (linear(a) + 0.05, linear(b) + 0.05);
            (a / b).max(b / a)
        };
        let mut last = 0;
        for tint in TINTS {
            let own = luminosity(tint);
            assert!(own > last && own < 100, "{tint}");
            last = own;
            // SystemChromeMediumLowColor and the text color of both themes.
            for (panel, text) in [(0xf2, 0.0), (0x2b, 255.0)] {
                for desktop in [0.0, 128.0, 255.0] {
                    let share = f64::from(own) / 100.0;
                    let shown = f64::from(panel) * share + desktop * (1.0 - share);
                    assert!(contrast(shown, text) > 4.4, "{tint} {panel:x} {desktop}");
                }
            }
        }
        assert_eq!(luminosity(0), 64);
    }

    #[test]
    fn glass_preferences_reject_bad_modes_levels_and_damaged_records() {
        let defaults = Preferences::default();
        let record = defaults.encode();
        for n in 0..record.len() {
            let mut corrupt = record;
            corrupt[n] ^= 1;
            assert!(Preferences::decode(&corrupt).is_none());
            assert!(Preferences::decode(&record[..n]).is_none());
        }
        assert!(Preferences::decode(&[record.as_slice(), &[0]].concat()).is_none());
        for (index, value) in [
            (0, b'X'),
            (3, b'2'),
            (4, 5),
            (5, 1),
            (6, 2),
            (7, 100),
            (8, 35),
        ] {
            let mut invalid = record;
            invalid[9] = invalid[9].wrapping_sub(invalid[index]).wrapping_add(value);
            invalid[index] = value;
            assert!(Preferences::decode(&invalid).is_none());
        }
    }
    #[test]
    fn notification_blur_has_a_native_default_and_scales_with_dpi() {
        assert_eq!(notification_sigma(0, 96), None);
        assert_eq!(notification_sigma(35, 96), None);
        assert_eq!(notification_sigma(12, 0), None);
        for r in NOTIFICATION_RADII.into_iter().skip(1) {
            assert_eq!(notification_sigma(r, 96), Some(f32::from(r) / 3.0));
            assert_eq!(notification_sigma(r, 144), Some(f32::from(r) / 2.0));
        }
    }
    #[test]
    fn overlays_and_the_media_card_never_count_as_the_main_background() {
        let grid = "Windows.UI.Xaml.Controls.Grid";
        for name in ["MediaTransportControlsRegion", "MediaTransportControlsRoot"] {
            assert!(Surface::Quick.brush(grid, name).is_some());
            assert!(!Surface::Quick.is_main(name));
        }
        assert!(Surface::Quick.is_main("ControlCenterRegion"));
        assert!(Surface::Start.is_main("AcrylicBorder"));
        assert!(!Surface::Start.is_main("AcrylicOverlay"));
        assert!(!Surface::Start.is_main("ControlCenterRegion"));
    }
    #[test]
    fn only_requested_panel_backgrounds_match() {
        assert!(!Surface::Notifications.uses_xaml());
        assert!(Surface::Quick.uses_xaml() && Surface::Start.uses_xaml());
        let grid = "Windows.UI.Xaml.Controls.Grid";
        for (surface, name) in [
            (Surface::Quick, "ControlCenterRegion"),
            (Surface::Notifications, "CalendarCenterGrid"),
            (Surface::Notifications, "NotificationCenterGrid"),
        ] {
            for target in Surface::ALL {
                assert_eq!(
                    target.brush(grid, name),
                    (target == surface).then_some(Brush::Panel)
                );
            }
        }
        let border = "Windows.UI.Xaml.Controls.Border";
        assert_eq!(
            Surface::Start.brush(border, "AcrylicBorder"),
            Some(Brush::Border)
        );
        assert_eq!(
            Surface::Notifications.brush(border, "ToastBackgroundBorder"),
            None
        );
        assert_eq!(
            Surface::Notifications.brush(border, "JumpListRestyledAcrylic"),
            None
        );
    }
    #[test]
    fn glass_sessions_are_disjoint_and_never_target_foreground() {
        for target in Surface::ALL {
            for tint in TINTS {
                let word = target.encode(tint);
                assert_eq!(Surface::decode(word), Some((target, tint)));
                assert!(crate::taskbar::TaskbarLayout::decode(word).is_none());
            }
            for class in [
                "TextBlock",
                "Image",
                "FontIcon",
                "Button",
                "ContentPresenter",
            ] {
                assert_eq!(
                    target.brush(
                        &format!("Windows.UI.Xaml.Controls.{class}"),
                        "AcrylicBorder"
                    ),
                    None
                );
            }
            assert_eq!(
                target.brush("Windows.UI.Xaml.Controls.Grid", "LayoutRoot"),
                None
            );
            assert_eq!(Surface::decode(target.encode(1)), None);
        }
        assert!(background_only("Explorer.EXE"));
        assert!(!background_only("myexplorer.exe"));
    }
}
