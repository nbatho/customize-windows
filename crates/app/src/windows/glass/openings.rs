//! Discovery stays armed even when the last Explorer process/window closes.
//! Only the visibility events are global. Pane updates stay PID-scoped.
use super::*;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};

pub(in crate::windows) const TIMER: usize = 555;
const LIMIT: usize = 128;
const DELAYS: [u64; 3] = [350, 450, 900];

#[derive(Clone, Copy)]
pub(super) struct Opening {
    pub hwnd: HWND,
    pid: u32,
    attempt: usize,
    due: Instant,
}

impl Opening {
    pub fn current(self) -> bool {
        let mut pid = 0;
        // SAFETY: A delayed HWND may have been recycled. Check the PID,
        // frame class and executable again before applying anything.
        unsafe { GetWindowThreadProcessId(self.hwnd, &mut pid) };
        pid == self.pid && explorer(self.hwnd)
    }

    pub fn retry(mut self) {
        self.attempt += 1;
        if let Some(delay) = DELAYS.get(self.attempt) {
            self.due = Instant::now() + Duration::from_millis(*delay);
            enqueue(self);
        }
    }
}

thread_local! {
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
    static QUEUE: RefCell<Vec<Opening>> = const { RefCell::new(Vec::new()) };
    static ARMED: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn arm() {
    let owner = OWNER.get();
    let next = QUEUE.with_borrow(|q| q.iter().map(|item| item.due).min());
    let Some(due) = next else { return };
    if owner.is_null() || ARMED.get().is_some_and(|old| old <= due) {
        return;
    }
    let delay = due
        .saturating_duration_since(Instant::now())
        .as_millis()
        .max(10) as u32;
    // SAFETY: Scalar ID on our window, canceled on dispatch and stop.
    if unsafe { SetTimer(owner, TIMER, delay, None) } != 0 {
        ARMED.set(Some(due));
    }
}

fn enqueue(item: Opening) {
    QUEUE.with_borrow_mut(|q| {
        if q.len() < LIMIT
            && !q
                .iter()
                .any(|prev| prev.hwnd == item.hwnd && prev.pid == item.pid)
        {
            q.push(item);
        }
    });
    arm();
}

unsafe extern "system" fn shown(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if OWNER.get().is_null() || hwnd.is_null() || object != 0 || child != 0 {
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        panes::Watch::foreground_changed(hwnd);
    }
    // SAFETY: Out-of-context callback on the registering thread. Never
    // inspect child content, launch Explorer, or write to a window here.
    if unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd && cabinet(hwnd) {
        schedule(hwnd);
    }
}

pub(super) fn schedule(hwnd: HWND) {
    let mut pid = 0;
    // SAFETY: Only read the scalar PID. Revalidate after the initial delay.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid != 0 {
        enqueue(Opening {
            hwnd,
            pid,
            attempt: 0,
            due: Instant::now() + Duration::from_millis(DELAYS[0]),
        });
    }
}

#[derive(Default)]
pub(super) struct Openings {
    hooks: Vec<HWINEVENTHOOK>,
}

impl Openings {
    pub fn start(&mut self, owner: HWND) -> bool {
        if owner.is_null() {
            return false;
        }
        if !self.hooks.is_empty() {
            return OWNER.get() == owner;
        }
        OWNER.set(owner);
        for event in [
            EVENT_OBJECT_SHOW,
            EVENT_SYSTEM_MINIMIZEEND,
            EVENT_SYSTEM_FOREGROUND,
        ] {
            // SAFETY: Same UI thread owns the callback, timers and hooks.
            // Global scope lets a new explorer.exe PID become the first frame.
            let hook = unsafe {
                SetWinEventHook(
                    event,
                    event,
                    null_mut(),
                    Some(shown),
                    0,
                    0,
                    if event == EVENT_SYSTEM_FOREGROUND {
                        WINEVENT_OUTOFCONTEXT
                    } else {
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS
                    },
                )
            };
            if hook.is_null() {
                self.stop();
                return false;
            }
            self.hooks.push(hook);
        }
        true
    }

    pub fn next(&self, owner: HWND) -> Option<Opening> {
        if OWNER.get() != owner {
            return None;
        }
        // SAFETY: Consume only our own one-shot timer.
        unsafe {
            KillTimer(owner, TIMER);
        }
        ARMED.set(None);
        let now = Instant::now();
        let item = QUEUE.with_borrow_mut(|q| {
            let index = q.iter().position(|item| item.due <= now)?;
            Some(q.swap_remove(index))
        });
        arm();
        item
    }

    pub fn stop(&mut self) {
        let owner = OWNER.replace(null_mut());
        ARMED.set(None);
        QUEUE.with_borrow_mut(Vec::clear);
        // SAFETY: Ignore late callbacks before releasing the handles.
        unsafe {
            if !owner.is_null() {
                KillTimer(owner, TIMER);
            }
            for hook in self.hooks.drain(..) {
                UnhookWinEvent(hook);
            }
        }
    }
}

impl Drop for Openings {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_events_merge_and_stop_cancels_delayed_work() {
        let first = Opening {
            hwnd: std::ptr::without_provenance_mut(1),
            pid: 7,
            attempt: 0,
            due: Instant::now(),
        };
        let mut openings = Openings::default();
        enqueue(first);
        enqueue(first);
        first.retry();
        QUEUE.with_borrow(|q| {
            assert_eq!(q.len(), 1);
            assert_eq!(q[0].due, first.due);
        });
        openings.stop();
        assert!(QUEUE.with_borrow(Vec::is_empty));
        let last = Opening {
            attempt: DELAYS.len() - 1,
            ..first
        };
        last.retry();
        assert!(QUEUE.with_borrow(Vec::is_empty));
    }
}
