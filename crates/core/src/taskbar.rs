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

#[cfg(test)]
mod tests {
    use super::*;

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
