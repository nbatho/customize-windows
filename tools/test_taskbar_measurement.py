"""Test the TB-13 measurement guardrails without touching Explorer."""

from contextlib import redirect_stderr, redirect_stdout
import importlib.util
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


def load_tool(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(name + ".py"))
    tool = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tool)
    return tool


measure = load_tool("measure-taskbar-reveal")
compare = load_tool("compare-taskbar-latency")
resources = load_tool("measure-taskbar-resources")


class MeasurementTests(unittest.TestCase):
    def setUp(self):
        tree = tempfile.TemporaryDirectory()
        self.addCleanup(tree.cleanup)
        self.path = Path(tree.name) / "snapshot.json"
        self.tray = self.enterContext(patch.object(measure, "find_window", return_value=7))
        self.state = self.enterContext(patch.object(measure, "appbar", return_value=(0, None)))
        self.write = self.enterContext(patch.object(measure, "change_autohide"))

    def test_bad_snapshot_blocks_first_write(self):
        with patch.object(Path, "read_text", return_value="{}"), self.assertRaises(RuntimeError):
            measure.save_baseline(self.path, "26300.9974", 7, 0)
        self.write.assert_not_called()

    def test_restore_keeps_snapshot_on_conflict_or_shell_restart(self):
        measure.save_baseline(self.path, "26300.9974", 7, 0)
        self.state.return_value = (3, None)
        with self.assertRaises(RuntimeError):
            measure.restore_baseline(self.path, 7, 0)
        self.tray.return_value = 8
        with self.assertRaises(RuntimeError):
            measure.restore_baseline(self.path, 7, 0)
        self.write.assert_not_called()
        self.assertTrue(self.path.exists())

    def test_only_verified_restore_removes_snapshot(self):
        measure.save_baseline(self.path, "26300.9974", 7, 0)
        self.state.return_value = (measure.AUTO_HIDE, None)
        with self.assertRaises(RuntimeError):
            measure.restore_baseline(self.path, 7, 0)
        self.assertTrue(self.path.exists())
        self.write.assert_called_once_with(7, 0)
        self.state.return_value = (0, None)
        measure.restore_baseline(self.path, 7, 0)
        self.assertFalse(self.path.exists())

    def test_latency_requires_thirty_distinct_paired_samples(self):
        header = "trial,first_frame_ms,interactive_ms\n"
        rows = "".join(f"{i},{i},{i+10}\n" for i in range(1, 30))
        for extra in ("", "1,30,40", " 1 ,30,40", " ,30,40", "30,40,30",
                      "30,nan,40", "30,30,40,unexpected", "30,30"):
            self.path.write_text(header + rows + extra, encoding="utf-8")
            with self.assertRaises(ValueError):
                compare.read_trials(self.path)
        self.path.write_text(header + rows + "30,30,40", encoding="utf-8")
        first, ready = compare.read_trials(self.path)
        self.assertEqual(compare.summarize(first)[1], 29)
        self.assertEqual(compare.summarize(ready)[1], 39)

    def test_latency_rejects_reused_input_and_requires_both_p95_metrics(self):
        def recording(name, first, ready):
            path = self.path.with_name(name)
            rows = [f"{i},{first},{ready}\n" for i in range(1, 30)]
            # A single outlier must not turn p95 into the maximum.
            rows.append("30,800,900\n")
            path.write_text("trial,first_frame_ms,interactive_ms\n" + "".join(rows),
                            encoding="utf-8")
            return str(path)

        kde = recording("plasma.csv", 10, 40)
        default = recording("default.csv", 60, 90)
        args = ["--refresh-hz", "100", "--plasma", kde, "--windows-default", default,
                "--windows-fast"]
        for reused in (kde, default):
            with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as error:
                compare.main([*args, reused])
            self.assertEqual(error.exception.code, 2)
        for first, ready, expected in [(20, 50, 0), (20.01, 50, 1), (20, 50.01, 1)]:
            with self.subTest(first=first, ready=ready), redirect_stdout(io.StringIO()):
                fast = recording("fast.csv", first, ready)
                self.assertEqual(compare.main([*args, fast]), expected)

    def test_resource_summary_uses_cpu_deltas_per_run_and_all_memory_samples(self):
        header = ",".join(resources.FIELDS) + "\n"
        runs = []
        for run in (1, 2, 3):
            base = run * 100_000_000
            runs.append(f"t,tray,22,{run},0,1048576,2097152,{base}\n"
                        f"t,tray,22,{run},300,3145728,4194304,{base + run * 3000000}\n")
        data = header + "".join(runs)
        self.path.write_text(data, encoding="utf-8")
        identity, samples, metrics = resources.summarize(self.path)
        self.assertEqual((identity, samples), (("tray", 22), 6))
        self.assertEqual(metrics["working_set_mib"], (2, 3))
        self.assertEqual(metrics["commit_mib"], (3, 4))
        median, peak = metrics["cpu_percent_one_logical_processor"]
        self.assertAlmostEqual(median, 0.2)
        self.assertAlmostEqual(peak, 0.3)
        for invalid in (header + "".join(runs[:2]), data.replace(",300,", ",299,", 1),
                        data.replace("tray,22", "tray,23", 1), data.replace(",300,", ",nan,", 1),
                        data.replace("103000000", "0"), data + "t,tray,22,3,301\n"):
            self.path.write_text(invalid, encoding="utf-8")
            with self.assertRaises(ValueError):
                resources.summarize(self.path)
