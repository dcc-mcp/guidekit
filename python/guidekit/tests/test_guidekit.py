import unittest
from guidekit import (
    EmitOutcome,
    GuideKitClient,
    Surface,
    chisel_highlighter,
    circle,
    felt_pen,
    marquee_lasso,
    marquee_rect,
    platter,
)


class GuideKitPythonSdkTests(unittest.TestCase):
    def test_show_patch_yield_and_clear_roundtrip(self) -> None:
        events: list[dict] = []
        client = GuideKitClient(
            "py-demo",
            Surface.dark(1280, 720, hand_ink=True),
            sink=events.append,
        )
        client.upsert_target("render_btn", 80, 40, 140, 38)
        frame, out = client.show(
            [
                circle("c1", "render_btn", padding=8, style="hand"),
                chisel_highlighter("hi", [(80, 58), (220, 58)], width=22, color="yellow", opacity=0.42),
                felt_pen("pen", [(300, 180), (420, 140), (500, 210)], width=7, color="orange"),
                marquee_rect("sel", (600, 120, 320, 200), label="REGION", dim_outside=0.2),
            ],
            hud="Python SDK Test",
        )
        self.assertEqual(out, EmitOutcome.SENT)
        self.assertEqual(frame["status"], "rendered")
        self.assertEqual(len(frame["items"]), 4)
        self.assertEqual(frame["items"][1]["nib"], "chisel_highlighter")
        self.assertEqual(frame["items"][3]["kind"], "marquee")

        patched, out2 = client.patch(
            upsert=[
                marquee_lasso("lasso", [(100, 300), (240, 320), (210, 450), (90, 410)]),
                platter("tip", "Lasso & Marquee verified", position=(620, 360), heading="Done"),
            ],
            remove=["c1"],
        )
        self.assertEqual(out2, EmitOutcome.SENT)
        self.assertEqual(patched["generation"], 2)
        self.assertEqual(len(patched["items"]), 5)

        with client.yielded(ttl_ms=400, reason="screenshot"):
            pass

        self.assertEqual(client.bind_pid(12345, hide_when_unfocused=True), EmitOutcome.SENT)
        self.assertEqual(client.unbind_target(), EmitOutcome.SENT)
        self.assertEqual(client.clear("stop"), EmitOutcome.SENT)
        ops = [e["op"] for e in events]
        self.assertEqual(
            ops,
            ["frame", "frame", "yield_overlay", "restore_overlay", "bind_target", "unbind_target", "clear"],
        )
        self.assertEqual(events[4]["pid"], 12345)
        self.assertTrue(events[4]["options"]["follow_move"])
        self.assertTrue(events[4]["options"]["follow_visibility"])
        self.assertTrue(events[4]["options"]["hide_when_unfocused"])

    def test_disabled_short_circuits_emit(self) -> None:
        events: list[dict] = []
        client = GuideKitClient("py-demo", Surface.light(640, 360), sink=events.append)
        client.disabled = True
        _, out = client.show([marquee_rect("m1", (20, 20, 100, 80))])
        self.assertEqual(out, EmitOutcome.DISABLED)
        self.assertEqual(events, [])

    def test_ipckit_backend_dispatch_when_available(self) -> None:
        import types
        from unittest import mock
        import guidekit.client as client_mod

        sent: list[tuple[str, bytes]] = []
        connects = 0

        class _FakeStream:
            def __init__(self, endpoint: str) -> None:
                self._endpoint = endpoint
                self.flushed = False

            def write_all(self, data: bytes) -> None:
                sent.append((self._endpoint, data))

            def flush(self) -> None:
                self.flushed = True

        class _FakeLocalSocketStream:
            @staticmethod
            def connect(endpoint: str) -> _FakeStream:
                nonlocal connects
                connects += 1
                return _FakeStream(endpoint)

        fake_ipckit = types.SimpleNamespace(LocalSocketStream=_FakeLocalSocketStream)
        with mock.patch.object(client_mod, "_ipckit", fake_ipckit):
            self.assertTrue(client_mod.uses_ipckit())
            with GuideKitClient(
                "py-ipckit",
                Surface.dark(1280, 720),
                endpoint=r"\\.\pipe\guidekit-v1",
            ) as client:
                self.assertEqual(client.bind_pid(1234), EmitOutcome.SENT)
                self.assertEqual(client.clear("stop"), EmitOutcome.SENT)
            self.assertEqual(connects, 1)
            self.assertEqual(len(sent), 2)
            self.assertEqual(sent[0][0], r"\\.\pipe\guidekit-v1")
            self.assertIn(b'"op":"bind_target"', sent[0][1])
            self.assertIn(b'"op":"clear"', sent[1][1])
            self.assertTrue(sent[1][1].endswith(b"\n"))


if __name__ == "__main__":
    unittest.main()
