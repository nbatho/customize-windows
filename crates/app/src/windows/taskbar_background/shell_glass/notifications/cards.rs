//! Resolve only the two direct children of the verified Win+N window.
//! No descendants, accessible names, notification text or images are read.
use super::*;
use std::ffi::c_void;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::UI::Accessibility::CUIAutomation;
use windows_sys::core::BSTR;

type Raw = *mut c_void;
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: A successful MTA initialization on this worker is balanced
        // after all the UI Automation references have been released.
        unsafe {
            CoUninitialize();
        }
    }
}
struct Reference(Raw);
impl Drop for Reference {
    fn drop(&mut self) {
        // SAFETY: Each out parameter transfers one COM reference.
        unsafe {
            let release: unsafe extern "system" fn(Raw) -> u32 = self.method(2);
            release(self.0);
        }
    }
}
impl Reference {
    unsafe fn method<T: Copy>(&self, slot: usize) -> T {
        // SAFETY: Method indices and signatures are from UIAutomationCore's
        // type library. The caller specifies the matching interface and ABI.
        unsafe {
            let vtable = *self.0.cast::<*const Raw>();
            std::mem::transmute_copy(&*vtable.add(slot))
        }
    }
    fn query(f: impl FnOnce(*mut Raw) -> i32) -> Option<Self> {
        let mut out = null_mut();
        (f(&mut out) >= 0 && !out.is_null()).then(|| Self(out))
    }
    fn panel(&self) -> Option<RECT> {
        // SAFETY: This is an IUIAutomationElement. Both getters synchronously
        // write to initialized storage. Release the returned BSTR exactly once.
        unsafe {
            let id: unsafe extern "system" fn(Raw, *mut BSTR) -> i32 = self.method(29);
            let mut name = null();
            if id(self.0, &mut name) < 0 || name.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(name, SysStringLen(name) as usize);
            let matched = ["CalendarCenterGrid", "NotificationCenterGrid"]
                .iter()
                .any(|n| units.iter().copied().eq(n.encode_utf16()));
            SysFreeString(name);
            if !matched {
                return None;
            }
            let bounds: unsafe extern "system" fn(Raw, *mut RECT) -> i32 = self.method(43);
            let mut r = RECT::default();
            (bounds(self.0, &mut r) >= 0).then_some(r)
        }
    }
}
pub(super) fn regions(h: HWND) -> Option<Vec<RECT>> {
    // SAFETY: The MTA and all COM objects are local to a temporary worker.
    // ElementFromHandle/RawViewWalker are slots 6/16 of IUIAutomation.
    // IUIAutomationTreeWalker slots 4/6 are first child and next sibling.
    unsafe {
        if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
            return None;
        }
        let _apartment = Apartment;
        let mut frame = RECT::default();
        if GetWindowRect(h, &mut frame) == 0 {
            return None;
        }
        let iid = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
        let client = Reference::query(|out| {
            CoCreateInstance(&CUIAutomation, null_mut(), CLSCTX_INPROC_SERVER, &iid, out)
        })?;
        let element: unsafe extern "system" fn(Raw, HWND, *mut Raw) -> i32 = client.method(6);
        let root = Reference::query(|out| element(client.0, h, out))?;
        let get: unsafe extern "system" fn(Raw, *mut Raw) -> i32 = client.method(16);
        let walker = Reference::query(|out| get(client.0, out))?;
        type Walk = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32;
        let first: Walk = walker.method(4);
        let next: Walk = walker.method(6);
        let mut child = Reference::query(|out| first(walker.0, root.0, out));
        let mut result = Vec::new();
        for _ in 0..12 {
            let Some(item) = child else {
                break;
            };
            if let Some(r) = item.panel()
                && inside(&frame, &r)
            {
                result.push(r);
            }
            child = Reference::query(|out| next(walker.0, item.0, out));
        }
        ordered(result)
    }
}
fn ordered(mut rects: Vec<RECT>) -> Option<Vec<RECT>> {
    // UI Automation can report both the old and incoming card during an
    // animation. Never stack two tints or cover the gap between cards.
    rects.sort_unstable_by_key(|r| r.top);
    ((1..=2).contains(&rects.len()) && rects.windows(2).all(|pair| pair[0].bottom <= pair[1].top))
        .then_some(rects)
}
fn inside(frame: &RECT, r: &RECT) -> bool {
    r.left >= frame.left
        && r.top >= frame.top
        && r.right <= frame.right
        && r.bottom <= frame.bottom
        && r.right.saturating_sub(r.left) >= 160
        && r.bottom.saturating_sub(r.top) >= 30
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn win_n_rejects_missing_and_outside_cards() {
        let frame = RECT {
            left: 1560,
            top: 0,
            right: 1920,
            bottom: 1048,
        };
        let card = RECT {
            left: 1572,
            top: 581,
            right: 1908,
            bottom: 1036,
        };
        assert!(inside(&frame, &card));
        let upper = RECT {
            top: 12,
            bottom: 570,
            ..card
        };
        assert!(ordered(vec![]).is_none());
        assert!(ordered(vec![card, card]).is_none());
        assert!(ordered(vec![upper, card, card]).is_none());
        assert_eq!(ordered(vec![card, upper]).unwrap()[0].top, 12);
        assert!(ordered(vec![upper, RECT { top: 569, ..card }]).is_none());
        assert!(!inside(&frame, &RECT::default()));
        assert!(!inside(
            &frame,
            &RECT {
                right: 1921,
                ..card
            }
        ));
    }
}
