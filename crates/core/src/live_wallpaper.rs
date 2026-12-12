use crate::taskbar::WindowsBuild;

pub fn supports_build(build: Option<WindowsBuild>) -> bool {
    build.is_some_and(WindowsBuild::is_lab_target)
}

pub const PROTOCOL: u8 = 1;
pub const MAX_PIXELS: u64 = 4096 * 2304;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rule {
    Fullscreen,
    Exclusive,
    Locked,
    Remote,
    Battery,
    Saver,
    Covered,
}

impl Rule {
    pub const ALL: [Self; 7] = [
        Self::Fullscreen,
        Self::Exclusive,
        Self::Locked,
        Self::Remote,
        Self::Battery,
        Self::Saver,
        Self::Covered,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fullscreen => "Cửa sổ toàn màn hình",
            Self::Exclusive => "Ứng dụng toàn màn hình độc quyền",
            Self::Locked => "Phiên bị khóa",
            Self::Remote => "Remote Desktop",
            Self::Battery => "Đang chạy pin",
            Self::Saver => "Đang tiết kiệm năng lượng",
            Self::Covered => "Desktop bị cửa sổ che kín",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Rules([bool; Rule::ALL.len()]);

impl Default for Rules {
    fn default() -> Self {
        Self([true; Rule::ALL.len()])
    }
}

impl Rules {
    pub fn enabled(self, rule: Rule) -> bool {
        self.0[rule as usize]
    }

    pub fn toggle(&mut self, rule: Rule) {
        self.0[rule as usize] = !self.enabled(rule);
    }

    pub fn pause_reason(self, mut active: impl FnMut(Rule) -> bool) -> Option<Rule> {
        Rule::ALL
            .into_iter()
            .filter(|&rule| self.enabled(rule))
            .find(|&rule| active(rule))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn covered(area: Rect, windows: &[Rect]) -> bool {
    if area.left >= area.right || area.top >= area.bottom {
        return false;
    }
    let mut edges = vec![area.left, area.right];
    for window in windows {
        edges.push(window.left.clamp(area.left, area.right));
        edges.push(window.right.clamp(area.left, area.right));
    }
    edges.sort_unstable();
    edges.dedup();
    edges.windows(2).all(|span| {
        let mut spans: Vec<_> = windows
            .iter()
            .filter(|r| r.left <= span[0] && r.right >= span[1])
            .map(|r| (r.top, r.bottom))
            .collect();
        spans.sort_unstable();
        let mut bottom = area.top;
        for (top, next) in spans {
            if top > bottom {
                break;
            }
            bottom = bottom.max(next);
        }
        bottom >= area.bottom
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_windows_cover_the_work_area_but_gaps_do_not() {
        let full = Rect {
            left: -800,
            top: 0,
            right: 0,
            bottom: 900,
        };
        let left = Rect {
            right: -400,
            ..full
        };
        let right = Rect { left: -400, ..full };
        assert!(covered(full, &[left, right]));
        assert!(!covered(
            full,
            &[
                left,
                Rect {
                    left: -399,
                    ..right
                }
            ]
        ));
    }

    #[test]
    fn disabling_one_rule_does_not_disable_the_others() {
        let mut rules = Rules::default();
        rules.toggle(Rule::Fullscreen);
        assert_eq!(
            rules.pause_reason(|rule| matches!(rule, Rule::Fullscreen | Rule::Battery)),
            Some(Rule::Battery)
        );
        assert_eq!(rules.pause_reason(|rule| rule == Rule::Fullscreen), None);
    }

    #[test]
    fn supports_target_build_families_and_rejects_unknown_builds() {
        assert!(supports_build(Some(WindowsBuild {
            build: 26200,
            revision: 7000,
        })));
        assert!(supports_build(Some(WindowsBuild {
            build: 26300,
            revision: 10248,
        })));
        assert!(!supports_build(Some(WindowsBuild {
            build: 22631,
            revision: 4000,
        })));
        assert!(!supports_build(None));
    }
}
