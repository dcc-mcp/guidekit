# Native Windows GPU Overlay Protocol (`guidekit-overlay`)

## Direct3D11 + Direct2D1 + DirectComposition Architecture

`guidekit-overlay` implements the zero-GDI GPU composition bridge:

1. **Window**: `WS_POPUP` with `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP` and `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
2. **SwapChain**: `D3D11CreateDevice(BGRA_SUPPORT)` → `IDXGIFactory2::CreateSwapChainForComposition` (`DXGI_FORMAT_B8G8R8A8_UNORM`, `DXGI_ALPHA_MODE_PREMULTIPLIED`, `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`, 2 buffers).
3. **Composition**: `IDCompositionDevice::CreateTargetForHwnd` + `CreateVisual` + `CreateEffectGroup` (GPU opacity for instant `YieldOverlay` fade/hide).
4. **Partial Dirty-Rect Upload**: `RasterBuffer(Bgra8Premul)` uploads only `prev_dirty.union(cur_dirty)` via `ID2D1Bitmap1::CopyFromMemory(&d2d_rect, ptr, stride)`.
5. **Typography**: DirectWrite (`Segoe UI` / `Segoe Print`) draws crisp `note`, `text`, `platter`, and HUD overlays directly onto the swap chain backbuffer.
6. **Presentation**: `SwapChain::Present(1, 0)` (VSync 60 fps) + `IDCompositionDevice::Commit()`.

## JSONL Wire Protocol (`--pipe \\.\pipe\guidekit-v1` or `--scene-pipe`)

Every newline-delimited JSON object uses `"op"`:
- `{"op":"frame","frame":{...RenderFrame...},"capture":"exclude","hud":"Optional HUD"}`
- `{"op":"clear","generation":2,"reason":"stop"}`
- `{"op":"bind_target","pid":12345,"options":{"follow_move":true,"follow_resize":true,"follow_visibility":true,"follow_z_order":true,"hide_when_unfocused":false,"auto_clear_on_exit":true}}`
- `{"op":"unbind_target"}`
- `{"op":"yield_overlay","lease_id":"yield-1","ttl_ms":500,"reason":"screenshot"}`
- `{"op":"restore_overlay","lease_id":"yield-1"}`
- `{"op":"set_capture","capture":"include"}`
- `{"op":"quit"}`

## Product Onboarding PID Tracking (`--bind-pid` / `bind_target`)

Launch `guidekit-overlay --bind-pid <PID> --pipe \\.\pipe\guidekit-v1` (optionally add `--hide-when-unfocused` or `--topmost`):
- **Dynamic PID window resolution**: automatically binds the target process's active primary window (even across splash-screen transitions or multi-window DCC sub-windows).
- **60 FPS move & resize sync**: tracks client rect every tick (`SetWindowPos` only when moved/resized/Z-drifted), resizing DXGI SwapChain + Direct2D bitmaps + `IncrementalSceneInk` seamlessly.
- **Auto-hide & auto-restore**: detects `IsIconic` (minimize), `!IsWindowVisible`, `DWMWA_CLOAKED` (Windows Virtual Desktop switch), and optional `hide_when_unfocused` (`GetForegroundWindow` PID check) — hiding immediately and snapping back on restore.
- **Natural Z-order anchoring (`follow_z_order: true`)**: places the overlay directly above the bound target window (`GW_HWNDPREV`) instead of forcing global `HWND_TOPMOST`, so switching to unrelated apps naturally covers the onboarding annotations.
- **Auto-clear on process exit**: polls `GetExitCodeProcess`; when the bound PID terminates, clears annotations and exits cleanly (or detaches cleanly in persistent `--pipe` daemon mode).

## Occlusion-Proof Mirror Recording

Pass `--bind-window <HWND>` or `--bind-pid <PID>` with `--scene-file scenes.jsonl --mirror-mp4 out.mp4 --mirror-fps 60` to capture the bound target window via background `PrintWindow(PW_RENDERFULLCONTENT)` and encode on a decoupled background ffmpeg thread—maintaining 60 fps live VSync with zero accidental capture of unrelated desktop windows.
