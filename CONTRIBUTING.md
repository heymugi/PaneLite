# 参与贡献 / Contributing

欢迎提交 Issue、硬件兼容性反馈和 Pull Request！在动手前请先了解以下规范。

## 开发与验证环境

- Windows 10/11 x64
- Rust 稳定工具链（Edition 2024），安装 `rustfmt` 与 `clippy`
- PowerShell 7（`pwsh`）、Git for Windows、.NET 10 SDK、.NET Framework 4.7.2+

提交 PR 前请在仓库根目录运行完整检查：

```powershell
pwsh -File ./build.ps1 -Check
pwsh -File ./verify.ps1
```

要求：
- `cargo fmt --check` 通过；
- `cargo clippy --release --all-targets --locked -- -D warnings` 零警告；
- `cargo test --release --locked` 与风扇组件离线测试全部通过；
- 不提交本机生成的 `dist/`、`reports/`、`previews/`、`tmp/` 或个人配置文件。

## 最欢迎的社区贡献方向

### 1. HWiNFO SM2 通用传感器字段适配（无需接副屏）
如果你使用的是 AMD CPU、AMD/Intel 显卡或笔记本电脑，可以这样协助我们完善字段匹配：
1. 启动 HWiNFO64（仅传感器模式即可），在「设置 → 常规」中勾选 **Shared Memory Support**；
2. 在程序目录运行只读导出命令：
   ```powershell
   ./PaneLite.exe --hwinfo-dump reports
   ```
3. 检查生成的 `reports/hwinfo-dump.txt`（不含主机名、路径和序列号），通过「硬件兼容报告」Issue 模板反馈未命中或偏差的指标。

### 2. 主板直采风扇白名单扩展
`fan/FanReader.cs` 目前仅对已实机验证的只读路径开放直采。如需新增主板支持，请确保：
- 严格基于只读补丁（不得恢复任何 SuperIO 写寄存器逻辑）；
- 同时校验主板完整 SMBIOS 名称、SuperIO 芯片型号、传感器类型与路径；
- 附带连续采样实测数据与冲突软件（如 HWiNFO）并发验证说明。

### 3. 跨机器 VK03 实机测试反馈
欢迎反馈主板 USB 2.0 9-pin 排针、USB-A 转接、不同集线器、休眠唤醒与长时间推屏的真实表现。提交前请脱敏设备序列号与系统路径。
