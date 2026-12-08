use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Apps,
    System,
    Accent,
}

impl Setting {
    pub const ALL: [Self; 3] = [Self::Apps, Self::System, Self::Accent];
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

fn persist(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    record: Option<Record>,
) -> io::Result<()> {
    let mut updated = *records;
    updated[setting as usize] = record;
    backend.save(&updated)?;
    *records = updated;
    Ok(())
}

fn conflict() -> io::Error {
    io::Error::other("Cài đặt này đã thay đổi bên ngoài. Giá trị hiện tại và mốc được giữ.")
}

#[derive(Clone, Copy)]
pub enum Choice {
    Light(bool),
    Rgb(u32),
}

pub fn apply(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    shown: Value,
    choice: Choice,
) -> io::Result<()> {
    let current = backend.read(setting)?;
    let prior = records[setting as usize];
    if !shown.matches(current) || prior.is_some_and(|record| record.conflicts(current)) {
        return Err(conflict());
    }
    let desired = match (setting, current, choice) {
        (Setting::Apps | Setting::System, Value::Mode(_), Choice::Light(light)) => {
            Value::Mode(Some(u32::from(light)))
        }
        (Setting::Accent, Value::Accent(current), Choice::Rgb(rgb)) if rgb <= 0xff_ffff => {
            Value::Accent(current.manual(rgb))
        }
        _ => return Err(io::Error::other("Lựa chọn không phù hợp với mục chủ đề.")),
    };
    if current == desired && prior.is_none_or(|record| !record.pending) {
        return Ok(());
    }
    let original = prior.map_or(current, |record| record.original);
    change(backend, records, setting, original, current, desired)
}

pub fn restore(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
) -> io::Result<()> {
    let record = records[setting as usize]
        .ok_or_else(|| io::Error::other("Mục này chưa có mốc khôi phục."))?;
    let current = backend.read(setting)?;
    if record.original.matches(current) {
        return persist(backend, records, setting, None);
    }
    if record.conflicts(current) {
        return Err(conflict());
    }
    change(
        backend,
        records,
        setting,
        record.original,
        current,
        record.original,
    )
}

fn change(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    original: Value,
    current: Value,
    desired: Value,
) -> io::Result<()> {
    let pending = Record {
        original,
        previous: current,
        intended: desired,
        pending: true,
    };
    persist(backend, records, setting, Some(pending))?;
    // The exact bytes read for the journal are the ones authorized for replacement.
    if backend.read(setting)? != current {
        return Err(conflict());
    }
    backend.write(setting, current, desired)?;
    let actual = backend.read(setting)?;
    if !desired.matches(actual) {
        return Err(io::Error::other(
            "Đọc lại không khớp cài đặt yêu cầu. Mốc vẫn còn để thử lại.",
        ));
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

    struct Fake {
        actual: Cell<[Value; 3]>,
        saved: Cell<Records>,
        fail_save: Cell<bool>,
        interrupt_color: Cell<bool>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                actual: Cell::new([
                    Value::Mode(None),
                    Value::Mode(Some(0)),
                    Value::Accent(auto()),
                ]),
                saved: Cell::new([None; 3]),
                fail_save: Cell::new(false),
                interrupt_color: Cell::new(false),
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
        assert!(restore(&backend, &mut records, Setting::Apps).is_err());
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
        assert!(
            apply(
                &backend,
                &mut records,
                Setting::Apps,
                Value::Mode(None),
                Choice::Light(false)
            )
            .is_err()
        );
        assert_eq!(backend.read(Setting::Apps).unwrap(), Value::Mode(None));
        assert_eq!(backend.saved.get(), [None; 3]);
    }

    #[test]
    fn interrupted_accent_update_restores_automatic_and_all_original_values() {
        let backend = Fake::new();
        let mut records = backend.saved.get();
        backend.interrupt_color.set(true);
        assert!(
            apply(
                &backend,
                &mut records,
                Setting::Accent,
                Value::Accent(auto()),
                Choice::Rgb(0x12_32_b9)
            )
            .is_err()
        );
        let mut reopened = backend.saved.get();
        assert!(reopened[Setting::Accent as usize].unwrap().pending);
        backend.interrupt_color.set(false);
        restore(&backend, &mut reopened, Setting::Accent).unwrap();
        assert_eq!(
            backend.read(Setting::Accent).unwrap(),
            Value::Accent(auto())
        );
        assert_eq!(reopened, [None; 3]);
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
}
