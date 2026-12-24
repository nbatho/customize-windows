"""Compare measured KDE Plasma and Windows pointer-to-taskbar latency."""

import argparse
import csv
import math
from pathlib import Path
from statistics import median


def read_trials(path):
    first_frames, interactions, seen = [], [], set()
    with path.open(encoding="utf-8-sig", newline="") as source:
        reader = csv.DictReader(source, strict=True)
        if reader.fieldnames != ["trial", "first_frame_ms", "interactive_ms"]:
            raise ValueError(f"{path}: expected trial,first_frame_ms,interactive_ms.")
        for row in reader:
            if None in row:
                raise ValueError(f"{path}:{reader.line_num}: unexpected extra column.")
            trial_id = (row["trial"] or "").strip()
            if not trial_id or trial_id in seen:
                raise ValueError(f"{path}:{reader.line_num}: missing or duplicate trial.")
            seen.add(trial_id)
            try:
                first, interactive = float(row["first_frame_ms"]), float(row["interactive_ms"])
            except (ValueError, TypeError) as error:
                raise ValueError(f"{path}:{reader.line_num}: invalid time.") from error
            if not (math.isfinite(first) and math.isfinite(interactive) and 0 <= first <= interactive):
                raise ValueError(f"{path}:{reader.line_num}: invalid frame and interaction ordering.")
            first_frames.append(first)
            interactions.append(interactive)
    if len(seen) < 30:
        raise ValueError(f"{path}: at least 30 measured attempts are required.")
    return first_frames, interactions


def summarize(values):
    return median(values), sorted(values)[math.ceil(0.95 * len(values)) - 1]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plasma", type=Path, required=True)
    parser.add_argument("--windows-default", type=Path, required=True)
    parser.add_argument("--windows-fast", type=Path, required=True)
    parser.add_argument("--refresh-hz", type=float, required=True)
    args = parser.parse_args(argv)
    if not math.isfinite(args.refresh_hz) or args.refresh_hz <= 0:
        parser.error("--refresh-hz must be a positive screen refresh rate.")
    tolerance = 1000 / args.refresh_hz
    try:
        paths = (args.plasma, args.windows_default, args.windows_fast)
        for index, path in enumerate(paths):
            if any(path.samefile(other) for other in paths[:index]):
                parser.error("Supply three separate recordings for the three configurations.")
        plasma = read_trials(args.plasma)
        regular = read_trials(args.windows_default)
        fast = read_trials(args.windows_fast)
    except (OSError, ValueError, csv.Error) as error:
        parser.error(str(error))

    passed = True
    print(f"Frame tolerance: {tolerance:.2f} ms at {args.refresh_hz:g} Hz")
    metrics = zip(("First visible frame", "Interaction ready"), plasma, regular, fast)
    for label, base_kde, base_win, candidate in metrics:
        _, kde_p95 = summarize(base_kde)
        _, fast_p95 = summarize(candidate)
        metric_pass = fast_p95 <= kde_p95 + tolerance
        passed = passed and metric_pass
        print(f"{label}: {'PASS' if metric_pass else 'FAIL'}")
        for name, samples in (("KDE Plasma", base_kde), ("Windows default", base_win), ("Windows fast", candidate)):
            p50, p95 = summarize(samples)
            print(f"  {name:<17} n={len(samples):>3}  p50={p50:>8.2f} ms  p95={p95:>8.2f} ms")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
