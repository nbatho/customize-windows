//! Public DWM backdrop on existing Explorer frames. No XAML attachment,
//! layered style or whole-window alpha changes.
use std::mem::size_of;
use std::ptr::null_mut;
pub(super) mod native;
mod openings;
pub(super) mod panes;
pub(super) mod preferences;
pub(super) use openings::TIMER as OPEN_TIMER;

use customize_windows_core::glass::{ExplorerMode, Surface};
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

pub(super) fn explorer_supported(build: Option<WindowsBuild>) -> bool {
    // GL-02/05: two 4 → 3 → 4 cycles, both panes and foreground verified.
    matches!(
        build,
        Some(WindowsBuild {
            build: 26300,
            revision: 9974 | 10251
        })
    )
}

pub(super) fn panel_supported(build: Option<WindowsBuild>, surface: Surface) -> bool {
    let Some(WindowsBuild {
        build: 26300,
        revision,
    }) = build
    else {
        return false;
    };
    // GL-06 verifies each XAML host independently of GL-07/08 and Explorer.
    match surface {
        Surface::Start | Surface::Quick => matches!(revision, 9974 | 10251),
        Surface::Notifications => matches!(revision, 9974 | 10251),
    }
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

/// Explorer sets its own material again on a theme or display change. That is
/// the value we saved, not another tool's choice, so our mark stays valid.
fn reclaim(hwnd: HWND) -> bool {
    match read(hwnd) {
        Some(ACRYLIC) => true,
        now => now.is_some() && now == baseline(marker(hwnd)) && write(hwnd, ACRYLIC),
    }
}

fn apply(hwnd: HWND, automatic: bool) -> bool {
    let Some(old) = read(hwnd) else { return false };
    let existing = marker(hwnd);
    if existing != 0 {
        return baseline(existing).is_some() && reclaim(hwnd);
    }
    if automatic && old != DWMSBT_TABBEDWINDOW {
        return false;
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

fn cabinet(hwnd: HWND) -> bool {
    let mut class = [0u16; 64];
    // SAFETY: Class buffer has the given UTF-16 capacity, no pointer retained.
    let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    n > 0
        && class[..n as usize]
            .iter()
            .copied()
            .eq("CabinetWClass".encode_utf16())
}

fn explorer(hwnd: HWND) -> bool {
    cabinet(hwnd) && process_basename(hwnd).eq_ignore_ascii_case("explorer.exe")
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
    // Includes an armed session with no open windows, so the user can stop it.
    pub pending: bool,
    pub watch: panes::Watch,
    openings: openings::Openings,
    native: native::Native,
    mode: ExplorerMode,
    tint: u8,
    // The DLL could not be attached since the mode was last chosen.
    pub refused: bool,
}

fn available(build: Option<WindowsBuild>) -> bool {
    explorer_supported(build)
        && matches!(high_contrast(), Ok(false))
        && matches!(
            Settings::new(build).read(Setting::Transparency),
            Ok(Value::On)
        )
}

fn visible(frame: HWND) -> bool {
    // SAFETY: Scalar checks on a borrowed top-level window, repeated on restore.
    unsafe { IsWindowVisible(frame) != 0 && IsIconic(frame) == 0 }
}

impl Frames {
    pub fn inspect(&mut self) {
        self.pending = self.mode != ExplorerMode::Off
            || frames().into_iter().any(|hwnd| {
                baseline(marker(hwnd)).is_some() || panes::pending(hwnd) || native::attached(hwnd)
            });
    }

    pub fn disable(&mut self) -> String {
        self.openings.stop();
        self.watch.stop();
        self.mode = ExplorerMode::Off;
        let mut complete = 0;
        let mut failed = false;
        for hwnd in frames().into_iter().filter(|h| explorer(*h)) {
            // The DLL would otherwise take the material back.
            if !native::detach(hwnd) {
                // The DLL still owns the frame, including its DWM baseline.
                failed = true;
                continue;
            }
            if !panes::restore(hwnd) {
                failed = true;
            }
            if marker(hwnd) != 0 {
                if restore(hwnd) {
                    complete += 1;
                } else {
                    failed = true;
                }
            }
        }
        self.inspect();
        if failed || self.pending {
            "Có lỗi hoặc xung đột khi trả nền. Hãy kiểm tra lại File Explorer.".into()
        } else {
            format!("Đã tắt tự áp dụng và khôi phục {complete} khung File Explorer.")
        }
    }

    // Some([0,0]) is a verified frame with no suitable pane pair yet.
    fn apply_one(&mut self, owner: HWND, frame: HWND, automatic: bool) -> Option<[usize; 2]> {
        // SAFETY: Never replace a layered window or change its whole-window alpha.
        if unsafe { GetWindowLongW(frame, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 }
            || !apply(frame, automatic)
        {
            return None;
        }
        if self.mode.panes() && baseline(marker(frame)) == Some(DWMSBT_TABBEDWINDOW) {
            if self.mode.native() {
                let bar = self.mode == ExplorerMode::Bar;
                if let Some(status) = self.native.attach(frame, self.tint, bar) {
                    return Some([status.lists, status.trees].map(usize::from));
                }
                if native::attached(frame) {
                    // Don't start a second painter over an unfinished rollback.
                    return None;
                }
                self.refused = true;
            }
            let layout = panes::draw(frame, self.tint).unwrap_or_default();
            let counts = layout.counts();
            if self.watch.track(owner, self.tint, frame, layout) {
                return Some(counts);
            }
            panes::restore(frame);
            return None;
        }
        Some([0, 0])
    }

    fn start(
        &mut self,
        owner: HWND,
        build: Option<WindowsBuild>,
        mode: ExplorerMode,
        tint: u8,
    ) -> Result<(), &'static str> {
        if mode == ExplorerMode::Off
            || !available(build)
            || !customize_windows_core::glass::EXPLORER_TINTS.contains(&tint)
        {
            return Err(
                "Cần bật hiệu ứng Windows, tắt tương phản cao và dùng bản dựng đã xác nhận.",
            );
        }
        // Subscribe before enumerating. A window can open during the initial paint.
        if !self.openings.start(owner) {
            return Err("Không thể theo dõi cửa sổ File Explorer mới.");
        }
        self.watch.stop();
        // Exactly one side may draw a frame. Switching the method in place
        // needs Explorer's own pixels in between.
        for frame in frames() {
            let released = if mode.native() {
                native::attached(frame) || panes::restore(frame)
            } else {
                native::detach(frame)
            };
            if !released {
                return Err("File Explorer chưa trả nền của lần trước. Hãy thử lại.");
            }
        }
        self.refused = false;
        self.mode = mode;
        self.pending = true;
        self.tint = tint;
        Ok(())
    }

    pub fn resume(
        &mut self,
        owner: HWND,
        build: Option<WindowsBuild>,
        mode: ExplorerMode,
        tint: u8,
    ) -> String {
        if let Err(note) = self.start(owner, build, mode, tint) {
            return note.into();
        }
        // Defer expensive drawing until the main window is ready. Use the
        // same eligibility checks for startup and subsequently opened frames.
        for frame in frames().into_iter().filter(|h| visible(*h)) {
            openings::schedule(frame);
        }
        "Tự áp dụng cho các cửa sổ File Explorer đủ điều kiện.".into()
    }

    pub fn enable(
        &mut self,
        owner: HWND,
        build: Option<WindowsBuild>,
        mode: ExplorerMode,
        tint: u8,
    ) -> Result<String, &'static str> {
        self.start(owner, build, mode, tint)?;
        let mut complete = 0;
        let mut failed = 0;
        let mut counts = [0; 2];
        for hwnd in frames() {
            if !explorer(hwnd) || !visible(hwnd) {
                continue;
            }
            match self.apply_one(owner, hwnd, false) {
                Some([files, tree]) => {
                    complete += 1;
                    counts[0] += files;
                    counts[1] += tree;
                }
                None => failed += 1,
            }
        }
        Ok(if failed > 0 {
            format!("Đã xử lý {complete} cửa sổ. Có {failed} lỗi hoặc xung đột, hãy kiểm tra lại.")
        } else if complete == 0 {
            "Sẽ áp dụng khi cửa sổ File Explorer hiện ra.".into()
        } else if self.refused {
            "Không nạp được DLL. Đang vẽ từ bên ngoài như trước.".into()
        } else if mode.native() {
            format!(
                "Đã nạp DLL cho {complete} khung · {} vùng danh sách · {} thanh bên{}.",
                counts[0],
                counts[1],
                if mode == ExplorerMode::Bar {
                    " · đang nối thanh lệnh"
                } else {
                    ""
                }
            )
        } else if mode == ExplorerMode::Panes && counts == [0, 0] {
            "Đã đổi khung. Chưa xác nhận được cả hai vùng nền.".into()
        } else if mode == ExplorerMode::Panes {
            format!(
                "Đã đổi {complete} khung · {} vùng danh sách · {} thanh bên.",
                counts[0], counts[1]
            )
        } else {
            format!("Đã bật Acrylic cho {complete} khung và cửa sổ mới.")
        })
    }

    /// Explorer crashed with our DLL loaded. The caller stores the change, so
    /// the next start doesn't try it again.
    pub fn retire_native(&mut self) -> bool {
        if !self.mode.native() || !self.native.crashed() {
            return false;
        }
        self.mode = ExplorerMode::Panes;
        true
    }

    pub fn opened(&mut self, owner: HWND, build: Option<WindowsBuild>) {
        let Some(item) = self.openings.next(owner) else {
            return;
        };
        let frame = item.hwnd;
        if self.mode == ExplorerMode::Off
            || self.watch.tracks(frame)
            || native::attached(frame)
            || !item.current()
            || !visible(frame)
        {
            return;
        }
        let raw = marker(frame);
        if raw != 0 && self.mode.panes() && baseline(raw) != Some(DWMSBT_TABBEDWINDOW) {
            return;
        }
        if !available(build) {
            return;
        }
        // Explorer may still be creating the client and selecting its native
        // material. Only auto-claim a fresh Tabbed frame or our own Acrylic.
        match (raw, read(frame)) {
            (0, Some(DWMSBT_TABBEDWINDOW)) => {}
            (0, Some(DWMSBT_AUTO) | None) => {
                item.retry();
                return;
            }
            // The frame alone is already done. Panes still have to be drawn.
            (saved, Some(ACRYLIC)) if saved != 0 && self.mode.panes() => {}
            // Explorer took its own material back, see reclaim.
            (saved, now) if saved != 0 && now.is_some() && now == baseline(saved) => {}
            _ => return,
        }
        // Once the frame is claimed, Watch owns the pane retries, including
        // when neither control is ready during the initial discovery.
        if self.apply_one(owner, frame, true).is_none() {
            item.retry();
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
    }

    #[test]
    fn glass_support_requires_verified_revisions_for_each_host() {
        let version = |revision| {
            Some(WindowsBuild {
                build: 26300,
                revision,
            })
        };
        for build in [
            None,
            version(0),
            version(9973),
            version(9975),
            version(10250),
            Some(WindowsBuild {
                build: 26200,
                revision: 9974,
            }),
        ] {
            assert!(!explorer_supported(build));
            assert!(Surface::ALL.into_iter().all(|s| !panel_supported(build, s)));
        }
        assert!(explorer_supported(version(9974)) && explorer_supported(version(10251)));
        for surface in Surface::ALL {
            assert!(panel_supported(version(9974), surface));
            assert!(panel_supported(version(10251), surface));
        }
    }

    #[test]
    #[ignore = "GL-15, loads the DLL into the Explorer window in CW_GLASS_TEST_HWND"]
    fn glass_native_round_trip() {
        let hwnd = std::env::var("CW_GLASS_TEST_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap() as HWND;
        assert!(explorer(hwnd) && !native::attached(hwnd) && marker(hwnd) == 0);
        // The DLL is built next to the executable, the test runs from deps.
        let exe = std::env::current_exe().unwrap();
        let dll = customize_windows_core::explorer_glass::DLL;
        let built = exe.parent().unwrap().parent().unwrap().join(dll);
        if built.is_file() {
            // Fails harmlessly while Explorer still holds an identical copy.
            let _ = std::fs::copy(built, exe.with_file_name(dll));
        }
        let settle = || std::thread::sleep(std::time::Duration::from_millis(500));
        let material = read(hwnd);
        let before = panes::lab_backgrounds(hwnd);
        eprintln!("Material {material:?}, panes {before:x?}");
        assert!(
            before.len() >= 2,
            "open a folder with a file list and sidebar"
        );
        let scene = std::env::var_os("CW_VISUAL").map(|_| lab::Scene::new(hwnd));
        let mut native = native::Native::default();
        for tint in [50, 20, 80] {
            if material.is_some() {
                assert!(apply(hwnd, false));
            }
            let status = native
                .attach(hwnd, tint, false)
                .expect("DLL did not attach");
            settle();
            let status = native.attach(hwnd, tint, false).unwrap_or(status);
            let during = panes::lab_backgrounds(hwnd);
            eprintln!("Tint {tint}: {status:?}, panes {during:x?}");
            assert!(status.lists > 0 && status.trees > 0);
            assert!(status.captured || status.corrected);
            assert!(!status.opaque, "a pane had no recognizable background");
            for ((kind, old), (_, new)) in before.iter().zip(&during) {
                let expected = customize_windows_core::glass_mask::material(*old as u8, tint);
                assert_eq!(*new, expected & 0xffffff, "pane {kind}");
            }
            if let Some(scene) = &scene {
                scene.show(0);
                let dark = scene.read();
                scene.show(1);
                let light = scene.read();
                eprintln!("Above black {dark:x?}, above white {light:x?}");
                assert!(scene.valid.get(), "control swatch obscured");
                for k in 0..2 {
                    assert!(lab::brightening(dark[k], light[k]) > 4, "pane {k}");
                }
            }
            assert!(native::detach(hwnd));
            assert!(material.is_none() || restore(hwnd));
            settle();
            assert_eq!(panes::lab_backgrounds(hwnd), before);
            assert_eq!(read(hwnd), material);
        }
        assert!(!native.crashed());
    }
    #[test]
    #[ignore = "GL-16, makes the command bar of the window in CW_GLASS_TEST_HWND clear"]
    fn glass_command_bar_round_trip() {
        use customize_windows_core::explorer_glass::Command;
        let hwnd = std::env::var("CW_GLASS_TEST_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap() as HWND;
        assert!(explorer(hwnd) && !native::attached(hwnd) && marker(hwnd) == 0);
        let material = read(hwnd);
        let scene = std::env::var_os("CW_VISUAL").map(|_| lab::Scene::new(hwnd));
        if scene.is_some() {
            eprintln!("Bar before {:06x?}", lab::bar_colors(hwnd));
        }
        let mut native = native::Native::default();
        assert!(material.is_none() || apply(hwnd, false));
        let mut status = native.attach(hwnd, 20, true).expect("DLL did not attach");
        // WinUI connects and reports its elements in the background.
        let started = std::time::Instant::now();
        while !status.bar && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            status = native::send(hwnd, Command::Query).expect("DLL stopped answering");
        }
        eprintln!("Command bar after {:?}: {status:?}", started.elapsed());
        let found = status.bar;
        // The pixels decide, not what the DLL believes to have done.
        let mut clear = true;
        if let Some(scene) = &scene {
            std::thread::sleep(std::time::Duration::from_millis(700));
            scene.show(0);
            let dark = lab::bar_colors(hwnd);
            scene.show(1);
            let light = lab::bar_colors(hwnd);
            eprintln!("Bar above black {dark:06x?}, above white {light:06x?}");
            clear = scene.valid.get()
                && !dark.is_empty()
                && dark.len() == light.len()
                && dark
                    .iter()
                    .zip(&light)
                    .all(|(&a, &b)| lab::brightening(a, b) > 4);
            if !clear {
                eprintln!("Layers below the bar:");
                lab::bar_layers(hwnd);
            }
        }
        let off = native
            .attach(hwnd, 20, false)
            .expect("DLL stopped answering");
        assert!(!off.bar);
        assert!(native::detach(hwnd));
        assert!(material.is_none() || restore(hwnd));
        assert_eq!(read(hwnd), material);
        assert!(!native.crashed());
        if status.held {
            eprintln!("WinUI can't let go of closed windows, Explorer will use more memory");
        }
        assert!(found, "no command bar was reported");
        assert!(clear, "the command bar is still solid");
    }

    // GL-20. Reads what the DLL has counted in every open window since its glass
    // was turned on. Changes nothing, the application can keep running.
    #[test]
    #[ignore = "reads open Explorer windows with glass"]
    fn glass_status() {
        use customize_windows_core::explorer_glass::Command;
        let open = frames().into_iter().filter(|&hwnd| native::attached(hwnd));
        for hwnd in open {
            eprintln!("{} {:?}", hwnd as usize, native::send(hwnd, Command::Query));
        }
    }

    // GL-17. The test script has opened CW_GLASS_PAGE, Home or Gallery, in this
    // window. The DLL has to name the same page, or the result means nothing.
    #[test]
    #[ignore = "requires a disposable Explorer window and CW_GLASS_TEST_HWND"]
    fn glass_page_round_trip() {
        use customize_windows_core::explorer_glass::{BarPart, Command, Status};
        let page = std::env::var("CW_GLASS_PAGE").unwrap();
        let wanted: &[BarPart] = match page.as_str() {
            "Home" => &[BarPart::Home],
            "Gallery" => &[BarPart::GalleryFrame, BarPart::Gallery],
            other => panic!("unknown page {other}"),
        };
        let reported = |status: &Status| {
            status.page
                && wanted
                    .iter()
                    .any(|part| status.parts >> *part as u8 & 1 != 0)
        };
        let hwnd = std::env::var("CW_GLASS_TEST_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap() as HWND;
        assert!(explorer(hwnd) && !native::attached(hwnd) && marker(hwnd) == 0);
        let material = read(hwnd);
        let scene = lab::Scene::new(hwnd);
        let mut native = native::Native::default();
        assert!(material.is_none() || apply(hwnd, false));
        let mut status = native.attach(hwnd, 20, true).expect("DLL did not attach");
        let started = std::time::Instant::now();
        while !reported(&status) && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            status = native::send(hwnd, Command::Query).expect("DLL stopped answering");
        }
        eprintln!("{page} after {:?}: {status:?}", started.elapsed());
        std::thread::sleep(std::time::Duration::from_millis(700));
        let opened = scene.look("opened");
        let first = native::send(hwnd, Command::Query);
        eprintln!("{page} when opened: {first:?}");
        // The part of a page that a larger window adds has a background, too.
        scene.resize(760, 480);
        scene.resize(980, 620);
        let grown = scene.look("made larger");
        let last = native::send(hwnd, Command::Query);
        eprintln!("{page} at the end: {last:?}");
        assert!(native::detach(hwnd));
        assert!(material.is_none() || restore(hwnd));
        assert_eq!(read(hwnd), material);
        assert!(!native.crashed());
        for (when, sample) in [("opened", first), ("resized", last)] {
            assert!(
                sample.as_ref().is_some_and(reported),
                "no background of {page} was reported when {when}"
            );
        }
        if let Err(reason) = lab::verdict(&opened, &grown) {
            panic!("{reason}");
        }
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
        let mut reference = [0; 2];
        for tint in [50, 0, 50, 0] {
            let base = scene.as_ref().map(|s| {
                s.show(0);
                s.read()
            });
            let ok = apply(hwnd, false);
            std::thread::sleep(std::time::Duration::from_millis(350));
            let actual = read(hwnd);
            let saved = baseline(marker(hwnd));
            let style = ex();
            let original = panes::lab_backgrounds(hwnd);

            let counts = panes::draw(hwnd, tint)
                .and_then(|layout| panes::lab_repaint(hwnd, tint, layout))
                .map(|l| l.counts())
                .unwrap_or_default();
            eprintln!("Tint {tint}, list/sidebar {counts:?}");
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
                    let delta = lab::brightening(dark[k], light[k]);
                    assert!(delta > 4, "pane {k} did not reveal the switch");
                    if tint == 50 {
                        reference[k] = delta;
                    } else {
                        assert!(delta > reference[k], "clear glass did not improve pane {k}");
                    }
                }
            }
        }
    }
}
