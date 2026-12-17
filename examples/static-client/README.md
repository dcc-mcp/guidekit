# DCC Buddy · 静态客户端练习

Windows 双击 start.cmd，在本机打开终端打印的 127.0.0.1 地址。首次构建需要 VX、Rust 工具链与 Node 22，可能下载依赖。页面和验收逻辑都在本机运行，不调用模型。练习中的开关只影响这个进程。

打开工作台，进入设置，确认目标页面，启用自动保存，返回 DCC Buddy 并确认进入，再点击验证。可以先点「模拟一次验证失败」，再重试。最后一步重新读取开关，单击返回不会自动完成。

暂停后能恢复，刷新网页可读取本轮状态。遇到缺失目标时恢复目标后刷新。完成或结束后点「重新练习」。Ctrl+C 停止本地服务并清除内存会话。若需要跨进程恢复，参见仓库中的 JSONL 协议。

在仓库根目录可运行以下命令。仅执行后台测试时用最后一行替代启动服务的命令。

```powershell
vx cargo build --locked --target-dir target
Set-Location sdk
vx node ../examples/shared/server.mjs static-client
# 后台复测
vx node --test ../examples/shared/verify.mjs
```
