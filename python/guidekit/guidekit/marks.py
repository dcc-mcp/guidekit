"""Typed builders for all 17 GuideKit agent-mark.v1 mark kinds."""

from __future__ import annotations

from typing import Any, Iterable, Mapping, Sequence

PointLike = tuple[float, float] | Mapping[str, float]
BoundsLike = tuple[float, float, float, float] | Mapping[str, float]


def _pt(p: PointLike) -> dict[str, float]:
    if isinstance(p, Mapping):
        return {"x": float(p["x"]), "y": float(p["y"])}
    return {"x": float(p[0]), "y": float(p[1])}


def _pts(points: Iterable[PointLike]) -> list[dict[str, float]]:
    return [_pt(p) for p in points]


def _bounds(b: BoundsLike) -> dict[str, float]:
    if isinstance(b, Mapping):
        return {
            "x": float(b["x"]),
            "y": float(b["y"]),
            "width": float(b["width"]),
            "height": float(b["height"]),
        }
    return {"x": float(b[0]), "y": float(b[1]), "width": float(b[2]), "height": float(b[3])}


def _anchor(
    target_id: str,
    nx: float = 0.5,
    ny: float = 0.5,
    offset_x: float = 0.0,
    offset_y: float = 0.0,
) -> dict[str, Any]:
    out: dict[str, Any] = {"target_id": target_id}
    if nx != 0.5:
        out["nx"] = float(nx)
    if ny != 0.5:
        out["ny"] = float(ny)
    if offset_x != 0.0:
        out["offset_x"] = float(offset_x)
    if offset_y != 0.0:
        out["offset_y"] = float(offset_y)
    return out


def circle(
    id: str,
    target_id: str,
    *,
    padding: float = 0.0,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {"kind": "circle", "id": id, "anchor": _anchor(target_id)}
    if padding:
        m["padding"] = float(padding)
    if style is not None:
        m["style"] = style
    return m


def arrow(
    id: str,
    from_target: str,
    to_target: str,
    *,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "arrow",
        "id": id,
        "from": _anchor(from_target),
        "to": _anchor(to_target),
    }
    if style is not None:
        m["style"] = style
    return m


def underline(
    id: str,
    target_id: str,
    *,
    offset_y: float = 0.0,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {"kind": "underline", "id": id, "anchor": _anchor(target_id)}
    if offset_y:
        m["offset_y"] = float(offset_y)
    if style is not None:
        m["style"] = style
    return m


def note(
    id: str,
    target_id: str,
    body: str,
    *,
    heading: str | None = None,
    placement: str = "right",
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "note",
        "id": id,
        "anchor": _anchor(target_id),
        "body": body,
        "placement": placement,
    }
    if heading is not None:
        m["heading"] = heading
    return m


def freehand(
    id: str,
    target_id: str,
    points: Sequence[PointLike],
    *,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "freehand",
        "id": id,
        "anchor": _anchor(target_id),
        "points": _pts(points),
    }
    if style is not None:
        m["style"] = style
    return m


def polyline(
    id: str,
    points: Sequence[PointLike],
    *,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {"kind": "polyline", "id": id, "points": _pts(points)}
    if style is not None:
        m["style"] = style
    return m


def brush(
    id: str,
    points: Sequence[PointLike],
    *,
    width: float | None = None,
    color: str | None = None,
    opacity: float = 1.0,
    width_model: str = "fixed",
    nib: str = "felt_pen",
    seed: int | None = None,
    speed: float | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "brush",
        "id": id,
        "points": _pts(points),
        "opacity": float(opacity),
        "width_model": width_model,
        "nib": nib,
    }
    if width is not None:
        m["width"] = float(width)
    if color is not None:
        m["color"] = color
    if seed is not None:
        m["seed"] = int(seed)
    if speed is not None:
        m["speed"] = float(speed)
    return m


def felt_pen(
    id: str,
    points: Sequence[PointLike],
    *,
    width: float = 7.0,
    color: str = "accent",
    opacity: float = 1.0,
    seed: int | None = None,
    speed: float | None = None,
) -> dict[str, Any]:
    """Beer-Lambert organic wet-ink felt pen with speed/curvature pressure dynamics."""
    return brush(
        id,
        points,
        width=width,
        color=color,
        opacity=opacity,
        width_model="physical_nib",
        nib="felt_pen",
        seed=seed,
        speed=speed,
    )


def chisel_highlighter(
    id: str,
    points: Sequence[PointLike],
    *,
    width: float = 22.0,
    color: str = "yellow",
    opacity: float = 0.44,
) -> dict[str, Any]:
    """4x4 MSAA rotated chisel highlighter that never double-darkens on overlap."""
    return brush(
        id,
        points,
        width=width,
        color=color,
        opacity=opacity,
        width_model="physical_nib",
        nib="chisel_highlighter",
    )


def text(
    id: str,
    position: PointLike,
    content: str,
    *,
    font: str = "system",
    font_size: float | None = None,
    text_style: str | None = None,
    emphasized: bool = False,
    color: str | None = None,
    max_width: float | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "text",
        "id": id,
        "position": _pt(position),
        "text": content,
        "font": font,
    }
    if font_size is not None:
        m["font_size"] = float(font_size)
    if text_style is not None:
        m["text_style"] = text_style
    if emphasized:
        m["emphasized"] = True
    if color is not None:
        m["color"] = color
    if max_width is not None:
        m["max_width"] = float(max_width)
    return m


def gesture(
    id: str,
    from_target: str,
    to_target: str,
    *,
    duration_ms: int = 600,
    progress: float = 0.5,
) -> dict[str, Any]:
    return {
        "kind": "gesture",
        "id": id,
        "from": _anchor(from_target),
        "to": _anchor(to_target),
        "duration_ms": int(duration_ms),
        "progress": float(progress),
    }


def pointer(
    id: str,
    *,
    target_id: str | None = None,
    position: PointLike | None = None,
    state: str = "hover",
    button: str | None = None,
    label: str | None = None,
    treatment: str = "skydive",
    speed_preset: str = "balanced",
    trail: bool = True,
    smear: bool = True,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "pointer",
        "id": id,
        "state": state,
        "treatment": treatment,
        "speed_preset": speed_preset,
        "trail": trail,
        "smear": smear,
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif position is not None:
        m["position"] = _pt(position)
    else:
        raise ValueError("pointer requires either target_id or position")
    if button is not None:
        m["button"] = button
    if label is not None:
        m["label"] = label
    return m


def ripple(
    id: str,
    *,
    target_id: str | None = None,
    position: PointLike | None = None,
    radius: float | None = None,
    duration_ms: int = 450,
    color: str = "accent",
) -> dict[str, Any]:
    m: dict[str, Any] = {"kind": "ripple", "id": id, "duration_ms": int(duration_ms), "color": color}
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif position is not None:
        m["position"] = _pt(position)
    else:
        raise ValueError("ripple requires either target_id or position")
    if radius is not None:
        m["radius"] = float(radius)
    return m


def spotlight(
    id: str,
    target_id: str,
    *,
    padding: float = 8.0,
    radius: float = 8.0,
    dim: float = 0.3,
) -> dict[str, Any]:
    return {
        "kind": "spotlight",
        "id": id,
        "anchor": _anchor(target_id),
        "padding": float(padding),
        "radius": float(radius),
        "dim": float(dim),
    }


def rect(
    id: str,
    *,
    target_id: str | None = None,
    bounds: BoundsLike | None = None,
    padding: float = 0.0,
    radius: float = 8.0,
    fill: str | None = None,
    stroke: str | None = None,
    stroke_width: float | None = None,
    opacity: float = 1.0,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "rect",
        "id": id,
        "padding": float(padding),
        "radius": float(radius),
        "opacity": float(opacity),
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif bounds is not None:
        m["bounds"] = _bounds(bounds)
    else:
        raise ValueError("rect requires either target_id or bounds")
    if fill is not None:
        m["fill"] = fill
    if stroke is not None:
        m["stroke"] = stroke
    if stroke_width is not None:
        m["stroke_width"] = float(stroke_width)
    if style is not None:
        m["style"] = style
    return m


def line(
    id: str,
    start: PointLike,
    end: PointLike,
    *,
    width: float | None = None,
    color: str = "accent",
    dashed: bool = False,
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "line",
        "id": id,
        "from": _pt(start),
        "to": _pt(end),
        "color": color,
        "dashed": dashed,
    }
    if width is not None:
        m["width"] = float(width)
    if style is not None:
        m["style"] = style
    return m


def arc(
    id: str,
    *,
    target_id: str | None = None,
    position: PointLike | None = None,
    radius: float | None = None,
    start_degrees: float = 0.0,
    end_degrees: float = 360.0,
    width: float | None = None,
    color: str = "accent",
    style: str | None = None,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "arc",
        "id": id,
        "start_degrees": float(start_degrees),
        "end_degrees": float(end_degrees),
        "color": color,
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif position is not None:
        m["position"] = _pt(position)
    else:
        raise ValueError("arc requires either target_id or position")
    if radius is not None:
        m["radius"] = float(radius)
    if width is not None:
        m["width"] = float(width)
    if style is not None:
        m["style"] = style
    return m


def platter(
    id: str,
    body: str,
    *,
    target_id: str | None = None,
    position: PointLike | None = None,
    heading: str | None = None,
    text_style: str = "callout",
    placement: str = "top",
    radius: float = 14.0,
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "platter",
        "id": id,
        "body": body,
        "text_style": text_style,
        "placement": placement,
        "radius": float(radius),
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif position is not None:
        m["position"] = _pt(position)
    else:
        raise ValueError("platter requires either target_id or position")
    if heading is not None:
        m["heading"] = heading
    return m


def marquee_rect(
    id: str,
    bounds: BoundsLike,
    *,
    padding: float = 0.0,
    radius: float = 4.0,
    marching_ants: bool = True,
    handles: bool = True,
    dim_outside: float = 0.0,
    drag_sweep: bool = True,
    size_badge: bool = True,
    label: str | None = None,
    color: str = "accent",
    action: str = "select",
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "marquee",
        "id": id,
        "bounds": _bounds(bounds),
        "padding": float(padding),
        "radius": float(radius),
        "marching_ants": marching_ants,
        "handles": handles,
        "dim_outside": float(dim_outside),
        "drag_sweep": drag_sweep,
        "size_badge": size_badge,
        "color": color,
        "action": action,
    }
    if label is not None:
        m["label"] = label
    return m


def marquee_anchor(
    id: str,
    target_id: str,
    *,
    padding: float = 8.0,
    radius: float = 4.0,
    marching_ants: bool = True,
    handles: bool = True,
    dim_outside: float = 0.22,
    drag_sweep: bool = True,
    size_badge: bool = True,
    label: str | None = None,
    color: str = "accent",
    action: str = "select",
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "marquee",
        "id": id,
        "anchor": _anchor(target_id),
        "padding": float(padding),
        "radius": float(radius),
        "marching_ants": marching_ants,
        "handles": handles,
        "dim_outside": float(dim_outside),
        "drag_sweep": drag_sweep,
        "size_badge": size_badge,
        "color": color,
        "action": action,
    }
    if label is not None:
        m["label"] = label
    return m


def marquee_lasso(
    id: str,
    points: Sequence[PointLike],
    *,
    marching_ants: bool = True,
    handles: bool = False,
    dim_outside: float = 0.0,
    size_badge: bool = True,
    label: str | None = None,
    color: str = "cyan",
    action: str = "select",
) -> dict[str, Any]:
    m: dict[str, Any] = {
        "kind": "marquee",
        "id": id,
        "points": _pts(points),
        "marching_ants": marching_ants,
        "handles": handles,
        "dim_outside": float(dim_outside),
        "drag_sweep": False,
        "size_badge": size_badge,
        "color": color,
        "action": action,
    }
    if label is not None:
        m["label"] = label
    return m


def eraser(id: str, points: Sequence[PointLike], *, width: float = 20.0) -> dict[str, Any]:
    """Subtractive ink eraser wiping prior ink strokes without punching holes in whiteboards."""
    return brush(id, points, width=width, width_model="physical_nib", nib="eraser")


def whiteboard(
    id: str,
    *,
    bounds: BoundsLike | None = None,
    target_id: str | None = None,
    title: str | None = None,
    paper: str = "dot_grid",
    background: str | None = None,
    border: str | None = None,
    radius: float = 16.0,
    pull_out: bool = True,
    dim_outside: float = 0.0,
) -> dict[str, Any]:
    """Pull out a floating sketch whiteboard on which subsequent brushes and notes draw."""
    m: dict[str, Any] = {
        "kind": "whiteboard",
        "id": id,
        "paper": paper,
        "radius": float(radius),
        "pull_out": pull_out,
        "dim_outside": float(dim_outside),
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif bounds is not None:
        m["bounds"] = _bounds(bounds)
    else:
        raise ValueError("whiteboard requires either target_id or bounds")
    if title is not None:
        m["title"] = title
    if background is not None:
        m["background"] = background
    if border is not None:
        m["border"] = border
    return m


def reply(
    id: str,
    lines: Sequence[str],
    *,
    position: PointLike | None = None,
    target_id: str | None = None,
    title: str | None = None,
    width: float | None = None,
    interval_ms: int = 180,
    instant: bool = False,
    tint: str | None = None,
    placement: str = "right",
) -> dict[str, Any]:
    """Skydive-style progressive on-screen agent reply card."""
    m: dict[str, Any] = {
        "kind": "reply",
        "id": id,
        "lines": list(lines),
        "interval_ms": int(interval_ms),
        "instant": instant,
        "placement": placement,
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif position is not None:
        m["position"] = _pt(position)
    else:
        raise ValueError("reply requires either target_id or position")
    if title is not None:
        m["title"] = title
    if width is not None:
        m["width"] = float(width)
    if tint is not None:
        m["tint"] = tint
    return m


def callout(
    id: str,
    step: int,
    *,
    position: PointLike | None = None,
    target_id: str | None = None,
    label: str | None = None,
    placement: str = "top",
    color: str = "accent",
    style: str | None = "hand",
) -> dict[str, Any]:
    """Numbered guided step badge (1..99) with optional pill label and hand-drawn leader."""
    m: dict[str, Any] = {
        "kind": "callout",
        "id": id,
        "step": int(step),
        "placement": placement,
        "color": color,
    }
    if target_id is not None:
        m["anchor"] = _anchor(target_id)
    elif position is not None:
        m["position"] = _pt(position)
    else:
        raise ValueError("callout requires either target_id or position")
    if label is not None:
        m["label"] = label
    if style is not None:
        m["style"] = style
    return m
