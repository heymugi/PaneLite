# PaneLite

**简体中文** | [English](README_EN.md)

**PaneLite** 是一款主打**高性能与极致轻量化**的开源机箱副屏控制器（Windows x64，当前已适配 **瓦尔基里 VK03 / MCVKC03 6.2 英寸，360×960 / 960×360**，并持续扩展更多同类 USB 屏显设备）。纯 Rust + Win32 + `tiny-skia` 原生构建，零 WebView / Electron / CEF 冗余，告别官方客户端高占用与卡死——150Hz/高分屏下原生 1:1 渲染，关动效推屏实测单核 CPU `< 1%`、私有内存约 `32 MiB`，单帧渲染+UYVY 打包平均 `1.1–3.2 ms`。

> **当前版本**：`v1.7.0` · **开源协议**：[Apache License 2.0](LICENSE)

---

## 界面预览与动效展示

### 25 FPS 平滑过渡动效演示（模拟负载）

<p align="center">
  <img src="docs/images/motion-demo.gif" alt="PaneLite 25 FPS 动效演示" width="760" />
</p>

### 桌面控制端（深色 Obsidian / 米白 Warm Cream 双模式）

| 硬件概览 · 深色模式 | 硬件概览 · 米白亮色模式 |
| :---: | :---: |
| ![硬件概览深色](docs/images/overview-dark.png) | ![硬件概览亮色](docs/images/overview-light.png) |

| 设备管理（预留多设备扩展） | 瀑布流主题库 · 米白亮色 |
| :---: | :---: |
| ![设备管理](docs/images/devices-dark.png) | ![瀑布流主题库](docs/images/gallery-light.png) |

<details>
<summary>展开查看：副屏色彩校准页（独立 UYVY 查找表校准，桌面预览保持原色）</summary>

![副屏色彩校准](docs/images/color-dark.png)

</details>

### 12 套内置高定主题一览（960 × 360 原生渲染）

![12 套内置主题合集](docs/images/themes-showcase.png)

---

## 核心特性

- **硬件概览主页（「硬件概览」）**：原生 Win32 / SMBIOS / 注册表一次性只读采集（零 WMI、零常驻轮询），一屏呈现 CPU、显卡、主板、内存插槽、显示器与物理硬盘清单，右侧联动实时传感器与 4 路温区渐变温度监控条。
- **设备管理 + 瀑布流主题库**：采用「硬件概览 → 设备管理 → 设备主题配置」两级结构（预留多设备扩展位）；12 套内置主题以鼠标滚轮瀑布流一屏浏览，无需翻页；「暖瓷 · 浅灰」一屏总览支持导入 PNG / JPEG / 静态 WebP 背景并调节遮罩与柔焦。
- **深色 & 米白亮色双模式**：顶栏一键切换 Modern Obsidian 深色与 Warm Cream 温润米白亮色，并实时联动 Windows 10/11 原生标题栏色彩。
- **副屏色彩校准（「屏幕调色」）**：针对副屏偏冷、偏绿或发灰问题，在 UYVY 打包环节通过预计算 `3×256` RGB 查找表与色度系数实时校准推屏信号，**桌面预览保持设计原色**。内置 5 套快捷预设（标准 / 暖白补偿 / 冷白补偿 / 去偏绿 / 通透增强），支持 R/G/B 通道增益、饱和度、暗部反差（Gamma）与 BT.601 限幅/全范围（0–255）切换。
- **通用传感器采集 + HWiNFO64 SM2 自动回退**：本机直连源（Windows 性能计数器、NVIDIA NVML、可选 Intel 只读温度服务）优先；缺失项自动从 `Global\HWiNFO_SENS_SM2` 共享内存补齐，无需额外驱动即可兼容 AMD CPU、AMD/Intel 显卡及任意主板风扇。
- **克制、低耗、可验证**：纯 Win32 原生渲染与 1:1 物理像素 HiDPI 界面；动效可随时开关以降低 USB 传输量；支持离线只读诊断、模拟断线/休眠压测与可复现构建。

---

## 硬件与平台支持矩阵

| 模块 | 支持状态 | 说明 |
| --- | :---: | --- |
| 屏幕型号 `VK03 (MCVKC03 360×960)` | ✅ | 仅支持通过 4 条只读 HID Feature 核对通过的 MCVKC03 面板；不向其他 `345F:9132` 型号写屏 |
| USB 传输驱动（MI_03 `libusb-win32` + `libusb0.dll`） | ✅ | 需 MI_00 系统 HID 与 MI_03 `libusb-win32` 驱动；WinUSB 驱动暂未适配 |
| CPU 利用率 / 频率 / 内存 / 磁盘 / 网络 | ✅ | Windows 原生计数，免提权、全平台可用 |
| CPU 温度与功耗（Intel） | ✅ | 可选按需只读服务（需系统已装 `PawnIO`）或 HWiNFO64 SM2 |
| CPU 温度与功耗（AMD） | ✅ | 通过 **HWiNFO64 Shared Memory Support** 通用回退读取（`CPU (Tctl/Tdie)` / `CPU PPT` 等） |
| GPU 专项指标（NVIDIA） | ✅ | 原生 `NVML` 直读，免提权 |
| GPU 专项指标（AMD / Intel / 核显） | ✅ | 通过 **HWiNFO64 Shared Memory Support** 通用回退读取 |
| CPU 风扇转速（所有主板） | ✅ | 优先通过 **HWiNFO64 Shared Memory Support** 通用读取 |
| CPU 风扇直采（无 HWiNFO） | ⚠️ | 内置只读补丁 LHM 助手当前仅在 `MSI MS-7D97 (NCT6687D)` 实机验证开放，欢迎按规范提交新主板适配 |

---

## 快速开始

1. 从 Releases 下载并解压 `PaneLite-<版本>-win-x64.zip`，**普通权限**运行 `PaneLite.exe`（未连接副屏也可完整预览全部主题并测试传感器）。
2. 如果之前运行过旧版程序或官方 `Myth.Cool` 等推屏软件，请先从系统托盘完全退出。
3. 在「设备管理」点击 `Valkyrie VK03 显示设备` 进入主题配置（鼠标滚轮瀑布流浏览 12 套主题，左右方向键直接切换）；顶栏可一键切换深色 / 米白亮色模式；左侧「屏幕输出」可切换动效、刷新间隔（1/2/5 秒）、屏幕亮度（100%–40%）、翻转 180° 或进入「屏幕调色」校准副屏偏色。
4. 在「常驻与设置」点击「只读检测设备」确认接口就绪，随后点击左下角「开始推屏」。
5. 点击「停止推屏」会立即释放设备并取消自动重连；切回官方客户端前请先完全退出本程序。

### 主题一览

| 页码 | 主题 |
| --- | --- |
| 1 | 刊格 · 暖纸、刊格 · 墨岩、精工 · 曜黑、精工 · 暖石 |
| 2 | 星夜 · 画室、荧光 · ES03、莫兰迪 · 燕麦、莫兰迪 · 暮灰 |
| 3 | 暖瓷 · 浅灰（一屏总览，支持自定义背景）、瑞格 · 暗岩、白瓷 · 刊物、墨金 · 奢雅 |

---

## 在无副屏电脑 / 笔记本上测试通用传感器

无需连接 VK03 屏幕，即可在任意 Windows 电脑或笔记本上实测 HWiNFO64 通用传感器回退：

1. 启动 HWiNFO64（勾选「仅传感器」即可），在「设置 → 常规」中启用 **Shared Memory Support**。
2. 运行 `PaneLite.exe`，即可在主界面实时预览中查看 CPU 温度/功耗、GPU 温度/负载/频率/显存与风扇读数。
3. 若部分指标仍显示 `—`，请在程序目录执行只读导出命令检查字段名：
   ```powershell
   ./PaneLite.exe --hwinfo-dump reports
   ```
   检查生成的 `reports/hwinfo-dump.txt`（不含主机名、路径或序列号），可通过 Issue 模板反馈未命中的传感器标签。

---

## 安全与权限边界

详细安全说明见 [SECURITY.md](SECURITY.md)。核心约束如下：

- **默认普通权限运行**：不要求管理员权限启动，绝不内置或静默安装任何内核驱动。
- **固定签名只读模块**：`PaneLite-Sensors.exe` 仅在用户主动授权安装/升级服务或单次启用时运行，仅加载内置哈希固定的签名 `IntelMSR.bin`，不接受外部传入寄存器或路径。
- **受保护的服务安装目录**：服务模式将运行文件写入受 ACL 保护的 `%ProgramFiles%\VKLight CPU 1.4\`，不会从普通用户便携目录执行 `LocalSystem` 代码。
- **只读补丁版 LibreHardwareMonitor**：风扇组件对 `LHM 0.9.6` 应用强制校验的只读补丁（[fan/read-only.patch](fan/read-only.patch)），只读转速，禁止任何风扇调速、水泵或 RGB 写入。
- **严格面板校验**：USB `345F:9132` 由多款设备共用，推屏前强制核对唯一控制器、HID 描述符、MI_03 驱动与 4 条只读 Flash 身份记录；重连若检测到面板变化即刻中止，不重置 USB、不替换驱动。

---

## 连接与常见排查

| 现象 | 排查建议 |
| --- | --- |
| 没有控制器 | 确认使用可传输数据的 USB 线（主板 9-pin 排针与 USB-A 转接走同一套识别逻辑）。 |
| 找不到 MI_00 或 MI_03 | 在设备管理器确认 MI_00 为系统 HID、MI_03 使用 `libusb-win32` 驱动且系统目录存在 x64 `libusb0.dll`（通常安装过原版软件即具备；WinUSB 暂未适配）。 |
| 发现多个候选 | 确认只连接一个 `345F:9132` 控制器，程序不会按插口顺序猜测。 |
| 画面偏色或发灰 | 进入左侧「屏幕调色」，先试「暖白补偿 / 去偏绿 / 通透增强」预设，或开启「YUV 全范围输出（0–255）」。 |
| 部分传感器显示 `—` | 等待 2 个采样周期；AMD CPU、AMD/Intel 显卡或非 MS-7D97 主板风扇请开启 HWiNFO64 的 Shared Memory Support。 |

---

## 从源码构建与验证

环境要求：Windows x64、Rust 稳定版（Edition 2024，含 `rustfmt` / `clippy`）、PowerShell 7（`pwsh`）、Git for Windows、.NET 10 SDK、.NET Framework 4.7.2+。

```powershell
pwsh -File ./build.ps1 -Check   # 构建风扇只读组件 + fmt/clippy/单测 + Release 输出至 dist/
pwsh -File ./verify.ps1         # 离线非破坏验证（常驻模拟、断线/休眠/阻塞、15 套主题帧率）
pwsh -File ./verify.ps1 -Probe  # 附加只读 USB 接口检查（不发 HID Feature、不写屏）
pwsh -File ./package.ps1        # 打包源码与 Windows x64 候选压缩包及 SHA256SUMS.txt
```

更多只读诊断命令：
- `./PaneLite.exe --probe reports`：只读检测 USB 控制器、驱动与冲突进程。
- `./PaneLite.exe --hwinfo-dump reports`：导出当前 HWiNFO SM2 脱敏传感器清单。
- `./PaneLite.exe --identify reports`：发送 4 条只读 HID Feature 核对 MCVKC03 型号（不初始化、不写屏，需先退出原版软件）。
- `./PaneLite.exe --preview reports`：渲染 12 套主题预览图与桌面主界面截图。

---

## 后续路线图 (Roadmap)

- [ ] **更多屏显设备兼容**：扩展支持其他 `345F:9132` 尺寸变体、瓦尔基里水冷屏及通用 USB 副屏抽象层（坚持先验型号再写屏）。
- [ ] **HWiNFO SM2 社区字段完善**：结合多机型笔记本与 AMD/Intel 平台实测持续补充标签映射。
- [ ] **WinUSB 驱动适配**：降低未安装原版驱动用户的上手门槛。
- [ ] **轻量动效与视频背景（待定）**：在严守极低资源占用的前提下，探索按需开启的前景微粒子动效（如飘落星尘/雪花）及轻量短循环动画/视频背景。
- [ ] **可选触摸屏交互（待定）**：仅限带 `374A:A401` 触控版本的 VK03 机型，默认关闭防误触（单指滑动切主题、点时钟计时、长按唤出媒体/音量/亮度临时浮层）。
- [ ] **社区主板只读风扇适配**：建立标准化只读验证提交流程（见 [CONTRIBUTING.md](CONTRIBUTING.md)）。

---

## 致谢与声明

- 协议与硬件参考：[syntensa/libre-panel#75](https://github.com/syntensa/libre-panel/issues/75)、[hogancv/valkyrie-240-lcd](https://github.com/hogancv/valkyrie-240-lcd)、[itsmylife44/LcdFusion](https://github.com/itsmylife44/LcdFusion)。
- 完整第三方依赖许可、签名模块源码及内置素材版权声明见 [THIRD-PARTY.txt](THIRD-PARTY.txt) 与 [third-party/pawnio/](third-party/pawnio/)。
- 更新历史见 [CHANGELOG.md](CHANGELOG.md)。
