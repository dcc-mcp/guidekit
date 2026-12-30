"""Python client for GuideKit CLI evaluation and `ipckit`-backed GPU overlay IPC."""

from __future__ import annotations

import contextlib
import json
import os
import shutil
import socket
import subprocess
import sys
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path
from typing import Any, Callable, Iterator, Sequence

try:
    import ipckit as _ipckit  # type: ignore[import-not-found]
except ImportError:  # pragma: no cover - optional in bare embedded DCC Python
    _ipckit = None

AGENT_MARK_PROTOCOL = "guidekit.agent-mark.v1"
TOOL_CALL_PROTOCOL = "guidekit.tool-call.v1"
DEFAULT_WINDOWS_PIPE = r"\\.\pipe\guidekit-v1"
DCC_BUDDY_WINDOWS_PIPE = r"\\.\pipe\dcc-buddy-v1"


def uses_ipckit() -> bool:
    """Return True when the shared `ipckit` LocalSocketStream backend is active."""
    return _ipckit is not None and hasattr(_ipckit, "LocalSocketStream")


class EmitOutcome(str, Enum):
    SENT = "sent"
    DISABLED = "disabled"
    NO_DAEMON = "no_daemon"


def _env_truthy(name: str) -> bool:
    return os.environ.get(name, "").strip().lower() in {"1", "true", "yes", "on"}


def is_globally_disabled() -> bool:
    return _env_truthy("GUIDEKIT_DISABLE") or _env_truthy("DCC_BUDDY_DISABLE")


@dataclass
class WindowFollowOptions:
    """Product-onboarding window tracking policy for `bind_pid` / `bind_window`."""

    follow_move: bool = True
    follow_resize: bool = True
    follow_visibility: bool = True
    follow_z_order: bool = True
    hide_when_unfocused: bool = False
    hide_when_occluded: bool = True
    auto_clear_on_exit: bool = True

    def to_dict(self) -> dict[str, bool]:
        return {
            "follow_move": bool(self.follow_move),
            "follow_resize": bool(self.follow_resize),
            "follow_visibility": bool(self.follow_visibility),
            "follow_z_order": bool(self.follow_z_order),
            "hide_when_unfocused": bool(self.hide_when_unfocused),
            "hide_when_occluded": bool(self.hide_when_occluded),
            "auto_clear_on_exit": bool(self.auto_clear_on_exit),
        }


@dataclass
class Surface:
    id: str
    width: float
    height: float
    x: float = 0.0
    y: float = 0.0
    scale: float = 1.0
    theme: str = "dark"
    device_pixel_ratio: float = 1.0
    ink_style: str = "clean"
    obstacles: list[dict[str, float]] = field(default_factory=list)

    @classmethod
    def dark(cls, width: float, height: float, *, id: str = "main", hand_ink: bool = True) -> "Surface":
        return cls(id=id, width=width, height=height, theme="dark", ink_style="hand" if hand_ink else "clean")

    @classmethod
    def light(cls, width: float, height: float, *, id: str = "main", hand_ink: bool = False) -> "Surface":
        return cls(id=id, width=width, height=height, theme="light", ink_style="hand" if hand_ink else "clean")

    def to_dict(self) -> dict[str, Any]:
        out: dict[str, Any] = {
            "id": self.id,
            "clip": {
                "x": float(self.x),
                "y": float(self.y),
                "width": float(self.width),
                "height": float(self.height),
            },
            "scale": float(self.scale),
            "theme": self.theme,
            "device_pixel_ratio": float(self.device_pixel_ratio),
        }
        if self.ink_style != "clean":
            out["ink_style"] = self.ink_style
        if self.obstacles:
            out["obstacles"] = self.obstacles
        return out


def resolve_guidekit_bin() -> str | None:
    env_bin = os.environ.get("GUIDEKIT_BIN")
    if env_bin and Path(env_bin).is_file():
        return env_bin
    found = shutil.which("guidekit")
    if found:
        return found
    repo_root = Path(__file__).resolve().parents[3]
    exe = "guidekit.exe" if sys.platform == "win32" else "guidekit"
    for profile in ("release", "debug"):
        candidate = repo_root / "target" / profile / exe
        if candidate.is_file():
            return str(candidate)
    return None


def default_endpoint(dcc_buddy: bool = False) -> str:
    if dcc_buddy:
        env = os.environ.get("DCC_BUDDY_ENDPOINT")
        if env:
            return env
        if sys.platform == "win32":
            return DCC_BUDDY_WINDOWS_PIPE
        return str(Path.home() / ".dcc-mcp" / "buddy.sock")
    env = os.environ.get("GUIDEKIT_ENDPOINT")
    if env:
        return env
    if sys.platform == "win32":
        return DEFAULT_WINDOWS_PIPE
    return str(Path.home() / ".dcc-mcp" / "guidekit.sock")


class GuideKitClient:
    """Thin Python client speaking `guidekit.agent-mark.v1` and overlay JSONL IPC."""

    def __init__(
        self,
        guide_id: str,
        surface: Surface,
        *,
        endpoint: str | None = None,
        sink: Callable[[dict[str, Any]], None] | None = None,
        guidekit_bin: str | None = None,
        capture: str | None = "exclude",
        best_effort: bool = True,
    ) -> None:
        self.guide_id = guide_id
        self.step_id = "step_1"
        self.surface = surface
        self.endpoint = endpoint or default_endpoint()
        self._sink = sink
        self._bin = guidekit_bin or resolve_guidekit_bin()
        self.capture = capture
        self.best_effort = best_effort
        self.disabled = False
        self.generation = 0
        self.targets: dict[str, dict[str, float]] = {}
        self.current_marks: list[dict[str, Any]] = []
        self._lease_seq = 0
        self._ipckit_stream: Any = None

    def close(self) -> None:
        """Close any cached persistent `ipckit` stream."""
        self._ipckit_stream = None

    def __enter__(self) -> "GuideKitClient":
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    @classmethod
    def connect(cls, guide_id: str, surface: Surface, **kwargs: Any) -> "GuideKitClient":
        return cls(guide_id, surface, endpoint=default_endpoint(False), **kwargs)

    @classmethod
    def dcc_buddy(cls, guide_id: str, surface: Surface, **kwargs: Any) -> "GuideKitClient":
        return cls(guide_id, surface, endpoint=default_endpoint(True), **kwargs)

    def upsert_target(self, target_id: str, x: float, y: float, width: float, height: float) -> None:
        self.targets[target_id] = {
            "x": float(x),
            "y": float(y),
            "width": float(width),
            "height": float(height),
        }

    def build_show_request(
        self,
        marks: Sequence[dict[str, Any]],
        *,
        coordinate_space: str = "surface",
        picture: tuple[float, float] | None = None,
    ) -> dict[str, Any]:
        next_gen = self.generation + 1
        req: dict[str, Any] = {
            "protocol": AGENT_MARK_PROTOCOL,
            "operation": "show",
            "guide_id": self.guide_id,
            "step_id": self.step_id,
            "surface": self.surface.to_dict(),
            "coordinate_space": coordinate_space,
            "targets": self.targets,
            "marks": list(marks),
            "generation": next_gen,
        }
        if self.generation > 0:
            req["current_generation"] = self.generation
        if self.capture is not None:
            req["capture"] = self.capture
        if picture is not None:
            req["picture"] = {"width": float(picture[0]), "height": float(picture[1])}
        return req

    def compile_request(self, request: dict[str, Any]) -> dict[str, Any]:
        if not self._bin:
            raise RuntimeError("guidekit binary not found; set GUIDEKIT_BIN or build guidekit")
        proc = subprocess.run(
            [self._bin, "mark"],
            input=json.dumps(request).encode("utf-8"),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )
        if proc.returncode != 0:
            raise ValueError(proc.stderr.decode("utf-8", errors="replace").strip())
        return json.loads(proc.stdout.decode("utf-8"))

    def show(
        self,
        marks: Sequence[dict[str, Any]],
        *,
        coordinate_space: str = "surface",
        picture: tuple[float, float] | None = None,
        hud: str | None = None,
    ) -> tuple[dict[str, Any], EmitOutcome]:
        req = self.build_show_request(marks, coordinate_space=coordinate_space, picture=picture)
        frame = self.compile_request(req)
        self.generation = int(frame["generation"])
        self.current_marks = list(marks)
        msg: dict[str, Any] = {"op": "frame", "frame": frame}
        if self.capture is not None:
            msg["capture"] = self.capture
        if hud is not None:
            msg["hud"] = hud
        return frame, self.emit(msg)

    def patch(
        self,
        *,
        upsert: Sequence[dict[str, Any]] = (),
        remove: Sequence[str] = (),
        hud: str | None = None,
    ) -> tuple[dict[str, Any], EmitOutcome]:
        remove_set = set(remove)
        merged = [m for m in self.current_marks if m.get("id") not in remove_set]
        by_id = {m["id"]: i for i, m in enumerate(merged) if "id" in m}
        for m in upsert:
            mid = m["id"]
            if mid in by_id:
                merged[by_id[mid]] = m
            else:
                by_id[mid] = len(merged)
                merged.append(m)
        return self.show(merged, hud=hud)

    def clear(self, reason: str = "stop") -> EmitOutcome:
        next_gen = self.generation + 1
        req: dict[str, Any] = {
            "protocol": AGENT_MARK_PROTOCOL,
            "operation": "clear",
            "guide_id": self.guide_id,
            "step_id": self.step_id,
            "surface": self.surface.to_dict(),
            "generation": next_gen,
            "reason": reason,
        }
        if self.generation > 0:
            req["current_generation"] = self.generation
        frame = self.compile_request(req)
        self.generation = int(frame["generation"])
        self.current_marks = []
        return self.emit({"op": "clear", "generation": self.generation, "reason": reason})

    def yield_overlay(self, ttl_ms: int = 500, reason: str | None = None) -> tuple[str, EmitOutcome]:
        self._lease_seq += 1
        lease_id = f"py-yield-{self.guide_id}-{self._lease_seq}"
        msg: dict[str, Any] = {
            "op": "yield_overlay",
            "lease_id": lease_id,
            "ttl_ms": max(50, min(30_000, int(ttl_ms))),
        }
        if reason is not None:
            msg["reason"] = reason
        return lease_id, self.emit(msg)

    def restore_overlay(self, lease_id: str) -> EmitOutcome:
        return self.emit({"op": "restore_overlay", "lease_id": lease_id})

    def bind_pid(
        self,
        pid: int,
        *,
        options: WindowFollowOptions | None = None,
        follow_move: bool = True,
        follow_resize: bool = True,
        follow_visibility: bool = True,
        follow_z_order: bool = True,
        hide_when_unfocused: bool = False,
        hide_when_occluded: bool = True,
        auto_clear_on_exit: bool = True,
    ) -> EmitOutcome:
        """Bind the live overlay to a process ID (follows move, resize, occlusion/minimize auto-hide, Z-order)."""
        pid_int = int(pid)
        if pid_int <= 0:
            raise ValueError("bind_pid requires a positive process id")
        opts = options or WindowFollowOptions(
            follow_move=follow_move,
            follow_resize=follow_resize,
            follow_visibility=follow_visibility,
            follow_z_order=follow_z_order,
            hide_when_unfocused=hide_when_unfocused,
            hide_when_occluded=hide_when_occluded,
            auto_clear_on_exit=auto_clear_on_exit,
        )
        return self.emit({"op": "bind_target", "pid": pid_int, "options": opts.to_dict()})

    def bind_window(
        self,
        hwnd: int,
        *,
        pid: int | None = None,
        options: WindowFollowOptions | None = None,
        follow_move: bool = True,
        follow_resize: bool = True,
        follow_visibility: bool = True,
        follow_z_order: bool = True,
        hide_when_unfocused: bool = False,
        hide_when_occluded: bool = True,
        auto_clear_on_exit: bool = True,
    ) -> EmitOutcome:
        """Bind the live overlay to an exact native window handle (optionally with owning PID)."""
        hwnd_int = int(hwnd)
        if hwnd_int == 0:
            raise ValueError("bind_window requires a non-zero window handle")
        opts = options or WindowFollowOptions(
            follow_move=follow_move,
            follow_resize=follow_resize,
            follow_visibility=follow_visibility,
            follow_z_order=follow_z_order,
            hide_when_unfocused=hide_when_unfocused,
            hide_when_occluded=hide_when_occluded,
            auto_clear_on_exit=auto_clear_on_exit,
        )
        msg: dict[str, Any] = {"op": "bind_target", "hwnd": hwnd_int, "options": opts.to_dict()}
        if pid is not None and int(pid) > 0:
            msg["pid"] = int(pid)
        return self.emit(msg)

    def unbind_target(self) -> EmitOutcome:
        """Detach the overlay from any bound PID/window."""
        return self.emit({"op": "unbind_target"})

    def bind_monitor(self, monitor_index: int, *, surface_id: str | None = None) -> EmitOutcome:
        """Switch/bind the overlay to a physical display monitor with persistent board state."""
        msg: dict[str, Any] = {"op": "bind_monitor", "monitor_index": int(monitor_index)}
        if surface_id is not None:
            msg["surface_id"] = surface_id
        return self.emit(msg)

    def dismiss_mark(self, mark_id: str) -> EmitOutcome:
        """Dismiss a single active mark by id (matching AnnotationCloseSurfaceWindows)."""
        return self.emit({"op": "dismiss_mark", "id": str(mark_id)})

    @contextlib.contextmanager
    def yielded(self, ttl_ms: int = 500, reason: str = "capture") -> Iterator[str]:
        lease_id, _ = self.yield_overlay(ttl_ms=ttl_ms, reason=reason)
        try:
            yield lease_id
        finally:
            self.restore_overlay(lease_id)

    def emit(self, msg: dict[str, Any]) -> EmitOutcome:
        if self.disabled or is_globally_disabled():
            return EmitOutcome.DISABLED
        if self._sink is not None:
            self._sink(msg)
            return EmitOutcome.SENT
        payload = (json.dumps(msg, separators=(",", ":")) + "\n").encode("utf-8")
        try:
            if _ipckit is not None and hasattr(_ipckit, "LocalSocketStream"):
                if self._ipckit_stream is not None:
                    try:
                        self._ipckit_stream.write_all(payload)
                        self._ipckit_stream.flush()
                        return EmitOutcome.SENT
                    except OSError:
                        self._ipckit_stream = None
                stream = _ipckit.LocalSocketStream.connect(self.endpoint)
                stream.write_all(payload)
                stream.flush()
                self._ipckit_stream = stream
            elif sys.platform == "win32":
                with open(self.endpoint, "wb") as pipe:
                    pipe.write(payload)
                    pipe.flush()
            else:
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
                    sock.connect(self.endpoint)
                    sock.sendall(payload)
            return EmitOutcome.SENT
        except OSError:
            self._ipckit_stream = None
            if self.best_effort:
                return EmitOutcome.NO_DAEMON
            raise
