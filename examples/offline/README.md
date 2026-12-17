# DCC Buddy 离线练习

构建后，双击 `dist/static-client.html` 练习自动保存设置，或双击 `dist/wecom.html` 练习模拟通道订阅。使用支持 WebAssembly 的现代浏览器。交付时每门课程只需要对应的一个 HTML 文件。运行时无需安装 VX、Node、Rust、Agent 或本地服务。

## 用法

- 在静态客户端打开工作台，进入设置后启用自动保存。返回 DCC Buddy，确认进入，再点击验证。
- 在企微模拟练习中，人工步骤会撤下引导。确认离开后，返回 DCC Buddy 主动验证。本地 MessageChannel 只模拟本轮订阅回执，不读取账号或密钥。请勿在练习中输入真实凭据。
- 可以先模拟一次失败，再重试。等待超过五分钟的跨应用请求会过期。刷新后由 Rust 重新检查时间和进度。
- 练习把进度保存在当前标签页的浏览历史状态中。正常刷新可继续，浏览器若禁止保存则只能在当前页面练习。重新练习会重置模拟开关。离线存档可由本机用户修改，仅适用于模拟练习，不能用于真实授权、身份或生产验收。

## 构建与复测

先按 [WASM 编译说明](../../adapters/wasm/README.md) 构建 WebAssembly 和用于对照测试的原生程序。再从仓库根目录运行以下命令。首次准备开发依赖可能联网。

```powershell
Set-Location sdk
vx node npm.cjs ci --ignore-scripts --no-audit --no-fund
vx node npm.cjs run build
Set-Location ../examples/offline
vx node ../../sdk/npm.cjs ci --ignore-scripts --no-audit --no-fund
vx node build.mjs static-client
vx node build.mjs wecom
vx node --test verify.mjs recovery.test.mjs
```

打包器复用共享的 session、SurfaceAdapter、view、HTML、CSS、Web SDK 和各课程的本地 host。课程与 WASM 字节均嵌入文件。内容安全策略限定脚本摘要并禁止网络连接。浏览器仅在进程内实例化 Rust 核心。JSONL 版本仍可单独使用。

测试逐条对照原生程序与 WASM 的状态和错误码，并在未开放网络或 Node 接口的 jsdom 环境中执行实际内嵌脚本。测试覆盖暂停、重载、请求过期、错误恢复、重复输入、私密环节与完成后的重新练习。它不验证实际浏览器绘制效果。

系统时钟早于存档或存档无法通过校验时，原数据保持不变。先校准时间并选择「重新尝试恢复」，或明确选择「放弃存档并重新练习」。原截止时间不会重置。验证过程中刷新会撤销未完成的验证，须重试并主动发起新请求。人工环节不解析外部适配器，目标暂时不可用时可结束或重新检测。

构建脚本只接受两门经过审阅的本地模拟课程。恢复时只按 Rust 返回的已完成事实重建本地模拟开关，不重放导航、私密环节和订阅。不要将这一恢复机制用于会修改外部应用的动作。页面样式沿用仓库 [Artwork 固定版本与摘要](../../artwork.lock)。
