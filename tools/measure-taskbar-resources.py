"""Sample Windows process resources for PF-01, PF-02 and PF-04."""

import argparse
import csv
import ctypes as ct
from ctypes import wintypes as wt
from datetime import datetime
import math
from pathlib import Path
import statistics
import time


class ProcessMemoryCounters(ct.Structure):
    _fields_ = [
        ("cb", wt.DWORD),
        ("page_fault_count", wt.DWORD),
        ("peak_working_set", ct.c_size_t),
        ("working_set", ct.c_size_t),
        ("peak_paged_pool", ct.c_size_t),
        ("paged_pool", ct.c_size_t),
        ("peak_nonpaged_pool", ct.c_size_t),
        ("nonpaged_pool", ct.c_size_t),
        ("pagefile", ct.c_size_t),
        ("peak_pagefile", ct.c_size_t),
        ("private_commit", ct.c_size_t),
        ("private_working_set", ct.c_size_t),
        ("shared_commit", ct.c_uint64),
    ]


def sample_process(args, writer):
    kernel = ct.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
    kernel.OpenProcess.restype = wt.HANDLE
    kernel.CloseHandle.argtypes = [wt.HANDLE]
    kernel.CloseHandle.restype = wt.BOOL
    kernel.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
    kernel.WaitForSingleObject.restype = wt.DWORD
    kernel.K32GetProcessMemoryInfo.argtypes = [
        wt.HANDLE, ct.POINTER(ProcessMemoryCounters), wt.DWORD
    ]
    kernel.K32GetProcessMemoryInfo.restype = wt.BOOL
    kernel.GetProcessTimes.argtypes = [wt.HANDLE] + [ct.POINTER(wt.FILETIME)] * 4
    kernel.GetProcessTimes.restype = wt.BOOL

    # SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION. No process write access.
    handle = kernel.OpenProcess(0x101000, False, args.pid)
    if not handle:
        raise ct.WinError(ct.get_last_error())

    try:
        writer.writerow(("timestamp", "state", "pid", "run", "elapsed_seconds",
                         "private_working_set_bytes", "private_commit_bytes", "cpu_100ns"))
        for run in range(1, args.runs + 1):
            start = time.monotonic()
            elapsed = 0
            working_sets = []
            commits = []
            cpu_start = None
            while True:
                wait_result = kernel.WaitForSingleObject(handle, 0)
                if wait_result == 0xFFFFFFFF:  # WAIT_FAILED
                    raise ct.WinError(ct.get_last_error())
                if wait_result != 0x102:  # WAIT_TIMEOUT
                    raise RuntimeError(f"Process {args.pid} stopped during run {run}")
                now = time.monotonic()
                memory = ProcessMemoryCounters()
                memory.cb = ct.sizeof(memory)
                if not kernel.K32GetProcessMemoryInfo(handle, ct.byref(memory), memory.cb):
                    raise ct.WinError(ct.get_last_error())
                created, exited, system, user = (wt.FILETIME() for _ in range(4))
                if not kernel.GetProcessTimes(handle, ct.byref(created), ct.byref(exited),
                                              ct.byref(system), ct.byref(user)):
                    raise ct.WinError(ct.get_last_error())
                cpu = sum((part.dwHighDateTime << 32) | part.dwLowDateTime
                          for part in (system, user))
                if cpu_start is None:
                    cpu_start = cpu
                working_sets.append(memory.private_working_set)
                commits.append(memory.private_commit)
                elapsed = now - start
                writer.writerow((datetime.now().astimezone().isoformat(timespec="seconds"),
                                 args.state, args.pid, run, f"{elapsed:.3f}",
                                 memory.private_working_set, memory.private_commit, cpu))
                if elapsed >= args.seconds:
                    break
                next_sample = min(len(working_sets) * args.interval, args.seconds)
                time.sleep(max(0, start + next_sample - time.monotonic()))
            mib = 2 ** 20
            cpu_percent = (cpu - cpu_start) * 1e-5 / elapsed
            print(f"run={run} samples={len(working_sets)} seconds={elapsed:.2f} "
                  f"working_set_mib={statistics.median(working_sets)/mib:.3f}/{max(working_sets)/mib:.3f} "
                  f"commit_mib={statistics.median(commits)/mib:.3f}/{max(commits)/mib:.3f} "
                  f"cpu_percent_one_logical_processor={cpu_percent:.5f}", flush=True)
    finally:
        kernel.CloseHandle(handle)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--state", required=True, help="Label for the condition being measured")
    parser.add_argument("--csv", type=Path, required=True)
    parser.add_argument("--seconds", type=float, default=300)
    parser.add_argument("--interval", type=float, default=5)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.pid <= 0 or args.runs <= 0 or not all(
        math.isfinite(value) and value > 0 for value in (args.seconds, args.interval)
    ):
        parser.error("PID, duration, sample interval and run count must be finite and positive")
    with args.csv.open("x", buffering=1, newline="", encoding="utf-8") as output:
        sample_process(args, csv.writer(output))


if __name__ == "__main__":
    main()
