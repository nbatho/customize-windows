//! GL-07/08. Interactive desktop only. No notification text or image capture.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[test]
#[ignore = "Read-only GL-07 verification while the user has Win+N open"]
fn inspect_open_notification_cards() {
    // SAFETY: Borrow visible handles only and compare numeric geometry and
    // styles. The UIA worker reads only the two permitted container IDs.
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        assert_eq!(pid, host(Surface::Notifications).unwrap().0);
        let target = h as usize;
        let bounds = std::thread::spawn(move || cards::regions(target as HWND))
            .join()
            .unwrap()
            .expect("open notification center");
        let mut matched = 0;
        for class in [
            w!("CustomizeWindows.WinN.Black"),
            w!("CustomizeWindows.WinN.White"),
        ] {
            let mut after = null_mut();
            loop {
                let card = FindWindowExW(null_mut(), after, class, null());
                if card.is_null() {
                    break;
                }
                assert_ne!(card, after);
                after = card;
                let mut rect = RECT::default();
                assert_ne!(GetWindowRect(card, &mut rect), 0);
                assert!(bounds.iter().any(|r| EqualRect(r, &rect) != 0));
                assert!(above(h, card) && IsWindowVisible(card) != 0);
                let required = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
                assert_eq!(
                    GetWindowLongW(card, GWL_EXSTYLE) as u32 & required,
                    required
                );
                eprintln!(
                    "Win+N backing {}x{} behind host",
                    rect.right - rect.left,
                    rect.bottom - rect.top
                );
                matched += 1;
            }
        }
        assert_eq!(matched, bounds.len());
        assert_eq!(GetForegroundWindow(), h);
    }
}

fn win_n() {
    let inputs = [
        (VK_LWIN, 0),
        (VK_N, 0),
        (VK_N, KEYEVENTF_KEYUP),
        (VK_LWIN, KEYEVENTF_KEYUP),
    ]
    .map(|(key, flags)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    });
    // SAFETY: Submit the whole shortcut together, with matching key releases.
    // All four INPUTs live for this call. Never combine with held modifiers.
    unsafe {
        for key in [VK_SHIFT, VK_MENU, VK_CONTROL, VK_LWIN, VK_RWIN, VK_N] {
            assert!(
                GetAsyncKeyState(key as i32) >= 0,
                "release keys before GL-07"
            );
        }
        assert_eq!(SendInput(4, inputs.as_ptr(), size_of::<INPUT>() as i32), 4);
    }
}

fn wait_for(backing: &mut Backing, visible: bool) {
    let deadline = Instant::now() + Duration::from_secs(6);
    // SAFETY: Run the same timer and bounds-ready handlers as the desktop
    // on this thread. Dispatch the compositor's own messages normally.
    unsafe {
        while Instant::now() < deadline {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.hwnd == backing.owner && msg.message == WM_TIMER && msg.wParam == TIMER {
                    assert_eq!(backing.update(), None);
                } else if msg.hwnd == backing.owner && msg.message == READY {
                    eprintln!("Win+N {:?}", backing.show());
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if backing.cards.is_empty() != visible {
                return;
            }
            MsgWaitForMultipleObjectsEx(0, null(), 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
    panic!("timeout waiting for Win+N visible={visible}");
}

#[test]
#[ignore = "interactive desktop, opens Win+N, requires CW_GLASS_LAB=Notifications"]
fn notification_live_round_trip() {
    assert_eq!(
        std::env::var("CW_GLASS_LAB").as_deref(),
        Ok("Notifications")
    );
    let build = crate::windows::reveal::windows_build().unwrap();
    eprintln!("Win+N {}.{}", build.build, build.revision);
    assert!(build.is_lab_target() && matches!(high_contrast(), Ok(false)));
    assert!(matches!(
        Settings::new(Some(build)).read(Setting::Transparency),
        Ok(Value::On)
    ));
    let dispatcher = blur::Dispatcher::new().unwrap();
    // SAFETY: We own only the hidden timer window and the backing cards.
    // Read scalar state of the foreground shell, never change its attributes.
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!hwnd.is_null());
        let owner = Card { hwnd, target: None };
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        if host(Surface::Notifications).is_ok_and(|(id, _)| id == pid) {
            let existing = GetForegroundWindow() as usize;
            assert!(
                std::thread::spawn(move || cards::regions(existing as HWND))
                    .join()
                    .unwrap()
                    .is_some_and(|rects| !rects.is_empty()),
                "close other shell panels first"
            );
            assert_eq!(GetForegroundWindow() as usize, existing);
            win_n();
            std::thread::sleep(Duration::from_millis(750));
            assert_ne!(GetForegroundWindow() as usize, existing);
        }
        win_n();
        let mut original = None;
        for (radius, tint) in [(0, 65), (24, 65), (24, 0)] {
            let mut backing = Backing::start(owner.hwnd, tint, radius, Some(&dispatcher)).unwrap();
            // Before creating the first backing, let the shell take focus.
            let deadline = Instant::now() + Duration::from_secs(4);
            let panel = loop {
                let h = GetForegroundWindow();
                GetWindowThreadProcessId(h, &mut pid);
                if host(Surface::Notifications).is_ok_and(|(id, _)| id == pid) {
                    break h;
                }
                assert!(Instant::now() < deadline, "Win+N did not receive focus");
                std::thread::sleep(Duration::from_millis(80));
            };
            let style = GetWindowLongW(panel, GWL_EXSTYLE);
            wait_for(&mut backing, true);
            assert_eq!(HOST.get(), panel);
            assert_eq!(GetForegroundWindow(), panel);
            assert_eq!(GetWindowLongW(panel, GWL_EXSTYLE), style);
            assert!((1..=2).contains(&backing.cards.len()));
            let mut rects = Vec::new();
            let mut handles = Vec::new();
            for layer in &backing.cards {
                let mut r = RECT::default();
                assert_ne!(GetWindowRect(layer.hwnd, &mut r), 0);
                let mut alpha = 0;
                let mut flags = 0;
                assert_ne!(
                    GetLayeredWindowAttributes(layer.hwnd, null_mut(), &mut alpha, &mut flags),
                    0
                );
                assert_eq!(alpha, if radius == 0 { 165 } else { 255 });
                assert_eq!(layer.target.is_some(), radius != 0);
                let required = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
                assert_eq!(
                    GetWindowLongW(layer.hwnd, GWL_EXSTYLE) as u32 & required,
                    required
                );
                assert!(above(panel, layer.hwnd) && IsWindowVisible(layer.hwnd) != 0);
                rects.push((r.top, r.bottom, r.left, r.right));
                handles.push(layer.hwnd);
                eprintln!(
                    "{radius} DIP, tint {tint}, {}x{}, alpha={alpha}, behind host, click-through",
                    r.right - r.left,
                    r.bottom - r.top
                );
            }
            rects.sort_unstable();
            assert!(rects.windows(2).all(|p| p[0].1 <= p[1].0));
            if radius == 0 {
                original = Some(rects);
            } else {
                assert_eq!(original.as_ref(), Some(&rects));
                if tint == 0 {
                    win_n();
                    wait_for(&mut backing, false);
                    assert_ne!(GetForegroundWindow(), panel);
                }
            }
            drop(backing);
            assert!(handles.into_iter().all(|h| IsWindow(h) == 0));
            assert!(OWNER.get().is_null() && HOST.get().is_null());
            assert!(IsWindow(panel) == 0 || GetWindowLongW(panel, GWL_EXSTYLE) == style);
            eprintln!("Win+N {radius} DIP restored, zero remaining cards");
        }
    }
}
