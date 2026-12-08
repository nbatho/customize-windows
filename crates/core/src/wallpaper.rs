use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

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
}
