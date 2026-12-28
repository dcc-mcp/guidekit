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
import os
import sys
from pathlib import Path
from typing import Any, Iterable


PROTOCOL = "guidekit.canvas.v1"
MAX_DIMENSION = 16_384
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


def _number(value: Any, name: str, *, positive: bool = False) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise FrameError(f"{name} must be a number")
    value = float(value)
    if not math.isfinite(value) or (positive and value <= 0):
        raise FrameError(f"{name} must be finite and positive" if positive else f"{name} must be finite")
    return value


def _point(value: Any) -> tuple[float, float]:
    if not isinstance(value, dict):
        raise FrameError("point must be an object")
    return _number(value.get("x"), "point.x"), _number(value.get("y"), "point.y")


def _rgb(value: Any) -> tuple[float, float, float]:
    if not isinstance(value, str) or len(value) != 7 or value[0] != "#":
        raise FrameError("color must be #RRGGBB")
    try:
        return tuple(int(value[i : i + 2], 16) / 255.0 for i in (1, 3, 5))  # type: ignore[return-value]
    except ValueError as exc:
        raise FrameError("color must be #RRGGBB") from exc


def _items(frame: dict[str, Any]) -> list[dict[str, Any]]:
    items = frame.get("items")
    if not isinstance(items, list):
        raise FrameError("items must be an array")
    for item in items:
        if not isinstance(item, dict):
            raise FrameError("each item must be an object")
        if not isinstance(item.get("id"), str) or not item["id"]:
            raise FrameError("each item needs an id")
        if item.get("kind") not in {"stroke", "label", "pointer"}:
            raise FrameError("unsupported canvas item kind")
        masks = item.get("masks", [])
        if not isinstance(masks, list):
            raise FrameError("masks must be an array")
        for mask in masks:
            if not isinstance(mask, dict):
                raise FrameError("mask must be an object")
            _number(mask.get("width"), "mask.width", positive=True)
            points = mask.get("points")
            if not isinstance(points, list) or not points:
                raise FrameError("mask.points must be non-empty")
            for point in points:
                _point(point)
    return items


def validate_frame(frame: Any) -> dict[str, Any]:
    """Validate a successful Rust frame before it reaches a native window."""

    if not isinstance(frame, dict):
        raise FrameError("frame must be an object")
    if frame.get("protocol") != PROTOCOL:
        raise FrameError("unsupported canvas protocol")
    if frame.get("status") != "ok":
        raise FrameError("only successful frames can be rendered")
    if frame.get("input_passthrough") is not True:
        raise FrameError("canvas frame must be input_passthrough")
    if not isinstance(frame.get("screen"), str) or not frame["screen"]:
        raise FrameError("screen must be a non-empty string")
    width = _number(frame.get("width"), "width", positive=True)
    height = _number(frame.get("height"), "height", positive=True)
    if width > MAX_DIMENSION or height > MAX_DIMENSION:
        raise FrameError("canvas extent exceeds host limit")
    if not isinstance(frame.get("active"), bool):
        raise FrameError("active must be boolean")
    selected = frame.get("selected")
    if not isinstance(selected, list) or not all(isinstance(x, str) for x in selected):
        raise FrameError("selected must be an array of strings")
    _items(frame)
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

    def __init__(self, width: int, height: int, title: str) -> None:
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
            0,
            0,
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
            ("cairo_xlib_surface_flush", [ctypes.c_void_p], None),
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

    def resize(self, width: int, height: int) -> None:
        width, height = int(width), int(height)
        if width == self.width and height == self.height:
            return
        self.width, self.height = width, height
        self.x11.XMoveResizeWindow(self.display, self.window, 0, 0, width, height)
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
        self.cairo.cairo_xlib_surface_flush(self.surface)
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
    def __init__(self, *, dry_run: bool = False, window_id_file: str | None = None) -> None:
        self.store = RetainedFrames()
        self.dry_run = dry_run
        self.window_id_file = Path(window_id_file) if window_id_file else None
        self.windows: dict[str, X11Canvas] = {}

    def consume(self, frame: dict[str, Any]) -> None:
        if frame.get("status") == "error":
            return
        frame = self.store.accept(frame)
        if self.dry_run:
            return
        screen = frame["screen"]
        window = self.windows.get(screen)
        if window is None:
            window = X11Canvas(int(frame["width"]), int(frame["height"]), f"GuideKit canvas {screen}")
            self.windows[screen] = window
            self._write_window_ids()
        for name, other in self.windows.items():
            if name == screen:
                continue
            other.hide()
        window.render(frame)
        window.show()

    def _write_window_ids(self) -> None:
        if self.window_id_file:
            payload = {name: int(window.window) for name, window in self.windows.items()}
            self.window_id_file.write_text(json.dumps(payload, sort_keys=True) + "\n", encoding="utf-8")

    def close(self) -> None:
        for window in self.windows.values():
            window.close()
        self.windows.clear()


def _json_lines(stream: Iterable[str]) -> Iterable[dict[str, Any]]:
    for line_number, line in enumerate(stream, 1):
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except json.JSONDecodeError as exc:
            raise FrameError(f"line {line_number}: invalid JSON: {exc.msg}") from exc
        if not isinstance(value, dict):
            raise FrameError(f"line {line_number}: frame must be an object")
        yield value


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Host GuideKit canvas frames in an input-transparent X11/XWayland window")
    parser.add_argument("--dry-run", action="store_true", help="validate and retain frames without opening a display")
    parser.add_argument("--window-id-file", help="write a JSON map of screen names to X11 window ids")
    args = parser.parse_args(argv)
    host = OverlayHost(dry_run=args.dry_run, window_id_file=args.window_id_file)
    try:
        for frame in _json_lines(sys.stdin):
            try:
                host.consume(frame)
            except FrameError as exc:
                print(f"canvas host: {exc}", file=sys.stderr)
                return 2
            print(json.dumps(frame, ensure_ascii=False, separators=(",", ":")), flush=True)
    except FrameError as exc:
        print(f"canvas host: {exc}", file=sys.stderr)
        return 2
    finally:
        host.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
