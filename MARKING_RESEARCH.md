# Screen marking research

This note records read-only source checks used for the local GuideKit changes. No competitor repository was downloaded, built or executed.

## Freefall

- [Windows client manifest](https://github.com/walidboulanouar/freefall/blob/main/clients/windows/Cargo.toml) identifies a real Windows client with Windows.Graphics.Capture, UI Automation and Win32 dependencies.
- [Windows client README](https://github.com/walidboulanouar/freefall/blob/main/clients/windows/README.md) documents capture, accessibility, background input and drive-mode plans. It does not document a Windows drawing overlay.
- [Shared command parser](https://github.com/walidboulanouar/freefall/blob/main/clients/core/src/lines.rs#L19-L23) explicitly says screen drawing is not implemented on Windows and Linux, and those clients do not send the `draw` capability. It sends point and v1 ink lines for later support.
- [Mac DrawOverlay.swift](https://github.com/walidboulanouar/freefall/blob/main/app/Sources/FreefallClient/UI/DrawOverlay.swift) contains `DrawingStore`, `DrawOverlayController`, multi-display panels, click-through state, target tracking and drawing lifecycle code. It is a macOS Swift/AppKit implementation and is excluded from Windows conclusions.
- [Freefall license](https://github.com/walidboulanouar/freefall/blob/main/LICENSE) is MIT. GuideKit did not copy code or assets.

## OpenSky

- [Windows-aware overlay renderer](https://github.com/saadkamal/opensky/blob/main/app/overlay.js) adds `win` and `windows` classes, maps native pixel offsets through `devicePixelRatio`, and otherwise maps normalized 0–1000 coordinates to the overlay viewport. It renders boxes, SVG lines, labels, number badges and a pointer. It has no freehand ink or handwriting renderer in this file.
- [Overlay host creation](https://github.com/saadkamal/opensky/blob/main/app/main.js#L4326-L4336) creates a non-focusable window at primary display bounds and enables mouse-event ignoring. The [Unseen implementation](https://github.com/saadkamal/opensky/blob/main/app/pointer.js) hides the Windows overlay before capture and restores it after the capture lag window. Windows 10 uses opacity hiding because see-through exclusion is unavailable there.
- [OpenSky license](https://github.com/saadkamal/opensky/blob/main/LICENSE) is MIT. GuideKit used the coordinate and lifecycle observations only.

## DCC-MCP Skydive

- [DCC-Skydive repository](https://github.com/DCC-MCP/dcc-skydive) is MIT licensed and has a separate Windows HUD crate.
- [Windows target source](https://github.com/DCC-MCP/dcc-skydive/blob/main/hud/src/win_target.rs) uses Win32 topmost, no-activate, transparent and layered styles. It also uses `SetWindowDisplayAffinity` with `WDA_EXCLUDEFROMCAPTURE`, shapes native regions, and manages z-order without stealing focus.
- [DCC-Skydive overlay source](https://github.com/DCC-MCP/dcc-skydive/blob/main/hud/assets/overlay.html) draws a full-screen cyan frame, normalized 0–1000 SVG trail, click reticle, drag vector and task notes. This is a pointer and task HUD. The inspected source does not establish freehand pen or handwritten text rendering.
- The [Windows research note](https://github.com/DCC-MCP/dcc-skydive/blob/main/docs/skydive-research.md) says its review is static and leaves runtime behavior unverified. GuideKit treats the overlay source as implementation evidence and keeps native runtime claims bounded.

## gInk

- [gInk DrawStrokes](https://github.com/geovens/gInk/blob/master/src/FormDisplay.cs#L228-L244) calls the Microsoft.Ink renderer for stored strokes and converts between pixel and ink space when moving them.
- The same source uses a layered window and `UpdateLayeredWindow` for alpha compositing. The README documents click-through mode, multiple displays, stylus pressure and a known mismatch problem for mixed-DPI monitors.
- [gInk repository metadata](https://github.com/geovens/gInk) identifies the project as MIT licensed. GuideKit did not copy Microsoft.Ink code or gInk code. The reference matters for native ink quality and DPI-aware host design, not for the agent protocol.

## Local Skydive drawing evidence

The local Windows build examined with REA has SHA-256 `889a934f2d68cb5109c9bd70bc2dc812cd0b8c76342bd1e9e2c909fa94f7366a`. The shipped binary contains the name `DrawingSurfaceWindows` at byte offset 11619120, a drawing size hint in picture pixels at 11632384, and a pen argument range at 11657184. Its imports include layered-window, DPI and composition APIs. These observations identify relevant UI components. They do not establish which render path runs, the timing units of an argument, the pressure model or the frame rate. The runtime inspection was denied. No Swift source was recovered and no privileges were changed.

A hand-drawn screenshot supplied by the user informed the shape and color of the brush example. It has no timing information. Any timing in the [Windows host](examples/windows-overlay/README.md) measures GuideKit alone.

REA recheck of that executable found the name DrawingOverlayWindows at byte offset 11620064 and a Direct2D overlay error string at 11620400. Its PE table includes d2d1.dll ordinals 1 and 2, DWriteCreateFactory, D3D11CreateDevice, DCompositionCreateDevice, UpdateLayeredWindow and CreateDIBSection. These static observations support the inference that there is a native drawing path. They do not exclude dynamically loaded components or establish what each frame uses. GuideKit uses its own GDI+ implementation.

## GuideKit decision

GuideKit now keeps logical surface coordinates in the agent contract, adds `surface.device_pixel_ratio` for a native host, and accepts `normalized_1000` for screen brush, polyline and text positions. The browser demo remains a visual reference host. It does not claim native cross-application behavior, Windows capture exclusion, Microsoft.Ink quality, or verified Freefall Windows drawing support.
