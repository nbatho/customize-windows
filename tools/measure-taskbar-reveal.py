"""Measure taskbar window geometry on a Windows test desktop."""

import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
from datetime import datetime, timezone
import json
import os
from pathlib import Path
from queue import Empty, SimpleQueue
import statistics
import subprocess
from threading import Event, Thread
import time
import winsound
import winreg


class AppBarData(c.Structure):
    _fields_ = [
        ("cb_size", w.DWORD),
        ("hwnd", w.HWND),
        ("callback", w.UINT),
        ("edge", w.UINT),
        ("rect", w.RECT),
        ("lparam", c.c_ssize_t),
    ]


class MonitorInfo(c.Structure):
    _fields_ = [
        ("cb_size", w.DWORD),
        ("monitor", w.RECT),
        ("work", w.RECT),
        ("flags", w.DWORD),
    ]


USER32 = c.WinDLL("user32", use_last_error=True)
SHELL32 = c.WinDLL("shell32", use_last_error=True)
KERNEL32 = c.WinDLL("kernel32", use_last_error=True)


def bind(dll, name, result, *arguments):
    function = getattr(dll, name)
    function.restype = result
    function.argtypes = arguments
    return function


find_window = bind(USER32, "FindWindowW", w.HWND, w.LPCWSTR, w.LPCWSTR)
find_child = bind(USER32, "FindWindowExW", w.HWND, w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR)
get_window_rect = bind(USER32, "GetWindowRect", w.BOOL, w.HWND, c.POINTER(w.RECT))
get_window_pid = bind(USER32, "GetWindowThreadProcessId", w.DWORD, w.HWND, c.POINTER(w.DWORD))
get_foreground_window = bind(USER32, "GetForegroundWindow", w.HWND)
get_class_name = bind(USER32, "GetClassNameW", w.INT, w.HWND, w.LPWSTR, w.INT)
get_window_style = bind(USER32, "GetWindowLongW", w.LONG, w.HWND, w.INT)
is_zoomed = bind(USER32, "IsZoomed", w.BOOL, w.HWND)
monitor_from_window = bind(USER32, "MonitorFromWindow", w.HMONITOR, w.HWND, w.DWORD)
get_monitor_info = bind(USER32, "GetMonitorInfoW", w.BOOL, w.HMONITOR, c.POINTER(MonitorInfo))
get_cursor_pos = bind(USER32, "GetPhysicalCursorPos", w.BOOL, c.POINTER(w.POINT))
set_cursor_pos = bind(USER32, "SetPhysicalCursorPos", w.BOOL, w.INT, w.INT)
set_dpi_awareness = bind(USER32, "SetProcessDpiAwarenessContext", w.BOOL, w.HANDLE)
post_message = bind(USER32, "PostMessageW", w.BOOL, w.HWND, w.UINT, c.c_size_t, c.c_ssize_t)
send_message_timeout = bind(
    USER32, "SendMessageTimeoutW", c.c_ssize_t,
    w.HWND, w.UINT, c.c_size_t, c.c_ssize_t, w.UINT, w.UINT, c.POINTER(c.c_size_t),
)
appbar_message = bind(SHELL32, "SHAppBarMessage", c.c_size_t, w.DWORD, c.POINTER(AppBarData))

AUTO_HIDE = 1
ABM_GETSTATE = 4
ABM_GETTASKBARPOS = 5
ABM_SETSTATE = 10
PROTOTYPE_CLASS = "CustomizeWindows.FastReveal.Prototype"
RESTORE_BUTTON = "Tắt và khôi phục"
SAMPLE_POINTER = 0x8001


class MouseHookData(c.Structure):
    _fields_ = [
        ("point", w.POINT),
        ("mouse_data", w.DWORD),
        ("flags", w.DWORD),
        ("time", w.DWORD),
        ("extra_info", c.c_size_t),
    ]


mouse_callback = c.WINFUNCTYPE(c.c_ssize_t, c.c_int, c.c_size_t, c.c_ssize_t)
install_hook = bind(USER32, "SetWindowsHookExW", w.HANDLE, c.c_int, mouse_callback, w.HINSTANCE, w.DWORD)
next_hook = bind(USER32, "CallNextHookEx", c.c_ssize_t, w.HANDLE, c.c_int, c.c_size_t, c.c_ssize_t)
uninstall_hook = bind(USER32, "UnhookWindowsHookEx", w.BOOL, w.HANDLE)
get_thread_id = bind(KERNEL32, "GetCurrentThreadId", w.DWORD)
peek_message = bind(USER32, "PeekMessageW", w.BOOL, c.POINTER(w.MSG), w.HWND, w.UINT, w.UINT, w.UINT)
get_message = bind(USER32, "GetMessageW", c.c_int, c.POINTER(w.MSG), w.HWND, w.UINT, w.UINT)
post_thread_message = bind(USER32, "PostThreadMessageW", w.BOOL, w.DWORD, w.UINT, c.c_size_t, c.c_ssize_t)


class MouseEdges:
    """Observe edge contacts without modifying or retaining mouse input."""

    def __init__(self, monitor):
        margin = (monitor.right - monitor.left) // 5
        self.left = monitor.left + margin
        self.right = monitor.right - margin
        self.bottom = monitor.bottom - 1
        self.contacts = SimpleQueue()
        self.ready = Event()
        self.thread = Thread(target=self.listen, daemon=True)
        self.thread_id = None
        self.error = None

    def __enter__(self):
        self.thread.start()
        if not self.ready.wait(3):
            raise RuntimeError("The physical mouse observer did not start.")
        if self.error:
            raise self.error
        return self

    def __exit__(self, *_):
        if self.thread_id and self.thread.is_alive():
            post_thread_message(self.thread_id, 0x0012, 0, 0)  # WM_QUIT
            self.thread.join(3)

    def listen(self):
        at_edge = False

        @mouse_callback
        def on_mouse(code, message, parameter):
            nonlocal at_edge
            if code == 0 and message == 0x0200:  # WM_MOUSEMOVE
                event = MouseHookData.from_address(parameter)
                if not event.flags & 3:  # LLMHF_INJECTED or LLMHF_LOWER_IL_INJECTED
                    in_range = self.left <= event.point.x < self.right
                    if in_range and event.point.y == self.bottom:
                        if not at_edge:
                            self.contacts.put(time.perf_counter())
                        at_edge = True
                    elif not in_range or event.point.y < self.bottom - 12:
                        at_edge = False
            return next_hook(None, code, message, parameter)

        message = w.MSG()
        peek_message(c.byref(message), None, 0, 0, 0)
        hook = install_hook(14, on_mouse, None, 0)  # WH_MOUSE_LL
        if not hook:
            self.error = c.WinError(c.get_last_error())
            self.ready.set()
            return
        self.thread_id = get_thread_id()
        self.ready.set()
        try:
            while get_message(c.byref(message), None, 0, 0) > 0:
                pass
        finally:
            uninstall_hook(hook)

    def next_contact(self, later_than, timeout):
        until = time.perf_counter() + timeout
        while (remaining := until - time.perf_counter()) > 0:
            try:
                stamp = self.contacts.get(timeout=remaining)
            except Empty:
                break
            if stamp >= later_than:
                return stamp
        raise TimeoutError("No physical mouse contact at the bottom edge.")


def appbar(window, message, flags=0):
    info = AppBarData(cb_size=c.sizeof(AppBarData), hwnd=window, lparam=flags)
    return appbar_message(message, c.byref(info)), info


def visible_height(window, monitor):
    rect = w.RECT()
    if not get_window_rect(window, c.byref(rect)):
        raise c.WinError(c.get_last_error())
    return max(0, min(rect.bottom, monitor.bottom) - max(rect.top, monitor.top))


def foreground_is_fullscreen(monitor):
    window = get_foreground_window()
    if not window:
        return False
    name = c.create_unicode_buffer(64)
    get_class_name(window, name, len(name))
    if name.value in ("Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"):
        return False
    caption = 0x00C00000
    if is_zoomed(window) and get_window_style(window, -16) & caption == caption:
        return False
    bounds = w.RECT()
    return bool(get_window_rect(window, c.byref(bounds))) and (
        bounds.left <= monitor.left and bounds.top <= monitor.top
        and bounds.right >= monitor.right and bounds.bottom >= monitor.bottom
    )


def change_autohide(window, flags):
    appbar(window, ABM_SETSTATE, flags)
    if appbar(window, ABM_GETSTATE)[0] != flags:
        raise RuntimeError("Windows did not confirm the requested taskbar state.")


def check_tray(tray):
    if find_window("Shell_TrayWnd", None) != tray:
        raise RuntimeError("Explorer restarted. Check the saved AppBar state before retrying.")


def save_baseline(journal, build, tray, original):
    snapshot = {"build": build, "appbar_flags": original}
    with journal.open("x", encoding="utf-8") as recovery:
        json.dump(snapshot, recovery)
        recovery.flush()
        os.fsync(recovery.fileno())
    if json.loads(journal.read_text(encoding="utf-8")) != snapshot:
        raise RuntimeError("Cannot verify the saved AppBar state.")
    check_tray(tray)
    if appbar(tray, ABM_GETSTATE)[0] != original:
        raise RuntimeError("AppBar state changed before measurement. No settings written.")


def restore_baseline(journal, tray, original):
    check_tray(tray)
    current = appbar(tray, ABM_GETSTATE)[0]
    if current != original:
        if current != (original | AUTO_HIDE):
            raise RuntimeError(f"External AppBar change detected. Retained {journal}.")
        change_autohide(tray, original)
    check_tray(tray)
    if appbar(tray, ABM_GETSTATE)[0] != original:
        raise RuntimeError(f"Restore not confirmed. Retained {journal}.")
    journal.unlink()


def exact_build():
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") as key:
        build = winreg.QueryValueEx(key, "CurrentBuildNumber")[0]
        revision = winreg.QueryValueEx(key, "UBR")[0]
    return f"{build}.{revision}"


def move_cursor(x, y, window):
    if not set_cursor_pos(x, y):
        raise c.WinError(c.get_last_error())
    point = w.POINT()
    if not get_cursor_pos(c.byref(point)) or (point.x, point.y) != (x, y):
        raise RuntimeError(f"Cursor did not reach the expected test point ({x}, {y}).")
    if not post_message(window, SAMPLE_POINTER, 0, 0):
        raise c.WinError(c.get_last_error())


def await_height(window, monitor, predicate, timeout=2.5):
    deadline = time.perf_counter() + timeout
    while time.perf_counter() < deadline:
        height = visible_height(window, monitor)
        if predicate(height):
            return height
        time.sleep(0.003)
    raise RuntimeError("Taskbar did not reach the expected geometry.")


def trial(tray, monitor, full_height, window):
    x = (monitor.left + monitor.right) // 2
    y = monitor.bottom - 1
    move_cursor(x, y - full_height - 40, window)
    hidden = await_height(tray, monitor, lambda height: height <= 5)
    time.sleep(0.12)
    start = time.perf_counter()
    move_cursor(x, y, window)
    await_height(tray, monitor, lambda height: height > hidden)
    first = (time.perf_counter() - start) * 1000
    await_height(tray, monitor, lambda height: height >= full_height - 2)
    full = (time.perf_counter() - start) * 1000
    return round(first, 2), round(full, 2)


def physical_trial(tray, monitor, full_height, observer, timeout):
    hidden = await_height(tray, monitor, lambda height: height <= 5, timeout)
    start = observer.next_contact(time.perf_counter(), timeout)
    await_height(tray, monitor, lambda height: height > hidden)
    first = (time.perf_counter() - start) * 1000
    await_height(tray, monitor, lambda height: height >= full_height - 2)
    full = (time.perf_counter() - start) * 1000
    return round(first, 2), round(full, 2)


def set_window_title(window, title):
    label = c.create_unicode_buffer(title)
    result = c.c_size_t()
    send_message_timeout(window, 0x000C, 0, c.addressof(label), 2, 1000, c.byref(result))


def prototype_window(process):
    deadline = time.perf_counter() + 3
    while time.perf_counter() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"Prototype exited early: {process.returncode}")
        hwnd = find_window(PROTOTYPE_CLASS, None)
        if hwnd:
            pid = w.DWORD()
            get_window_pid(hwnd, c.byref(pid))
            if pid.value == process.pid:
                return hwnd
        time.sleep(0.02)
    raise RuntimeError("Prototype window unavailable or already open.")


def set_prototype_mode(window, active):
    button = find_child(window, None, "BUTTON", None)
    if not button:
        raise RuntimeError("Prototype toggle button unavailable.")
    def button_title():
        title = c.create_unicode_buffer(120)
        copied = c.c_size_t()
        if not send_message_timeout(button, 0x000D, len(title), c.addressof(title), 2, 1000, c.byref(copied)):
            raise RuntimeError("Could not read the prototype toggle.")
        return title.value

    title = button_title()
    if (title == RESTORE_BUTTON) == active:
        return
    # This command goes only to the window created by our own prototype process.
    if not post_message(window, 0x0111, 100, button):
        raise c.WinError(c.get_last_error())
    deadline = time.perf_counter() + 2
    while time.perf_counter() < deadline:
        title = button_title()
        if (title == RESTORE_BUTTON) == active:
            return
        time.sleep(0.02)
    raise RuntimeError(f"Prototype did not switch modes. Button text: {title!r}")


def run(args):
    if not set_dpi_awareness(c.c_void_p(-4)):
        raise c.WinError(c.get_last_error())
    build = exact_build()
    tray = find_window("Shell_TrayWnd", None)
    if not tray or build != args.build or build.split(".")[0] not in ("26200", "26300"):
        raise RuntimeError(f"Expected interactive Windows build {args.build}; found {build}.")
    original, _ = appbar(tray, ABM_GETSTATE)
    succeeded, bar = appbar(tray, ABM_GETTASKBARPOS)
    if not succeeded or bar.edge != 3:
        raise RuntimeError("This diagnostic measures a primary bottom taskbar.")
    info = MonitorInfo(cb_size=c.sizeof(MonitorInfo))
    if not get_monitor_info(monitor_from_window(tray, 2), c.byref(info)):
        raise c.WinError(c.get_last_error())
    monitor = info.monitor
    full_height = bar.rect.bottom - bar.rect.top
    if full_height < 16 or (not original & AUTO_HIDE and not args.temporarily_enable_auto_hide):
        raise RuntimeError("A normal bottom taskbar with auto-hide enabled is required.")
    if foreground_is_fullscreen(monitor):
        raise RuntimeError("Leave the fullscreen application before starting the diagnostic.")
    original_cursor = w.POINT()
    if not get_cursor_pos(c.byref(original_cursor)):
        raise c.WinError(c.get_last_error())

    args.csv.parent.mkdir(parents=True, exist_ok=True)
    process = None
    window = None
    journal = args.csv.with_suffix(".restore.json")
    changed = False
    rows = []
    with args.csv.open("x", encoding="utf-8", newline="") as output:
        writer = csv.writer(output)
        writer.writerow(("utc", "build", "mode", "trial", "first_geometry_ms", "full_geometry_ms", "input"))
        output.flush()
        try:
            if not original & AUTO_HIDE:
                save_baseline(journal, build, tray, original)
                changed = True
                change_autohide(tray, original | AUTO_HIDE)
            command = [str(args.prototype.resolve()), "--lab-build", build]
            if not args.physical:
                command.append("--diagnostic-input")
            process = subprocess.Popen(command)
            window = prototype_window(process)
            time.sleep(0.25)

            def record(mode, sample, times, source):
                writer.writerow((datetime.now(timezone.utc).isoformat(), build, mode, sample, *times, source))
                output.flush()
                rows.append((mode, *times))

            if args.physical:
                phases = (
                    ("baseline", "Windows mặc định", False, args.trials),
                    ("prototype", "Hiện nhanh", True, args.trials),
                    ("restored", "Đã tắt Hiện nhanh", False, args.restore_trials),
                )
                with MouseEdges(monitor) as observer:
                    for mode, label, enabled, count in phases:
                        set_prototype_mode(window, enabled)
                        print(f"phase={mode} count={count}", flush=True)
                        set_window_title(window, f"Đo Taskbar · {label} · 0/{count}")
                        winsound.MessageBeep()
                        for sample in range(1, count + 1):
                            if foreground_is_fullscreen(monitor):
                                raise RuntimeError("A fullscreen app is covering the test screen.")
                            times = physical_trial(tray, monitor, full_height, observer, args.idle_timeout)
                            record(mode, sample, times, "physical mouse")
                            set_window_title(window, f"Đo Taskbar · {label} · {sample}/{count}")
                            print(f"{mode} {sample}/{count}: {times[0]:.2f}, {times[1]:.2f} ms", flush=True)
            else:
                set_prototype_mode(window, True)
                for sample in range(1, args.trials + 1):
                    if foreground_is_fullscreen(monitor):
                        raise RuntimeError("A fullscreen app is covering the test screen.")
                    times = trial(tray, monitor, full_height, window)
                    record("prototype", sample, times, "SetPhysicalCursorPos + diagnostic sample")
                set_prototype_mode(window, False)
        finally:
            # Restore the shell state even when the benchmark or child fails.
            try:
                if changed:
                    restore_baseline(journal, tray, original)
            finally:
                if process is not None:
                    if window:
                        post_message(window, 0x0010, 0, 0)
                    try:
                        process.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        process.terminate()
                        process.wait(timeout=3)
                if not args.physical:
                    set_cursor_pos(original_cursor.x, original_cursor.y)
                final = appbar(tray, ABM_GETSTATE)[0]
                restored = find_window("Shell_TrayWnd", None) == tray and final == original
                print(f"auto_hide_flags_original={original} final={final} restored={restored}", flush=True)

    for mode in ("baseline", "prototype", "restored"):
        samples = [(first, full) for phase, first, full in rows if phase == mode]
        if not samples:
            continue
        firsts, fulls = zip(*samples)
        for label, values in (("first geometry", firsts), ("full geometry", fulls)):
            p95 = sorted(values)[(95 * len(values) + 99) // 100 - 1]
            print(f"{build} {mode} {label}: n={len(values)} median={statistics.median(values):.2f} ms "
                  f"p95={p95:.2f} ms")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prototype", type=Path, required=True)
    parser.add_argument("--build", required=True)
    parser.add_argument("--csv", type=Path, required=True)
    parser.add_argument("--trials", type=int, default=30)
    parser.add_argument("--temporarily-enable-auto-hide", action="store_true")
    parser.add_argument("--physical", action="store_true", help="Observe real mouse movement in three phases.")
    parser.add_argument("--restore-trials", type=int, default=5)
    parser.add_argument("--idle-timeout", type=float, default=90)
    args = parser.parse_args()
    if args.trials < 1 or args.restore_trials < 1 or args.idle_timeout <= 0:
        parser.error("Trial counts and timeout must be positive.")
    run(args)


if __name__ == "__main__":
    main()
