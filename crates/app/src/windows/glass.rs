//! Public DWM backdrop on existing Explorer frames. No XAML attachment,
//! layered style or whole-window alpha changes.
use std::mem::size_of;
use std::ptr::null_mut;
pub(super) mod panes;

use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{Setting, Value};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{
    registry::high_contrast, taskbar_settings::Settings, window_manager::process_basename,
};

const KEY: *const u16 = w!("CustomizeWindows.ExplorerBackdrop.v1");
const BASE: usize = 0x43574000;
const SIZE: u32 = size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32;
const ACRYLIC: i32 = DWMSBT_TRANSIENTWINDOW;

pub(super) fn supported(build: Option<WindowsBuild>) -> bool {
    // Exact revisions with a verified Explorer round trip only.
    // GL-02: two independent 4 → 3 → 4 cycles on a disposable CabinetWClass.
    const VERIFIED: &[WindowsBuild] = &[WindowsBuild {
        build: 26300,
        revision: 10251,
    }];
    build.is_some_and(|version| VERIFIED.contains(&version))
}

fn read(hwnd: HWND) -> Option<i32> {
    let mut value: DWM_SYSTEMBACKDROP_TYPE = -1;
    // SAFETY: The DWM attribute is a 32-bit enum. The writable local remains
    // live through the call, and unknown values cannot be used for recovery.
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&mut value as *mut DWM_SYSTEMBACKDROP_TYPE).cast(),
            SIZE,
        )
    };
    (hr == 0 && (DWMSBT_AUTO..=DWMSBT_TABBEDWINDOW).contains(&value)).then_some(value)
}

fn write(hwnd: HWND, value: DWM_SYSTEMBACKDROP_TYPE) -> bool {
    // SAFETY: DWM copies only the typed enum from this stack frame. No
    // foreground, caption, icon, frame margin or window style is written.
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&value as *const DWM_SYSTEMBACKDROP_TYPE).cast(),
            SIZE,
        )
    };
    hr == 0 && read(hwnd) == Some(value)
}

fn marker(hwnd: HWND) -> usize {
    // SAFETY: Static property name, the HANDLE is only an encoded integer.
    unsafe { GetPropW(hwnd, KEY) as usize }
}

fn baseline(raw: usize) -> Option<i32> {
    let value = i32::try_from(raw.checked_sub(BASE)?).ok()?;
    ((DWMSBT_AUTO..=DWMSBT_TABBEDWINDOW).contains(&value) && value != ACRYLIC).then_some(value)
}

fn forget(hwnd: HWND, raw: usize) -> bool {
    // SAFETY: Only remove our own property after comparing its value.
    unsafe { marker(hwnd) == raw && RemovePropW(hwnd, KEY) as usize == raw && marker(hwnd) == 0 }
}

fn restore(hwnd: HWND) -> bool {
    let raw = marker(hwnd);
    let Some(old) = baseline(raw) else {
        return raw == 0;
    };
    let Some(now) = read(hwnd) else { return false };
    if now != old && now != ACRYLIC {
        // Relinquish a superseded setting without overwriting another tool.
        forget(hwnd, raw);
        return false;
    }
    (now == old || (marker(hwnd) == raw && write(hwnd, old))) && forget(hwnd, raw)
}

fn apply(hwnd: HWND) -> bool {
    let Some(old) = read(hwnd) else { return false };
    let existing = marker(hwnd);
    if existing != 0 {
        return baseline(existing).is_some() && old == ACRYLIC;
    }
    if old == ACRYLIC {
        return true;
    }
    let raw = BASE + old as usize;
    // SAFETY: The mark belongs to this HWND, cannot be inherited on handle
    // reuse, and contains no process-local pointer. Verify before writing DWM.
    if unsafe { SetPropW(hwnd, KEY, raw as _) } == 0 || marker(hwnd) != raw {
        return false;
    }
    if read(hwnd) == Some(old) && marker(hwnd) == raw && write(hwnd, ACRYLIC) {
        return true;
    }
    restore(hwnd);
    false
}

fn explorer(hwnd: HWND) -> bool {
    let mut class = [0u16; 64];
    // SAFETY: Class buffer has the given UTF-16 capacity, no pointer retained.
    let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    n > 0
        && class[..n as usize]
            .iter()
            .copied()
            .eq("CabinetWClass".encode_utf16())
        && process_basename(hwnd).eq_ignore_ascii_case("explorer.exe")
}

fn frames() -> Vec<HWND> {
    let mut result = Vec::new();
    let mut after = null_mut();
    loop {
        // SAFETY: With no parent this only enumerates top-level frames.
        // No window title is read or sent to the application.
        let hwnd =
            unsafe { FindWindowExW(null_mut(), after, w!("CabinetWClass"), std::ptr::null()) };
        if hwnd.is_null() || result.contains(&hwnd) {
            break;
        }
        result.push(hwnd);
        after = hwnd;
    }
    result
}

#[derive(Default)]
pub(super) struct Frames {
    pub pending: bool,
    pub watch: panes::Watch,
}

impl Frames {
    pub fn inspect(&mut self) {
        self.pending = frames()
            .into_iter()
            .any(|hwnd| baseline(marker(hwnd)).is_some() || panes::pending(hwnd));
        if !self.pending {
            self.watch.stop();
        }
    }

    pub fn run(&mut self, build: Option<WindowsBuild>, enable: bool) -> String {
        self.set(build, enable, None)
    }

    pub fn set(
        &mut self,
        build: Option<WindowsBuild>,
        enable: bool,
        panes_target: Option<(HWND, u8)>,
    ) -> String {
        if enable
            && (!supported(build)
                || !matches!(high_contrast(), Ok(false))
                || !matches!(
                    Settings::new(build).read(Setting::Transparency),
                    Ok(Value::On)
                ))
        {
            return "Cần bật hiệu ứng Windows, tắt tương phản cao và dùng bản dựng đã xác nhận."
                .into();
        }
        let mut complete = 0;
        let mut failed = 0;
        let mut counts = [0; 2];
        if !enable || panes_target.is_some() {
            self.watch.stop();
        }

        for hwnd in frames() {
            if !explorer(hwnd) {
                continue;
            }
            if enable {
                // SAFETY: Read scalar state only on this confirmed Explorer frame.
                if unsafe { IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 } {
                    continue;
                }
                if unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 } {
                    failed += 1;
                    continue;
                }
            } else {
                if !panes::restore(hwnd) {
                    failed += 1;
                }
                if marker(hwnd) == 0 {
                    continue;
                }
            }
            let verified = if enable { apply(hwnd) } else { restore(hwnd) };
            if verified
                && enable
                && let Some((_, tint)) = panes_target
            {
                let [files, tree] = panes::draw(hwnd, tint);
                counts[0] += files;
                counts[1] += tree;
            }
            if verified { complete += 1 } else { failed += 1 }
        }
        self.inspect();
        if let Some((owner, tint)) = panes_target
            && counts != [0, 0]
            && !self.watch.start(owner, tint)
        {
            self.watch.stop();
            return "Đã vẽ nền nhưng không theo dõi được thay đổi. Hãy trả nền gốc.".into();
        }
        if counts == [0, 0] && panes_target.is_some() {
            self.watch.stop();
        }
        if failed > 0 || (!enable && self.pending) {
            format!("Đã xử lý {complete} cửa sổ. Có lỗi hoặc xung đột, hãy kiểm tra và khôi phục.")
        } else if enable && complete == 0 {
            "Hãy mở một cửa sổ File Explorer và thử lại.".into()
        } else if enable && panes_target.is_some() && counts == [0, 0] {
            "Chỉ đổi được khung. Không xác nhận được cả hai vùng nền.".into()
        } else if enable && panes_target.is_some() {
            format!(
                "Đã đổi {complete} khung · {} vùng danh sách · {} thanh bên.",
                counts[0], counts[1]
            )
        } else if enable {
            format!(
                "DWM xác nhận Acrylic trên {complete} khung. Vùng tự vẽ nền đục có thể che hiệu ứng."
            )
        } else {
            format!("Đã khôi phục {complete} khung File Explorer.")
        }
    }
}

#[cfg(test)]
mod lab;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_recovery_rejects_unrecognized_materials() {
        assert_eq!(baseline(0), None);
        assert_eq!(baseline(BASE + 3), None);
        assert_eq!(baseline(BASE + 5), None);
        for i in [0, 1, 2, 4] {
            assert_eq!(baseline(BASE + i), Some(i as i32));
        }
        assert!(!supported(None));
        assert!(!supported(Some(WindowsBuild {
            build: 26300,
            revision: 0
        })));
    }

    #[test]
    #[ignore = "requires a disposable Explorer window and CW_GLASS_TEST_HWND"]
    fn glass_live_explorer_round_trip() {
        let hwnd = std::env::var("CW_GLASS_TEST_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap() as HWND;
        assert!(explorer(hwnd) && frames().contains(&hwnd));

        assert!(matches!(high_contrast(), Ok(false)));
        assert_eq!(marker(hwnd), 0);
        // SAFETY: Read the borrowed lab frame's scalar style, do not alter it.
        let ex = || unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
        let before = ex();
        assert_eq!(before & WS_EX_LAYERED, 0);
        let old = read(hwnd).expect("No readable DWM backdrop");
        assert_ne!(old, ACRYLIC);
        let scene = std::env::var_os("CW_VISUAL").map(|_| lab::Scene::new(hwnd));
        for _ in 0..2 {
            let base = scene.as_ref().map(|s| {
                s.show(0);
                s.read()
            });
            let ok = apply(hwnd);
            std::thread::sleep(std::time::Duration::from_millis(350));
            let actual = read(hwnd);
            let saved = baseline(marker(hwnd));
            let style = ex();
            let original = panes::lab_backgrounds(hwnd);

            let counts = panes::draw(hwnd, 50);
            eprintln!("List/sidebar {counts:?}");
            std::thread::sleep(std::time::Duration::from_millis(450));
            let pair = scene.as_ref().map(|s| {
                let dark = s.read();
                s.show(1);
                let light = s.read();
                (dark, light)
            });
            let repainted = panes::restore(hwnd);

            let undone = restore(hwnd);
            let restored = read(hwnd);
            let after = scene.as_ref().map(|s| {
                s.show(0);
                s.read()
            });
            eprintln!(
                "Explorer DWM {old} -> {actual:?} -> {restored:?}, saved {saved:?}, apply {ok}, undo {undone}"
            );
            assert!(undone && restored == Some(old) && marker(hwnd) == 0);
            assert!(ok && actual == Some(ACRYLIC) && saved == Some(old));
            assert_eq!(style & WS_EX_LAYERED, 0);
            assert_eq!(ex() & WS_EX_LAYERED, 0);
            assert!(repainted && !panes::pending(hwnd));
            if std::env::var_os("CW_REQUIRE_PANES").is_some() {
                assert!(counts.into_iter().all(|n| n > 0));
                assert!(original.len() >= 2);
                assert_eq!(original, panes::lab_backgrounds(hwnd));
            }
            if let (Some(base), Some((dark, light)), Some(after)) = (base, pair, after) {
                eprintln!(
                    "visible black/white switch {base:x?} -> {dark:x?} -> {light:x?} -> {after:x?}"
                );
                assert!(
                    scene.as_ref().unwrap().valid.get(),
                    "control swatch obscured"
                );
                assert_eq!(base, after);
                for k in 0..2 {
                    assert_ne!(base[k], u32::MAX);
                    assert_ne!(dark[k], u32::MAX);
                    assert_ne!(light[k], u32::MAX);
                    assert!(
                        (dark[k] & 255).abs_diff(light[k] & 255) > 4,
                        "pane {k} did not reveal the switch"
                    );
                }
            }
        }
    }
}
