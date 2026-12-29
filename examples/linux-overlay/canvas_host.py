#!/usr/bin/env python3
"""Linux X11/XWayland host for GuideKit canvas frames.

The Rust ``guidekit canvas`` process owns protocol state.  This process owns
the native overlay windows and consumes the complete frames emitted by that
process.  It intentionally uses only Python's standard library plus the
libraries already supplied by the display system.  No toolkit or package is
required.

The renderer uses an ARGB X11 window, an empty XFixes input region and Cairo's
Xlib backend.  That makes the window visible through a real X11 or XWayland
display while keeping it input-transparent.  A native Wayland backend is not
provided by this host.
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import json
import math
import re
import unicodedata
import os
import sys
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
import time
from pathlib import Path
from typing import Any, Iterable


PROTOCOL = "guidekit.canvas.v1"
MAX_DIMENSION = 16_384
MAX_HOLD_SECONDS = 3_600.0
CAIRO_FORMAT_ARGB32 = 0
CAIRO_OPERATOR_SOURCE = 1
CAIRO_OPERATOR_OVER = 2
CAIRO_OPERATOR_DEST_OUT = 6
CAIRO_LINE_CAP_BUTT = 0
CAIRO_LINE_CAP_ROUND = 1
CAIRO_FONT_SLANT_NORMAL = 0
CAIRO_FONT_WEIGHT_NORMAL = 0
TRUE_COLOR = 4
INPUT_SHAPE = 2
PROP_REPLACE = 0
XA_ATOM = 4


class FrameError(ValueError):
    """Raised when an emitted canvas frame cannot be hosted safely."""

@dataclass(frozen=True)
class ScreenPlacement:
    x: int
    y: int


def _x11_geometry(x: Any, y: Any, width: Any, height: Any) -> tuple[int, int, int, int, int, int]:
    x_value = _number(x, "x")
    y_value = _number(y, "y")
    width_value = _number(width, "width")
    height_value = _number(height, "height")
    if x_value != int(x_value) or y_value != int(y_value):
        raise FrameError("X11 window origins must be integer pixels")
    if not MIN_X11_ROOT <= x_value <= MAX_X11_ROOT or not MIN_X11_ROOT <= y_value <= MAX_X11_ROOT:
        raise FrameError("X11 window origins exceed the INT16 wire range")
    if width_value != int(width_value) or height_value != int(height_value):
        raise FrameError("X11 window sizes must be integer pixels")
    if not 1 <= width_value <= MAX_X11_DIMENSION or not 1 <= height_value <= MAX_X11_DIMENSION:
        raise FrameError("X11 window sizes exceed the CARD16 wire range or are zero")
    x_int, y_int, width_int, height_int = int(x_value), int(y_value), int(width_value), int(height_value)
    return x_int, y_int, width_int, height_int, x_int + width_int, y_int + height_int

def _screen_pixel(value: Any, field: str) -> float:
    # Keep the source decimal exact until integrality and wire range are known.
    if isinstance(value, Decimal):
        if not value.is_finite() or value != value.to_integral_value():
            raise FrameError(f"{field} must be an integer pixel")
        if not MIN_X11_ROOT <= value <= MAX_X11_ROOT:
            raise FrameError(f"{field} exceeds the INT16 wire range")
        return float(value)
    return _number(value, field)


def load_screen_map(path: str | None) -> dict[str, ScreenPlacement] | None:
    if path is None:
        return None
    try:
        payload = _normalize_unicode(
            json.loads(Path(path).read_text(encoding="utf-8"), parse_float=Decimal,
                       object_pairs_hook=_reject_duplicate_pairs),
            "screen_map",
        )
    except UnicodeDecodeError as exc:
        raise FrameError("invalid screen map: expected UTF-8") from exc
    except (OSError, ValueError, RecursionError, InvalidOperation) as exc:
        raise FrameError(f"invalid screen map: {exc}") from exc
    if not isinstance(payload, dict):
        raise FrameError("screen map must be an object keyed by screen")
    result: dict[str, ScreenPlacement] = {}
    for screen, value in payload.items():
        if not isinstance(screen, str) or not screen or not isinstance(value, dict):
            raise FrameError("screen map entries need a screen key and x/y object")
        x = _screen_pixel(value.get("x"), "screen_map.x")
        y = _screen_pixel(value.get("y"), "screen_map.y")
        _x11_geometry(x, y, 1, 1)
        result[screen] = ScreenPlacement(int(x), int(y))
    return result

def _number(value: Any, name: str, *, positive: bool = False) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise FrameError(f"{name} must be a number")
    try:
        value = float(value)
    except (OverflowError, ValueError) as exc:
        raise FrameError(f"{name} must be finite") from exc
    if not math.isfinite(value) or (positive and value <= 0):
        raise FrameError(f"{name} must be finite and positive" if positive else f"{name} must be finite")
    return value


def _point(value: Any) -> tuple[float, float]:
    if not isinstance(value, dict):
        raise FrameError("point must be an object")
    return _number(value.get("x"), "point.x"), _number(value.get("y"), "point.y")


KEY_RE = re.compile(r"[A-Za-z0-9._-]{1,128}")
COLOR_RE = re.compile(r"#[0-9A-F]{6}")
PENS = {"pen", "pencil", "brush", "marker"}
CAPS = {"butt", "round"}
MAX_ITEMS = 512
MAX_POINTS = 8192
MAX_MASK_POINTS = 512
MAX_NODES = 65_536
MAX_SCREENS = 16
MAX_SURFACE_PIXELS = 16_777_216
MIN_X11_ROOT = -(1 << 15)
MAX_X11_ROOT = (1 << 15) - 1
MAX_X11_DIMENSION = (1 << 16) - 1
MAX_TEXT_BYTES = 512
MAX_COORDINATE = 65_536.0


def _key(value: Any, name: str) -> str:
    if not isinstance(value, str) or not KEY_RE.fullmatch(value):
        raise FrameError(f"{name} must be a GuideKit key")
    return value


def _point(value: Any, name: str = "point") -> tuple[float, float]:
    if not isinstance(value, dict):
        raise FrameError(f"{name} must be an object")
    x = _number(value.get("x"), f"{name}.x")
    y = _number(value.get("y"), f"{name}.y")
    if abs(x) > MAX_COORDINATE or abs(y) > MAX_COORDINATE:
        raise FrameError(f"{name} is outside the canvas coordinate limit")
    return x, y


def _rgb(value: Any, name: str = "color") -> tuple[float, float, float]:
    if not isinstance(value, str) or not COLOR_RE.fullmatch(value):
        raise FrameError(f"{name} must be uppercase #RRGGBB")
    return tuple(int(value[i : i + 2], 16) / 255.0 for i in (1, 3, 5))  # type: ignore[return-value]


def _validate_text(value: Any, name: str) -> None:
    if not isinstance(value, str) or not value.strip():
        raise FrameError(f"{name} must be nonblank text")
    try:
        text_bytes = value.encode("utf-8")
    except UnicodeEncodeError as exc:
        raise FrameError(f"{name} must be valid UTF-8 text") from exc
    if len(text_bytes) > MAX_TEXT_BYTES:
        raise FrameError(f"{name} must be within {MAX_TEXT_BYTES} UTF-8 bytes")
    if any(unicodedata.category(char) == "Cc" or char in "\u2028\u2029" for char in value):
        raise FrameError(f"{name} contains a control character")


def _validate_mask(mask: Any) -> int:
    if not isinstance(mask, dict) or set(mask) != {"width", "points"}:
        raise FrameError("mask must contain only width and points")
    width = _number(mask["width"], "mask.width", positive=True)
    if width > 65_536.0:
        raise FrameError("mask.width exceeds the mask limit")
    points = mask["points"]
    if not isinstance(points, list) or not 1 <= len(points) <= MAX_MASK_POINTS:
        raise FrameError("mask.points has an invalid length")
    for point in points:
        _point(point, "mask.point")
    return len(points) + 1


def _validate_style(item: dict[str, Any], width_limit: float, prefix: str) -> int:
    if not isinstance(item.get("pen"), str) or item["pen"] not in PENS:
        raise FrameError(f"{prefix}.pen is invalid")
    width = _number(item.get("width"), f"{prefix}.width", positive=True)
    if width > width_limit:
        raise FrameError(f"{prefix}.width exceeds the limit")
    _rgb(item.get("color"), f"{prefix}.color")
    opacity = _number(item.get("opacity"), f"{prefix}.opacity")
    if not 0.0 < opacity <= 1.0:
        raise FrameError(f"{prefix}.opacity must be in (0,1]")
    if not isinstance(item.get("cap"), str) or item["cap"] not in CAPS:
        raise FrameError(f"{prefix}.cap is invalid")
    return 1


def _items(frame: dict[str, Any]) -> list[dict[str, Any]]:
    items = frame.get("items")
    if not isinstance(items, list) or len(items) > MAX_ITEMS:
        raise FrameError("items exceeds the canvas item budget")
    seen: set[str] = set()
    nodes = 0
    for item in items:
        if not isinstance(item, dict):
            raise FrameError("each item must be an object")
        kind = item.get("kind")
        item_id = _key(item.get("id"), "item.id")
        if item_id in seen:
            raise FrameError("duplicate item id")
        seen.add(item_id)
        masks = item.get("masks")
        if not isinstance(masks, list):
            raise FrameError("masks has an invalid length")
        for mask in masks:
            nodes += _validate_mask(mask)
        if kind == "stroke":
            required = {"id", "kind", "pen", "width", "color", "opacity", "cap", "points", "masks"}
            optional_pressure = {"pressures", "pressure_floor"}
            if not required <= set(item) or not (set(item) - required) <= optional_pressure:
                raise FrameError("stroke fields are incomplete or unknown")
            points = item["points"]
            if not isinstance(points, list) or not 1 <= len(points) <= MAX_POINTS:
                raise FrameError("stroke.points has an invalid length")
            _validate_style(item, 256.0, "stroke")
            for point in points:
                _point(point, "stroke.point")
            has_pressures = "pressures" in item
            has_floor = "pressure_floor" in item
            if has_pressures != has_floor:
                raise FrameError("pressures and pressure_floor must be supplied together")
            if has_pressures:
                pressures = item["pressures"]
                if not isinstance(pressures, list) or len(pressures) != len(points):
                    raise FrameError("pressures length must equal stroke.points length")
                for pressure in pressures:
                    value = _number(pressure, "stroke.pressure")
                    if not 0.0 <= value <= 1.0:
                        raise FrameError("stroke.pressure must be in [0,1]")
                floor = _number(item["pressure_floor"], "stroke.pressure_floor")
                if not 0.05 <= floor <= 1.0:
                    raise FrameError("stroke.pressure_floor must be in [0.05,1]")
            nodes += len(points)
        elif kind == "label":
            allowed = {"id", "kind", "text", "position", "width", "height", "font_size", "font", "color", "background", "masks"}
            if set(item) != allowed:
                raise FrameError("label fields are incomplete or unknown")
            _validate_text(item["text"], "label.text")
            _point(item["position"], "label.position")
            width = _number(item["width"], "label.width", positive=True)
            height = _number(item["height"], "label.height", positive=True)
            if width > 32_768.0 or height > 32_768.0:
                raise FrameError("label bounds exceed the limit")
            nodes += 1
            font_size = _number(item["font_size"], "label.font_size", positive=True)
            if not 1.0 <= font_size <= 1_024.0:
                raise FrameError("label.font_size is outside the limit")
            if not isinstance(item["font"], str) or item["font"] not in {"system", "handwriting"}:
                raise FrameError("label.font is invalid")
            _rgb(item["color"], "label.color")
            if item["background"] != "none":
                _rgb(item["background"], "label.background")
        elif kind == "pointer":
            allowed = {"id", "kind", "position", "size", "angle", "color", "masks"}
            if set(item) != allowed:
                raise FrameError("pointer fields are incomplete or unknown")
            _point(item["position"], "pointer.position")
            size = _number(item["size"], "pointer.size", positive=True)
            if size > 4_096.0:
                raise FrameError("pointer.size is outside the limit")
            _number(item["angle"], "pointer.angle")
            _rgb(item["color"], "pointer.color")
            nodes += 1
        else:
            raise FrameError("unsupported canvas item kind")
        if nodes > MAX_NODES:
            raise FrameError("canvas node budget exceeded")
    return items

def _extent(value: Any, name: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float, Decimal)):
        raise FrameError(f"{name} must be a number")
    if isinstance(value, Decimal):
        if not value.is_finite():
            raise FrameError(f"{name} must be finite")
        if value != value.to_integral_value():
            raise FrameError("canvas extent must use integer pixels")
        if value < 1 or value > MAX_DIMENSION:
            raise FrameError("canvas extent is outside the host limit")
        return float(value)
    result = _number(value, name, positive=True)
    if result != int(result):
        raise FrameError("canvas extent must use integer pixels")
    if result < 1.0 or result > MAX_DIMENSION:
        raise FrameError("canvas extent is outside the host limit")
    return result


def validate_frame(frame: Any) -> dict[str, Any]:
    """Validate a successful Rust frame before it reaches a native window."""

    if not isinstance(frame, dict):
        raise FrameError("frame must be an object")
    if frame.get("protocol") != PROTOCOL:
        raise FrameError("unsupported canvas protocol")
    if frame.get("status") != "ok":
        raise FrameError("only successful frames can be rendered")
    seq = frame.get("seq")
    if isinstance(seq, bool) or not isinstance(seq, int) or not 1 <= seq <= (1 << 53) - 1:
        raise FrameError("seq must be an integer in the canvas sequence range")
    if not isinstance(frame.get("op"), str) or not frame["op"].strip():
        raise FrameError("op must be a nonblank string")
    if frame.get("input_passthrough") is not True:
        raise FrameError("canvas frame must be input_passthrough")
    screen = _key(frame.get("screen"), "screen")
    width = _extent(frame.get("width"), "width")
    height = _extent(frame.get("height"), "height")
    if width * height > MAX_SURFACE_PIXELS:
        raise FrameError("canvas surface exceeds the host pixel budget")
    if not isinstance(frame.get("theme"), str) or frame["theme"] not in {"light", "dark"}:
        raise FrameError("theme is invalid")
    if not isinstance(frame.get("active"), bool):
        raise FrameError("active must be boolean")
    items = _items(frame)
    item_ids = {item["id"] for item in items}
    selected = frame.get("selected")
    if not isinstance(selected, list) or len(selected) > len(items) or any(not isinstance(x, str) for x in selected):
        raise FrameError("selected must be an array of item ids")
    if len(set(selected)) != len(selected) or not set(selected) <= item_ids:
        raise FrameError("selected contains an unknown or duplicate item")
    selection = frame.get("selection")
    if selection is not None:
        if not isinstance(selection, dict) or set(selection) != {"x", "y", "width", "height"}:
            raise FrameError("selection must be a bounds object or null")
        _point(selection, "selection")
        _number(selection["width"], "selection.width")
        _number(selection["height"], "selection.height")
        if selection["width"] < 0 or selection["height"] < 0:
            raise FrameError("selection dimensions must be nonnegative")
    clipboard_count = frame.get("clipboard_count")
    if isinstance(clipboard_count, bool) or not isinstance(clipboard_count, int) or not 0 <= clipboard_count <= MAX_ITEMS:
        raise FrameError("clipboard_count is outside the limit")
    tool = frame.get("tool")
    if not isinstance(tool, dict) or set(tool) != {"pen", "width", "color", "opacity", "cap"}:
        raise FrameError("tool is incomplete or has unknown fields")
    _validate_style(tool, 256.0, "tool")
    return frame

def _item_bounds(item: dict[str, Any]) -> tuple[float, float, float, float]:
    kind = item["kind"]
    if kind == "stroke":
        points = [_point(p) for p in item["points"]]
        half = _number(item["width"], "stroke.width", positive=True) / 2.0
        return (
            min(p[0] for p in points) - half,
            min(p[1] for p in points) - half,
            max(p[0] for p in points) + half,
            max(p[1] for p in points) + half,
        )
    if kind == "label":
        x, y = _point(item["position"])
        return x, y, x + _number(item["width"], "label.width"), y + _number(item["height"], "label.height")
    x, y = _point(item["position"])
    size = _number(item["size"], "pointer.size", positive=True)
    angle = math.radians(_number(item["angle"], "pointer.angle"))
    corners = ((-size, -size * 0.5), (0.0, -size * 0.5), (0.0, size * 0.5), (-size, size * 0.5))
    rotated = [(x + px * math.cos(angle) - py * math.sin(angle), y + px * math.sin(angle) + py * math.cos(angle)) for px, py in corners]
    return min(p[0] for p in rotated), min(p[1] for p in rotated), max(p[0] for p in rotated), max(p[1] for p in rotated)


class RetainedFrames:
    """Retain the last full frame for every screen seen by the host."""

    def __init__(self) -> None:
        self.frames: dict[str, dict[str, Any]] = {}
        self.current: str | None = None

    def accept(self, frame: dict[str, Any]) -> dict[str, Any]:
        frame = validate_frame(frame)
        screen = frame["screen"]
        if screen not in self.frames and len(self.frames) >= MAX_SCREENS:
            raise FrameError("screen count exceeds the host limit")
        self.frames[screen] = frame
        self.current = screen
        return frame


class XVisualInfo(ctypes.Structure):
    _fields_ = [
        ("visual", ctypes.c_void_p),
        ("visualid", ctypes.c_ulong),
        ("screen", ctypes.c_int),
        ("depth", ctypes.c_int),
        ("class_", ctypes.c_int),
        ("red_mask", ctypes.c_ulong),
        ("green_mask", ctypes.c_ulong),
        ("blue_mask", ctypes.c_ulong),
        ("colormap_size", ctypes.c_int),
        ("bits_per_rgb", ctypes.c_int),
    ]


class XSetWindowAttributes(ctypes.Structure):
    _fields_ = [
        ("background_pixmap", ctypes.c_ulong),
        ("background_pixel", ctypes.c_ulong),
        ("border_pixmap", ctypes.c_ulong),
        ("border_pixel", ctypes.c_ulong),
        ("bit_gravity", ctypes.c_int),
        ("win_gravity", ctypes.c_int),
        ("backing_store", ctypes.c_int),
        ("backing_planes", ctypes.c_ulong),
        ("backing_pixel", ctypes.c_ulong),
        ("save_under", ctypes.c_int),
        ("event_mask", ctypes.c_long),
        ("do_not_propagate_mask", ctypes.c_long),
        ("override_redirect", ctypes.c_int),
        ("colormap", ctypes.c_ulong),
        ("cursor", ctypes.c_ulong),
    ]


def _library(name: str) -> ctypes.CDLL:
    path = ctypes.util.find_library(name) or name
    try:
        return ctypes.CDLL(path)
    except OSError as exc:
        raise RuntimeError(f"required display library unavailable: {name}") from exc


class X11Canvas:
    """One input-transparent ARGB X11/XWayland overlay window."""

    def __init__(self, width: int, height: int, title: str, x: int = 0, y: int = 0) -> None:
        x, y, width, height, _, _ = _x11_geometry(x, y, width, height)
        self.x11 = _library("X11")
        self.xfixes = _library("Xfixes")
        self.cairo = _library("cairo")
        self._bind()
        display_name = os.environ.get("DISPLAY")
        if not display_name:
            raise RuntimeError("DISPLAY is unset. This host needs X11 or XWayland")
        self.display = self.x11.XOpenDisplay(display_name.encode())
        if not self.display:
            raise RuntimeError(f"cannot open DISPLAY={display_name}")
        self.screen = self.x11.XDefaultScreen(self.display)
        visual_info = XVisualInfo()
        if not self.x11.XMatchVisualInfo(self.display, self.screen, 32, TRUE_COLOR, ctypes.byref(visual_info)):
            self.x11.XCloseDisplay(self.display)
            raise RuntimeError("display has no 32-bit ARGB visual")
        self.visual = visual_info.visual
        self.depth = visual_info.depth
        self.root = self.x11.XRootWindow(self.display, self.screen)
        self.colormap = self.x11.XCreateColormap(self.display, self.root, self.visual, 0)
        attrs = XSetWindowAttributes()
        attrs.background_pixel = 0
        attrs.border_pixel = 0
        attrs.override_redirect = 1
        attrs.colormap = self.colormap
        mask = (1 << 1) | (1 << 3) | (1 << 9) | (1 << 13)
        self.window = self.x11.XCreateWindow(
            self.display,
            self.root,
            int(x),
            int(y),
            int(width),
            int(height),
            0,
            self.depth,
            1,
            self.visual,
            mask,
            ctypes.byref(attrs),
        )
        if not self.window:
            self.x11.XCloseDisplay(self.display)
            raise RuntimeError("XCreateWindow failed")
        self.x = int(x)
        self.y = int(y)
        self.width = int(width)
        self.height = int(height)
        self.surface = self.cairo.cairo_xlib_surface_create(
            self.display, self.window, self.visual, self.width, self.height
        )
        self._set_window_properties(title)
        self._set_input_passthrough()
        self.hide()

    def _bind(self) -> None:
        x = self.x11
        x.XOpenDisplay.argtypes = [ctypes.c_char_p]
        x.XOpenDisplay.restype = ctypes.c_void_p
        x.XCloseDisplay.argtypes = [ctypes.c_void_p]
        x.XDefaultScreen.argtypes = [ctypes.c_void_p]
        x.XDefaultScreen.restype = ctypes.c_int
        x.XRootWindow.argtypes = [ctypes.c_void_p, ctypes.c_int]
        x.XRootWindow.restype = ctypes.c_ulong
        x.XMatchVisualInfo.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.POINTER(XVisualInfo)]
        x.XMatchVisualInfo.restype = ctypes.c_int
        x.XCreateColormap.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p, ctypes.c_int]
        x.XCreateColormap.restype = ctypes.c_ulong
        x.XCreateWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint, ctypes.c_uint, ctypes.c_int, ctypes.c_uint, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(XSetWindowAttributes)]
        x.XCreateWindow.restype = ctypes.c_ulong
        x.XDestroyWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        x.XMapRaised.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        x.XUnmapWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        x.XMoveResizeWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint]
        x.XStoreName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_char_p]
        x.XFlush.argtypes = [ctypes.c_void_p]
        x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        x.XInternAtom.restype = ctypes.c_ulong
        x.XChangeProperty.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_ubyte), ctypes.c_int]
        x.XChangeProperty.restype = ctypes.c_int
        f = self.xfixes
        f.XFixesCreateRegion.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_int]
        f.XFixesCreateRegion.restype = ctypes.c_ulong
        f.XFixesSetWindowShapeRegion.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
        f.XFixesDestroyRegion.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        c = self.cairo
        for fn, args, restype in [
            ("cairo_xlib_surface_create", [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p, ctypes.c_int, ctypes.c_int], ctypes.c_void_p),
            ("cairo_xlib_surface_set_size", [ctypes.c_void_p, ctypes.c_int, ctypes.c_int], None),
            ("cairo_surface_flush", [ctypes.c_void_p], None),
            ("cairo_surface_destroy", [ctypes.c_void_p], None),
            ("cairo_image_surface_create", [ctypes.c_int, ctypes.c_int, ctypes.c_int], ctypes.c_void_p),
            ("cairo_create", [ctypes.c_void_p], ctypes.c_void_p),
            ("cairo_destroy", [ctypes.c_void_p], None),
            ("cairo_save", [ctypes.c_void_p], None),
            ("cairo_restore", [ctypes.c_void_p], None),
            ("cairo_set_operator", [ctypes.c_void_p, ctypes.c_int], None),
            ("cairo_set_source_rgba", [ctypes.c_void_p, ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_double], None),
            ("cairo_set_source_surface", [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_double, ctypes.c_double], None),
            ("cairo_paint", [ctypes.c_void_p], None),
            ("cairo_set_line_width", [ctypes.c_void_p, ctypes.c_double], None),
            ("cairo_set_line_cap", [ctypes.c_void_p, ctypes.c_int], None),
            ("cairo_new_path", [ctypes.c_void_p], None),
            ("cairo_move_to", [ctypes.c_void_p, ctypes.c_double, ctypes.c_double], None),
            ("cairo_line_to", [ctypes.c_void_p, ctypes.c_double, ctypes.c_double], None),
            ("cairo_close_path", [ctypes.c_void_p], None),
            ("cairo_stroke", [ctypes.c_void_p], None),
            ("cairo_fill", [ctypes.c_void_p], None),
            ("cairo_rectangle", [ctypes.c_void_p, ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_double], None),
            ("cairo_translate", [ctypes.c_void_p, ctypes.c_double, ctypes.c_double], None),
            ("cairo_rotate", [ctypes.c_void_p, ctypes.c_double], None),
            ("cairo_select_font_face", [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int, ctypes.c_int], None),
            ("cairo_set_font_size", [ctypes.c_void_p, ctypes.c_double], None),
            ("cairo_show_text", [ctypes.c_void_p, ctypes.c_char_p], None),
        ]:
            function = getattr(c, fn)
            function.argtypes = args
            function.restype = restype

    def _set_window_properties(self, title: str) -> None:
        self.x11.XStoreName(self.display, self.window, title.encode("utf-8", "replace"))
        atom = self.x11.XInternAtom(self.display, b"_NET_WM_WINDOW_TYPE", 0)
        dock = self.x11.XInternAtom(self.display, b"_NET_WM_WINDOW_TYPE_DOCK", 0)
        value = (ctypes.c_ulong * 1)(dock)
        self.x11.XChangeProperty(self.display, self.window, atom, XA_ATOM, 32, PROP_REPLACE, ctypes.cast(value, ctypes.POINTER(ctypes.c_ubyte)), 1)

    def _set_input_passthrough(self) -> None:
        region = self.xfixes.XFixesCreateRegion(self.display, None, 0)
        self.xfixes.XFixesSetWindowShapeRegion(self.display, self.window, INPUT_SHAPE, 0, 0, region)
        self.xfixes.XFixesDestroyRegion(self.display, region)

    def resize(self, width: int, height: int, x: int | None = None, y: int | None = None) -> None:
        x = self.x if x is None else x
        y = self.y if y is None else y
        x, y, width, height, _, _ = _x11_geometry(x, y, width, height)
        if width == self.width and height == self.height and x == self.x and y == self.y:
            return
        self.x, self.y = x, y
        self.width, self.height = width, height
        self.x11.XMoveResizeWindow(self.display, self.window, x, y, width, height)
        self.cairo.cairo_xlib_surface_set_size(self.surface, width, height)

    def show(self) -> None:
        self.x11.XMapRaised(self.display, self.window)
        self.x11.XFlush(self.display)

    def hide(self) -> None:
        self.x11.XUnmapWindow(self.display, self.window)
        self.x11.XFlush(self.display)

    def render(self, frame: dict[str, Any]) -> None:
        self.resize(int(frame["width"]), int(frame["height"]))
        ctx = self.cairo.cairo_create(self.surface)
        self.cairo.cairo_set_operator(ctx, CAIRO_OPERATOR_SOURCE)
        self.cairo.cairo_set_source_rgba(ctx, 0.0, 0.0, 0.0, 0.0)
        self.cairo.cairo_paint(ctx)
        self.cairo.cairo_set_operator(ctx, CAIRO_OPERATOR_OVER)
        for item in frame["items"]:
            self._paint_private_item(ctx, item)
        self.cairo.cairo_destroy(ctx)
        self.cairo.cairo_surface_flush(self.surface)
        self.x11.XFlush(self.display)

    def _paint_private_item(self, destination: ctypes.c_void_p, item: dict[str, Any]) -> None:
        image = self.cairo.cairo_image_surface_create(CAIRO_FORMAT_ARGB32, self.width, self.height)
        source = self.cairo.cairo_create(image)
        self.cairo.cairo_set_operator(source, CAIRO_OPERATOR_SOURCE)
        self.cairo.cairo_set_source_rgba(source, 0.0, 0.0, 0.0, 0.0)
        self.cairo.cairo_paint(source)
        self.cairo.cairo_set_operator(source, CAIRO_OPERATOR_OVER)
        kind = item["kind"]
        if kind == "stroke":
            self._draw_stroke(source, item)
        elif kind == "label":
            self._draw_label(source, item)
        elif kind == "pointer":
            self._draw_pointer(source, item)
        for mask in item.get("masks", []):
            self._draw_mask(source, mask)
        self.cairo.cairo_destroy(source)
        self.cairo.cairo_set_operator(destination, CAIRO_OPERATOR_OVER)
        self.cairo.cairo_set_source_surface(destination, image, 0.0, 0.0)
        self.cairo.cairo_paint(destination)
        self.cairo.cairo_surface_destroy(image)

    def _color(self, ctx: ctypes.c_void_p, value: str, opacity: float = 1.0) -> None:
        r, g, b = _rgb(value)
        self.cairo.cairo_set_source_rgba(ctx, r, g, b, max(0.0, min(1.0, opacity)))

    def _draw_stroke(self, ctx: ctypes.c_void_p, item: dict[str, Any]) -> None:
        points = [_point(p) for p in item["points"]]
        self._color(ctx, item["color"], _number(item["opacity"], "stroke.opacity"))
        width = _number(item["width"], "stroke.width", positive=True)
        self.cairo.cairo_set_line_width(ctx, width)
        self.cairo.cairo_set_line_cap(ctx, CAIRO_LINE_CAP_BUTT if item["cap"] == "butt" else CAIRO_LINE_CAP_ROUND)
        if len(points) == 1:
            self.cairo.cairo_arc = getattr(self.cairo, "cairo_arc")
            self.cairo.cairo_arc.argtypes = [ctypes.c_void_p, ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_double, ctypes.c_double]
            self.cairo.cairo_arc.restype = None
            self.cairo.cairo_arc(ctx, points[0][0], points[0][1], width / 2.0, 0.0, math.tau)
            self.cairo.cairo_fill(ctx)
            return
        self.cairo.cairo_new_path(ctx)
        self.cairo.cairo_move_to(ctx, *points[0])
        for point in points[1:]:
            self.cairo.cairo_line_to(ctx, *point)
        self.cairo.cairo_stroke(ctx)

    def _draw_label(self, ctx: ctypes.c_void_p, item: dict[str, Any]) -> None:
        x, y = _point(item["position"])
        width = _number(item["width"], "label.width")
        height = _number(item["height"], "label.height")
        background = item["background"]
        if background != "none":
            self._color(ctx, background)
            self.cairo.cairo_rectangle(ctx, x, y, width, height)
            self.cairo.cairo_fill(ctx)
        self._color(ctx, item["color"])
        size = _number(item["font_size"], "label.font_size", positive=True)
        family = b"cursive" if item["font"] == "handwriting" else b"sans-serif"
        self.cairo.cairo_select_font_face(ctx, family, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL)
        self.cairo.cairo_set_font_size(ctx, size)
        padding = size * 0.28
        self.cairo.cairo_move_to(ctx, x + padding, y + padding + size)
        self.cairo.cairo_show_text(ctx, item["text"].encode("utf-8"))

    def _draw_pointer(self, ctx: ctypes.c_void_p, item: dict[str, Any]) -> None:
        x, y = _point(item["position"])
        size = _number(item["size"], "pointer.size", positive=True)
        angle = math.radians(_number(item["angle"], "pointer.angle"))
        self.cairo.cairo_save(ctx)
        self.cairo.cairo_translate(ctx, x, y)
        self.cairo.cairo_rotate(ctx, angle)
        self._color(ctx, item["color"])
        self.cairo.cairo_new_path(ctx)
        self.cairo.cairo_move_to(ctx, 0.0, 0.0)
        self.cairo.cairo_line_to(ctx, -size * 0.82, -size * 0.24)
        self.cairo.cairo_line_to(ctx, -size * 0.64, 0.0)
        self.cairo.cairo_line_to(ctx, -size, 0.0)
        self.cairo.cairo_line_to(ctx, -size * 0.82, size * 0.24)
        self.cairo.cairo_close_path(ctx)
        self.cairo.cairo_fill(ctx)
        self.cairo.cairo_restore(ctx)

    def _draw_mask(self, ctx: ctypes.c_void_p, mask: dict[str, Any]) -> None:
        points = [_point(p) for p in mask["points"]]
        self.cairo.cairo_set_operator(ctx, CAIRO_OPERATOR_DEST_OUT)
        self.cairo.cairo_set_source_rgba(ctx, 0.0, 0.0, 0.0, 1.0)
        self.cairo.cairo_set_line_width(ctx, _number(mask["width"], "mask.width", positive=True))
        self.cairo.cairo_set_line_cap(ctx, CAIRO_LINE_CAP_ROUND)
        if len(points) == 1:
            self.cairo.cairo_new_path(ctx)
            self.cairo.cairo_move_to(ctx, *points[0])
            self.cairo.cairo_line_to(ctx, *points[0])
        else:
            self.cairo.cairo_new_path(ctx)
            self.cairo.cairo_move_to(ctx, *points[0])
            for point in points[1:]:
                self.cairo.cairo_line_to(ctx, *point)
        self.cairo.cairo_stroke(ctx)
        self.cairo.cairo_set_operator(ctx, CAIRO_OPERATOR_OVER)

    def close(self) -> None:
        if getattr(self, "surface", None):
            self.cairo.cairo_surface_destroy(self.surface)
        if getattr(self, "window", None):
            self.x11.XDestroyWindow(self.display, self.window)
        if getattr(self, "display", None):
            self.x11.XCloseDisplay(self.display)


class OverlayHost:
    def __init__(self, *, dry_run: bool = False, window_id_file: str | None = None, screen_map: dict[str, ScreenPlacement] | None = None) -> None:
        self.store = RetainedFrames()
        self.dry_run = dry_run
        self.window_id_file = Path(window_id_file) if window_id_file else None
        self.screen_map = screen_map
        self.windows: dict[str, X11Canvas] = {}

    def consume(self, frame: dict[str, Any]) -> None:
        if frame.get("status") == "error":
            return
        if self.screen_map is None:
            frame = self.store.accept(frame)
        else:
            frame = validate_frame(frame)
            screen_key = frame["screen"]
            if screen_key not in self.screen_map:
                raise FrameError(f"screen {screen_key} is missing from explicit screen map")
            frame = self.store.accept(frame)
        if self.dry_run:
            return
        screen = frame["screen"]
        placement = self.screen_map.get(screen, ScreenPlacement(0, 0)) if self.screen_map is not None else ScreenPlacement(0, 0)
        window = self.windows.get(screen)
        if window is None:
            window = X11Canvas(int(frame["width"]), int(frame["height"]), f"GuideKit canvas {screen}", placement.x, placement.y)
            self.windows[screen] = window
            self._write_window_ids()
        else:
            window.resize(int(frame["width"]), int(frame["height"]), placement.x, placement.y)
        # Map the selected target before painting it. Hidden X11 windows can drop the first draw.
        window.show()
        window.render(frame)
        for name, other in self.windows.items():
            if name == screen:
                continue
            other.hide()
        window.show()

    def _write_window_ids(self) -> None:
        if self.window_id_file:
            payload = {name: int(window.window) for name, window in self.windows.items()}
            self.window_id_file.write_text(json.dumps(payload, sort_keys=True) + "\n", encoding="utf-8")

    def close(self) -> None:
        for window in self.windows.values():
            window.close()
        self.windows.clear()


def _reject_duplicate_pairs(pairs: list[tuple[Any, Any]]) -> dict[Any, Any]:
    result: dict[Any, Any] = {}
    for key, value in pairs:
        if key in result:
            raise FrameError(f"duplicate JSON key: {key!r}")
        result[key] = value
    return result

def _normalize_unicode(value: Any, path: str = "frame", *, convert_decimals: bool = False) -> Any:
    # json.loads also accepts non-standard constants and can overflow finite
    # number tokens. Check every value before either retention or echo.
    # Keep path segments on a shared stack to avoid O(n^2) string copying.
    stack = [path]

    def current_path() -> str:
        return "".join(stack)

    def walk(node: Any) -> Any:
        if isinstance(node, Decimal):
            if not node.is_finite():
                raise FrameError(f"{current_path()} contains a non-finite number")
            if convert_decimals:
                try:
                    converted = float(node)
                except (OverflowError, ValueError) as exc:
                    raise FrameError(f"{current_path()} contains a non-finite number") from exc
                if not math.isfinite(converted):
                    raise FrameError(f"{current_path()} contains a non-finite number")
                return converted
            return node
        if isinstance(node, float) and not math.isfinite(node):
            raise FrameError(f"{current_path()} contains a non-finite number")
        if isinstance(node, str):
            output: list[str] = []
            index = 0
            while index < len(node):
                code = ord(node[index])
                if 0xD800 <= code <= 0xDBFF:
                    if index + 1 >= len(node) or not 0xDC00 <= ord(node[index + 1]) <= 0xDFFF:
                        raise FrameError(f"{current_path()} contains an unpaired high surrogate")
                    low = ord(node[index + 1])
                    output.append(chr(0x10000 + ((code - 0xD800) << 10) + low - 0xDC00))
                    index += 2
                    continue
                if 0xDC00 <= code <= 0xDFFF:
                    raise FrameError(f"{current_path()} contains an unpaired low surrogate")
                output.append(node[index])
                index += 1
            return "".join(output)
        if isinstance(node, list):
            result = []
            for index, item in enumerate(node):
                stack.append(f"[{index}]")
                try:
                    result.append(walk(item))
                finally:
                    stack.pop()
            return result
        if isinstance(node, dict):
            normalized: dict[Any, Any] = {}
            for key, item in node.items():
                stack.append(".key")
                try:
                    normalized_key = walk(key)
                finally:
                    stack.pop()
                if normalized_key in normalized:
                    raise FrameError(f"{current_path()} has duplicate keys after Unicode normalization")
                stack.append(f".{normalized_key}")
                try:
                    normalized[normalized_key] = walk(item)
                finally:
                    stack.pop()
            return normalized
        return node

    return walk(value)


def _hold_seconds(raw: str) -> float:
    try:
        value = float(raw)
    except ValueError as exc:
        raise argparse.ArgumentTypeError("hold-seconds must be a number") from exc
    if not math.isfinite(value) or not 0.0 <= value <= MAX_HOLD_SECONDS:
        raise argparse.ArgumentTypeError(
            f"hold-seconds must be finite and between 0 and {MAX_HOLD_SECONDS:g}"
        )
    return value


def _json_lines(stream: Iterable[str | bytes]) -> Iterable[dict[str, Any]]:
    """Decode one raw UTF-8 line at a time before parsing or echoing it."""
    source = getattr(stream, "buffer", stream)
    for line_number, raw_line in enumerate(source, 1):
        if isinstance(raw_line, bytes):
            try:
                line = raw_line.decode("utf-8", "strict")
            except UnicodeDecodeError as exc:
                raise FrameError(f"line {line_number}: invalid UTF-8: {exc}") from exc
        elif isinstance(raw_line, str):
            try:
                raw_line.encode("utf-8", "strict")
            except UnicodeEncodeError as exc:
                raise FrameError(f"line {line_number}: invalid UTF-8 text: {exc}") from exc
            line = raw_line
        else:
            raise FrameError(f"line {line_number}: input stream must yield bytes or text")
        if not line.strip():
            continue
        try:
            parsed = json.loads(line, parse_float=Decimal, object_pairs_hook=_reject_duplicate_pairs)
            if isinstance(parsed, dict) and parsed.get("status") != "error":
                for field in ("width", "height"):
                    if isinstance(parsed.get(field), Decimal):
                        _extent(parsed[field], field)
            value = _normalize_unicode(parsed, f"line {line_number}", convert_decimals=True)
        except (ValueError, RecursionError, InvalidOperation) as exc:
            raise FrameError(f"line {line_number}: invalid JSON: {exc}") from exc
        if not isinstance(value, dict):
            raise FrameError(f"line {line_number}: frame must be an object")
        yield value


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Host GuideKit canvas frames in an input-transparent X11/XWayland window")
    parser.add_argument("--dry-run", action="store_true", help="validate and retain frames without opening a display")
    parser.add_argument("--window-id-file", help="write a JSON map of screen names to X11 window ids")
    parser.add_argument("--screen-map", metavar="PATH", help="UTF-8 JSON file with X11 root pixel origins for all incoming screen keys")
    parser.add_argument(
        "--hold-seconds",
        type=_hold_seconds,
        default=0.0,
        help=f"keep mapped windows alive after EOF for an external display check (0 to {MAX_HOLD_SECONDS:g} seconds)",
    )
    args = parser.parse_args(argv)
    try:
        screen_map = load_screen_map(args.screen_map)
    except FrameError as exc:
        print(f"canvas host: {exc}", file=sys.stderr)
        return 2
    host = OverlayHost(dry_run=args.dry_run, window_id_file=args.window_id_file, screen_map=screen_map)
    try:
        for frame in _json_lines(sys.stdin):
            try:
                host.consume(frame)
            except FrameError as exc:
                print(f"canvas host: {exc}", file=sys.stderr)
                return 2
            encoded = json.dumps(frame, ensure_ascii=False, allow_nan=False, separators=(",", ":")).encode("utf-8") + b"\n"
            # Protocol stdout is UTF-8 even when the host locale uses another encoding.
            if hasattr(sys.stdout, "buffer"):
                sys.stdout.buffer.write(encoded)
                sys.stdout.buffer.flush()
            else:
                sys.stdout.write(encoded.decode("utf-8"))
                sys.stdout.flush()
        if args.hold_seconds > 0:
            time.sleep(args.hold_seconds)
    except FrameError as exc:
        print(f"canvas host: {exc}", file=sys.stderr)
        return 2
    finally:
        host.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
