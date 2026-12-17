# DCC Buddy · 首次连接

从 GuideKit 仓库根目录运行。只需 Rust 工具链和 VX，不必安装 DCC Buddy 或创作软件。示例输入是合成状态，不会连接任何进程。

```powershell
vx cargo test --locked --target-dir target --test guides -- --nocapture
vx cargo build --locked --target-dir target
cmd /d /c "target\debug\guidekit.exe evaluate < examples\dcc-buddy\request.json"
```

在 macOS 或 Linux 上可以改用以下命令。

```sh
vx cargo run --locked --target-dir target --quiet -- evaluate < examples/dcc-buddy/request.json
```

预期返回 `status=active`、`step_id=verify` 和 `event=advanced`。把请求中的 `dcc.verified` 改为 `true` 再运行，结果应为 `completed`。保持 `previous_step` 为 `connect`，把 `dcc.selected` 改为 `false`，应返回 `select` 和 `recovery`。

## 客户端接入

[guide.json](guide.json) 是课程定义。[request.json](request.json) 包含完整课程及一次示例快照。客户端使用 GuideKit Rust 库的 `evaluate_json`，每次以最新状态重新求值。引导文案只展示为纯文本。

| 事实 | 客户端判定 |
| --- | --- |
| `dcc.detected` | 检测到已安装的软件、运行中的宿主或可用实例 |
| `dcc.selected` | 已选择目标软件或具体实例 |
| `dcc.connected` | 当前本地 Core 注册表中存在同一实例，标识、应用、端口和进程信息匹配 |
| `dcc.verified` | 对该实例的只读 MCP 初始化握手或健康检查成功 |

在集成该课程的 DCC Buddy 客户端中，打开标题栏「新手引导」，选择本机软件和实例。如果尚未连接，进入「连接设置」检查适配器，再重新打开引导。点击「验证连接」才会发起首次校验。断开、切换实例或重新进入后需要重新验证。远端网关和未注册的直接连接不作为本地验证成功的依据。客户端不会根据课程文件执行脚本、安装适配器或更改场景。

引导文件的 UTF-8、LF 版本 SHA-256 为 `bb5525bab958d0f6b29fbeab721398c4dabb80e7d1e3ba61194293eb1432de1f`。如需同步客户端副本，请同时更新示例请求并验证两份课程内容一致。
