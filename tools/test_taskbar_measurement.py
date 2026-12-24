"""Test the TB-13 measurement guardrails without touching Explorer."""

import importlib.util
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
        for extra in ("", "1,30,40", "30,40,30", "30,nan,40"):
            self.path.write_text(header + rows + extra, encoding="utf-8")
            with self.assertRaises(ValueError):
                compare.read_trials(self.path)
        self.path.write_text(header + rows + "30,30,40", encoding="utf-8")
        first, ready = compare.read_trials(self.path)
        self.assertEqual(compare.summarize(first)[1], 29)
        self.assertEqual(compare.summarize(ready)[1], 39)
