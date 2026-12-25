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

pub const TINTS: [u8; 5] = [20, 35, 50, 65, 80];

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
            assert_eq!(Surface::decode(target.encode(0)), None);
        }
        assert!(background_only("Explorer.EXE"));
        assert!(!background_only("myexplorer.exe"));
    }
}
