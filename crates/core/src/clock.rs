//! Configuration, geometry, and versioned persistence for the Desktop Clock widget.
use std::io;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Corner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "Trên-Trái",
            Self::TopRight => "Trên-Phải",
            Self::BottomLeft => "Dưới-Trái",
            Self::BottomRight => "Dưới-Phải",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::TopLeft => "top_left",
            Self::TopRight => "top_right",
            Self::BottomLeft => "bottom_left",
            Self::BottomRight => "bottom_right",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FontScale {
    Small,
    #[default]
    Medium,
    Large,
}

impl FontScale {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Nhỏ",
            Self::Medium => "Vừa",
            Self::Large => "Lớn",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// Returns `(width, height_with_date, height_time_only, time_font_px, date_font_px)` in DIPs.
    pub const fn metrics(self) -> (i32, i32, i32, i32, i32) {
        match self {
            Self::Small => (220, 88, 60, 28, 13),
            Self::Medium => (268, 111, 74, 36, 16),
            Self::Large => (340, 142, 94, 48, 20),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockConfig {
    pub corner: Corner,
    pub font_scale: FontScale,
    pub show_date: bool,
}

impl Default for ClockConfig {
    fn default() -> Self {
        Self {
            corner: Corner::TopRight,
            font_scale: FontScale::Medium,
            show_date: true,
        }
    }
}

impl ClockConfig {
    /// Returns `(width, height)` in DIPs for the current font scale and date visibility.
    pub const fn dimensions(self) -> (i32, i32) {
        let (w, h_date, h_time, _, _) = self.font_scale.metrics();
        (w, if self.show_date { h_date } else { h_time })
    }

    /// Computes `(x, y)` inside `work_area = [left, top, right, bottom]` for `corner`.
    pub fn compute_origin(self, work_area: [i32; 4], size: (i32, i32), margin: i32) -> (i32, i32) {
        let [work_left, work_top, work_right, work_bottom] = work_area;
        let (width, height) = size;
        let x = match self.corner {
            Corner::TopLeft | Corner::BottomLeft => {
                (work_left + margin).min((work_right - width).max(work_left))
            }
            Corner::TopRight | Corner::BottomRight => (work_right - margin - width).max(work_left),
        };
        let y = match self.corner {
            Corner::TopLeft | Corner::TopRight => {
                (work_top + margin).min((work_bottom - height).max(work_top))
            }
            Corner::BottomLeft | Corner::BottomRight => {
                (work_bottom - margin - height).max(work_top)
            }
        };
        (x, y)
    }
}

const MAGIC: &str = "CWCK1";

pub fn encode_config(config: &ClockConfig) -> String {
    format!(
        "{MAGIC}\ncorner={}\nfont_scale={}\nshow_date={}\n",
        config.corner.key(),
        config.font_scale.key(),
        u8::from(config.show_date),
    )
}

pub fn decode_config(text: &str) -> io::Result<ClockConfig> {
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Cấu hình Đồng hồ desktop không hợp lệ.",
        ));
    }
    let mut config = ClockConfig::default();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Dòng cấu hình Đồng hồ desktop không hợp lệ.",
            ));
        };
        match key {
            "corner" => {
                config.corner = Corner::from_key(value).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Vị trí góc đồng hồ không hợp lệ.",
                    )
                })?;
            }
            "font_scale" => {
                config.font_scale = FontScale::from_key(value).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "Cỡ chữ đồng hồ không hợp lệ.")
                })?;
            }
            "show_date" => {
                config.show_date = match value {
                    "0" | "false" => false,
                    "1" | "true" => true,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Trạng thái hiển thị ngày không hợp lệ.",
                        ));
                    }
                };
            }
            _ => {}
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_config_computes_all_four_corners_and_date_heights() {
        let (w_date, h_date) = ClockConfig::default().dimensions();
        let (w_only, h_only) = ClockConfig {
            show_date: false,
            ..ClockConfig::default()
        }
        .dimensions();
        assert_eq!(w_date, w_only);
        assert!(h_only < h_date);

        let area = [0, 0, 1920, 1032];
        let size = (268, 111);
        let tl = ClockConfig {
            corner: Corner::TopLeft,
            ..ClockConfig::default()
        }
        .compute_origin(area, size, 24);
        assert_eq!(tl, (24, 24));

        let tr = ClockConfig {
            corner: Corner::TopRight,
            ..ClockConfig::default()
        }
        .compute_origin(area, size, 24);
        assert_eq!(tr, (1920 - 24 - 268, 24));

        let bl = ClockConfig {
            corner: Corner::BottomLeft,
            ..ClockConfig::default()
        }
        .compute_origin(area, size, 24);
        assert_eq!(bl, (24, 1032 - 24 - 111));

        let br = ClockConfig {
            corner: Corner::BottomRight,
            ..ClockConfig::default()
        }
        .compute_origin(area, size, 24);
        assert_eq!(br, (1920 - 24 - 268, 1032 - 24 - 111));
    }

    #[test]
    fn clock_config_round_trips_through_text_format() {
        let cfg = ClockConfig {
            corner: Corner::BottomLeft,
            font_scale: FontScale::Large,
            show_date: false,
        };
        let encoded = encode_config(&cfg);
        assert_eq!(decode_config(&encoded).unwrap(), cfg);
        assert!(decode_config("INVALID").is_err());
    }
}
