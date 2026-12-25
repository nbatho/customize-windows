//! Coalesce events per opted-in frame, independent of foreground and monitor.
use super::*;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};

const BATCH: Duration = Duration::from_millis(32);
const SETTLE: Duration = Duration::from_millis(180);
const RETRIES: [u64; 3] = [100, 220, 450];
// New input restarts the retries. In a scroll that lasts longer than this,
// accept black areas as content instead of leaving holes in dark pictures.
const PATIENCE: Duration = Duration::from_secs(2);
const HOVER: Duration = Duration::from_millis(50);
// Explorer applies a theme change in several steps without a final event.
const THEME_CHECKS: u8 = 3;
const THEME_DELAY: Duration = Duration::from_millis(400);

struct Job {
    frame: HWND,
    pid: u32,
    layout: Layout,
    due: Option<Instant>,
    // None means recheck the entire pair, including newly created panes.
    dirty: Option<HWND>,
    settle: bool,
    failures: usize,
    foreground: bool,
    // Start of an unbroken run of incomplete passes.
    waiting: Option<Instant>,
    // Duration of the last pass. Large windows get proportionally more room.
    cost: Duration,
    checks: u8,
}

impl Job {
    fn new(frame: HWND, pid: u32, layout: Layout) -> Self {
        Self {
            frame,
            pid,
            layout,
            due: None,
            dirty: None,
            settle: false,
            failures: 0,
            foreground: false,
            waiting: None,
            cost: Duration::ZERO,
            checks: 0,
        }
    }
    fn request(&mut self, now: Instant, dirty: Option<HWND>) {
        // Never slide the deadline forward during a continuous scroll.
        // A live stream of new input isn't a failed attempt to settle.
        self.failures = 0;
        self.dirty = if !self.settle || self.dirty == dirty {
            dirty
        } else {
            None
        };
        // Spend at most a quarter of the time painting during a long scroll.
        let next = now + (self.cost * 3).clamp(BATCH, SETTLE);
        self.due = Some(self.due.map_or(next, |old| old.min(next)));
        self.settle = true;
    }
    fn hover(&mut self, now: Instant, pane: HWND) {
        // A retry already covers the pane. Don't use up its attempts early.
        if self.failures == 0 {
            self.request(now, Some(pane));
        }
    }
    fn settled(&self, now: Instant) -> bool {
        self.failures >= RETRIES.len() || self.waiting.is_some_and(|start| now - start >= PATIENCE)
    }
    fn retry(&mut self, now: Instant) -> bool {
        let Some(&delay) = RETRIES.get(self.failures) else {
            return false;
        };
        self.waiting.get_or_insert(now);
        self.failures += 1;
        self.dirty = None;
        self.due = Some(now + Duration::from_millis(delay));
        true
    }

    fn invalidate(&mut self) {
        // A restored surface can reuse the same HWND and size with entirely
        // new pixels. Keep the ownership markers until refresh resets them.
        self.layout = Layout::default();
        self.dirty = None;
    }

    fn pause(&mut self) {
        self.invalidate();
        self.due = None;
        self.settle = false;
        self.waiting = None;
        self.checks = 0;
    }
    fn focus(&mut self, foreground: HWND, now: Instant) {
        let current = self.frame == foreground;
        if current == self.foreground {
            return;
        }
        self.foreground = current;
        // Explorer reinstalls its native top-only margins on activation
        // and deactivation, without changing the backdrop or pane pixels.
        self.layout.dpi = 0;
        self.request(now, None);
        self.due = Some(now);
    }
}

thread_local! {
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
    static ARMED: Cell<Option<Instant>> = const { Cell::new(None) };
    static JOBS: RefCell<Vec<Job>> = const { RefCell::new(Vec::new()) };
    static POINTER: Cell<(Option<Instant>, HWND)> = const { Cell::new((None, null_mut())) };
}

fn arm() {
    let owner = OWNER.get();
    let next = JOBS.with_borrow(|jobs| jobs.iter().filter_map(|j| j.due).min());
    let Some(due) = next else { return };
    if owner.is_null() || ARMED.get().is_some_and(|old| old <= due) {
        return;
    }
    let ms = due.saturating_duration_since(Instant::now()).as_millis() as u32;
    // SAFETY: One owner-thread timer with a scalar ID, canceled at dispatch
    // and on stop. No references to the queue escape to Windows.
    if unsafe { SetTimer(owner, TIMER, ms.max(10), None) } != 0 {
        ARMED.set(Some(due));
    }
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if hwnd.is_null() || OWNER.get().is_null() {
        return;
    }
    // SAFETY: Out-of-context hooks run on the registering UI thread. Never
    // query a destroyed HWND. Match it by its last known frame or pane ID.
    let root = if event == EVENT_OBJECT_DESTROY && object == 0 {
        null_mut()
    } else {
        unsafe { GetAncestor(hwnd, GA_ROOT) }
    };
    let queued = JOBS.with_borrow_mut(|jobs| {
        let Some(job) = jobs.iter_mut().find(|j| {
            j.frame == root
                || (root.is_null()
                    && (j.frame == hwnd || j.layout.panes.iter().any(|p| p.hwnd == hwnd)))
        }) else {
            return false;
        };
        // A folder without a sidebar keeps a passive watch. A new view,
        // restored sidebar or tab switch can supply the pair later.
        if job.layout.panes.is_empty()
            && job.due.is_none()
            && !matches!(
                event,
                EVENT_OBJECT_SHOW
                    | EVENT_OBJECT_CREATE
                    | EVENT_OBJECT_DESTROY
                    | EVENT_SYSTEM_FOREGROUND
                    | EVENT_SYSTEM_MINIMIZEEND
                    | EVENT_SYSTEM_MOVESIZEEND
            )
        {
            return false;
        }
        if event == EVENT_SYSTEM_MINIMIZEEND {
            job.invalidate();
        }
        let only_pane = matches!(
            event,
            EVENT_OBJECT_CONTENTSCROLLED | EVENT_SYSTEM_SCROLLINGEND | EVENT_OBJECT_VALUECHANGE
        ) && job.layout.panes.iter().any(|p| p.hwnd == hwnd);
        job.request(Instant::now(), only_pane.then_some(hwnd));
        true
    });
    if queued {
        arm();
    }
}

// Explorer repaints an item natively when the pointer enters or leaves it, but
// raises no event for that. Without this, every hovered row stays behind as a
// lighter block. The cursor's own location event has no HWND.
unsafe extern "system" fn moved(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !hwnd.is_null() || object != OBJID_CURSOR || OWNER.get().is_null() {
        return;
    }
    let now = Instant::now();
    let (last, left) = POINTER.get();
    // The settling pass after each request covers a final skipped move.
    if last.is_some_and(|last| now - last < HOVER) {
        return;
    }
    let mut point = windows_sys::Win32::Foundation::POINT::default();
    // SAFETY: Read the pointer position and the HWND below it. Neither sends
    // a message or activates the window.
    let entered = unsafe {
        if GetCursorPos(&mut point) == 0 {
            return;
        }
        WindowFromPoint(point)
    };
    POINTER.set((Some(now), entered));
    let queued = JOBS.with_borrow_mut(|jobs| {
        let mut queued = false;
        for job in jobs {
            for i in 0..job.layout.panes.len() {
                let pane = job.layout.panes[i].hwnd;
                if pane == entered || pane == left {
                    job.hover(now, pane);
                    queued = true;
                }
            }
        }
        queued
    });
    if queued {
        arm();
    }
}

#[derive(Default)]
pub(in crate::windows) struct Watch {
    pointer: Option<HWINEVENTHOOK>,
    hooks: Vec<(u32, HWINEVENTHOOK)>,
    tint: u8,
    dark: bool,
}

impl Watch {
    pub(in crate::windows::glass) fn foreground_changed(hwnd: HWND) {
        if OWNER.get().is_null() {
            return;
        }
        let now = Instant::now();
        JOBS.with_borrow_mut(|jobs| {
            for job in jobs {
                job.focus(hwnd, now);
            }
        });
        arm();
    }
    pub(in crate::windows::glass) fn tracks(&self, frame: HWND) -> bool {
        JOBS.with_borrow(|jobs| jobs.iter().any(|job| job.frame == frame))
    }

    pub(in crate::windows::glass) fn track(
        &mut self,
        owner: HWND,
        tint: u8,
        frame: HWND,
        layout: Layout,
    ) -> bool {
        let mut pid = 0;
        // SAFETY: Subscribe only to processes that own verified frames.
        // A folder can run in another Explorer process than the taskbar.
        unsafe {
            GetWindowThreadProcessId(frame, &mut pid);
            if pid == 0 || owner.is_null() {
                return false;
            }
            if !self.hooks.iter().any(|(id, _)| *id == pid) {
                let start = self.hooks.len();
                for (first, last) in [
                    (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
                    (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                    (EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND),
                    (EVENT_SYSTEM_SCROLLINGEND, EVENT_SYSTEM_SCROLLINGEND),
                    (EVENT_OBJECT_REORDER, EVENT_OBJECT_SELECTIONWITHIN),
                    (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_VALUECHANGE),
                    (EVENT_OBJECT_CONTENTSCROLLED, EVENT_OBJECT_CONTENTSCROLLED),
                ] {
                    let hook = SetWinEventHook(
                        first,
                        last,
                        null_mut(),
                        Some(changed),
                        pid,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    );
                    if hook.is_null() {
                        for (_, hook) in self.hooks.drain(start..) {
                            UnhookWinEvent(hook);
                        }
                        return false;
                    }
                    self.hooks.push((pid, hook));
                }
            }
        }
        if self.pointer.is_none() {
            // SAFETY: Same UI thread and callback contract as the hooks above.
            // The cursor belongs to no Explorer process, so this one can't be
            // scoped. It lives only as long as a tracked frame.
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_OBJECT_LOCATIONCHANGE,
                    EVENT_OBJECT_LOCATIONCHANGE,
                    null_mut(),
                    Some(moved),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            // Everything except hovered rows still works without it.
            self.pointer = (!hook.is_null()).then_some(hook);
        }
        if JOBS.with_borrow(Vec::is_empty) {
            self.dark = crate::windows::registry::apps_dark();
        }
        self.tint = tint;
        // SAFETY: Borrow only the current foreground HWND for comparison.
        let foreground = unsafe { GetForegroundWindow() };
        JOBS.with_borrow_mut(|jobs| {
            jobs.retain(|job| job.frame != frame);
            let mut job = Job::new(frame, pid, layout);
            job.foreground = frame == foreground;
            // DWM and thumbnail loading can repaint after the first draw
            // without a separate scroll or foreground notification.
            job.due = Some(Instant::now() + SETTLE);
            job.settle = true;
            jobs.push(job);
        });
        OWNER.set(owner);
        arm();
        true
    }

    pub fn theme_changed(&mut self) {
        if self.hooks.is_empty() {
            return;
        }
        let dark = crate::windows::registry::apps_dark();
        if self.dark != dark {
            self.dark = dark;
            JOBS.with_borrow_mut(|jobs| {
                for job in jobs {
                    job.invalidate();
                    job.request(Instant::now(), None);
                    job.checks = THEME_CHECKS;
                }
            });
            arm();
        }
    }

    pub fn display_changed(&self) {
        let now = Instant::now();
        JOBS.with_borrow_mut(|jobs| {
            for job in jobs {
                job.layout.dpi = 0;
                job.request(now, None);
            }
        });
        arm();
    }

    pub fn stop(&mut self) {
        // SAFETY: Unhook and cancel on the registering UI thread. Clear the
        // owner first so late callbacks cannot reschedule a previous session.
        let owner = OWNER.replace(null_mut());
        ARMED.set(None);
        POINTER.set((None, null_mut()));
        JOBS.with_borrow_mut(Vec::clear);
        unsafe {
            if !owner.is_null() {
                KillTimer(owner, TIMER);
            }
            if let Some(hook) = self.pointer.take() {
                UnhookWinEvent(hook);
            }
            for (_, hook) in self.hooks.drain(..) {
                UnhookWinEvent(hook);
            }
        }
    }

    // Service one due frame per message to let the UI process input between
    // large windows. Never hold a RefCell borrow across Explorer or DWM calls.
    pub fn dispatch(&mut self, window: HWND) -> bool {
        // SAFETY: This is the GUI thread's window and our reserved timer.
        unsafe {
            KillTimer(window, TIMER);
        }
        ARMED.set(None);
        let now = Instant::now();
        let work = JOBS.with_borrow_mut(|jobs| {
            let job = jobs
                .iter_mut()
                .filter(|j| j.due.is_some_and(|d| d <= now))
                .min_by_key(|j| j.due)?;
            job.due = if job.settle {
                Some(now + SETTLE)
            } else if job.checks > 0 {
                job.checks -= 1;
                Some(now + THEME_DELAY)
            } else {
                None
            };
            job.settle = false;
            Some((
                job.frame,
                job.pid,
                job.layout.clone(),
                job.dirty.take(),
                job.settled(now),
            ))
        });
        let mut removed = false;
        if let Some((frame, pid, mut old, dirty, settled)) = work {
            let mut current = 0;
            // SAFETY: A recycled HWND must not inherit work from another PID.
            unsafe { GetWindowThreadProcessId(frame, &mut current) };
            let owned = current == pid
                && explorer(frame)
                && baseline(marker(frame)) == Some(DWMSBT_TABBEDWINDOW);
            // SAFETY: Query scalar state only. Skip minimized frames until
            // Windows reports a restore, and never paint over external alpha.
            let visible = unsafe { IsWindowVisible(frame) != 0 && IsIconic(frame) == 0 };
            if !owned || visible {
                // Explorer reinstalls its own material and margins together,
                // for example when the theme changes. Take both back.
                if read(frame) != Some(ACRYLIC) {
                    old.dpi = 0;
                }
                let compatible = owned
                    && unsafe { GetWindowLongW(frame, GWL_EXSTYLE) as u32 & WS_EX_LAYERED == 0 }
                    && reclaim(frame);
                let updated = compatible.then(|| refresh(frame, self.tint, &old, dirty, settled));
                let mut release = owned && !compatible;
                removed = JOBS.with_borrow_mut(|jobs| {
                    let Some(i) = jobs.iter().position(|j| j.frame == frame) else {
                        return false;
                    };
                    let done = Instant::now();
                    jobs[i].cost = done - now;
                    match updated {
                        Some(Ok(layout)) => {
                            jobs[i].layout = layout;
                            jobs[i].failures = 0;
                            jobs[i].waiting = None;
                        }
                        // Keep showing what we have. A teardown here is what
                        // made the window flash on every scroll and folder.
                        Some(Err(layout)) => {
                            jobs[i].layout = layout;
                            if !jobs[i].retry(done) {
                                jobs[i].pause();
                                release = true;
                            }
                        }
                        None => {
                            jobs.swap_remove(i);
                            return true;
                        }
                    }
                    false
                });
                if release {
                    // Never leave an incomplete pair under extended margins
                    // once nothing is going to look at it again.
                    restore(frame);
                }
            }
        }
        if JOBS.with_borrow(Vec::is_empty) {
            self.stop();
        } else {
            if removed {
                self.hooks.retain(|(pid, hook)| {
                    if JOBS.with_borrow(|jobs| jobs.iter().any(|job| job.pid == *pid)) {
                        return true;
                    }
                    // SAFETY: No panes remain in this PID. Release its hooks
                    // on the UI thread, outside any borrow of the job list.
                    unsafe {
                        UnhookWinEvent(*hook);
                    }
                    false
                });
            }
            arm();
        }
        removed
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_bursts_keep_independent_deadlines_and_merge_dirty_panes() {
        let now = Instant::now();
        let mut first = Job::new(null_mut(), 1, Layout::default());
        let mut second = Job::new(null_mut(), 2, Layout::default());
        let files = Some(std::ptr::without_provenance_mut(1));
        first.request(now, files);
        second.request(now + Duration::from_millis(15), files);
        for i in 1..70 {
            first.request(now + Duration::from_millis(i), files);
        }
        assert_eq!(first.due, Some(now + BATCH));
        assert_eq!(second.due, Some(now + BATCH + Duration::from_millis(15)));
        assert_eq!(first.dirty, files);
        first.request(now + BATCH, Some(std::ptr::without_provenance_mut(2)));
        assert!(first.dirty.is_none());
        assert_eq!(second.dirty, files);
    }

    #[test]
    fn restore_discards_cached_layout_and_preserves_retry_budget() {
        let mut job = Job::new(null_mut(), 1, Layout::default());
        job.layout.dpi = 144;
        job.layout.margin = 900;
        let now = Instant::now();
        job.retry(now);
        job.dirty = Some(std::ptr::without_provenance_mut(1));
        job.invalidate();
        assert_eq!(job.layout.dpi, 0);
        assert_eq!(job.layout.margin, 0);
        assert!(job.dirty.is_none());
        assert_eq!(job.failures, 1);
        assert!(job.due.is_some());
    }

    #[test]
    fn navigation_retries_are_bounded_and_recheck_both_panes() {
        let mut job = Job::new(null_mut(), 1, Layout::default());
        let now = Instant::now();
        job.request(now, Some(std::ptr::without_provenance_mut(1)));
        for ms in RETRIES {
            assert!(job.retry(now));
            assert_eq!(job.due, Some(now + Duration::from_millis(ms)));
            assert!(job.dirty.is_none());
        }
        assert!(!job.retry(now));
        job.pause();
        assert!(job.due.is_none() && !job.settle);
        job.request(now, None);
        assert_eq!(job.due, Some(now + BATCH));
        assert_eq!(job.failures, 0);
    }

    #[test]
    fn a_long_scroll_settles_dark_pictures_without_giving_up_the_glass() {
        let mut job = Job::new(null_mut(), 1, Layout::default());
        let start = Instant::now();
        let mut now = start;
        // Every wheel step restarts the short retries, but not the clock.
        while !job.settled(now) {
            assert!(now - start < PATIENCE);
            assert!(job.retry(now));
            now += Duration::from_millis(40);
            job.request(now, None);
        }
        assert_eq!(job.failures, 0);
        assert!(now - start >= PATIENCE);
        assert!(job.retry(now));
        // Only once the input stops can the attempts run out.
        assert!(job.retry(now) && job.retry(now) && !job.retry(now));
        job.pause();
        assert!(job.due.is_none() && job.waiting.is_none());
    }

    #[test]
    fn hover_never_consumes_retries_and_slow_windows_get_longer_pauses() {
        let pane = std::ptr::without_provenance_mut(1);
        let mut job = Job::new(null_mut(), 1, Layout::default());
        let now = Instant::now();
        job.retry(now);
        let due = job.due;
        job.hover(now, pane);
        assert_eq!((job.failures, job.due), (1, due));
        job.pause();
        job.failures = 0;
        job.cost = Duration::from_millis(20);
        job.hover(now, pane);
        assert_eq!(job.due, Some(now + Duration::from_millis(60)));
        assert_eq!(job.dirty, Some(pane));
        job.pause();
        job.cost = Duration::from_secs(1);
        job.request(now, None);
        assert_eq!(job.due, Some(now + SETTLE));
    }
}
