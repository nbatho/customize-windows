#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowsBuild {
    pub build: u32,
    pub revision: u32,
}

impl WindowsBuild {
    pub fn parse(value: &str) -> Option<Self> {
        let (build, revision) = value.split_once('.')?;
        if ![build, revision]
            .into_iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return None;
        }
        Some(Self {
            build: build.parse().ok()?,
            revision: revision.parse().ok()?,
        })
    }

    pub fn is_lab_target(self) -> bool {
        matches!(self.build, 26200 | 26300)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn intersection(self, other: Self) -> Option<Self> {
        let overlap = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (overlap.left < overlap.right && overlap.top < overlap.bottom).then_some(overlap)
    }

    pub fn contains(self, point: Point) -> bool {
        (self.left..self.right).contains(&point.x) && (self.top..self.bottom).contains(&point.y)
    }

    pub fn edges_at(self, point: Point) -> u8 {
        if !self.contains(point) {
            return 0;
        }
        u8::from(point.x == self.left)
            | (u8::from(point.x == self.right - 1) << 1)
            | (u8::from(point.y == self.top) << 2)
            | (u8::from(point.y == self.bottom - 1) << 3)
    }

    pub fn covers(self, other: Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }
}

pub fn hidden_taskbar_at(monitor: Rect, bar: Rect, cursor: Point) -> bool {
    hidden_taskbar_edge(monitor, bar).is_some_and(|edge| edge.contains(cursor))
}

pub fn hidden_taskbar_edge(monitor: Rect, bar: Rect) -> Option<Rect> {
    let width = bar.right - bar.left;
    let height = bar.bottom - bar.top;
    let overlap = bar.intersection(monitor)?;
    if width > height {
        if overlap.bottom - overlap.top > (height / 6).clamp(3, 12) {
            return None;
        }
        if bar.top < monitor.top {
            Some(Rect {
                bottom: monitor.top + 1,
                ..overlap
            })
        } else if bar.bottom > monitor.bottom {
            Some(Rect {
                top: monitor.bottom - 1,
                ..overlap
            })
        } else {
            None
        }
    } else {
        if overlap.right - overlap.left > (width / 6).clamp(3, 12) {
            return None;
        }
        if bar.left < monitor.left {
            Some(Rect {
                right: monitor.left + 1,
                ..overlap
            })
        } else if bar.right > monitor.right {
            Some(Rect {
                left: monitor.right - 1,
                ..overlap
            })
        } else {
            None
        }
    }
}

/// The docked footprint, including when the tray HWND has slid off the screen.
pub fn taskbar_footprint(monitor: Rect, bar: Rect) -> Option<Rect> {
    let overlap = bar.intersection(monitor)?;
    let hidden = hidden_taskbar_edge(monitor, bar).is_some();
    let width = bar.right - bar.left;
    let height = bar.bottom - bar.top;
    let footprint = if width > height {
        if bar.top == monitor.top || (hidden && bar.top < monitor.top) {
            Rect {
                bottom: monitor.top + height,
                ..overlap
            }
        } else if bar.bottom == monitor.bottom || (hidden && bar.bottom > monitor.bottom) {
            Rect {
                top: monitor.bottom - height,
                ..overlap
            }
        } else {
            return None;
        }
    } else if bar.left == monitor.left || (hidden && bar.left < monitor.left) {
        Rect {
            right: monitor.left + width,
            ..overlap
        }
    } else if bar.right == monitor.right || (hidden && bar.right > monitor.right) {
        Rect {
            left: monitor.right - width,
            ..overlap
        }
    } else {
        return None;
    };
    footprint.intersection(monitor)
}

#[derive(Default)]
pub struct EdgeContact {
    monitor: Option<isize>,
    edges: u8,
}

impl EdgeContact {
    // A single request per contact keeps rapid input and a held cursor from
    // repeatedly asking Explorer to reveal the same taskbar.
    pub fn enter(&mut self, monitor: isize, edges: u8) -> bool {
        let entered = edges != 0 && (self.monitor != Some(monitor) || edges & !self.edges != 0);
        self.monitor = (edges != 0).then_some(monitor);
        self.edges = edges;
        entered
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The foreground window selects one fill level for all taskbars in this session.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    Desktop,
    Window,
    Maximized,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct TaskbarLayout {
    pub radius: u8,
    pub inset: u8,
    pub gap: u8,
    pub height: u8,
    pub icon: u8,
    pub button: u8,
    pub spacing: u8,
}

impl TaskbarLayout {
    pub fn valid(self) -> bool {
        let height = if self.height == 0 {
            48u8.saturating_sub(self.gap)
        } else {
            self.height
        };
        let icon = if self.icon == 0 { 24 } else { self.icon };
        self.radius <= 24
            && self.inset <= 96
            && self.gap <= 10
            && self.spacing <= 12
            && (36..=48).contains(&height)
            && height + self.gap <= 48
            && (16..=32).contains(&icon)
            && icon + 4 <= height
            && (self.button == 0 || ((32..=64).contains(&self.button) && self.button >= icon + 4))
    }

    pub fn frame(self) -> bool {
        self.inset != 0 || self.gap != 0 || self.height != 0
    }

    pub fn encode(self, levels: Option<[u8; 2]>) -> u64 {
        let [fill, stroke] = levels.unwrap_or([255; 2]);
        u64::from_le_bytes([
            fill,
            stroke,
            self.radius,
            self.inset,
            // Low nibble is the bottom gap, high nibble the gap between buttons.
            self.gap | (self.spacing << 4),
            self.height,
            self.icon,
            self.button,
        ])
    }

    pub fn decode(word: u64) -> Option<(Self, Option<[u8; 2]>)> {
        let [fill, stroke, radius, inset, gap, height, icon, button] = word.to_le_bytes();
        let layout = Self {
            radius,
            inset,
            gap: gap & 15,
            spacing: gap >> 4,
            height,
            icon,
            button,
        };
        let levels = match [fill, stroke] {
            [255, 255] if layout != Self::default() => None,
            [0..=100, 0..=100] => Some([fill, stroke]),
            _ => return None,
        };
        layout.valid().then_some((layout, levels))
    }
}

pub struct AppAppearance {
    pub executable: String,
    pub levels: [u8; 2],
}

pub struct TaskbarAppearance {
    pub rules: Vec<AppAppearance>,
    pub adaptive: bool,
    pub fixed: u8,
    pub border: u8,
    pub desktop: u8,
    pub window: u8,
    pub maximized: u8,
}

impl Default for TaskbarAppearance {
    fn default() -> Self {
        Self {
            adaptive: false,
            rules: Vec::new(),
            fixed: 0,
            border: 0,
            desktop: 0,
            window: 35,
            maximized: 85,
        }
    }
}

impl TaskbarAppearance {
    pub fn needs_watch(&self) -> bool {
        self.adaptive || !self.rules.is_empty()
    }

    pub fn rule(&self, executable: &str) -> Option<usize> {
        self.rules
            .iter()
            .position(|rule| rule.executable.eq_ignore_ascii_case(executable))
    }

    pub fn select_or_add_rule(&mut self, executable: &str) -> usize {
        if let Some(index) = self.rule(executable) {
            return index;
        }
        let index = self.rules.len();
        self.rules.push(AppAppearance {
            executable: executable.into(),
            levels: [85, 0],
        });
        index
    }

    pub fn resolve(&self, foreground: Backdrop, executable: &str) -> [u8; 2] {
        self.rule(executable)
            .map(|index| self.rules[index].levels)
            .unwrap_or_else(|| self.levels(foreground))
    }

    pub fn levels(&self, foreground: Backdrop) -> [u8; 2] {
        let fill = match (self.adaptive, foreground) {
            (false, _) => self.fixed,
            (_, Backdrop::Desktop) => self.desktop,
            (_, Backdrop::Window) => self.window,
            (_, Backdrop::Maximized) => self.maximized,
        };
        [fill.min(100), self.border.min(100)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_rules_override_both_levels_and_preserve_existing_edits() {
        let mut appearance = TaskbarAppearance {
            fixed: 45,
            border: 10,
            ..Default::default()
        };
        assert!(!appearance.needs_watch());
        let first = appearance.select_or_add_rule("Editor.exe");
        assert!(appearance.needs_watch());
        assert_eq!(appearance.rules[first].levels, [85, 0]);
        appearance.rules[first].levels = [75, 20];
        let second = appearance.select_or_add_rule("player.exe");
        appearance.rules[second].levels = [0, 90];
        assert_eq!(appearance.select_or_add_rule("EDITOR.EXE"), first);
        assert_eq!(appearance.rules.len(), 2);
        for adaptive in [false, true] {
            appearance.adaptive = adaptive;
            for (state, fill) in [
                (Backdrop::Desktop, 0),
                (Backdrop::Window, 35),
                (Backdrop::Maximized, 85),
            ] {
                assert_eq!(appearance.resolve(state, "editor.exe"), [75, 20]);
                assert_eq!(appearance.resolve(state, "Player.exe"), [0, 90]);
                for missing in ["", "other-editor.exe"] {
                    assert_eq!(
                        appearance.resolve(state, missing),
                        [if adaptive { fill } else { 45 }, 10]
                    );
                }
            }
        }
        appearance.rules.remove(first);
        assert_eq!(appearance.resolve(Backdrop::Window, "editor.exe"), [35, 10]);
        assert_eq!(appearance.resolve(Backdrop::Window, "PLAYER.EXE"), [0, 90]);
        appearance.rules.clear();
        assert!(appearance.needs_watch());
        appearance.adaptive = false;
        assert!(!appearance.needs_watch());
        assert_eq!(
            appearance.resolve(Backdrop::Maximized, "player.exe"),
            [45, 10]
        );
    }

    #[test]
    fn xaml_payload_rejects_partial_sentinels_and_out_of_range_fields() {
        let layout = TaskbarLayout {
            radius: 8,
            ..Default::default()
        };
        for pair in [[0, 255], [255, 0], [101, 0], [0, 101]] {
            assert!(TaskbarLayout::decode(layout.encode(Some(pair))).is_none());
        }
        for (byte, invalid) in [
            (2, 25),
            (3, 97),
            (4, 11),
            (4, 13 << 4),
            (5, 35),
            (5, 49),
            (6, 15),
            (6, 33),
            (7, 31),
            (7, 65),
        ] {
            let mut payload = layout.encode(Some([100, 0])).to_le_bytes();
            payload[byte] = invalid;
            assert!(TaskbarLayout::decode(u64::from_le_bytes(payload)).is_none());
        }
    }

    const SCREEN: Rect = Rect {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };

    #[test]
    fn build_must_be_exact_and_a_planned_lab_target() {
        let current = WindowsBuild {
            build: 26300,
            revision: 9974,
        };
        assert_eq!(WindowsBuild::parse("26300.9974"), Some(current));
        assert_ne!(WindowsBuild::parse("26300.9975"), Some(current));
        assert!(current.is_lab_target());
        assert!(!WindowsBuild::parse("26100.9974").unwrap().is_lab_target());
        for invalid in ["26300", "26300.", "26300.9974.0", "+26300.9974", "26300.-1"] {
            assert_eq!(WindowsBuild::parse(invalid), None);
        }
    }

    #[test]
    fn matches_hidden_bottom_bar_on_negative_coordinate_monitor() {
        let bar = Rect {
            top: 1078,
            bottom: 1126,
            ..SCREEN
        };
        assert!(hidden_taskbar_at(SCREEN, bar, Point { x: -300, y: 1079 }));
        assert!(!hidden_taskbar_at(SCREEN, bar, Point { x: -300, y: 1078 }));
        assert!(!hidden_taskbar_at(SCREEN, bar, Point { x: 0, y: 1079 }));
    }

    #[test]
    fn identifies_hidden_bar_on_target_display_without_using_the_pointer() {
        let bar = Rect {
            top: 1078,
            bottom: 1126,
            ..SCREEN
        };
        let other_display = Rect {
            left: 0,
            right: 1920,
            ..SCREEN
        };
        assert_eq!(
            hidden_taskbar_edge(SCREEN, bar),
            Some(Rect {
                top: 1079,
                ..SCREEN
            })
        );
        assert_eq!(hidden_taskbar_edge(other_display, bar), None);
        assert_eq!(
            hidden_taskbar_edge(
                SCREEN,
                Rect {
                    top: 1032,
                    ..SCREEN
                }
            ),
            None
        );
    }

    #[test]
    fn mixed_scale_displays_rearm_across_shared_edge_and_after_leaving() {
        let right = Rect {
            left: 0,
            top: -360,
            right: 2560,
            bottom: 1080,
        };
        let left_bar = Rect {
            top: 1078,
            bottom: 1126,
            ..SCREEN
        };
        let right_bar = Rect {
            top: 1077,
            bottom: 1149,
            ..right
        };
        let mut contact = EdgeContact::default();
        for _ in 0..20 {
            let left_corner = Point { x: -1, y: 1079 };
            let right_corner = Point { x: 0, y: 1079 };
            assert!(contact.enter(1, SCREEN.edges_at(left_corner)));
            assert!(hidden_taskbar_at(SCREEN, left_bar, left_corner));
            assert!(!hidden_taskbar_at(SCREEN, right_bar, left_corner));
            assert!(contact.enter(2, right.edges_at(right_corner)));
            assert!(hidden_taskbar_at(right, right_bar, right_corner));
            assert!(!hidden_taskbar_at(right, left_bar, right_corner));
            assert!(!contact.enter(2, right.edges_at(right_corner)));
            let near = Point { x: 12, y: 1078 };
            assert!(!hidden_taskbar_at(right, right_bar, near));
            assert!(!contact.enter(2, right.edges_at(near)));
            assert!(contact.enter(2, right.edges_at(right_corner)));
        }
    }

    #[test]
    fn dodge_uses_the_docked_footprint_and_requires_actual_overlap() {
        let shown = Rect {
            top: 1032,
            ..SCREEN
        };
        let hidden = Rect {
            top: 1078,
            bottom: 1126,
            ..SCREEN
        };
        let stacked_display = Rect {
            top: 1080,
            bottom: 2160,
            ..SCREEN
        };
        let mut window = Rect {
            left: -1700,
            top: 400,
            right: -200,
            bottom: 1032,
        };
        assert_eq!(taskbar_footprint(SCREEN, shown), Some(shown));
        assert_eq!(taskbar_footprint(SCREEN, hidden), Some(shown));
        assert_eq!(taskbar_footprint(stacked_display, hidden), None);
        assert_eq!(window.intersection(shown), None);
        window.bottom += 1;
        assert!(window.intersection(shown).is_some());
    }

    #[test]
    fn ignores_visible_bar_and_wrong_edge() {
        let bar = Rect {
            top: 1032,
            ..SCREEN
        };
        assert!(!hidden_taskbar_at(SCREEN, bar, Point { x: -150, y: 1079 }));
        let hidden = Rect {
            top: 1078,
            bottom: 1126,
            ..SCREEN
        };
        assert!(!hidden_taskbar_at(
            SCREEN,
            hidden,
            Point { x: -1920, y: 1078 }
        ));
    }

    #[test]
    fn matches_hidden_vertical_and_top_bars() {
        let left = Rect {
            left: -1964,
            right: -1917,
            ..SCREEN
        };
        let right = Rect {
            left: -2,
            right: 47,
            ..SCREEN
        };
        let top = Rect {
            top: -46,
            bottom: 2,
            ..SCREEN
        };
        assert!(hidden_taskbar_at(SCREEN, left, Point { x: -1920, y: 500 }));
        assert!(hidden_taskbar_at(SCREEN, right, Point { x: -1, y: 500 }));
        assert!(hidden_taskbar_at(SCREEN, top, Point { x: -500, y: 0 }));
    }

    #[test]
    fn requests_once_until_cursor_leaves_or_changes_monitor() {
        let mut contact = EdgeContact::default();
        let bottom = SCREEN.edges_at(Point { x: -300, y: 1079 });
        assert!(!contact.enter(1, 0));
        assert!(contact.enter(1, bottom));
        assert!(!contact.enter(1, bottom));
        assert!(contact.enter(2, bottom));
        assert!(!contact.enter(1, 0));
        assert!(contact.enter(1, bottom));
    }

    #[test]
    fn reaching_the_bottom_via_a_corner_rearms_the_other_edge() {
        let mut contact = EdgeContact::default();
        assert!(contact.enter(1, SCREEN.edges_at(Point { x: -1920, y: 800 })));
        assert!(contact.enter(1, SCREEN.edges_at(Point { x: -1920, y: 1079 })));
        assert!(!contact.enter(1, SCREEN.edges_at(Point { x: -1800, y: 1079 })));
    }
}
