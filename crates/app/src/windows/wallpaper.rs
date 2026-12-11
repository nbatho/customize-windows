mod backend;
mod com;
mod store;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::wallpaper::{
    Changes, Checkpoint, Monitor, Position, Scope, Source, State, selected_source,
};

use self::backend::{Backend, context};
use self::store::{Journal, Record};

pub(super) struct View {
    pub monitors: Vec<Monitor>,
    pub state: State,
    pub fallback: bool,
    pub saved: bool,
    pub pending: bool,
}

pub(super) enum Job {
    Read,
    Apply {
        monitors: Vec<Monitor>,
        changes: Changes,
    },
    Restore {
        monitors: Vec<Monitor>,
        observed: Option<State>,
    },
}

pub(super) struct Outcome {
    pub view: Option<View>,
    pub status: String,
    pub succeeded: bool,
    pub conflict: Option<State>,
}

pub(super) fn supported(build: Option<WindowsBuild>) -> bool {
    build.is_some_and(|build| matches!(build.build, 26200 | 26300))
        && super::native_x64().unwrap_or(false)
}

pub(super) fn primary_picture() -> Option<PathBuf> {
    let (desktop, monitors) = com::Desktop::open()
        .and_then(|desktop| Ok((desktop.monitors()?, desktop)))
        .map(|(monitors, desktop)| (desktop, monitors))
        .ok()?;
    let primary = monitors
        .iter()
        .find(|monitor| monitor.bounds[..2] == [0, 0])?;
    desktop
        .picture(&primary.id)
        .ok()
        .filter(|path| path.is_absolute())
}

pub(super) fn execute(job: Job) -> Outcome {
    let error = |error: io::Error| Outcome {
        view: None,
        status: error.to_string(),
        succeeded: false,
        conflict: None,
    };
    let journal = match Journal::open() {
        Ok(journal) => journal,
        Err(err) => return error(context("Không mở được mốc khôi phục hình nền", err)),
    };
    let saved = match journal.read() {
        Ok(record) => record,
        Err(err) => return error(context("Không đọc được mốc khôi phục hình nền", err)),
    };
    let backend = match Backend::open(saved.as_ref().map(|record| record.fallback)) {
        Ok(backend) => backend,
        Err(err) => return error(err),
    };

    let read_view = |saved: Option<&Record>| -> io::Result<View> {
        let monitors = backend.monitors()?;
        let state = backend.read(&monitors)?;
        Ok(View {
            monitors,
            state,
            fallback: backend.fallback(),
            saved: saved.is_some(),
            pending: saved.is_some_and(|saved| saved.checkpoint.pending),
        })
    };
    let before = match read_view(saved.as_ref()) {
        Ok(before) => before,
        Err(err) => return error(err),
    };

    let (message, conflict, view) = match job {
        Job::Read => (Ok(""), None, Ok(before)),
        Job::Apply { monitors, changes } => {
            let result = if monitors != before.monitors {
                Err(io::Error::other(
                    "Cấu hình màn hình đã đổi. Hãy chọn lại trước khi áp dụng.",
                ))
            } else {
                apply(&backend, &journal, &before, saved, changes)
            };
            (
                result,
                None,
                journal.read().and_then(|saved| read_view(saved.as_ref())),
            )
        }
        Job::Restore { monitors, observed } => {
            let mut conflict = None;
            let result = if monitors != before.monitors {
                Err(io::Error::other(
                    "Cấu hình màn hình đã đổi. Hãy kiểm tra rồi thử khôi phục lại.",
                ))
            } else if let Some(record) = saved {
                let checkpoint = &record.checkpoint;
                let target = checkpoint.restore_target(&before.state);
                if target == before.state {
                    journal.clear().map(|()| "Hình nền đã ở trạng thái gốc.")
                } else if checkpoint.conflict(&before.state)
                    && observed.as_ref() != Some(&before.state)
                {
                    conflict = Some(before.state.clone());
                    Err(io::Error::other(
                        "Trạng thái hình nền đã đổi. Cần xác nhận trước khi khôi phục.",
                    ))
                } else {
                    restore(&backend, &journal, &before, record, &target)
                }
            } else {
                Err(io::Error::other("Chưa có hình nền để khôi phục."))
            };
            (
                result,
                conflict,
                journal.read().and_then(|saved| read_view(saved.as_ref())),
            )
        }
    };

    match (message, view) {
        (Ok(message), Ok(view)) => Outcome {
            view: Some(view),
            status: message.into(),
            succeeded: true,
            conflict,
        },
        (Err(err), Ok(view)) => Outcome {
            view: Some(view),
            status: err.to_string(),
            succeeded: false,
            conflict,
        },
        (result, Err(err)) => error(match result {
            Ok(_) => context("Không đọc lại được hình nền", err),
            Err(original) => context(&original.to_string(), err),
        }),
    }
}

fn apply(
    backend: &Backend,
    journal: &Journal,
    before: &View,
    saved: Option<Record>,
    changes: Changes,
) -> io::Result<&'static str> {
    let previous = saved.map(|saved| saved.checkpoint);
    if previous
        .as_ref()
        .is_some_and(|saved| saved.conflict(&before.state))
    {
        return Err(io::Error::other(
            "Hình nền đã thay đổi hoặc lần ghi trước chưa xong. Hãy khôi phục trước.",
        ));
    }
    let mut target = before.state.clone();
    if let Some(source) = changes.source {
        target.source = selected_source(&before.state, &before.monitors, source)?;
    }
    if let Some(position) = changes.position {
        target.layout.position = position;
    }
    if let Some(color) = changes.color {
        target.color = color;
    }
    let scope = Scope {
        source: target.source != before.state.source,
        layout: target.layout != before.state.layout,
        color: target.color != before.state.color,
    };
    if scope == Scope::default() {
        return Ok("Hình nền đã khớp lựa chọn.");
    }
    if scope.source && before.state.source == Source::Solid {
        return Err(io::Error::other(
            "Đổi chế độ Nền màu sang Ảnh trong Windows Settings trước khi chọn nguồn mới.",
        ));
    }
    let prior_scope = previous
        .as_ref()
        .map_or(Scope::default(), |saved| saved.scope);
    let prior_picture_targets = previous
        .as_ref()
        .and_then(|saved| saved.picture_targets.clone());
    let targets = if scope.source {
        picture_changes(&before.state.source, &target.source)
    } else {
        None
    };
    // The Shell may write the fit keys when it switches the background mode.
    // Preserve them while the change is pending, then keep ownership only if changed.
    let pending_scope = Scope {
        layout: scope.layout || scope.source,
        source: scope.source
            || (scope.layout
                && (before.state.layout.position == Position::Span
                    || target.layout.position == Position::Span)),
        ..scope
    };
    if pending_scope.source {
        validate_source(
            &before.monitors,
            &before.state.source,
            before.fallback,
            targets.as_ref(),
            false,
        )
        .map_err(|error| context("Không thể lưu trạng thái hiện tại để khôi phục", error))?;
    }
    validate_target(before, &target, scope, true)?;
    let prior_record = previous.clone().map(|checkpoint| Record {
        fallback: before.fallback,
        checkpoint,
    });
    let mut record = Record {
        fallback: before.fallback,
        checkpoint: Checkpoint::before_write(previous, &before.state, pending_scope, targets),
    };
    save(journal, &record)?;
    if let Err(error) = ensure_unchanged(backend, before) {
        let _ = match &prior_record {
            Some(prior) => journal.save(prior),
            None => journal.clear(),
        };
        return Err(error);
    }
    backend.write(&before.monitors, &before.state, &target, scope, false)?;
    let actual = verify(backend, &before.monitors, &target, false)?;
    record.checkpoint.scope = prior_scope.includes(Scope {
        layout: actual.layout != before.state.layout,
        ..scope
    });
    if !scope.source {
        record.checkpoint.picture_targets = prior_picture_targets;
    }
    record.checkpoint.last = actual;
    record.checkpoint.pending = false;
    save(journal, &record)?;
    Ok("Đã áp dụng và đọc lại hình nền.")
}

fn restore(
    backend: &Backend,
    journal: &Journal,
    before: &View,
    mut record: Record,
    target: &State,
) -> io::Result<&'static str> {
    let scope = record.checkpoint.scope;
    validate_target(before, target, scope, false)?;
    if !matches!(&before.state.source, Source::Pictures(_)) {
        record.checkpoint.picture_targets = None;
    }
    record.checkpoint.last = before.state.clone();
    record.checkpoint.pending = true;
    save(journal, &record)?;
    ensure_unchanged(backend, before)?;
    backend.write(&before.monitors, &before.state, target, scope, true)?;
    verify(backend, &before.monitors, target, true)?;
    journal.clear()?;
    Ok("Đã khôi phục và đọc lại hình nền.")
}

fn verify(
    backend: &Backend,
    monitors: &[Monitor],
    target: &State,
    restoring: bool,
) -> io::Result<State> {
    // The Shell can report its previous mode briefly after a successful COM call.
    // Retry only on this worker, with a fixed limit, and never issue another write.
    for attempt in 0..3 {
        if attempt != 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        match backend.read(monitors) {
            Ok(actual) if matches_target(&actual, target, restoring) => return Ok(actual),
            Err(error) if attempt == 2 => {
                return Err(context(
                    "Không đọc lại được hình nền. Mốc khôi phục vẫn còn",
                    error,
                ));
            }
            _ => {}
        }
    }
    Err(io::Error::other(
        "Windows trả về hình nền khác giá trị yêu cầu. Mốc khôi phục vẫn còn.",
    ))
}

fn ensure_unchanged(backend: &Backend, before: &View) -> io::Result<()> {
    if backend.read(&before.monitors)? != before.state {
        return Err(io::Error::other(
            "Windows đã đổi hình nền trước khi ghi. Hãy làm mới.",
        ));
    }
    Ok(())
}

fn save(journal: &Journal, record: &Record) -> io::Result<()> {
    journal
        .save(record)
        .map_err(|error| context("Không lưu và xác minh được mốc khôi phục hình nền", error))
}

fn matches_target(actual: &State, target: &State, raw_layout: bool) -> bool {
    let source_matches = match (&actual.source, &target.source) {
        (Source::Slideshow(actual), Source::Slideshow(target)) => {
            actual.interval == target.interval
                && actual.shuffle == target.shuffle
                && (actual.items == target.items
                    || matches!(&target.items[..], [folder] if folder.is_dir()
                        && actual.items.iter().all(|item| item.parent() == Some(folder.as_path()))
                        && !actual.items.is_empty()))
        }
        _ => actual.source == target.source,
    };
    source_matches
        && actual.color == target.color
        && actual.layout.position == target.layout.position
        && (!raw_layout || actual.layout == target.layout)
}

fn validate_target(
    before: &View,
    target: &State,
    scope: Scope,
    strict_target: bool,
) -> io::Result<()> {
    if before.fallback
        && (target.layout != before.state.layout || target.color != before.state.color)
    {
        return Err(io::Error::other("Đổi kiểu khớp và màu nền cần COM."));
    }
    if scope.source {
        let changed = picture_changes(&before.state.source, &target.source);
        validate_source(
            &before.monitors,
            &target.source,
            before.fallback,
            changed.as_ref(),
            strict_target,
        )?;
    }
    if target.layout.position == Position::Span && (scope.source || scope.layout) {
        if let Source::Pictures(paths) = &target.source {
            if paths
                .values()
                .next()
                .is_some_and(|first| paths.values().any(|path| path != first))
            {
                return Err(io::Error::other(
                    "Chọn một ảnh cho tất cả màn hình trước khi dùng kiểu Trải rộng.",
                ));
            }
        }
    }
    Ok(())
}

fn picture_changes(before: &Source, target: &Source) -> Option<BTreeSet<OsString>> {
    if let (Source::Pictures(before), Source::Pictures(target)) = (before, target) {
        return Some(
            target
                .iter()
                .filter(|(id, path)| before.get(*id) != Some(*path))
                .map(|(id, _)| id.clone())
                .collect(),
        );
    }
    None
}

fn validate_source(
    monitors: &[Monitor],
    source: &Source,
    fallback: bool,
    pictures_to_write: Option<&BTreeSet<OsString>>,
    strict_target: bool,
) -> io::Result<()> {
    let missing = |path: &Path| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("Không tìm thấy ảnh hoặc thư mục: {}", path.display()),
        )
    };
    match source {
        Source::Pictures(pictures) => {
            if pictures.len() != monitors.len()
                || monitors
                    .iter()
                    .any(|monitor| !pictures.contains_key(&monitor.id))
            {
                return Err(io::Error::other(
                    "Hãy kết nối lại đúng các màn hình có trong mốc hình nền.",
                ));
            }
            for (id, path) in pictures {
                if pictures_to_write.is_some_and(|ids| !ids.contains(id)) {
                    continue;
                }
                backend::validate_picture_file(path, fallback, strict_target)?;
            }
        }
        Source::Slideshow(slide) if !fallback => {
            if slide.interval == 0 || slide.items.is_empty() || slide.items.len() > com::MAX_ITEMS {
                return Err(io::Error::other(
                    "Nguồn hoặc chu kỳ trình chiếu không hợp lệ.",
                ));
            }
            if let [folder] = &slide.items[..] {
                if folder.is_absolute() && folder.is_dir() {
                    let has_images = std::fs::read_dir(folder)?
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .any(|path| path.is_file() && is_image(&path));
                    return if has_images {
                        Ok(())
                    } else {
                        Err(io::Error::other(
                            "Thư mục trình chiếu chưa có ảnh được hỗ trợ.",
                        ))
                    };
                }
            }
            for path in &slide.items {
                if !path.is_absolute() || !path.is_file() {
                    return Err(missing(path));
                }
            }
        }
        Source::Solid if !fallback => {}
        _ => {
            return Err(io::Error::other(
                "Không thể dùng SPI cho trình chiếu hoặc nền màu.",
            ));
        }
    }
    Ok(())
}

fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff"]
            .into_iter()
            .any(|value| extension.eq_ignore_ascii_case(value))
    })
}
