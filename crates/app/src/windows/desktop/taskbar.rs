use customize_windows_core::taskbar_settings::{
    self as transaction, Error, Record, Records, SETTING_COUNT, Setting, Transaction, Value,
};

use crate::windows::taskbar_settings::{
    LockedSettings, Settings, saved_records, temporary_auto_hide_saved,
};

#[derive(Clone, Copy)]
struct Draft {
    before: Value,
    desired: Value,
}

#[derive(Clone, Copy)]
enum RestoreDecision {
    Check(Option<Record>),
    Keep,
    Confirmed(Record, Value),
}

type Decisions = [RestoreDecision; SETTING_COUNT];
const NO_RESTORE: Decisions = [RestoreDecision::Keep; SETTING_COUNT];

#[derive(Clone, Copy)]
pub(super) enum Action {
    Apply,
    Restore,
    EnableGlass,
    RestoreGlass,
    ToggleAutoHide,
    AdaptiveAutoHide(bool),
}

pub(super) const fn label(setting: Setting) -> &'static str {
    match setting {
        Setting::AutoHide => "Tự ẩn Taskbar",
        Setting::Transparency => "Hiệu ứng trong suốt",
        Setting::Alignment => "Căn nút Taskbar",
        Setting::Combine => "Gộp nút cửa sổ",
        Setting::CombineSecondary => "Gộp nút, màn hình phụ",
        Setting::Search => "Nút Search",
        Setting::Widgets => "Nút Widgets",
        Setting::TaskView => "Nút Task View",
        Setting::ClockSeconds => "Giây đồng hồ khay",
        Setting::AccentOnTaskbar => "Màu nhấn Taskbar & Start",
        Setting::Animations => "Hoạt ảnh Taskbar",
        Setting::Badges => "Huy hiệu số thông báo",
        Setting::ShowDesktopButton => "Nút Show Desktop góc phải",
        Setting::AeroPeek => "Aero Peek xem nhanh Desktop",
        Setting::EndTask => "Nút End Task chuột phải",
        Setting::MultiMonitorEnabled => "Taskbar trên mọi màn hình",
        Setting::MultiMonitorMode => "Chế độ Taskbar màn phụ",
        Setting::ThumbnailHoverDelay => "Độ trễ hiện hình thu nhỏ",
        Setting::JumpListMax => "Số mục tối đa Jump List",
    }
}

pub(super) fn select_label(setting: Setting, value: Option<Value>) -> String {
    match (setting, value) {
        (_, Some(Value::Missing)) => "Mặc định".into(),
        (Setting::Search, Some(Value::Number(3))) => "Kèm nhãn".into(),
        (Setting::Alignment, Some(Value::Number(0))) => "Trái".into(),
        (Setting::Alignment, Some(Value::Number(1))) => "Giữa".into(),
        (Setting::Combine | Setting::CombineSecondary, Some(Value::Number(1))) => {
            "Khi thanh đầy".into()
        }
        (Setting::MultiMonitorMode, Some(Value::Number(0))) => "Mọi màn hình".into(),
        (Setting::MultiMonitorMode, Some(Value::Number(1))) => "Chính & nơi mở".into(),
        (Setting::MultiMonitorMode, Some(Value::Number(2))) => "Chỉ nơi mở".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(0))) => "Tức thì (0ms)".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(ms))) => format!("{ms} ms"),
        (Setting::JumpListMax, Some(Value::Number(n))) => format!("{n} mục"),
        _ => value_label(setting, value),
    }
}

pub(super) const fn has_dropdown(setting: Setting) -> bool {
    matches!(setting.choices().first(), Some(Value::Number(_)))
}

pub(super) fn value_label(setting: Setting, value: Option<Value>) -> String {
    match (setting, value) {
        (_, Some(Value::On)) => "Bật".into(),
        (_, Some(Value::Off)) => "Tắt".into(),
        (_, Some(Value::Missing)) => "Mặc định Windows".into(),
        (Setting::Alignment, Some(Value::Number(0))) => "Căn trái".into(),
        (Setting::Alignment, Some(Value::Number(1))) => "Căn giữa".into(),
        (Setting::Combine | Setting::CombineSecondary, Some(Value::Number(0))) => "Luôn gộp".into(),
        (Setting::Combine | Setting::CombineSecondary, Some(Value::Number(1))) => {
            "Gộp khi thanh đầy".into()
        }
        (Setting::Combine | Setting::CombineSecondary, Some(Value::Number(2))) => {
            "Không gộp".into()
        }
        (Setting::Search, Some(Value::Number(0))) => "Ẩn".into(),
        (Setting::Search, Some(Value::Number(1))) => "Biểu tượng".into(),
        (Setting::Search, Some(Value::Number(2))) => "Ô tìm kiếm".into(),
        (Setting::Search, Some(Value::Number(3))) => "Biểu tượng kèm nhãn".into(),
        (Setting::MultiMonitorMode, Some(Value::Number(0))) => "Mọi thanh tác vụ".into(),
        (Setting::MultiMonitorMode, Some(Value::Number(1))) => "Màn chính & nơi cửa sổ mở".into(),
        (Setting::MultiMonitorMode, Some(Value::Number(2))) => "Chỉ nơi cửa sổ mở".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(0))) => "Tức thì (0 ms)".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(100))) => "Nhanh (100 ms)".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(400))) => "Mặc định (400 ms)".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(1000))) => "Chậm (1000 ms)".into(),
        (Setting::ThumbnailHoverDelay, Some(Value::Number(ms))) => format!("{ms} ms"),
        (Setting::JumpListMax, Some(Value::Number(10))) => "10 mục (Mặc định)".into(),
        (Setting::JumpListMax, Some(Value::Number(n))) => format!("{n} mục"),
        (_, Some(Value::Number(number))) => format!("Không nhận diện ({number})"),
        (_, None) => "Không dùng được".into(),
    }
}

pub(super) struct Panel {
    settings: Settings,
    current: [Option<Value>; SETTING_COUNT],
    unavailable: [Option<String>; SETTING_COUNT],
    drafts: [Option<Draft>; SETTING_COUNT],
    records: Records,
    journal_readable: bool,
    adaptive: Result<bool, String>,
    pub(super) feedback: String,
    pub(super) details: Vec<String>,
    operation: Option<(Action, Receiver<Outcome>)>,
}

struct Outcome {
    clear_drafts: [bool; SETTING_COUNT],
    feedback: String,
    details: Vec<String>,
}

impl Panel {
    pub(super) fn new(settings: Settings) -> Self {
        Self {
            settings,
            current: [None; SETTING_COUNT],
            unavailable: std::array::from_fn(|_| None),
            drafts: [None; SETTING_COUNT],
            records: [None; SETTING_COUNT],
            journal_readable: true,
            adaptive: Ok(false),
            feedback: String::new(),
            details: Vec::new(),
            operation: None,
        }
    }

    pub(super) fn refresh(&mut self) {
        if self.busy() {
            return;
        }
        self.adaptive = temporary_auto_hide_saved().map_err(|error| error.to_string());
        for setting in Setting::ALL {
            let index = setting as usize;
            match self.settings.read(setting) {
                Ok(value) => {
                    self.current[index] = Some(value);
                    self.unavailable[index] = None;
                }
                Err(error) => {
                    self.current[index] = None;
                    self.unavailable[index] = Some(error.to_string());
                }
            }
        }
        self.update_records(saved_records());
    }

    fn update_records(&mut self, result: std::io::Result<Records>) {
        match result {
            Ok(records) => {
                self.records = records;
                if !self.journal_readable && self.feedback == "Không đọc được mốc khôi phục."
                {
                    self.feedback.clear();
                    self.details.clear();
                }
                self.journal_readable = true;
            }
            Err(error) => {
                self.journal_readable = false;
                self.records = [None; SETTING_COUNT];
                self.feedback = "Không đọc được mốc khôi phục.".into();
                self.details = vec![error.to_string()];
            }
        }
    }

    pub(super) fn journal_readable(&self) -> bool {
        self.journal_readable
    }

    pub(super) fn available(&self, setting: Setting) -> bool {
        !self.busy()
            && self.journal_readable
            && self.current[setting as usize].is_some()
            && (setting != Setting::AutoHide || self.adaptive == Ok(false))
    }

    pub(super) fn changed(&self, setting: Setting) -> bool {
        self.drafts[setting as usize].is_some()
    }

    pub(super) fn unavailable_reason(&self, setting: Setting) -> Option<&str> {
        if let Some(reason) = self.unavailable[setting as usize].as_deref() {
            return Some(reason);
        }
        if setting == Setting::AutoHide && self.adaptive != Ok(false) {
            return Some(
                self.adaptive
                    .as_ref()
                    .err()
                    .map_or("Đang có mốc tự ẩn tạm thời.", String::as_str),
            );
        }
        None
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn value(&self, setting: Setting) -> Option<Value> {
        self.drafts[setting as usize]
            .map(|draft| draft.desired)
            .or(self.current[setting as usize])
    }

    pub(super) fn subtitle(&self, setting: Setting, fallback: &str) -> String {
        if self.busy() || self.unavailable_reason(setting).is_some() {
            return self.status(setting);
        }
        let value = self.value(setting);
        if setting == Setting::Search && value == Some(Value::Number(0)) {
            return if self.changed(setting) {
                "Sẽ ẩn nút. Win+S vẫn mở tìm kiếm."
            } else {
                "Đã ẩn nút. Nhấn Win+S để tìm kiếm."
            }
            .into();
        }
        if self.changed(setting)
            || value.is_some_and(|v| !setting.accepts(v))
            || (setting == Setting::Alignment && value == Some(Value::Missing))
        {
            return self.status(setting);
        }
        fallback.into()
    }

    pub(super) fn status(&self, setting: Setting) -> String {
        if self.busy() {
            return "Đang xử lý…".into();
        }
        let index = setting as usize;
        if let Some(reason) = &self.unavailable[index] {
            return reason.clone();
        }
        if setting == Setting::AutoHide && self.adaptive != Ok(false) {
            return self
                .adaptive
                .as_ref()
                .err()
                .cloned()
                .unwrap_or_else(|| "Đang có mốc tự ẩn tạm thời".into());
        }
        let value = self.value(setting);
        if self.drafts[index].is_some() {
            format!(
                "{} → {}",
                value_label(setting, self.current[index]),
                value_label(setting, value)
            )
        } else {
            value_label(setting, value)
        }
    }

    pub(super) fn auto_hide(&self) -> bool {
        self.current[Setting::AutoHide as usize] == Some(Value::On)
    }

    pub(super) fn adaptive_saved(&self) -> bool {
        self.adaptive == Ok(true)
    }

    pub(super) fn adaptive_readable(&self) -> bool {
        self.adaptive.is_ok()
    }

    pub(super) fn auto_hide_available(&self) -> bool {
        self.current[Setting::AutoHide as usize].is_some()
    }

    pub(super) fn auto_hide_pending(&self) -> bool {
        self.records[Setting::AutoHide as usize].is_some_and(|record| record.pending)
    }

    pub(super) fn dropdown_values(&self, setting: Setting) -> impl Iterator<Item = Value> {
        let choices = setting.choices();
        let original = self.current[setting as usize].filter(|value| !choices.contains(value));
        choices.iter().copied().chain(original)
    }

    pub(super) fn toggle(&mut self, setting: Setting) {
        let Some(before) = self.current[setting as usize] else {
            return;
        };
        let desired = match self.value(setting).unwrap_or(before) {
            Value::On => Value::Off,
            Value::Off if !matches!(before, Value::Off | Value::On) => before,
            _ => Value::On,
        };
        self.set_value(setting, desired);
    }

    pub(super) fn set_value(&mut self, setting: Setting, desired: Value) {
        if !self.available(setting) {
            return;
        }
        let index = setting as usize;
        let Some(before) = self.current[index] else {
            return;
        };
        if desired != before && !setting.accepts(desired) {
            return;
        }
        self.drafts[index] = (desired != before).then_some(Draft { before, desired });
        self.feedback.clear();
        self.details.clear();
    }

    pub(super) fn discard_drafts(&mut self) {
        self.drafts = [None; SETTING_COUNT];
        self.feedback.clear();
        self.details.clear();
    }

    pub(super) fn pending_count(&self) -> usize {
        Setting::ALL
            .into_iter()
            .filter(|&setting| self.available(setting) && self.drafts[setting as usize].is_some())
            .count()
    }

    pub(super) fn can_apply(&self) -> bool {
        self.pending_count() > 0
    }

    pub(super) fn can_restore(&self) -> bool {
        Setting::ALL
            .into_iter()
            .any(|setting| self.available(setting) && self.records[setting as usize].is_some())
    }

    pub(super) fn saved(&self, setting: Setting) -> Option<(Record, Option<Value>)> {
        self.records[setting as usize].map(|record| (record, self.current[setting as usize]))
    }

    fn restore_decisions(&self, confirm: impl FnMut(&str) -> bool) -> Decisions {
        self.scoped_decisions(None, confirm)
    }

    fn scoped_decisions(
        &self,
        only: Option<Setting>,
        mut confirm: impl FnMut(&str) -> bool,
    ) -> Decisions {
        // A prompt for one item may remain open while another item's
        // checkpoint changes. Bind every decision to the displayed list.
        let mut decisions = self.records.map(RestoreDecision::Check);
        for setting in Setting::ALL {
            if only.is_some_and(|item| item != setting) {
                decisions[setting as usize] = RestoreDecision::Keep;
                continue;
            }
            let Some((record, Some(current))) = self.saved(setting) else {
                continue;
            };
            if current == record.original || !transaction::conflicts(record, current) {
                continue;
            }
            let question = format!(
                "{} đã đổi bên ngoài ứng dụng.\n\nHiện tại  ·  {}\nMốc gốc  ·  {}\n\nGhi đè để khôi phục mục này?",
                label(setting),
                value_label(setting, Some(current)),
                value_label(setting, Some(record.original))
            );
            decisions[setting as usize] = if confirm(&question) {
                RestoreDecision::Confirmed(record, current)
            } else {
                RestoreDecision::Keep
            };
        }
        decisions
    }

    pub(super) fn start(
        &mut self,
        action: Action,
        confirm: impl FnMut(&str) -> bool,
        notify: impl FnOnce() + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        let settings = self.settings;
        let mut drafts = self.drafts;
        let decisions = match action {
            Action::Restore => self.restore_decisions(confirm),
            Action::RestoreGlass => self.scoped_decisions(Some(Setting::Transparency), confirm),
            Action::EnableGlass => {
                let index = Setting::Transparency as usize;
                let Some(before) = self.current[index] else {
                    return;
                };
                drafts[index] = Some(Draft {
                    before,
                    desired: Value::On,
                });
                NO_RESTORE
            }
            _ => NO_RESTORE,
        };
        let (sender, receiver) = mpsc::channel();
        match std::thread::Builder::new().spawn(move || {
            let result = operate(settings, drafts, action, decisions);
            // Send the completed value before notifying the UI thread.
            let _ = sender.send(result);
            notify();
        }) {
            Ok(_) => {
                self.operation = Some((action, receiver));
                self.feedback = if matches!(
                    action,
                    Action::Restore | Action::RestoreGlass | Action::AdaptiveAutoHide(false)
                ) {
                    "Đang khôi phục…"
                } else {
                    "Đang áp dụng…"
                }
                .into();
                self.details.clear();
            }
            Err(error) => {
                self.feedback = "Không thể bắt đầu thao tác.".into();
                self.details = vec![error.to_string()];
            }
        }
    }

    pub(super) fn finish(&mut self) -> Option<Action> {
        let (action, operation) = self.operation.as_ref()?;
        let action = *action;
        let outcome = match operation.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Outcome {
                clear_drafts: [false; SETTING_COUNT],
                feedback: "Thao tác bị gián đoạn.".into(),
                details: vec!["Mở Khôi phục để kiểm tra các mục đã lưu.".into()],
            },
        };
        self.operation = None;
        for (draft, clear) in self.drafts.iter_mut().zip(outcome.clear_drafts) {
            if clear {
                *draft = None;
            }
        }
        self.feedback = outcome.feedback;
        self.details = outcome.details;
        self.refresh();
        Some(action)
    }
}

fn operate(
    settings: Settings,
    drafts: [Option<Draft>; SETTING_COUNT],
    action: Action,
    decisions: Decisions,
) -> Outcome {
    if let Action::AdaptiveAutoHide(hidden) = action {
        let result = LockedSettings::lock(settings)
            .map_err(Error::from)
            .and_then(|backend| backend.adaptive_auto_hide(hidden));
        return Outcome {
            clear_drafts: [false; SETTING_COUNT],
            feedback: match &result {
                Ok(()) if hidden => "Đã đối chiếu tự ẩn theo quy tắc.",
                Ok(()) => "Đã trả tự ẩn về trạng thái trước quy tắc.",
                Err(_) => "Tự ẩn tạm thời chưa hoàn tất.",
            }
            .into(),
            details: result.err().map(error_reason).into_iter().collect(),
        };
    }
    match LockedSettings::open(settings) {
        Ok((backend, mut records)) => {
            operate_items(&backend, &mut records, drafts, action, decisions)
        }
        Err(error) => Outcome {
            clear_drafts: [false; SETTING_COUNT],
            feedback: "Không thể mở mốc khôi phục.".into(),
            details: vec![error.to_string()],
        },
    }
}

fn operate_items(
    backend: &impl Transaction,
    records: &mut Records,
    drafts: [Option<Draft>; SETTING_COUNT],
    action: Action,
    decisions: Decisions,
) -> Outcome {
    let mut failures = Vec::new();
    let mut clear_drafts = [false; SETTING_COUNT];
    let mut completed = 0;
    let mut taskbar_registry_checked = false;
    for setting in Setting::ALL {
        if matches!(action, Action::EnableGlass | Action::RestoreGlass)
            && setting != Setting::Transparency
        {
            continue;
        }
        let index = setting as usize;
        let result = match action {
            Action::Restore | Action::RestoreGlass if records[index].is_some() => {
                match decisions[index] {
                    RestoreDecision::Check(expected) if records[index] != expected => {
                        failures.push(format!(
                            "{} — Mốc khôi phục đã đổi. Hãy kiểm tra lại trước khi khôi phục.",
                            label(setting)
                        ));
                        continue;
                    }
                    RestoreDecision::Check(_) => transaction::restore(backend, records, setting),
                    RestoreDecision::Keep => Err(Error::Conflict),
                    RestoreDecision::Confirmed(record, current) => {
                        transaction::restore_confirmed(backend, records, setting, record, current)
                    }
                }
            }
            Action::Restore | Action::RestoreGlass => continue,
            Action::Apply | Action::EnableGlass => {
                let Some(draft) = drafts[index] else {
                    continue;
                };
                transaction::apply(backend, records, setting, draft.before, draft.desired)
            }
            Action::ToggleAutoHide if setting == Setting::AutoHide => backend
                .read(setting)
                .map_err(Error::from)
                .and_then(|current| match current {
                    Value::On => transaction::apply(backend, records, setting, current, Value::Off),
                    Value::Off => transaction::apply(backend, records, setting, current, Value::On),
                    _ => Err(Error::Io(std::io::Error::other(
                        "Trạng thái tự ẩn chưa được nhận diện.",
                    ))),
                }),
            Action::ToggleAutoHide | Action::AdaptiveAutoHide(_) => continue,
        };
        match result {
            Ok(()) => {
                completed += 1;
                taskbar_registry_checked |=
                    !matches!(setting, Setting::AutoHide | Setting::Transparency);
                clear_drafts[index] = true;
            }
            Err(error) => {
                if matches!(action, Action::Apply) && matches!(error, Error::Conflict) {
                    clear_drafts[index] = true;
                }
                let reason = error_reason(error);
                failures.push(format!("{} — {reason}", label(setting)));
            }
        }
    }
    let feedback = if !failures.is_empty() {
        if completed == 0 {
            "Thao tác chưa hoàn tất.".into()
        } else {
            format!("Đã đối chiếu {completed} mục. Còn mục cần xử lý.")
        }
    } else if taskbar_registry_checked {
        format!("Đã đối chiếu {completed} mục. Kiểm tra hiển thị trên Taskbar.")
    } else if matches!(action, Action::Restore | Action::RestoreGlass) {
        format!("Đã khôi phục và kiểm tra lại {completed} mục.")
    } else {
        format!("Đã áp dụng và kiểm tra lại {completed} mục.")
    };
    Outcome {
        clear_drafts,
        feedback,
        details: failures,
    }
}

fn error_reason(error: Error) -> String {
    match error {
        Error::Conflict => {
            "Cài đặt đã đổi bên ngoài ứng dụng. Đã giữ giá trị Windows hiện tại.".into()
        }
        Error::Verification => {
            "Windows trả về giá trị khác yêu cầu. Hãy kiểm tra lại hoặc dùng Khôi phục.".into()
        }
        Error::Io(error) => error.to_string(),
    }
}
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io;

    struct Fake {
        values: Cell<[Value; SETTING_COUNT]>,
        saved: Cell<Records>,
        unavailable: Cell<Option<Setting>>,
        deny_write: Cell<Option<Setting>>,
        ignore_write: Cell<Option<Setting>>,
        saves_left: Cell<usize>,
        writes: Cell<usize>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                values: Cell::new([Value::Missing; SETTING_COUNT]),
                saved: Cell::new([None; SETTING_COUNT]),
                unavailable: Cell::new(None),
                deny_write: Cell::new(None),
                ignore_write: Cell::new(None),
                saves_left: Cell::new(usize::MAX),
                writes: Cell::new(0),
            }
        }

        fn set(&self, setting: Setting, value: Value) {
            let mut values = self.values.get();
            values[setting as usize] = value;
            self.values.set(values);
        }

        fn run(&self, action: Action, changes: &[(Setting, Value)]) -> Outcome {
            let mut records = self.saved.get();
            let mut drafts = [None; SETTING_COUNT];
            for &(setting, desired) in changes {
                let index = setting as usize;
                let before = self.values.get()[index];
                drafts[index] = Some(Draft { before, desired });
            }
            let decisions = records.map(RestoreDecision::Check);
            operate_items(self, &mut records, drafts, action, decisions)
        }
    }

    impl Transaction for Fake {
        fn read(&self, setting: Setting) -> io::Result<Value> {
            if self.unavailable.get() == Some(setting) {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Chính sách đã khóa",
                ));
            }
            Ok(self.values.get()[setting as usize])
        }

        fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
            assert!(self.saved.get()[setting as usize].unwrap().pending);
            if self.deny_write.get() == Some(setting) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Từ chối ghi",
                ));
            }
            self.writes.set(self.writes.get() + 1);
            if self.ignore_write.get() != Some(setting) {
                self.set(setting, value);
            }
            Ok(())
        }

        fn save(&self, records: &Records) -> io::Result<()> {
            let Some(left) = self.saves_left.get().checked_sub(1) else {
                return Err(io::Error::other("Không lưu được"));
            };
            self.saves_left.set(left);
            self.saved.set(*records);
            Ok(())
        }
    }

    #[test]
    fn glass_never_commits_or_restores_other_taskbar_settings() {
        let fake = Fake::new();
        fake.set(Setting::Transparency, Value::Off);
        fake.set(Setting::Alignment, Value::Number(0));
        assert!(
            fake.run(Action::Apply, &[(Setting::Alignment, Value::Number(1))])
                .details
                .is_empty()
        );
        let original = fake.saved.get();
        let applied = fake.run(
            Action::EnableGlass,
            &[
                (Setting::Transparency, Value::On),
                (Setting::Alignment, Value::Number(0)),
            ],
        );
        assert!(applied.details.is_empty());
        assert!(!applied.clear_drafts[Setting::Alignment as usize]);
        assert_eq!(fake.read(Setting::Transparency).unwrap(), Value::On);
        assert_eq!(fake.read(Setting::Alignment).unwrap(), Value::Number(1));
        assert!(fake.run(Action::RestoreGlass, &[]).details.is_empty());
        assert_eq!(fake.saved.get(), original);
        assert_eq!(fake.read(Setting::Transparency).unwrap(), Value::Off);
        assert_eq!(fake.read(Setting::Alignment).unwrap(), Value::Number(1));
    }

    #[test]
    fn damaged_journal_hides_stale_rows_until_a_successful_recheck() {
        let mut panel = Panel::new(Settings::new(None));
        let setting = Setting::AutoHide;
        let index = setting as usize;
        panel.current[index] = Some(Value::On);
        let mut records = [None; SETTING_COUNT];
        records[index] = Some(Record {
            original: Value::Off,
            previous: Value::On,
            intended: Value::On,
            pending: false,
        });
        panel.update_records(Ok(records));
        assert!(panel.can_restore());
        panel.update_records(Err(io::ErrorKind::InvalidData.into()));
        assert!(!panel.journal_readable());
        assert!(!panel.can_restore() && !panel.available(setting));
        assert!(panel.saved(setting).is_none());
        assert!(!panel.details.is_empty());
        panel.update_records(Ok(records));
        assert!(panel.journal_readable() && panel.can_restore());
        assert!(panel.saved(setting).is_some());
        assert!(panel.details.is_empty() && panel.feedback.is_empty());
    }

    #[test]
    fn search_describes_the_hidden_button_and_preserves_win_s() {
        let mut panel = Panel::new(Settings::new(None));
        let setting = Setting::Search;
        panel.current[setting as usize] = Some(Value::Number(1));
        panel.set_value(setting, Value::Number(0));
        assert!(panel.subtitle(setting, "").contains("Win+S"));
        panel.set_value(setting, Value::Number(1));
        assert!(!panel.can_apply());
        panel.current[setting as usize] = Some(Value::Number(0));
        assert!(panel.subtitle(setting, "").contains("Win+S"));
    }

    #[test]
    fn unknown_alignment_is_not_assumed_to_be_centered() {
        let mut panel = Panel::new(Settings::new(None));
        let key = Setting::Alignment;
        panel.current[key as usize] = Some(Value::Number(42));
        assert_eq!(panel.subtitle(key, ""), "Không nhận diện (42)");
        assert!(!panel.can_apply());
    }

    #[test]
    fn settings_change_after_selection_blocks_only_the_conflicting_write() {
        let fake = Fake::new();
        let mut drafts = [None; SETTING_COUNT];
        for key in [Setting::Combine, Setting::Search] {
            drafts[key as usize] = Some(Draft {
                before: Value::Missing,
                desired: Value::Number(1),
            });
        }
        fake.set(Setting::Combine, Value::Number(2));
        let mut records = fake.saved.get();
        let result = operate_items(&fake, &mut records, drafts, Action::Apply, NO_RESTORE);
        assert_eq!(result.details.len(), 1);
        assert!(result.clear_drafts[Setting::Combine as usize]);
        assert_eq!(fake.read(Setting::Combine).unwrap(), Value::Number(2));
        assert_eq!(fake.read(Setting::Search).unwrap(), Value::Number(1));
        assert!(records[Setting::Combine as usize].is_none());
        assert_eq!(fake.writes.get(), 1);
    }

    #[test]
    fn dropdown_selection_can_return_to_the_original_windows_value() {
        let mut panel = Panel::new(Settings::new(None));
        let setting = Setting::Combine;
        let index = setting as usize;
        for original in [Value::Missing, Value::Number(u32::MAX)] {
            panel.current[index] = Some(original);
            assert_eq!(panel.dropdown_values(setting).last(), Some(original));
            panel.set_value(setting, Value::Number(2));
            assert_eq!(panel.value(setting), Some(Value::Number(2)));
            assert_eq!(panel.current[index], Some(original));
            assert!(panel.can_apply());
            panel.set_value(setting, original);
            assert_eq!(panel.value(setting), Some(original));
            assert!(!panel.can_apply());
        }
    }

    #[test]
    fn applying_changes_preserves_unrelated_settings_and_original_baseline() {
        let fake = Fake::new();
        fake.set(Setting::Alignment, Value::Number(1));
        fake.set(Setting::CombineSecondary, Value::Number(2));
        let initial_changes = [
            (Setting::Combine, Value::Number(0)),
            (Setting::Search, Value::Number(1)),
            (Setting::Widgets, Value::Off),
        ];
        let next_changes = [
            (Setting::Combine, Value::Number(1)),
            (Setting::TaskView, Value::On),
        ];
        assert!(fake.run(Action::Apply, &initial_changes).details.is_empty());
        assert_eq!(fake.read(Setting::Combine).unwrap(), Value::Number(0));
        assert_eq!(fake.read(Setting::Search).unwrap(), Value::Number(1));
        assert_eq!(fake.read(Setting::Widgets).unwrap(), Value::Off);
        assert_eq!(fake.read(Setting::TaskView).unwrap(), Value::Missing);
        assert!(fake.run(Action::Apply, &next_changes).details.is_empty());
        assert_eq!(fake.read(Setting::Combine).unwrap(), Value::Number(1));
        assert_eq!(fake.read(Setting::TaskView).unwrap(), Value::On);
        assert_eq!(fake.read(Setting::Alignment).unwrap(), Value::Number(1));
        assert_eq!(
            fake.read(Setting::CombineSecondary).unwrap(),
            Value::Number(2)
        );
        let written = fake.writes.get();
        assert!(fake.run(Action::Apply, &next_changes).details.is_empty());
        assert_eq!(fake.writes.get(), written);
        assert!(fake.run(Action::Restore, &[]).details.is_empty());
        for setting in [
            Setting::Combine,
            Setting::Search,
            Setting::Widgets,
            Setting::TaskView,
        ] {
            assert_eq!(fake.read(setting).unwrap(), Value::Missing);
        }
    }

    #[test]
    fn apply_reports_unavailable_items_and_continues_with_other_changes() {
        let fake = Fake::new();
        fake.unavailable.set(Some(Setting::Widgets));
        let result = fake.run(
            Action::Apply,
            &[
                (Setting::Combine, Value::Number(0)),
                (Setting::Widgets, Value::Off),
            ],
        );
        assert_eq!(fake.read(Setting::Combine).unwrap(), Value::Number(0));
        assert_eq!(fake.read(Setting::Search).unwrap(), Value::Missing);
        assert_eq!(fake.writes.get(), 1);
        assert_eq!(result.details.len(), 1);
        assert!(result.details[0].contains("Chính sách đã khóa"));
    }

    #[test]
    fn denied_write_identifies_only_the_failed_item_and_retries_its_checkpoint() {
        let changes = Setting::ALL.map(|setting| (setting, setting.choices()[1]));
        for (blocked, target) in changes {
            let fake = Fake::new();
            fake.set(Setting::AutoHide, Value::Off);
            let original = fake.values.get();
            let index = blocked as usize;
            let message = format!("{} — Từ chối ghi", label(blocked));
            fake.deny_write.set(Some(blocked));
            let applied = fake.run(Action::Apply, &changes);
            assert_eq!(applied.details, [message.as_str()]);
            for (setting, desired) in changes {
                let i = setting as usize;
                let record = fake.saved.get()[i].unwrap();
                assert_eq!(record.original, original[i]);
                assert_eq!(record.pending, setting == blocked);
                assert_eq!(applied.clear_drafts[i], setting != blocked);
                assert_eq!(
                    fake.values.get()[i],
                    if setting == blocked {
                        original[i]
                    } else {
                        desired
                    }
                );
            }
            fake.deny_write.set(None);
            assert!(
                fake.run(Action::Apply, &[(blocked, target)])
                    .details
                    .is_empty()
            );
            assert_eq!(fake.writes.get(), SETTING_COUNT);

            fake.deny_write.set(Some(blocked));
            let restored = fake.run(Action::Restore, &[]);
            assert_eq!(restored.details, [message.as_str()]);
            let mut expected = original;
            expected[index] = target;
            assert_eq!(fake.values.get(), expected);
            let saved = fake.saved.get();
            assert_eq!(saved.iter().flatten().count(), 1);
            assert!(saved[index].unwrap().pending);
            assert_eq!(saved[index].unwrap().original, original[index]);

            fake.deny_write.set(None);
            assert!(fake.run(Action::Restore, &[]).details.is_empty());
            assert_eq!(fake.values.get(), original);
            assert_eq!(fake.saved.get(), [None; SETTING_COUNT]);
            assert_eq!(fake.writes.get(), SETTING_COUNT * 2);
        }
    }

    #[test]
    fn readback_mismatch_for_number_and_switch_leaves_other_records_recoverable() {
        for (setting, desired) in [
            (Setting::Search, Value::Number(1)),
            (Setting::Widgets, Value::Off),
        ] {
            let fake = Fake::new();
            fake.ignore_write.set(Some(setting));
            let result = fake.run(
                Action::Apply,
                &[(Setting::Combine, Value::Number(0)), (setting, desired)],
            );
            assert_eq!(result.details.len(), 1);
            assert!(result.details[0].contains(label(setting)));
            let failure = fake.saved.get()[setting as usize].unwrap();
            assert_eq!(failure.intended, desired);
            assert!(failure.pending);
            assert!(!fake.saved.get()[Setting::Combine as usize].unwrap().pending);
            assert!(fake.run(Action::Restore, &[]).details.is_empty());
            assert_eq!(fake.saved.get(), [None; SETTING_COUNT]);
        }
    }

    #[test]
    fn explicit_change_can_restore_an_unknown_dword_without_coercion() {
        let fake = Fake::new();
        let setting = Setting::Combine;
        let unknown = Value::Number(u32::MAX);
        fake.set(setting, unknown);
        assert!(value_label(setting, Some(unknown)).contains("Không nhận diện"));
        assert!(
            fake.run(Action::Apply, &[(setting, Value::Number(2))])
                .details
                .is_empty()
        );
        assert!(fake.run(Action::Restore, &[]).details.is_empty());
        assert_eq!(fake.read(setting).unwrap(), unknown);
    }

    #[test]
    fn restore_consent_is_bound_to_one_setting_value_and_checkpoint() {
        let fake = Fake::new();
        let setting = Setting::Search;
        let index = setting as usize;
        fake.run(
            Action::Apply,
            &[
                (setting, Value::Number(1)),
                (Setting::Combine, Value::Number(0)),
            ],
        );
        fake.set(setting, Value::Number(2));
        let mut panel = Panel::new(Settings::new(None));
        panel.records = fake.saved.get();
        panel.current = fake.values.get().map(Some);
        let restore = |decisions| {
            operate_items(
                &fake,
                &mut fake.saved.get(),
                [None; SETTING_COUNT],
                Action::Restore,
                decisions,
            )
        };
        let keep = panel.restore_decisions(|text| {
            assert!(text.contains(label(setting)));
            assert!(text.contains("Ô tìm kiếm"));
            false
        });
        assert_eq!(restore(keep).details.len(), 1);
        assert_eq!(fake.read(Setting::Combine).unwrap(), Value::Missing);
        assert_eq!(fake.read(setting).unwrap(), Value::Number(2));
        let confirmed = panel.restore_decisions(|_| true);
        fake.set(setting, Value::Number(3));
        assert_eq!(restore(confirmed).details.len(), 1);
        assert_eq!(fake.read(setting).unwrap(), Value::Number(3));
        fake.set(setting, Value::Number(2));
        let original = fake.saved.get();
        let mut changed = original;
        changed[index].as_mut().unwrap().original = Value::Number(0);
        fake.saved.set(changed);
        assert_eq!(restore(confirmed).details.len(), 1);
        assert_eq!(fake.read(setting).unwrap(), Value::Number(2));
        fake.saved.set(original);
        assert!(restore(confirmed).details.is_empty());
        assert_eq!(fake.read(setting).unwrap(), Value::Missing);
        assert_eq!(fake.saved.get(), [None; SETTING_COUNT]);
    }

    #[test]
    fn restore_skips_new_and_replaced_checkpoints_during_another_items_prompt() {
        let fake = Fake::new();
        fake.run(
            Action::Apply,
            &[
                (Setting::Alignment, Value::Number(1)),
                (Setting::Search, Value::Number(1)),
                (Setting::TaskView, Value::Off),
            ],
        );
        fake.set(Setting::Search, Value::Number(2));
        let mut panel = Panel::new(Settings::new(None));
        panel.records = fake.saved.get();
        panel.current = fake.values.get().map(Some);
        let decisions = panel.restore_decisions(|question| {
            assert!(question.contains(label(Setting::Search)));
            // The current alignment still matches the intended value, but
            // the replacement checkpoint would restore a different original.
            let mut replaced = fake.saved.get();
            replaced[Setting::Alignment as usize]
                .as_mut()
                .unwrap()
                .original = Value::Number(0);
            fake.saved.set(replaced);
            fake.run(Action::Apply, &[(Setting::Widgets, Value::On)]);
            true
        });
        let before = fake.saved.get();
        let result = operate_items(
            &fake,
            &mut fake.saved.get(),
            [None; SETTING_COUNT],
            Action::Restore,
            decisions,
        );
        assert_eq!(result.details.len(), 2);
        for setting in [Setting::Alignment, Setting::Widgets] {
            assert!(
                result
                    .details
                    .iter()
                    .any(|line| line.starts_with(label(setting)))
            );
            assert_eq!(fake.saved.get()[setting as usize], before[setting as usize]);
        }
        assert_eq!(fake.read(Setting::Alignment).unwrap(), Value::Number(1));
        assert_eq!(fake.read(Setting::Widgets).unwrap(), Value::On);
        assert_eq!(fake.read(Setting::TaskView).unwrap(), Value::Missing);
        assert_eq!(fake.read(Setting::Search).unwrap(), Value::Missing);
        assert!(fake.run(Action::Restore, &[]).details.is_empty());
        assert_eq!(fake.read(Setting::Alignment).unwrap(), Value::Number(0));
        assert_eq!(fake.saved.get(), [None; SETTING_COUNT]);
    }

    #[test]
    fn restore_keeps_failed_item_for_retry_and_preserves_external_edits() {
        let fake = Fake::new();
        fake.run(
            Action::Apply,
            &[
                (Setting::Combine, Value::Number(0)),
                (Setting::Search, Value::Number(1)),
                (Setting::Widgets, Value::Off),
            ],
        );
        fake.ignore_write.set(Some(Setting::Search));
        fake.set(Setting::Combine, Value::Number(2));
        let result = fake.run(Action::Restore, &[]);
        assert_eq!(result.details.len(), 2);
        assert_eq!(fake.read(Setting::Combine).unwrap(), Value::Number(2));
        assert_eq!(fake.read(Setting::Widgets).unwrap(), Value::Missing);
        fake.ignore_write.set(None);
        assert_eq!(fake.run(Action::Restore, &[]).details.len(), 1);
        assert_eq!(fake.read(Setting::Search).unwrap(), Value::Missing);
        assert!(fake.saved.get()[Setting::Combine as usize].is_some());
    }

    #[test]
    fn journal_recovers_interruption_before_and_after_first_write() {
        let setting = Setting::Alignment;
        for stopped_after_write in [false, true] {
            let fake = Fake::new();
            let pending = Record {
                original: Value::Missing,
                previous: Value::Missing,
                intended: Value::Number(0),
                pending: true,
            };
            if stopped_after_write {
                fake.saves_left.set(1);
                let mut records = fake.saved.get();
                assert!(
                    transaction::apply(
                        &fake,
                        &mut records,
                        setting,
                        pending.original,
                        pending.intended
                    )
                    .is_err()
                );
                assert_eq!(fake.read(setting).unwrap(), pending.intended);
                fake.saves_left.set(2);
            } else {
                let mut records = fake.saved.get();
                records[setting as usize] = Some(pending);
                fake.save(&records).unwrap();
            }
            assert_eq!(fake.saved.get()[setting as usize], Some(pending));
            assert!(fake.run(Action::Restore, &[]).details.is_empty());
            assert_eq!(fake.read(setting).unwrap(), pending.original);
            assert_eq!(fake.saved.get(), [None; SETTING_COUNT]);
        }
    }
}
