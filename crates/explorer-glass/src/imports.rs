//! Redirects BeginPaint and EndPaint for the few system modules that paint
//! Explorer's panes. Only their import tables change, never any code, and the
//! replacements forward every window that isn't being painted as glass.
use std::ffi::CStr;
use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::ProcessStatus::{
    K32EnumProcessModules, K32GetModuleBaseNameW, K32GetModuleInformation, MODULEINFO,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::pane::{begin_paint, end_paint};

const MODULES: [&str; 5] = [
    "duser.dll",
    "dui70.dll",
    "comctl32.dll",
    "explorerframe.dll",
    "uxtheme.dll",
];

struct Slot {
    address: usize,
    original: usize,
    replacement: usize,
}

static SLOTS: Mutex<Vec<Slot>> = Mutex::new(Vec::new());

// Reads never leave the mapped image, even if a table is damaged.
struct Image {
    base: usize,
    size: usize,
}

impl Image {
    fn read<T: Copy>(&self, offset: usize) -> Option<T> {
        let end = offset.checked_add(size_of::<T>())?;
        // SAFETY: Bounds checked above. The loader keeps headers and import
        // data of a loaded module readable. No alignment is assumed.
        (end <= self.size).then(|| unsafe { ((self.base + offset) as *const T).read_unaligned() })
    }

    fn is(&self, offset: usize, name: &CStr) -> bool {
        let wanted = name.to_bytes_with_nul();
        wanted
            .iter()
            .enumerate()
            .all(|(i, byte)| self.read::<u8>(offset + i) == Some(*byte))
    }

    /// Import address table entries of the two functions, if both exist.
    fn paint_slots(&self) -> Option<[usize; 2]> {
        let nt = self.read::<u32>(0x3c)? as usize;
        // "PE\0\0" and the PE32+ optional header.
        if self.read::<u32>(nt)? != 0x4550 || self.read::<u16>(nt + 24)? != 0x20b {
            return None;
        }
        let count = self.read::<u32>(nt + 24 + 108)?;
        let directory = |index: u32| {
            (index < count)
                .then(|| self.read::<u32>(nt + 24 + 112 + index as usize * 8))
                .flatten()
                .filter(|rva| *rva != 0)
                .map(|rva| rva as usize)
        };
        let mut found = [None; 2];
        // Regular imports, then delay-loaded ones. Offsets of the name table
        // and the address table inside each descriptor.
        for (index, stride, names, addresses) in [(1, 20, 0, 16), (13, 32, 16, 12)] {
            let Some(mut descriptor) = directory(index) else {
                continue;
            };
            for _ in 0..512 {
                let (Some(name_table), Some(address_table)) = (
                    self.read::<u32>(descriptor + names),
                    self.read::<u32>(descriptor + addresses),
                ) else {
                    break;
                };
                if name_table == 0 || address_table == 0 {
                    break;
                }
                for i in 0..4096 {
                    let Some(entry) = self
                        .read::<u64>(name_table as usize + i * 8)
                        .filter(|entry| *entry != 0)
                    else {
                        break;
                    };
                    // Imports by ordinal have no name to compare.
                    if entry >> 63 != 0 {
                        continue;
                    }
                    for (slot, name) in found.iter_mut().zip([c"BeginPaint", c"EndPaint"]) {
                        // The name follows a 16-bit hint.
                        if slot.is_none() && self.is(entry as usize + 2, name) {
                            *slot = Some(self.base + address_table as usize + i * 8);
                        }
                    }
                }
                descriptor += stride;
            }
        }
        Some([found[0]?, found[1]?])
    }
}

fn swap(address: usize, expected: Option<usize>, value: usize) -> Option<usize> {
    let mut old = 0;
    // SAFETY: The address is an aligned entry of a loaded module's import
    // table. Other threads may call through it, so the pointer changes in one
    // atomic step and the page protection returns to what it was.
    unsafe {
        let page = address as *const std::ffi::c_void;
        if VirtualProtect(page, 8, PAGE_READWRITE, &mut old) == 0 {
            return None;
        }
        let entry = AtomicUsize::from_ptr(address as *mut usize);
        let current = entry.load(Ordering::Acquire);
        let result = (expected.is_none_or(|e| e == current)
            && entry
                .compare_exchange(current, value, Ordering::AcqRel, Ordering::Acquire)
                .is_ok())
        .then_some(current);
        let mut ignored = 0;
        VirtualProtect(page, 8, old, &mut ignored);
        result
    }
}

fn modules() -> Vec<HMODULE> {
    let mut list = vec![null_mut(); 1024];
    let mut bytes = 0;
    // SAFETY: The byte length matches the buffer. The pseudo handle is valid.
    let ok = unsafe {
        K32EnumProcessModules(
            GetCurrentProcess(),
            list.as_mut_ptr(),
            (list.len() * size_of::<HMODULE>()) as u32,
            &mut bytes,
        )
    };
    list.truncate(if ok == 0 {
        0
    } else {
        bytes as usize / size_of::<HMODULE>()
    });
    list
}

/// Redirects what it can. A module without both imports is skipped, its panes
/// are then corrected after they were painted.
pub(crate) fn install() {
    let Ok(mut slots) = SLOTS.lock() else { return };
    if !slots.is_empty() {
        return;
    }
    let replacements = [
        begin_paint as *const () as usize,
        end_paint as *const () as usize,
    ];
    for module in modules() {
        let mut name = [0u16; 64];
        let mut info = MODULEINFO::default();
        // SAFETY: Both outputs are local and sized as stated. A module that
        // was unloaded meanwhile makes the call fail.
        let len = unsafe {
            if K32GetModuleInformation(
                GetCurrentProcess(),
                module,
                &mut info,
                size_of::<MODULEINFO>() as u32,
            ) == 0
            {
                continue;
            }
            K32GetModuleBaseNameW(GetCurrentProcess(), module, name.as_mut_ptr(), 64)
        };
        let name = String::from_utf16_lossy(&name[..len as usize]);
        if !MODULES.iter().any(|m| m.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let image = Image {
            base: info.lpBaseOfDll as usize,
            size: info.SizeOfImage as usize,
        };
        let Some(addresses) = image.paint_slots() else {
            continue;
        };
        // EndPaint first. Once BeginPaint hands out our DC, its counterpart
        // has to be in place already.
        let mut changed = Vec::new();
        for i in [1, 0] {
            if let Some(original) = swap(addresses[i], None, replacements[i]) {
                changed.push(Slot {
                    address: addresses[i],
                    original,
                    replacement: replacements[i],
                });
            }
        }
        if changed.len() == 2 {
            slots.append(&mut changed);
        } else {
            for slot in changed {
                swap(slot.address, Some(slot.replacement), slot.original);
            }
        }
    }
}

/// Puts the original entries back unless another tool replaced ours.
pub(crate) fn remove() {
    let Ok(mut slots) = SLOTS.lock() else { return };
    // BeginPaint before EndPaint, the reverse of the installation.
    for slot in slots.drain(..).rev() {
        swap(slot.address, Some(slot.replacement), slot.original);
    }
}
