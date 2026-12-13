use std::fmt;
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Apps,
    System,
    Accent,
    TitleBarAccent,
}

impl Setting {
    pub const ALL: [Self; 4] = [Self::Apps, Self::System, Self::Accent, Self::TitleBarAccent];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Apps => "Chế độ cho ứng dụng Windows",
            Self::System => "Chế độ cho hệ thống Windows",
            Self::Accent => "Màu nhấn Windows",
            Self::TitleBarAccent => "Màu nhấn thanh tiêu đề & viền cửa sổ",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PolicyState {
    pub high_contrast: bool,
    pub theme_locked: bool,
    pub accent_locked: bool,
}

pub fn availability(setting: Setting, policy: PolicyState) -> Result<(), &'static str> {
    if policy.high_contrast {
        return Err("Windows đang dùng chủ đề tương phản cao.");
    }
    if policy.theme_locked {
        return Err("Chính sách Windows khóa tùy chỉnh màu và chủ đề.");
    }
    if matches!(setting, Setting::Accent | Setting::TitleBarAccent) && policy.accent_locked {
        return Err("Màu nhấn do chính sách Windows kiểm soát.");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    pub automatic: Option<u32>,
    pub color: Option<u32>,
    pub colorization: Option<u32>,
    pub afterglow: Option<u32>,
    pub menu: Option<u32>,
    pub start: Option<u32>,
    pub palette: Option<[u8; 32]>,
}

impl Accent {
    pub fn manual(self, rgb: u32) -> Self {
        let channels = rgb.to_be_bytes();
        let rgb = [channels[1], channels[2], channels[3]];
        let mut palette = self.palette.unwrap_or([0; 32]);
        for (entry, percent) in palette
            .chunks_exact_mut(4)
            .zip([70i32, 50, 28, 0, -22, -44, -68])
        {
            let base = if percent >= 0 { 255 } else { 0 };
            for (output, input) in entry[..3].iter_mut().zip(rgb) {
                let input = i32::from(input);
                *output = (input + (base - input) * percent.abs() / 100) as u8;
            }
        }
        let bgr =
            |channels: [u8; 3]| u32::from_le_bytes([channels[0], channels[1], channels[2], 255]);
        let rgb = u32::from_be_bytes([196, rgb[0], rgb[1], rgb[2]]);
        let color = bgr([channels[1], channels[2], channels[3]]);
        Self {
            automatic: Some(0),
            color: Some(color),
            colorization: Some(rgb),
            afterglow: Some(rgb),
            menu: Some(color),
            start: Some(bgr([palette[16], palette[17], palette[18]])),
            palette: Some(palette),
        }
    }

    pub fn selected_rgb(self) -> Option<u32> {
        self.menu.or(self.color).map(|bgr| {
            let [red, green, blue, _] = bgr.to_le_bytes();
            u32::from_be_bytes([0, red, green, blue])
        })
    }

    pub fn is_automatic(self) -> bool {
        self.automatic == Some(1)
    }

    pub fn automatic_mode(self) -> Self {
        Self {
            automatic: Some(1),
            ..self
        }
    }

    fn between(self, previous: Self, intended: Self) -> bool {
        use std::array::from_fn;
        if self.is_automatic() {
            // Windows may replace any of the derived colors while auto is on.
            return previous.is_automatic() || intended.is_automatic();
        }
        let actual = self.words();
        let old = previous.words();
        let new = intended.words();
        let matches: [bool; 6] =
            from_fn(|index| actual[index] == old[index] || actual[index] == new[index]);
        matches.into_iter().all(|matches| matches)
            && (self.palette == previous.palette || self.palette == intended.palette)
    }

    pub fn words(self) -> [Option<u32>; 6] {
        [
            self.automatic,
            self.color,
            self.colorization,
            self.afterglow,
            self.menu,
            self.start,
        ]
    }

    pub fn from_words(words: [Option<u32>; 6], palette: Option<[u8; 32]>) -> Self {
        let [automatic, color, colorization, afterglow, menu, start] = words;
        Self {
            automatic,
            color,
            colorization,
            afterglow,
            menu,
            start,
            palette,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Mode(Option<u32>),
    Accent(Accent),
}

impl Value {
    pub fn matches(self, observed: Self) -> bool {
        self == observed
            || matches!((self, observed), (Self::Accent(a), Self::Accent(b))
            if a.is_automatic() && b.is_automatic())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub original: Value,
    pub previous: Value,
    pub intended: Value,
    pub pending: bool,
}

impl Record {
    pub fn conflicts(self, actual: Value) -> bool {
        if self.intended.matches(actual) {
            return false;
        }
        if !self.pending {
            return true;
        }
        match (actual, self.previous, self.intended) {
            (Value::Accent(actual), Value::Accent(previous), Value::Accent(intended)) => {
                !actual.between(previous, intended)
            }
            _ => !self.previous.matches(actual),
        }
    }
}

pub type Records = [Option<Record>; Setting::ALL.len()];

pub trait Transaction {
    fn read(&self, setting: Setting) -> io::Result<Value>;
    fn write(&self, setting: Setting, current: Value, value: Value) -> io::Result<()>;
    fn save(&self, records: &Records) -> io::Result<()>;
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Conflict(Value),
    Verification,
    InvalidChoice,
    NoRecord,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Conflict(_) => {
                f.write_str("Cài đặt này đã thay đổi bên ngoài. Giá trị hiện tại và mốc được giữ.")
            }
            Self::Verification => {
                f.write_str("Đọc lại không khớp cài đặt yêu cầu. Mốc vẫn còn để thử lại.")
            }
            Self::InvalidChoice => f.write_str("Lựa chọn không phù hợp với mục chủ đề."),
            Self::NoRecord => f.write_str("Mục này chưa có mốc khôi phục."),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn persist(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    record: Option<Record>,
) -> Result<(), Error> {
    let mut updated = *records;
    updated[setting as usize] = record;
    backend.save(&updated)?;
    *records = updated;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Light(bool),
    Rgb(u32),
    AutoAccent,
}

pub fn apply(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    shown: Value,
    choice: Choice,
) -> Result<(), Error> {
    apply_with(backend, records, setting, shown, choice, None)
}

pub fn apply_confirmed(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
    choice: Choice,
) -> Result<(), Error> {
    apply_with(backend, records, setting, expected, choice, Some(expected))
}

fn apply_with(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    shown: Value,
    choice: Choice,
    confirmed: Option<Value>,
) -> Result<(), Error> {
    let current = backend.read(setting)?;
    let prior = records[setting as usize];
    if let Some(expected) = confirmed {
        if !expected.matches(current) {
            return Err(Error::Conflict(current));
        }
    } else if !shown.matches(current) || prior.is_some_and(|record| record.conflicts(current)) {
        return Err(Error::Conflict(current));
    }
    let desired = match (setting, current, choice) {
        (
            Setting::Apps | Setting::System | Setting::TitleBarAccent,
            Value::Mode(_),
            Choice::Light(light),
        ) => Value::Mode(Some(u32::from(light))),
        (Setting::Accent, Value::Accent(current), Choice::Rgb(rgb)) if rgb <= 0xff_ffff => {
            Value::Accent(current.manual(rgb))
        }
        (Setting::Accent, Value::Accent(current), Choice::AutoAccent) => {
            Value::Accent(current.automatic_mode())
        }
        _ => return Err(Error::InvalidChoice),
    };
    let original = prior.map_or(current, |record| record.original);
    if current == desired {
        if prior.is_none_or(|record| !record.pending && !record.conflicts(current)) {
            return Ok(());
        }
        let saved = (original != desired).then_some(Record {
            original,
            previous: current,
            intended: current,
            pending: false,
        });
        return persist(backend, records, setting, saved);
    }
    change(backend, records, setting, prior, original, current, desired)
}

pub fn restore(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
) -> Result<(), Error> {
    restore_with(backend, records, setting, None)
}

pub fn restore_confirmed(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
) -> Result<(), Error> {
    restore_with(backend, records, setting, Some(expected))
}

fn restore_with(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    confirmed: Option<Value>,
) -> Result<(), Error> {
    let record = records[setting as usize].ok_or(Error::NoRecord)?;
    let current = backend.read(setting)?;
    if record.original.matches(current) {
        return persist(backend, records, setting, None);
    }
    if record.conflicts(current) && confirmed.is_none_or(|expected| !expected.matches(current)) {
        return Err(Error::Conflict(current));
    }
    change(
        backend,
        records,
        setting,
        Some(record),
        record.original,
        current,
        record.original,
    )
}

fn change(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    prior: Option<Record>,
    original: Value,
    current: Value,
    desired: Value,
) -> Result<(), Error> {
    let pending = Record {
        original,
        previous: current,
        intended: desired,
        pending: true,
    };
    persist(backend, records, setting, Some(pending))?;
    // The exact bytes read for the journal are the ones authorized for replacement.
    let reread = backend.read(setting)?;
    if reread != current {
        let _ = persist(backend, records, setting, prior);
        return Err(Error::Conflict(reread));
    }
    backend.write(setting, current, desired)?;
    let actual = backend.read(setting)?;
    if !desired.matches(actual) {
        return Err(Error::Verification);
    }
    let saved = (original != desired).then_some(Record {
        original,
        previous: actual,
        intended: actual,
        pending: false,
    });
    persist(backend, records, setting, saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn auto() -> Accent {
        Accent::from_words(
            [
                Some(1),
                Some(0xff_96_74_5e),
                None,
                Some(0x005e7496),
                None,
                None,
            ],
            Some([15; 32]),
        )
    }

    fn all_missing_accent() -> Accent {
        Accent::from_words([None; 6], None)
    }

    struct Fake {
        actual: Cell<[Value; Setting::ALL.len()]>,
        saved: Cell<Records>,
        fail_save: Cell<bool>,
        fail_before_write: Cell<bool>,
        ignore_write: Cell<bool>,
        interrupt_color: Cell<bool>,
        mutate_on_save: Cell<Option<(Setting, Value)>>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                actual: Cell::new([
                    Value::Mode(None),
                    Value::Mode(Some(0)),
                    Value::Accent(auto()),
                    Value::Mode(None),
                ]),
                saved: Cell::new([None; Setting::ALL.len()]),
                fail_save: Cell::new(false),
                fail_before_write: Cell::new(false),
                ignore_write: Cell::new(false),
                interrupt_color: Cell::new(false),
                mutate_on_save: Cell::new(None),
            }
        }

        fn replace(&self, setting: Setting, value: Value) {
            let mut values = self.actual.get();
            values[setting as usize] = value;
            self.actual.set(values);
        }
    }

    impl Transaction for Fake {
        fn read(&self, setting: Setting) -> io::Result<Value> {
            Ok(self.actual.get()[setting as usize])
        }

        fn write(&self, setting: Setting, current: Value, value: Value) -> io::Result<()> {
            assert!(self.saved.get()[setting as usize].unwrap().pending);
            assert_eq!(self.read(setting)?, current);
            if self.fail_before_write.get() {
                return Err(io::Error::other("closed before registry write"));
            }
            if self.ignore_write.get() {
                return Ok(());
            }
            if let (true, Value::Accent(old), Value::Accent(new)) =
                (self.interrupt_color.get(), current, value)
            {
                self.replace(
                    setting,
                    Value::Accent(Accent {
                        automatic: new.automatic,
                        color: new.color,
                        ..old
                    }),
                );
                return Err(io::Error::other("interrupted registry write"));
            }
            self.replace(setting, value);
            Ok(())
        }

        fn save(&self, records: &Records) -> io::Result<()> {
            if self.fail_save.get() {
                return Err(io::Error::other("journal unavailable"));
            }
            self.saved.set(*records);
            if let Some((setting, value)) = self.mutate_on_save.take() {
                self.replace(setting, value);
            }
            Ok(())
        }
    }

    #[test]
    fn app_and_system_modes_restore_independently_even_with_a_conflict() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        apply(
            &backend,
            &mut records,
            Setting::Apps,
            Value::Mode(None),
            Choice::Light(false),
        )
        .unwrap();
        apply(
            &backend,
            &mut records,
            Setting::System,
            Value::Mode(Some(0)),
            Choice::Light(true),
        )
        .unwrap();
        backend.replace(Setting::Apps, Value::Mode(Some(1)));
        assert!(matches!(
            restore(&backend, &mut records, Setting::Apps),
            Err(Error::Conflict(Value::Mode(Some(1))))
        ));
        restore(&backend, &mut records, Setting::System).unwrap();
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(Some(1)));
        assert_eq!(backend.read(Setting::System).unwrap(), Value::Mode(Some(0)));
        assert_eq!(
            backend.read(Setting::Accent).unwrap(),
            Value::Accent(auto())
        );
    }

    #[test]
    fn impossible_to_write_if_the_checkpoint_cannot_be_saved() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        backend.fail_save.set(true);
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::Apps,
                Value::Mode(None),
                Choice::Light(false)
            ),
            Err(Error::Io(_))
        ));
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(None));
        assert_eq!(backend.saved.get(), [None; Setting::ALL.len()]);
    }

    #[test]
    fn interrupted_accent_update_restores_automatic_and_all_original_values() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        backend.interrupt_color.set(true);
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::Accent,
                Value::Accent(auto()),
                Choice::Rgb(0x12_32_b9)
            ),
            Err(Error::Io(_))
        ));
        let mut reopened = backend.saved.get();
        assert!(reopened[Setting::Accent as usize].unwrap().pending);
        backend.interrupt_color.set(false);
        restore(&backend, &mut reopened, Setting::Accent).unwrap();
        assert_eq!(
            backend.read(Setting::Accent).unwrap(),
            Value::Accent(auto())
        );
        assert_eq!(reopened, [None; Setting::ALL.len()]);
    }

    #[test]
    fn stores_color_in_both_channel_orders_and_keeps_reserved_palette_bytes() {
        let manual = auto().manual(0x12_32_b9);
        assert_eq!(manual.color, Some(0xff_b9_32_12));
        assert_eq!(manual.colorization, Some(0xc4_12_32_b9));
        assert_eq!(manual.selected_rgb(), Some(0x12_32_b9));
        let palette = manual.palette.unwrap();
        assert_eq!(&palette[12..16], &[0x12, 0x32, 0xb9, 15]);
        assert_eq!(&palette[28..], &[15; 4]);
    }

    #[test]
    fn apply_and_restore_missing_mode_and_accent_return_to_missing() {
        let backend = Fake::new();
        backend.replace(Setting::Accent, Value::Accent(all_missing_accent()));
        let mut records = backend.saved.get();
        apply(
            &backend,
            &mut records,
            Setting::Apps,
            Value::Mode(None),
            Choice::Light(true),
        )
        .unwrap();
        apply(
            &backend,
            &mut records,
            Setting::Apps,
            Value::Mode(Some(1)),
            Choice::Light(false),
        )
        .unwrap();
        assert_eq!(
            records[Setting::Apps as usize].unwrap().original,
            Value::Mode(None)
        );
        restore(&backend, &mut records, Setting::Apps).unwrap();
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(None));

        apply(
            &backend,
            &mut records,
            Setting::Accent,
            Value::Accent(all_missing_accent()),
            Choice::Rgb(0x33_66_99),
        )
        .unwrap();
        restore(&backend, &mut records, Setting::Accent).unwrap();
        assert_eq!(
            backend.read(Setting::Accent).unwrap(),
            Value::Accent(all_missing_accent())
        );
        assert_eq!(records, [None; Setting::ALL.len()]);
    }

    #[test]
    fn external_change_reports_conflict_before_apply_or_restore_overwrite() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        apply(
            &backend,
            &mut records,
            Setting::Apps,
            Value::Mode(None),
            Choice::Light(false),
        )
        .unwrap();

        // Windows changes Apps mode externally to Light.
        backend.replace(Setting::Apps, Value::Mode(Some(1)));

        // Re-applying Dark must report conflict without overwriting.
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::Apps,
                Value::Mode(Some(1)),
                Choice::Light(false)
            ),
            Err(Error::Conflict(Value::Mode(Some(1))))
        ));
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(Some(1)));

        // Confirmed apply overwrites while preserving the original missing baseline.
        apply_confirmed(
            &backend,
            &mut records,
            Setting::Apps,
            Value::Mode(Some(1)),
            Choice::Light(false),
        )
        .unwrap();
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(Some(0)));
        assert_eq!(
            records[Setting::Apps as usize].unwrap().original,
            Value::Mode(None)
        );

        // Windows changes Apps mode externally again; restore requires confirmation.
        backend.replace(Setting::Apps, Value::Mode(Some(1)));
        assert!(matches!(
            restore(&backend, &mut records, Setting::Apps),
            Err(Error::Conflict(Value::Mode(Some(1))))
        ));
        // If Windows changed again before confirmation arrived, conflict is raised again.
        assert!(matches!(
            restore_confirmed(&backend, &mut records, Setting::Apps, Value::Mode(Some(0))),
            Err(Error::Conflict(Value::Mode(Some(1))))
        ));
        restore_confirmed(&backend, &mut records, Setting::Apps, Value::Mode(Some(1))).unwrap();
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(None));
        assert_eq!(records[Setting::Apps as usize], None);
    }

    #[test]
    fn closed_before_first_write_and_readback_mismatch_remain_recoverable() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        backend.fail_before_write.set(true);
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::System,
                Value::Mode(Some(0)),
                Choice::Light(true)
            ),
            Err(Error::Io(_))
        ));
        let mut reopened = backend.saved.get();
        assert!(reopened[Setting::System as usize].unwrap().pending);
        backend.fail_before_write.set(false);
        restore(&backend, &mut reopened, Setting::System).unwrap();
        assert_eq!(backend.read(Setting::System).unwrap(), Value::Mode(Some(0)));
        assert_eq!(reopened[Setting::System as usize], None);

        backend.ignore_write.set(true);
        assert!(matches!(
            apply(
                &backend,
                &mut reopened,
                Setting::System,
                Value::Mode(Some(0)),
                Choice::Light(true)
            ),
            Err(Error::Verification)
        ));
        assert!(reopened[Setting::System as usize].unwrap().pending);
        backend.ignore_write.set(false);
        restore(&backend, &mut reopened, Setting::System).unwrap();
        assert_eq!(backend.read(Setting::System).unwrap(), Value::Mode(Some(0)));
        assert_eq!(reopened[Setting::System as usize], None);
    }

    #[test]
    fn pre_write_race_rolls_back_phantom_pending_record() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        backend
            .mutate_on_save
            .set(Some((Setting::Apps, Value::Mode(Some(1)))));
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::Apps,
                Value::Mode(None),
                Choice::Light(false)
            ),
            Err(Error::Conflict(Value::Mode(Some(1))))
        ));
        assert_eq!(records[Setting::Apps as usize], None);
        assert_eq!(backend.saved.get()[Setting::Apps as usize], None);
    }

    #[test]
    fn policy_and_high_contrast_lock_expected_settings_with_reasons() {
        assert!(availability(Setting::Apps, PolicyState::default()).is_ok());
        assert!(availability(Setting::Accent, PolicyState::default()).is_ok());

        let contrast = PolicyState {
            high_contrast: true,
            ..PolicyState::default()
        };
        for setting in Setting::ALL {
            assert!(
                availability(setting, contrast)
                    .unwrap_err()
                    .contains("tương phản cao")
            );
        }

        let theme_policy = PolicyState {
            theme_locked: true,
            ..PolicyState::default()
        };
        for setting in Setting::ALL {
            assert!(
                availability(setting, theme_policy)
                    .unwrap_err()
                    .contains("Chính sách")
            );
        }

        let accent_policy = PolicyState {
            accent_locked: true,
            ..PolicyState::default()
        };
        assert!(availability(Setting::Apps, accent_policy).is_ok());
        assert!(availability(Setting::System, accent_policy).is_ok());
        assert!(
            availability(Setting::Accent, accent_policy)
                .unwrap_err()
                .contains("Màu nhấn")
        );
        assert!(
            availability(Setting::TitleBarAccent, accent_policy)
                .unwrap_err()
                .contains("Màu nhấn")
        );
    }

    #[test]
    fn title_bar_accent_and_auto_colorization_apply_and_restore_cleanly() {
        let backend = Fake::new();
        let manual = all_missing_accent().manual(0x00_78_d6);
        backend.replace(Setting::Accent, Value::Accent(manual));
        let mut records = backend.saved.get();

        // Enable TitleBarAccent (DWM\ColorPrevalence) from Missing -> 1 -> restore Missing
        apply(
            &backend,
            &mut records,
            Setting::TitleBarAccent,
            Value::Mode(None),
            Choice::Light(true),
        )
        .unwrap();
        assert_eq!(
            backend.read(Setting::TitleBarAccent).unwrap(),
            Value::Mode(Some(1))
        );
        restore(&backend, &mut records, Setting::TitleBarAccent).unwrap();
        assert_eq!(
            backend.read(Setting::TitleBarAccent).unwrap(),
            Value::Mode(None)
        );

        // Enable AutoColorization actively from manual accent -> verify auto -> restore manual
        apply(
            &backend,
            &mut records,
            Setting::Accent,
            Value::Accent(manual),
            Choice::AutoAccent,
        )
        .unwrap();
        let Value::Accent(after_auto) = backend.read(Setting::Accent).unwrap() else {
            panic!("expected accent");
        };
        assert!(after_auto.is_automatic());
        restore(&backend, &mut records, Setting::Accent).unwrap();
        assert_eq!(
            backend.read(Setting::Accent).unwrap(),
            Value::Accent(manual)
        );
        assert_eq!(records, [None; Setting::ALL.len()]);
    }
}
