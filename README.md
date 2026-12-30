# GuideKit

[DCC-MCP Website](https://dcc-mcp.github.io/) · [DCC Buddy](https://github.com/dcc-mcp/dcc-mcp-desktop) · [DCC-CUA](https://github.com/dcc-mcp/dcc-cua)

A headless Rust evaluator for ordered, fact-driven guides. Hosts supply boolean snapshots and render the next instruction. A guide cannot run code.

## Real-Web DOM Annotation & Bilingual Translation · 33 seconds (2K)

[![GuideKit live DOM annotation and Chinese translation on dcc-mcp GitHub homepage](docs/demo/guidekit-web-github-annotation.jpg)](https://github.com/dcc-mcp/guidekit/releases/download/v0.1.0/guidekit-web-github-annotation-2k.mp4)

[Watch the 2K MP4 (2560×1440, 30 fps, 33 s)](https://github.com/dcc-mcp/guidekit/releases/download/v0.1.0/guidekit-web-github-annotation-2k.mp4) · [Web SDK (`@guidekit/sdk`)](packages/guidekit-js/index.mjs) · [DOM & Text-Range Recognition](packages/guidekit-js/dom.mjs)

Recorded live on [`https://github.com/dcc-mcp`](https://github.com/dcc-mcp) using `@guidekit/sdk` (`Range.getClientRects()` exact text underlines, non-darkening 30° chisel highlighter, outward-only DOM marquee & lasso selections with zero icon slicing, collision-free Chinese margin translation notes, and clickable `×` status pill dismissal) and finished 1:1 unscaled at 2K (`2560×1440`) via StageCut `auto-camera --focus-track`.

## Chrome walkthrough

[![GuideKit points to the Releases link in Chrome](docs/demo/guidekit-chrome.jpg)](https://github.com/user-attachments/assets/b7fab881-ddb5-479b-b023-9c27f9105bd2)

[Watch the four-step guide (MP4, 38 seconds)](https://github.com/user-attachments/assets/b7fab881-ddb5-479b-b023-9c27f9105bd2) · [Browser host and recording notes](docs/demo/README.md)

Follow the Agent SDK from GitHub search to the DCC Buddy Windows installer.
At **00:26**, Chrome narrows and the note moves below the same download link.
The video ends after the downloaded file passes SHA-256 verification.

## Choose a rendering contract

Run `guidekit capabilities` and inspect `entrypoints`. The top-level `generation` section applies only to `mark`. For ordinary generations below the reserved maximum, the same numbers have different meanings.

| Entry point | Counter | Show at current 5 with 5 | Cancellation at current 5 with 4 |
| --- | --- | --- | --- |
| [Legacy render](PRESENTATION.md) | Inclusive generation floor | Render | Stale, keep 5 |
| [Agent Mark](AGENT_MARKING.md) | Last applied generation | Stale | Clear, reserve 6 |
| [Stream](STREAM.md) | One sequence per connection | Duplicate event rejected | Older clear rejected |

Supply the active session's current generation on each frame. Do not treat a stream sequence as a frame generation. For both frame contracts ordinary generation `u64::MAX` is invalid. A valid clear can saturate at that value.

For CUA, Agent Buddy and other agent adapters, see [Agent Mark SDK](AGENT_MARKING.md). It provides the `guidekit mark` JSON protocol for target notes, handwritten screen text, brush strokes and inert overlay frames.

To register marking with a model, see [Agent tools](AGENT_TOOLS.md). `guidekit tools` emits MCP-compatible tool definitions and `guidekit schema` emits a JSON Schema, both generated from one mark catalog. `guidekit call` merges a model tool call with host state and reports which marks are visible, hidden or clipped.

The [local Windows overlay](examples/windows-overlay/README.md) runs the CLI and presents its output in a native, click-through window. Try the progressive brush example, replay a custom request, or inspect timing and cleanup locally. The example is independent of any agent installation.

For real-time input, see [Native ink stream](STREAM.md). It covers ordered pen events, grouped handwriting, progressive typed replies and selection scaling.

## Pure-Rust Raster Engine, GPU Overlay, Multi-Language SDKs & Agent Skills

- **22-Mark Pure-Rust `guidekit::raster` (zero extra deps)**: Beer-Lambert organic wet-ink dab absorption, per-fiber-ceiling `3.2:1` Copic broad `marker` (non-flattening bristle channels), 4×4 subpixel MSAA `30°` slanted non-darkening `chisel_highlighter`, animated-head subtractive `eraser`, 3D spatial depth (`box3d` perspective cage with hidden dashed back edges & RGB `X/Y/Z` triad, `perspective_tilt` 3D ground orbit `circle`, soaring `elevation` solid notched & hand `arrow`), Skydive floating `status_pill` (`working` 3.6 s shimmer / `pause_confirm` countdown / `notice` Guardian alert), borderless webpage reading `margin` notes (`badge_number` `①..⑳`) + color-coded `underline`, CJK + Latin centered `text`, pull-out `whiteboard`, progressive `reply`, unified glass `callout` pills, two-pass marching-ants + 8-handle `marquee`, incremental dirty-rect ink (`IncrementalSceneInk`), and deterministic PNG encoding.
- **60 FPS Native Windows GPU Overlay (`crates/guidekit-overlay`)**: GPU-first Direct3D11 + Direct2D1 + DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) + DirectWrite (`YouYuan`/`Segoe Print`/`Microsoft YaHei UI`) host. Supports product-onboarding PID window tracking (`--bind-pid` / IPC `bind_target`) with true Z-order occlusion auto-hide (`hide_when_occluded: true` hides immediately when a foreign/topmost window covers the target, and Win32 `SetWindowRgn` `RGN_DIFF` region-clips partial side overlaps so zero pixels bleed over foreign apps), interactive click-to-dismiss native close chips (`AnnotationCloseSurfaceWindows`), multi-monitor independent board persistence (`--list-monitors` / `bind_monitor` / `DisplayAnnotationBoards`), `WDA_EXCLUDEFROMCAPTURE`, Named Pipe IPC, `YieldOverlay` lease handoff, and decoupled background-thread `PrintWindow` mirror recording.
- **Multi-Product Thin SDKs**:
  - `crates/guidekit-client`: Zero-Tokio sync Rust IPC client backed by [`ipckit`](https://github.com/loonghao/ipckit) (`LocalSocketStream` / `LocalSocketListener` over `\\.\pipe\guidekit-v1` & `\\.\pipe\dcc-buddy-v1`), `<2 ns` `GUIDEKIT_DISABLE=1` no-op, fluent `SceneBuilder` covering all 22 marks, `BindTarget`/`BindMonitor`/`DismissMark`, and `YieldOverlay` / `RestoreOverlay`.
  - `crates/guidekit-ffi`: C ABI (`cdylib`/`staticlib` + `include/guidekit.h`) including `guidekit_render_frame_rgba` for C++/C#/DCC native plugins.
  - `python/guidekit`: Thin Python SDK (`ipckit.LocalSocketStream` preferred with stdlib fallback) for Blender, Maya, Houdini, Nuke, and desktop orchestrators.
  - `packages/guidekit-js`: Zero-dependency ESM + TypeScript + Canvas2D SDK (`@guidekit/sdk`) for WebView/AuroraView/Electron.
- **Agent Skills Plugin (`plugins/guidekit/`)**: Canonical multi-agent plugin (`guidekit-mark` + `guidekit-host` skills) validated by `scripts/validate_plugin.py` and co-bundled offline with StageCut (`edit.guidekit`, `stagecut annotate`, `stagecut guidekit`).

## Quick start

From a checkout with [VX](https://github.com/vx-org/vx) and a Rust toolchain, run in PowerShell

```powershell
vx cargo test --locked --target-dir target -- --nocapture
'{"guide":{"id":"sample","version":1,"steps":[{"id":"ready","instruction":"Connect","condition":"connected"}]},"facts":{}}' | vx cargo run --locked --target-dir target --quiet -- evaluate
```

The tests require both shipped guides and compare the library and CLI at each step, completion and recovery. See [contract and decisions](CONTRACT.md).

Measure the per-frame hot paths with the dependency-free harness. Pass a substring to filter.

```powershell
vx cargo bench --bench hot_paths
vx cargo bench --bench hot_paths -- crossing
```

## Rust SDK releases

[Release Please](.github/workflows/release-please.yml) manages the root `guidekit` crate.
The crate ships the library, CLI, protocol documentation and test data. It builds
without a desktop shell, Node.js, native overlays or installers.

On a clean checkout, run the same packaging checks as the SDK job with stable Rust and Python 3.11 or newer.

```sh
python3 -m unittest discover -s tests/release -v
python3 scripts/check_sdk.py
cargo publish --locked --registry crates-io --dry-run
```

Conventional commits on `main` feed a version PR. The empty manifest bootstraps
the first Rust release. Review the proposed version, lockfile and changelog
before merging that PR. Once merged, the workflow creates a tag and a GitHub
draft, tests the packaged sources, publishes to crates.io and checks the
registry checksum before making the draft public.

The version PR uses `PERSONAL_ACCESS_TOKEN` when available so its CI can run.
The upload step alone receives `CARGO_REGISTRY_TOKEN`, which needs permission
to publish `guidekit`, including creation for the first release. To resume an
interrupted publish, run **Release Please** from `main` with the existing draft
tag in `retry_tag`. A matching published crate is reused. A mismatched or
yanked version stops the workflow.

## DCC Buddy 首次连接

[首次连接示例](examples/dcc-buddy/README.md)使用合成快照验证检测、选择、连接和只读校验四步。以下命令在 Windows 仓库根目录运行，预期返回 active / verify / advanced。示例不会访问真实实例或启动客户端。

```powershell
vx cargo build --locked --target-dir target
cmd /d /c "target\debug\guidekit.exe evaluate < examples\dcc-buddy\request.json"
```

## Blender 中文课程

[课程说明、恢复步骤与本地记录](examples/blender/README.md)

Windows 下双击 [examples/blender/start.cmd](examples/blender/start.cmd)。需要 VX、Rust 构建环境、Blender 5.1。默认路径为 C:\Program Files\Blender Foundation\Blender 5.1\blender.exe，可用 DCC_BUDDY_BLENDER 指定完整路径。首次构建和准备 uv、Python 3.13 可能联网。使用临时配置的新进程，仅移除新出厂场景的默认物体。请勿打开工作文件。

在 3D 视图按 Shift+A → Mesh → Plane，Tab 进入编辑，A 全选，E → Z → 2 → Enter，Tab 退出。左下方按场景数据提示，错误时按提示恢复。练习检测默认原点、尺寸、拓扑和模式。每 150 ms 采样，无法确认每个按键。顶部「帮我做这一步」仅尝试当前步骤，可按 Ctrl+Z 撤销。异常状态请先手动修正。保存或加载文件后停用帮助。

点击「语音帮忙」，等「正在听」出现后 5 秒内说「你来帮我做」。再点「停止收音」可取消。一次只执行一步，冷却一秒。仅该按钮启动默认麦克风。本地限定词表可能误判相似声音，音频不上传、不写盘。需要 Windows PowerShell 5.1、System.Speech 简体中文桌面识别器和录音权限。语音不可用时仍可手动操作。

```powershell
.\examples\blender\start.cmd --verify
.\examples\blender\start.cmd --verify-voice
.\examples\blender\start.cmd --static
```

前两条分别验证后台建模与额外的合成语音闭环。语音测试需要中文桌面合成音色，仅用内存流，不访问麦克风或扬声器。第三条启动静态说明对照。完成后在课程目录追加 blender-runs.jsonl，记录耗时、异常次数、帮助次数和模式。后台测试记录仅存临时目录。合成语音通过不代表真人准确率或人工提效。

## Sources

Blender adapter adapted from the DCC Buddy example developed in dcc-mcp/dcc-cua (MIT, see LICENSE). artwork.lock records dcc-mcp/artwork revision and SHA-256 design references. No portraits, fonts, audio or application binaries are distributed.
