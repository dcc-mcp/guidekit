# GuideKit

A headless Rust evaluator for ordered, fact-driven guides. Hosts supply boolean snapshots and render the next instruction. A guide cannot run code.

## Agent-free runtime and local courses

The Rust [Runtime](docs/architecture/runtime-surfaces.md) runs typed steps without an agent, network dependency or model. Existing evaluate_json, the evaluate command, the Web SDK and Blender lesson retain their original contracts. The [session protocol](docs/protocol/cross-surface-session.md) includes event and course schemas, JSONL examples and recovery rules.

| Demo | Windows launcher | Final check |
| --- | --- | --- |
| [Static client](examples/static-client/README.md) | examples/static-client/start.cmd | Read the in-memory autosave setting |
| [Mock WeCom](examples/wecom/README.md) | examples/wecom/start.cmd | Match a fresh in-process subscription receipt |

Double-click a launcher and open the printed loopback URL. Alternatively run from the checkout root with VX, a Rust build toolchain and Node 22. First build may download dependencies. No installed DCC or real messaging service is required.

```powershell
vx cargo build --locked --target-dir target
Set-Location sdk
vx node ../examples/shared/server.mjs static-client
# Stop with Ctrl+C. To run the other lesson:
vx node ../examples/shared/server.mjs wecom
```

These frontends are static HTML, CSS and JS served by a constrained 127.0.0.1 bridge. The bridge serves a fixed asset list and validates same-origin JSON intents against the current binding. It launches only the local Rust binary. Each launch owns one shared practice session. Refresh to resume, explicitly retry after a failed check, or end and replay. Stop the launcher to discard the session. All external surfaces and subscription replies are simulations. Do not enter real credentials. No operation depends on window focus.

### Reproduce the checks

```powershell
# Run from the repository root
vx cargo test --locked --target-dir target
vx cargo build --locked --target-dir target
Get-Content docs/protocol/commands-v1.jsonl | .\target\debug\guidekit.exe runtime
Set-Location sdk
vx node npm.cjs ci --ignore-scripts --no-audit --no-fund
vx node npm.cjs run build
vx node npm.cjs test
vx node --test ../examples/shared/verify.mjs ../examples/shared/view.test.mjs ../examples/shared/receipts.test.mjs
```

The tests include a real JSONL subprocess and ephemeral loopback server, simulated external surfaces and in-memory DOM rendering. They do not inspect an application window or establish a real WeCom connection.

## Quick start

From a checkout with [VX](https://github.com/loonghao/vx) and a Rust toolchain, run in PowerShell

```powershell
vx cargo test --locked --target-dir target -- --nocapture
'{"guide":{"id":"sample","version":1,"steps":[{"id":"ready","instruction":"Connect","condition":"connected"}]},"facts":{}}' | vx cargo run --locked --target-dir target --quiet -- evaluate
```

The tests require both shipped guides and compare the library and CLI at each step, completion and recovery. See [contract and decisions](CONTRACT.md).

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

## Web SDK

[SDK integration and example](sdk/SDK.md) covers first use, release notes, conditional delivery and replay for React, Tauri and browser hosts. The optional DOM renderer uses the shared artwork.lock design references and host CSS tokens. The Rust evaluator remains independent of presentation.
