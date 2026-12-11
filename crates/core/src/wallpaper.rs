use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub const MAX_WALLPAPER_PATH_UNITS: usize = 259;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Com,
    SpiFallback,
}

pub fn select_backend(
    saved_fallback: Option<bool>,
    com_available: bool,
    monitor_count: usize,
) -> io::Result<Mode> {
    if saved_fallback == Some(true) {
        return if monitor_count == 1 {
            Ok(Mode::SpiFallback)
        } else {
            Err(io::Error::other(
                "COM không khả dụng. SPI yêu cầu đúng một màn hình.",
            ))
        };
    }
    if com_available {
        return if monitor_count > 0 {
            Ok(Mode::Com)
        } else {
            Err(io::Error::other("Windows chưa báo màn hình đang kết nối."))
        };
    }
    if saved_fallback == Some(false) {
        return Err(io::Error::other("Không mở được COM để dùng mốc khôi phục."));
    }
    if monitor_count == 1 {
        Ok(Mode::SpiFallback)
    } else {
        Err(io::Error::other(
            "COM không khả dụng. SPI yêu cầu đúng một màn hình.",
        ))
    }
}

pub fn is_unc_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw
        .strip_prefix("\\\\?\\")
        .or_else(|| raw.strip_prefix("\\\\.\\"))
    {
        return rest.len() >= 4 && rest[..4].eq_ignore_ascii_case("UNC\\");
    }
    raw.starts_with("\\\\") || raw.starts_with("//")
}

pub fn path_utf16_len(path: &Path) -> usize {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().count()
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().encode_utf16().count()
    }
}

pub fn validate_picture_path(path: &Path, fallback: bool, remote_drive: bool) -> io::Result<()> {
    if is_unc_path(path) || remote_drive {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Ảnh trên ổ mạng hoặc đường dẫn UNC không được hỗ trợ cho hình nền tĩnh. Hãy chép ảnh về ổ cục bộ.",
        ));
    }
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Không tìm thấy ảnh hoặc thư mục: {}", path.display()),
        ));
    }
    if path_utf16_len(path) > MAX_WALLPAPER_PATH_UNITS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            if fallback {
                "Đường dẫn ảnh BMP vượt quá giới hạn 259 ký tự của SPI."
            } else {
                "Đường dẫn ảnh vượt quá giới hạn 259 ký tự của Windows cho hình nền."
            },
        ));
    }
    if fallback && !bmp(path) {
        return Err(io::Error::other(
            "SPI yêu cầu ảnh gốc và ảnh mới là tệp BMP còn tồn tại.",
        ));
    }
    Ok(())
}

pub fn validate_image_header(path: &Path, header: &[u8]) -> io::Result<()> {
    if header.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Tệp ảnh trống hoặc không đọc được: {}", path.display()),
        ));
    }
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    let valid = match ext.as_deref() {
        Some("bmp") => header.len() >= 18 && header.starts_with(b"BM"),
        Some("png") => header.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        Some("jpg" | "jpeg") => header.starts_with(&[0xff, 0xd8, 0xff]),
        Some("gif") => header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a"),
        Some("tif" | "tiff") => header.starts_with(b"II*\0") || header.starts_with(b"MM\0*"),
        _ => false,
    };
    if !valid {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "Tệp ảnh không đúng định dạng hoặc bị hỏng: {}",
                path.display()
            ),
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Position {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}

impl Position {
    pub const ALL: [Self; 6] = [
        Self::Center,
        Self::Tile,
        Self::Stretch,
        Self::Fit,
        Self::Fill,
        Self::Span,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slideshow {
    pub items: Vec<PathBuf>,
    pub interval: u32,
    pub shuffle: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Pictures(BTreeMap<OsString, PathBuf>),
    Slideshow(Slideshow),
    Solid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub position: Position,
    pub style: Option<Vec<u16>>,
    pub tile: Option<Vec<u16>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub source: Source,
    pub layout: Layout,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: OsString,
    pub bounds: [i32; 4],
}

#[derive(Clone)]
pub enum SourceChoice {
    Picture {
        monitor: Option<OsString>,
        path: PathBuf,
    },
    Slideshow(Slideshow),
}

#[derive(Clone, Default)]
pub struct Changes {
    pub source: Option<SourceChoice>,
    pub position: Option<Position>,
    pub color: Option<u32>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.source.is_none() && self.position.is_none() && self.color.is_none()
    }
}

pub fn selected_source(
    current: &State,
    monitors: &[Monitor],
    choice: SourceChoice,
) -> io::Result<Source> {
    match choice {
        SourceChoice::Picture {
            monitor: Some(id),
            path,
        } => {
            let Source::Pictures(mut pictures) = current.source.clone() else {
                return Err(io::Error::other(
                    "Chọn tất cả màn hình để chuyển sang chế độ Ảnh.",
                ));
            };
            if current.layout.position == Position::Span {
                return Err(io::Error::other(
                    "Đổi kiểu Trải rộng trước khi đặt ảnh riêng.",
                ));
            }
            let slot = pictures.get_mut(&id).ok_or_else(|| {
                io::Error::other("Màn hình đã chọn đã ngắt kết nối. Hãy chọn lại.")
            })?;
            *slot = path;
            Ok(Source::Pictures(pictures))
        }
        SourceChoice::Picture {
            monitor: None,
            path,
        } => Ok(Source::Pictures(
            monitors
                .iter()
                .map(|monitor| (monitor.id.clone(), path.clone()))
                .collect(),
        )),
        SourceChoice::Slideshow(slideshow) => Ok(Source::Slideshow(slideshow)),
    }
}

pub fn bmp(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("bmp"))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    pub source: bool,
    pub layout: bool,
    pub color: bool,
}

impl Scope {
    pub fn overlay(self, onto: &State, from: &State) -> State {
        let mut next = onto.clone();
        if self.source {
            next.source = from.source.clone();
        }
        if self.layout {
            next.layout = from.layout.clone();
        }
        if self.color {
            next.color = from.color;
        }
        next
    }

    pub fn includes(self, scope: Self) -> Self {
        Self {
            source: self.source || scope.source,
            layout: self.layout || scope.layout,
            color: self.color || scope.color,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub original: State,
    pub last: State,
    pub scope: Scope,
    /// Set for picture-to-picture changes; mode changes own the whole source.
    pub picture_targets: Option<BTreeSet<OsString>>,
    // Set before the first OS write. Kept on disk if any part fails.
    pub pending: bool,
}

impl Checkpoint {
    pub fn before_write(
        saved: Option<Self>,
        current: &State,
        scope: Scope,
        picture_targets: Option<BTreeSet<OsString>>,
    ) -> Self {
        let (original, scope, picture_targets) = match saved {
            Some(saved) => {
                let original = saved.restore_target(current);
                let targets =
                    match (saved.scope.source, scope.source) {
                        (true, true) => saved.picture_targets.zip(picture_targets).map(
                            |(mut previous, next)| {
                                previous.extend(next);
                                previous
                            },
                        ),
                        (true, false) => saved.picture_targets,
                        _ => picture_targets,
                    };
                (original, saved.scope.includes(scope), targets)
            }
            None => (current.clone(), scope, picture_targets),
        };
        Self {
            original,
            last: current.clone(),
            scope,
            picture_targets,
            pending: true,
        }
    }

    pub fn conflict(&self, current: &State) -> bool {
        self.overlay(current, &self.last) != *current
    }

    pub fn restore_target(&self, current: &State) -> State {
        self.overlay(current, &self.original)
    }

    fn overlay(&self, current: &State, saved: &State) -> State {
        let mut next = self.scope.overlay(current, saved);
        if let (Some(targets), Source::Pictures(current), Source::Pictures(saved)) =
            (&self.picture_targets, &current.source, &saved.source)
        {
            let mut pictures = current.clone();
            for id in targets {
                if let Some(path) = saved.get(id) {
                    pictures.insert(id.clone(), path.clone());
                }
            }
            next.source = Source::Pictures(pictures);
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(color: u32, position: Position) -> State {
        State {
            source: Source::Solid,
            layout: Layout {
                position,
                style: None,
                tile: None,
            },
            color,
        }
    }

    #[test]
    fn baseline_is_preserved_only_for_fields_the_app_already_changed() {
        let layout = Scope {
            layout: true,
            ..Scope::default()
        };
        let color = Scope {
            color: true,
            ..Scope::default()
        };
        let mut record = Checkpoint::before_write(None, &state(0, Position::Center), color, None);
        record.last = state(1, Position::Center);
        let external_layout = state(1, Position::Fill);
        assert!(!record.conflict(&external_layout));
        let next = Checkpoint::before_write(Some(record), &external_layout, layout, None);
        assert_eq!(
            next.restore_target(&state(1, Position::Fit)),
            state(0, Position::Fill)
        );
        assert!(next.conflict(&state(2, Position::Fill)));
    }

    #[test]
    fn restore_preserves_a_field_edited_outside_the_app() {
        let scope = Scope {
            layout: true,
            ..Scope::default()
        };
        let record = Checkpoint::before_write(None, &state(0, Position::Center), scope, None);
        assert_eq!(
            record.restore_target(&state(1, Position::Tile)),
            state(1, Position::Center)
        );
    }

    #[test]
    fn selects_by_monitor_id_instead_of_enumeration_order() {
        let monitors: Vec<_> = ["second", "first"]
            .into_iter()
            .map(|id| Monitor {
                id: id.into(),
                bounds: [0; 4],
            })
            .collect();
        let mut current = state(0, Position::Fill);
        current.source = Source::Pictures(BTreeMap::from([
            ("first".into(), "one.jpg".into()),
            ("second".into(), "two.jpg".into()),
        ]));
        let selection = |id: &str| SourceChoice::Picture {
            monitor: Some(id.into()),
            path: "new.jpg".into(),
        };
        let target = selected_source(&current, &monitors, selection("first")).unwrap();
        assert_eq!(
            target,
            Source::Pictures(BTreeMap::from([
                ("first".into(), "new.jpg".into()),
                ("second".into(), "two.jpg".into()),
            ]))
        );
        assert!(selected_source(&current, &monitors, selection("disconnected")).is_err());
    }

    #[test]
    fn restores_the_selected_monitor_and_preserves_external_edits_on_another() {
        let with_pictures = |first: &str, second: &str| {
            let mut state = state(0, Position::Fill);
            state.source = Source::Pictures(BTreeMap::from([
                ("one".into(), first.into()),
                ("two".into(), second.into()),
            ]));
            state
        };
        let mut checkpoint = Checkpoint::before_write(
            None,
            &with_pictures("original", "before"),
            Scope {
                source: true,
                ..Scope::default()
            },
            Some(BTreeSet::from(["one".into()])),
        );
        checkpoint.last = with_pictures("applied", "before");
        let current = with_pictures("applied", "external");
        assert!(!checkpoint.conflict(&current));
        assert_eq!(
            checkpoint.restore_target(&current),
            with_pictures("original", "external")
        );
    }

    #[test]
    fn backend_selection_covers_com_single_spi_and_multi_monitor_spi_rejection() {
        // Path 1: COM available for single and multiple monitors.
        assert_eq!(select_backend(None, true, 1).unwrap(), Mode::Com);
        assert_eq!(select_backend(None, true, 2).unwrap(), Mode::Com);
        assert_eq!(select_backend(Some(false), true, 2).unwrap(), Mode::Com);
        assert!(select_backend(None, true, 0).is_err());

        // Path 2: COM unavailable -> SPI fallback permitted only with exactly 1 monitor.
        assert_eq!(select_backend(None, false, 1).unwrap(), Mode::SpiFallback);
        assert_eq!(
            select_backend(Some(true), false, 1).unwrap(),
            Mode::SpiFallback
        );

        // Path 3: COM unavailable with 2+ monitors -> SPI rejected with explicit reason.
        let err = select_backend(None, false, 2).unwrap_err();
        assert!(err.to_string().contains("đúng một màn hình"));
        let err_saved = select_backend(Some(true), true, 2).unwrap_err();
        assert!(err_saved.to_string().contains("đúng một màn hình"));

        // COM checkpoint cannot downgrade to SPI when COM is unavailable.
        let err_com_checkpoint = select_backend(Some(false), false, 1).unwrap_err();
        assert!(err_com_checkpoint.to_string().contains("COM"));
    }

    #[test]
    fn rejects_network_paths_long_paths_and_corrupt_or_empty_images() {
        // UNC and mapped network drives.
        let unc = Path::new(r"\\fileserver\share\wall.jpg");
        assert!(is_unc_path(unc));
        assert!(
            validate_picture_path(unc, false, false)
                .unwrap_err()
                .to_string()
                .contains("ổ mạng")
        );
        assert!(is_unc_path(Path::new(r"\\?\UNC\fileserver\share\wall.bmp")));
        assert!(
            validate_picture_path(Path::new(r"Z:\wall.jpg"), false, true)
                .unwrap_err()
                .to_string()
                .contains("ổ mạng")
        );

        // Long paths exceeding MAX_WALLPAPER_PATH_UNITS (259).
        let long = PathBuf::from(format!(r"C:\{}\wall.bmp", "a".repeat(260)));
        assert!(path_utf16_len(&long) > MAX_WALLPAPER_PATH_UNITS);
        assert!(
            validate_picture_path(&long, false, false)
                .unwrap_err()
                .to_string()
                .contains("259")
        );
        assert!(
            validate_picture_path(&long, true, false)
                .unwrap_err()
                .to_string()
                .contains("SPI")
        );

        // SPI requires BMP extension.
        assert!(validate_picture_path(Path::new(r"C:\wall.png"), true, false).is_err());
        assert!(validate_picture_path(Path::new(r"C:\wall.bmp"), true, false).is_ok());
        assert!(validate_picture_path(Path::new(r"C:\wall.png"), false, false).is_ok());

        // Header checks for empty, corrupt, and valid images.
        assert!(validate_image_header(Path::new("a.jpg"), &[]).is_err());
        assert!(validate_image_header(Path::new("a.jpg"), b"NOT_A_JPEG").is_err());
        assert!(validate_image_header(Path::new("a.bmp"), b"BMshort").is_err());
        assert!(
            validate_image_header(
                Path::new("a.bmp"),
                &[b'B', b'M', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 40, 0, 0, 0]
            )
            .is_ok()
        );
        assert!(
            validate_image_header(
                Path::new("a.png"),
                &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
            )
            .is_ok()
        );
        assert!(validate_image_header(Path::new("a.jpeg"), &[0xff, 0xd8, 0xff, 0xe0]).is_ok());
        assert!(validate_image_header(Path::new("a.gif"), b"GIF89a").is_ok());
        assert!(validate_image_header(Path::new("a.tif"), b"II*\0").is_ok());
    }

    #[test]
    fn span_position_rejects_per_monitor_selection_and_all_six_positions_are_tracked() {
        assert_eq!(Position::ALL.len(), 6);
        let monitors = vec![
            Monitor {
                id: "m1".into(),
                bounds: [0, 0, 1920, 1080],
            },
            Monitor {
                id: "m2".into(),
                bounds: [1920, 0, 3840, 1080],
            },
        ];
        let mut span_state = state(0x112233, Position::Span);
        span_state.source = Source::Pictures(BTreeMap::from([
            ("m1".into(), PathBuf::from(r"C:\shared.jpg")),
            ("m2".into(), PathBuf::from(r"C:\shared.jpg")),
        ]));
        assert!(
            selected_source(
                &span_state,
                &monitors,
                SourceChoice::Picture {
                    monitor: Some("m1".into()),
                    path: PathBuf::from(r"C:\other.jpg"),
                }
            )
            .is_err()
        );
        // Shared selection (monitor: None) updates every monitor.
        let shared = selected_source(
            &span_state,
            &monitors,
            SourceChoice::Picture {
                monitor: None,
                path: PathBuf::from(r"C:\other.jpg"),
            },
        )
        .unwrap();
        assert_eq!(
            shared,
            Source::Pictures(BTreeMap::from([
                ("m1".into(), PathBuf::from(r"C:\other.jpg")),
                ("m2".into(), PathBuf::from(r"C:\other.jpg")),
            ]))
        );
    }
}
