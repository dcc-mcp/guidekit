---
name: guidekit-host
description: >-
  Integrate GuideKit into desktop applications, DCC plugins, CUA runtimes, and WebView UIs using
  the pure-Rust core crate, `guidekit-client` sync IPC SDK, `guidekit-ffi` C ABI library, Python
  `guidekit` package, `@guidekit/sdk` ESM/Canvas2D library, or native Windows D3D11/Direct2D1/
  DirectComposition `guidekit-overlay` GPU daemon. Use when embedding screen annotations or
  `YieldOverlay` handoff in dcc-buddy, dcc-skydive, dcc-mcp-desktop, dcc-cua, StageCut,
  AuroraView, Blender, Maya, Houdini, or Unreal.
license: MIT
---

# GuideKit Host — Multi-Product SDK & GPU Overlay Integration

GuideKit splits into a pure-Rust headless core (`guidekit`, only `serde` + `serde_json`) and thin
companion SDKs so every product integrates with minimal overhead.

## Choose your integration layer

| Host Runtime | Package | Key Feature |
| --- | --- | --- |
| Rust compositor / offline renderer (`stagecut`) | `guidekit` (root crate) | Pure-Rust `guidekit::raster::render_frame_at`, zero platform deps |
| Rust app / CUA / daemon (`dcc-buddy`, `dcc-cua`) | `crates/guidekit-client` | Zero-Tokio `<2 ns` headless no-op, Named Pipe / Unix Socket, `YieldOverlay` |
| C++ / C# / Unreal / Maya / Houdini native | `crates/guidekit-ffi` | `guidekit.h` C ABI + `guidekit_render_frame_rgba` |
| Embedded DCC Python (Blender/Maya/Nuke) | `python/guidekit` | Zero-dep stdlib client + `with client.yielded():` |
| WebView / AuroraView / Electron / Browser / StageCut Web | `packages/guidekit-js` (`@guidekit/sdk`) | HiDPI `GuideKitWebOverlay`, DOM `resolveDomTargets` + `resolveTextRangeRects`, outward lasso, margin note layout; embedded in `stagecut guidekit web-sdk` |
| Windows live desktop GPU overlay | `crates/guidekit-overlay` | D3D11 + Direct2D1 + DirectComposition + DirectWrite (`NATURAL_SYMMETRIC` HiDPI text), occlusion auto-hide/clip, close chips, multi-monitor boards, VSync |

## Essential host invariants

1. **Zero-cost headless CI**: honor `GUIDEKIT_DISABLE=1` and `DCC_BUDDY_DISABLE=1`.
2. **Product onboarding PID tracking (`bind_pid` / `--bind-pid`)**: bind the overlay to the target app's PID so it follows move/resize at 60 fps, auto-hides on minimize / virtual-desktop cloak / optional focus loss (`hide_when_unfocused`), anchors naturally directly above the target window in Z-order (never rudely floating over unrelated apps), and auto-clears when the process exits.
3. **Clean capture handoff**: call `yield_overlay(ttl_ms=500)` before screenshots and `restore_overlay(lease_id)` after; hosts auto-restore on `ttl_ms` expiry.
4. **Never steal focus or input**: overlay windows stay `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP` unless selectively hit-testing a platter/marquee via `SetWindowRgn`.
5. **60 FPS GPU-first rendering**: use `IncrementalSceneInk` dirty-rect `ID2D1Bitmap::CopyFromMemory` uploads (`<1%` bandwidth) paired with native Direct2D1 vector chrome.

## References

- SDK examples for Rust, C FFI, Python, and JS: [references/sdk-integration.md](references/sdk-integration.md)
- GPU overlay daemon, Named Pipe wire protocol, and `YieldOverlay`: [references/gpu-overlay-protocol.md](references/gpu-overlay-protocol.md)
