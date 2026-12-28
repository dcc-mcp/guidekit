from __future__ import annotations

import importlib.util
import json
import pathlib
import subprocess
import sys
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]
HOST_PATH = ROOT / "examples" / "linux-overlay" / "canvas_host.py"
SAMPLES = ROOT / "examples" / "canvas" / "output.ndjson"


def load_host():
    spec = importlib.util.spec_from_file_location("guidekit_linux_canvas_host", HOST_PATH)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


host = load_host()


class CanvasHostTests(unittest.TestCase):
    def test_sample_frames_validate_and_retain_each_screen(self):
        store = host.RetainedFrames()
        frames = [json.loads(line) for line in SAMPLES.read_text(encoding="utf-8").splitlines()]
        self.assertEqual(len(frames), 24)
        for frame in frames:
            store.accept(frame)
        self.assertEqual(set(store.frames), {"0", "1"})
        self.assertEqual(store.current, "0")
        self.assertEqual(store.frames["1"]["items"], [])
        self.assertEqual(len(store.frames["0"]["items"]), 4)

    def test_validation_requires_passthrough_and_complete_items(self):
        frame = {
            "protocol": host.PROTOCOL,
            "status": "ok",
            "screen": "0",
            "width": 640,
            "height": 480,
            "input_passthrough": True,
            "active": False,
            "selected": [],
            "items": [],
        }
        host.validate_frame(frame)
        frame["input_passthrough"] = False
        with self.assertRaises(host.FrameError):
            host.validate_frame(frame)

    def test_masked_stroke_bounds_include_stroke_width(self):
        item = {
            "kind": "stroke",
            "width": 10,
            "points": [{"x": 20, "y": 40}, {"x": 80, "y": 60}],
        }
        self.assertEqual(host._item_bounds(item), (15.0, 35.0, 85.0, 65.0))

    def test_dry_run_cli_replays_all_sample_lines(self):
        result = subprocess.run(
            [sys.executable, str(HOST_PATH), "--dry-run"],
            input=SAMPLES.read_text(encoding="utf-8"),
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        output = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual(len(output), 24)
        self.assertEqual(output[-1]["screen"], "0")
        self.assertFalse(result.stderr)


if __name__ == "__main__":
    unittest.main()
