from __future__ import annotations

import copy
import importlib.util
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]
HOST_PATH = ROOT / "examples" / "linux-overlay" / "canvas_host.py"
FIXTURE = ROOT / "tests" / "linux" / "fixtures" / "canvas_frames.ndjson"
SAMPLE_OUTPUT = ROOT / "examples" / "canvas" / "output.ndjson"


def load_host():
    spec = importlib.util.spec_from_file_location("guidekit_linux_canvas_host", HOST_PATH)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


host = load_host()


class CanvasHostTests(unittest.TestCase):

    def test_local_fixture_frames_validate_and_retain_each_screen(self):
        store = host.RetainedFrames()
        frames = [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines()]
        self.assertEqual(len(frames), 4)
        for frame in frames:
            store.accept(frame)
        self.assertEqual(set(store.frames), {"0", "1"})
        self.assertEqual(store.current, "0")
        self.assertEqual(store.frames["1"]["items"], [])
        self.assertEqual(len(store.frames["0"]["items"]), 3)

    def test_screen_roundtrip_renders_before_hiding_and_keeps_content(self):
        frames = [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines()]
        events = []
        instances = {}
        original_canvas = host.X11Canvas

        class FakeCanvas:
            next_id = 1

            def __init__(self, width, height, title, x=0, y=0):
                self.window = FakeCanvas.next_id
                FakeCanvas.next_id += 1
                self.screen = title.rsplit(" ", 1)[-1]
                self.position = (x, y)
                self.size = (width, height)
                instances[self.screen] = self
                events.append(("create", self.screen, x, y))

            def resize(self, width, height, x=None, y=None):
                position = self.position if x is None or y is None else (x, y)
                if (width, height) == self.size and position == self.position:
                    return
                self.position = position
                self.size = (width, height)
                events.append(("resize", self.screen, self.position))

            def render(self, frame):
                events.append(("render", frame["screen"]))

            def show(self):
                events.append(("show", self.screen))

            def hide(self):
                events.append(("hide", self.screen))

            def close(self):
                events.append(("close", self.screen))

        host.X11Canvas = FakeCanvas
        overlay = host.OverlayHost(
            screen_map={"0": host.ScreenPlacement(0, 0), "1": host.ScreenPlacement(1920, 0)}
        )
        try:
            for frame in frames:
                overlay.consume(frame)
        finally:
            overlay.close()
            host.X11Canvas = original_canvas

        self.assertEqual(
            events[:16],
            [
                ("create", "0", 0, 0),
                ("show", "0"),
                ("render", "0"),
                ("show", "0"),
                ("show", "0"),
                ("render", "0"),
                ("show", "0"),
                ("create", "1", 1920, 0),
                ("show", "1"),
                ("render", "1"),
                ("hide", "0"),
                ("show", "1"),
                ("show", "0"),
                ("render", "0"),
                ("hide", "1"),
                ("show", "0"),
            ],
        )
        self.assertEqual(instances["0"].position, (0, 0))
        self.assertEqual(instances["1"].position, (1920, 0))
        self.assertEqual([item["id"] for item in overlay.store.frames["0"]["items"]], ["demo", "a", "b"])

    def test_validation_requires_passthrough_and_complete_items(self):
        frame = {
            "protocol": host.PROTOCOL,
            "status": "ok",
            "seq": 1,
            "op": "open",
            "screen": "0",
            "width": 640,
            "height": 480,
            "input_passthrough": True,
            "theme": "light",
            "active": False,
            "selected": [],
            "selection": None,
            "clipboard_count": 0,
            "tool": {"pen": "pen", "width": 4, "color": "#147EEC", "opacity": 1, "cap": "round"},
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

    def test_dry_run_cli_replays_local_fixture(self):
        result = subprocess.run(
            [sys.executable, str(HOST_PATH), "--dry-run"],
            input=FIXTURE.read_text(encoding="utf-8"),
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        output = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual(len(output), 4)
        self.assertEqual(output[-1]["screen"], "0")
        self.assertFalse(result.stderr)

    def test_malformed_fields_are_rejected_atomically(self):
        frames = [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines()]
        store = host.RetainedFrames()
        good = frames[1]
        store.accept(good)
        before = copy.deepcopy(store.frames["0"])
        bads = []

        bad = copy.deepcopy(good)
        bad["items"][0]["color"] = "#-1+2A3"
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][0]["points"] = []
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][0]["cap"] = "square"
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][0]["pressures"] = [0.5]
        bad["items"][0]["pressure_floor"] = 0.05
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][0]["pressures"] = [0.5, 0.75]
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][1]["text"] = 7
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][2]["size"] = -1
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][2]["angle"] = "bad"
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][0]["masks"] = [{"width": 0, "points": [{"x": 1, "y": 1}]}]
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["theme"] = []
        bads.append(bad)
        bad = copy.deepcopy(good)
        bad["items"][1]["font"] = []
        bads.append(bad)

        for candidate in bads:
            with self.assertRaises(host.FrameError):
                store.accept(candidate)
            self.assertEqual(store.frames["0"], before)

    def test_pressure_arrays_are_accepted_without_pressure_widening(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[1])
        stroke = frame["items"][0]
        stroke["pressures"] = [0.25, 0.75]
        stroke["pressure_floor"] = 0.05
        host.validate_frame(frame)

    def test_explicit_screen_map_rejects_missing_keys_and_no_map_compatibility_remains(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[1])
        explicit = host.OverlayHost(dry_run=True, screen_map={"1": host.ScreenPlacement(0, 0)})
        with self.assertRaises(host.FrameError):
            explicit.consume(frame)
        self.assertEqual(explicit.store.frames, {})

        compatible = host.OverlayHost(dry_run=True)
        compatible.consume(frame)
        self.assertEqual(compatible.store.current, "0")

    def test_json_escaped_surrogates_in_fields_are_rejected_without_echo(self):
        first = (ROOT / "examples" / "canvas" / "output.ndjson").read_bytes().splitlines()[0]
        cases = [
            first.replace(b'"op":"open"', b'"op":"\\ud800"', 1),
            first[:-1] + b',"\\ud900":true}',
            first[:-1] + b',"more":{"items":["\\ud800"]}}',
            b'{"status":"error","message":"\\ud800"}',
        ]
        for raw in cases:
            result = subprocess.run(
                [sys.executable, str(HOST_PATH), "--dry-run"],
                input=raw + b"\n",
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, b"")
            self.assertNotIn(b"Traceback", result.stderr)
            self.assertIn(b"unpaired", result.stderr)

    def test_duplicate_json_keys_are_rejected_before_state_or_stdout(self):
        first = (ROOT / "examples" / "canvas" / "output.ndjson").read_bytes().splitlines()[0]
        cases = [
            first.replace(b'"op":"open"', b'"op":"bad","op":"open"', 1),
            first.replace(b'"op":"open"', b'"op":"open","op":"bad"', 1),
            first.replace(b'"op":"open"', b'"op":"open","\\u006fp":"bad"', 1),
            first[:-1] + b',"more":{"message":"a","message":"b"}}',
            b'{"status":"error","message":"a","message":"b"}',
        ]
        for raw in cases:
            result = subprocess.run(
                [sys.executable, str(HOST_PATH), "--dry-run"],
                input=raw + b"\n",
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, b"")
            self.assertIn(b"duplicate JSON key", result.stderr)
            self.assertNotIn(b"Traceback", result.stderr)

        # Windows cannot reopen a delete-on-close NamedTemporaryFile from a child.
        with tempfile.TemporaryDirectory() as temp:
            mapping = pathlib.Path(temp) / "map.json"
            mapping.write_bytes(b'{"0":{"x":0,"x":1,"y":0}}')
            result = subprocess.run(
                [sys.executable, str(HOST_PATH), "--dry-run", "--screen-map", str(mapping)],
                input=first + b"\n",
                capture_output=True,
                check=False,
            )
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"duplicate JSON key", result.stderr)
        self.assertNotIn(b"Traceback", result.stderr)

        result = subprocess.run(
            [sys.executable, str(HOST_PATH), "--dry-run"],
            input=first + b"\n" + cases[0] + b"\n",
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertEqual(len(result.stdout.splitlines()), 1)

    def test_json_escaped_surrogate_pair_is_normalized_and_echoed_as_utf8(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[1])
        frame["items"][1]["text"] = "🎨"
        raw = json.dumps(frame, ensure_ascii=True, separators=(",", ":")).encode("ascii")
        result = subprocess.run(
            [sys.executable, str(HOST_PATH), "--dry-run"],
            input=raw,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0)
        output = json.loads(result.stdout.decode("utf-8"))
        self.assertEqual(output["items"][1]["text"], "🎨")

    def test_stdin_invalid_bytes_are_rejected_strictly_in_both_text_modes(self):
        first = (ROOT / "examples" / "canvas" / "output.ndjson").read_bytes().splitlines()[0]
        invalid = first.replace(b'"op":"open"', b'"op":"\xffpen"', 1) + b"\r\n"
        for encoding in ("utf-8:strict", "utf-8:surrogateescape"):
            env = os.environ.copy()
            env["PYTHONIOENCODING"] = encoding
            result = subprocess.run(
                [sys.executable, str(HOST_PATH), "--dry-run"],
                input=invalid,
                capture_output=True,
                check=False,
                env=env,
            )
            self.assertEqual(result.returncode, 2, encoding)
            self.assertEqual(result.stdout, b"", encoding)
            self.assertNotIn(b"Traceback", result.stderr, encoding)
            self.assertIn(b"invalid UTF-8", result.stderr, encoding)

    def test_stdin_accepts_non_ascii_crlf_and_no_final_newline(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[1])
        frame["items"][1]["text"] = "中文标注"
        raw = json.dumps(frame, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        for suffix in (b"\r\n", b""):
            result = subprocess.run(
                [sys.executable, str(HOST_PATH), "--dry-run"],
                input=raw + suffix,
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, suffix)
            self.assertNotIn(b"Traceback", result.stderr)
            output = json.loads(result.stdout.decode("utf-8"))
            self.assertEqual(output["items"][1]["text"], "中文标注")

    def test_stdin_keeps_previous_output_then_stops_on_invalid_bytes(self):
        first = (ROOT / "examples" / "canvas" / "output.ndjson").read_bytes().splitlines()[0]
        invalid = first.replace(b'"op":"open"', b'"op":"\xffpen"', 1)
        result = subprocess.run(
            [sys.executable, str(HOST_PATH), "--dry-run"],
            input=first + b"\n" + invalid + b"\n",
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertEqual(len(result.stdout.splitlines()), 1)
        self.assertNotIn(b"Traceback", result.stderr)

    def test_background_parsing_rejects_huge_json_without_traceback(self):
        result = subprocess.run(
            [sys.executable, str(HOST_PATH), "--dry-run"],
            input='{"seq":1,"op":"open","screen":"0","width":640,"height":360,"theme":"light","huge":' + ("9" * 4500) + ".0e999}\n",
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("canvas host: line 1: invalid JSON", result.stderr)
        self.assertNotIn("Traceback", result.stderr)

    def test_x11_wire_geometry_keeps_int16_origins_and_card16_sizes(self):
        self.assertEqual(
            host._x11_geometry(-32768, -32768, 65535, 65535),
            (-32768, -32768, 65535, 65535, 32767, 32767),
        )
        for args in [(-32769, 0, 1, 1), (32768, 0, 1, 1), (0, 0, 0, 1), (0, 0, 65536, 1)]:
            with self.assertRaises(host.FrameError):
                host._x11_geometry(*args)

    def test_screen_map_rejects_non_utf8_huge_and_truncated_root_coordinates(self):
        with self.assertRaises(host.FrameError):
            host.load_screen_map(str(FIXTURE.with_name("missing-screen-map.json")))
        with tempfile.TemporaryDirectory() as tmp:
            bad_encoding = pathlib.Path(tmp) / "screen-map-nonutf8.json"
            bad_encoding.write_bytes(b'{"0":"\x80"}')
            with self.assertRaisesRegex(host.FrameError, "expected UTF-8"):
                host.load_screen_map(str(bad_encoding))
            temp = pathlib.Path(tmp) / "screen-map-huge.json"
            temp.write_text('{"0":{"x":4294967297,"y":0}}', encoding="utf-8")
            with self.assertRaises(host.FrameError):
                host.load_screen_map(str(temp))
        self.assertEqual(host.load_screen_map(None), None)

    def test_host_surface_and_screen_budgets_reject_zero_and_huge_inputs(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[1])
        small = copy.deepcopy(frame)
        small["width"] = 0.5
        with self.assertRaises(host.FrameError):
            host.validate_frame(small)

        fractional = copy.deepcopy(frame)
        fractional["width"] = 640.5
        with self.assertRaises(host.FrameError):
            host.validate_frame(fractional)
        fractional["height"] = 360.25
        with self.assertRaises(host.FrameError):
            host.validate_frame(fractional)

        huge = copy.deepcopy(frame)
        huge["width"] = 4096
        huge["height"] = 4097
        with self.assertRaises(host.FrameError):
            host.validate_frame(huge)

        store = host.RetainedFrames()
        for index in range(host.MAX_SCREENS):
            candidate = copy.deepcopy(frame)
            candidate["screen"] = f"screen.{index}"
            store.accept(candidate)
        extra = copy.deepcopy(frame)
        extra["screen"] = "screen.extra"
        with self.assertRaises(host.FrameError):
            store.accept(extra)

    def test_rust_bounds_pressure_and_unicode_edges_are_safe(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[1])

        huge = copy.deepcopy(frame)
        huge["width"] = 10**450
        with self.assertRaises(host.FrameError):
            host.validate_frame(huge)

        surrogate = copy.deepcopy(frame)
        surrogate["items"][1]["text"] = "\ud800"
        with self.assertRaises(host.FrameError):
            host.validate_frame(surrogate)

        full = copy.deepcopy(frame)
        full["items"] = [copy.deepcopy(frame["items"][0])]
        full["selected"] = []
        full["items"][0]["points"] = [{"x": float(i), "y": 0.0} for i in range(8192)]
        host.validate_frame(full)

        mask = copy.deepcopy(frame)
        mask["items"][0]["masks"] = [{"width": 512, "points": [{"x": 1, "y": 1}]}]
        host.validate_frame(mask)

    def test_seq23_final_switch_and_seq24_followup_are_background_frame_checks(self):
        frames = [json.loads(line) for line in SAMPLE_OUTPUT.read_text(encoding="utf-8").splitlines()]
        self.assertEqual(len(frames), 24)
        self.assertEqual((frames[22]["seq"], frames[22]["op"], frames[22]["screen"]), (23, "switch", "0"))
        self.assertEqual((frames[23]["seq"], frames[23]["op"], frames[23]["screen"]), (24, "deselect", "0"))
        store = host.RetainedFrames()
        for frame in frames[:23]:
            store.accept(frame)
        before = copy.deepcopy(store.frames["0"])
        self.assertEqual(store.current, "0")
        self.assertEqual(len(before["items"]), 4)
        store.accept(frames[23])
        self.assertEqual(store.current, "0")
        self.assertEqual([item["id"] for item in store.frames["0"]["items"]], [item["id"] for item in before["items"]])
        self.assertEqual(store.frames["0"]["items"], before["items"])

    def test_non_finite_numbers_fail_before_yield_even_in_extensions(self):
        first = SAMPLE_OUTPUT.read_bytes().splitlines()[0]
        for token in (b"1e999", b"-1e999", b"NaN", b"Infinity", b"-Infinity"):
            for raw in (first[:-1] + b',"ext":[{"n":' + token + b'}]}',
                        b'{"status":"error","info":' + token + b'}'):
                with self.subTest(token=token):
                    lines = host._json_lines([first, raw, first])
                    self.assertEqual(next(lines), json.loads(first))
                    with self.assertRaisesRegex(host.FrameError, "non-finite"):
                        next(lines)
                    self.assertEqual(list(lines), [])
        self.assertEqual(list(host._json_lines([b'{"ext":1e2}'])), [{"ext": 100}])

    def test_map_keys_and_nested_values_reject_unpaired_surrogates(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "map.json"
            for payload in (br'{"\ud800":{"x":0,"y":0}}',
                            br'{"0":{"x":0,"y":0,"more":["\udcff"]}}'):
                path.write_bytes(payload)
                with self.assertRaisesRegex(host.FrameError, "unpaired"):
                    host.load_screen_map(str(path))
            path.write_bytes(br'{"\ud83c\udfa8":{"x":0,"y":0}}')
            self.assertIn("\U0001f3a8", host.load_screen_map(str(path)))

    def test_map_decimal_origins_are_checked_before_float_rounding(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "map.json"
            for token in ("32767.000000000001", "-32768.000000000001", "1e-400",
                          "-1e-400", "0.9999999999999999999", "1e1000000"):
                for key in ("x", "y"):
                    values = {"x": "0", "y": "0", key: token}
                    path.write_text('{"0":{"x":%s,"y":%s}}' % (values["x"], values["y"]),
                                    encoding="utf-8")
                    with self.assertRaises(host.FrameError):
                        host.load_screen_map(str(path))
            path.write_text('{"0":{"x":-32768.000,"y":3.2767e4}}', encoding="utf-8")
            self.assertEqual(host.load_screen_map(str(path))["0"], host.ScreenPlacement(-32768, 32767))

    def test_switch_only_must_restore_the_scene_before_any_next_command(self):
        # Model the diagnostic failure: a draw issued against a hidden X11
        # surface is lost. No display is opened by this test.
        from unittest.mock import patch
        frames = [json.loads(line) for line in SAMPLE_OUTPUT.read_text(encoding="utf8").splitlines()]

        class HiddenLosesDraws:
            def __init__(self, width, height, title, x, y):
                self.position = (x, y)
                self.hide()

            def resize(self, width, height, x, y):
                self.position = (x, y)

            def show(self):
                self.mapped = True

            def hide(self):
                self.mapped = False
                self.scene = None

            def render(self, frame):
                if self.mapped:
                    self.scene = copy.deepcopy(frame["items"])

            def close(self):
                self.hide()

        for stop in (23, 24):
            with self.subTest(stop=stop), patch.object(host, "X11Canvas", HiddenLosesDraws):
                overlay = host.OverlayHost(screen_map={
                    "0": host.ScreenPlacement(0, 0), "1": host.ScreenPlacement(-1366, -97)
                })
                try:
                    for f in frames[:stop]:
                        overlay.consume(f)
                    self.assertEqual(overlay.windows["0"].scene, frames[15]["items"])
                    self.assertEqual(overlay.windows["1"].position, (-1366, -97))
                    self.assertFalse(overlay.windows["1"].mapped)
                finally:
                    overlay.close()
                self.assertFalse(overlay.windows)

    def test_invalid_map_encoding_is_rejected_before_processing_frames(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            path = pathlib.Path(d) / "invalid.json"
            path.write_bytes(b'{"0":"\xff"}')
            with self.assertRaisesRegex(host.FrameError, "expected UTF-8"):
                host.load_screen_map(str(path))
            run = subprocess.run(
                [sys.executable, "-B", str(HOST_PATH), "--dry-run", "--screen-map", str(path)],
                input=SAMPLE_OUTPUT.read_bytes(), capture_output=True, timeout=10)
            self.assertEqual(run.returncode, 2)
            self.assertEqual(run.stdout, b"")
            self.assertIn(b"expected UTF-8", run.stderr)
            self.assertNotIn(b"Traceback", run.stderr)

    def test_map_file_cli_only_emits_valid_prefix_on_failure(self):
        import tempfile
        lines = SAMPLE_OUTPUT.read_text(encoding="utf8").splitlines()
        with tempfile.TemporaryDirectory() as d:
            path = pathlib.Path(d) / "screen map.json"
            for mapping, accepted in (({}, 0), ({"0": {"x": 0, "y": 0}}, 16),
                                      ({"0": {"x": 0, "y": 0}, "1": {"x": -1366, "y": -97}}, 24)):
                path.write_text(json.dumps(mapping), encoding="utf8")
                run = subprocess.run(
                    [sys.executable, "-B", str(HOST_PATH), "--dry-run", "--screen-map", str(path)],
                    input=("\n".join(lines)+"\n").encode(), capture_output=True, timeout=10)
                self.assertEqual(run.returncode, 0 if accepted == 24 else 2)
                self.assertNotIn(b"Traceback", run.stderr)
                self.assertEqual([json.loads(row) for row in run.stdout.splitlines()],
                                 [json.loads(row) for row in lines[:accepted]])

    def test_whitespace_op_is_rejected(self):
        frame = json.loads(FIXTURE.read_text(encoding="utf-8").splitlines()[0])
        frame["op"] = "   "
        with self.assertRaisesRegex(host.FrameError, "op must be a nonblank string"):
            host.validate_frame(frame)

    def test_dimension_tokens_are_checked_before_float_rounding(self):
        first = FIXTURE.read_bytes().splitlines()[0]
        for token in (b"640.00000000000000000001", b"16384.00000000000000001"):
            raw = first.replace(b'"width":640.0', b'"width":' + token, 1)
            run = subprocess.run(
                [sys.executable, "-B", str(HOST_PATH), "--dry-run"],
                input=raw + b"\n",
                capture_output=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(run.returncode, 2, token)
            self.assertEqual(run.stdout, b"", token)
            self.assertIn(b"invalid JSON", run.stderr, token)
        valid = first.replace(b'"width":640.0', b'"width":640.000', 1)
        run = subprocess.run(
            [sys.executable, "-B", str(HOST_PATH), "--dry-run"],
            input=valid + b"\n",
            capture_output=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads(run.stdout.decode("utf-8"))["width"], 640.0)

    def test_hold_seconds_rejects_non_finite_and_out_of_range_values(self):
        first = FIXTURE.read_bytes().splitlines()[0]
        for value in ("nan", "inf", "-inf", "-1", "3601"):
            run = subprocess.run(
                [sys.executable, "-B", str(HOST_PATH), "--dry-run", "--hold-seconds", value],
                input=first + b"\n",
                capture_output=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(run.returncode, 2, value)
            self.assertEqual(run.stdout, b"", value)
            self.assertIn(b"--hold-seconds", run.stderr, value)

    def test_normalize_unicode_preserves_diagnostic_paths_for_nested_objects(self):
        nested: dict[str, object] = {"bad": "\ud800"}
        for index in range(10):
            nested = {f"level_{index}": nested}
        with self.assertRaisesRegex(host.FrameError, r"frame\.level_9.*\.level_0\.bad contains an unpaired"):
            host._normalize_unicode(nested)


if __name__ == "__main__":
    unittest.main()
