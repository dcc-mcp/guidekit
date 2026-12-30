# GuideKit Python SDK

Thin Python SDK designed for embedded DCC Python runtimes (Blender, Maya,
Houdini, Nuke, 3ds Max) and desktop agent orchestrators.

Uses [`ipckit`](https://github.com/loonghao/ipckit) (`ipckit.LocalSocketStream`)
when installed (`pip install "guidekit[ipc]"`), with a built-in stdlib Named
Pipe / Unix socket fallback for bare embedded DCC Python interpreters.

```python
from guidekit import GuideKitClient, Surface, marquee_rect, felt_pen, chisel_highlighter

client = GuideKitClient.connect("blender-tour", Surface.dark(1920, 1080, hand_ink=True))
client.show([
    chisel_highlighter("hi", [(100, 120), (420, 120)], width=22, color="yellow", opacity=0.45),
    felt_pen("ring", [(400, 260), (540, 240), (560, 360), (390, 340)], width=7, color="orange"),
    marquee_rect("crop", (640, 200, 480, 300), label="VIEWPORT", dim_outside=0.22),
])
```
