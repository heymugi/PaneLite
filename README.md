# PaneLite

**简体中文** | [English](README_EN.md)

**PaneLite** 是面向 Windows x64 的开源机箱副屏控制器，支持**瓦尔基里 VK03 / MCVKC03 6.2 英寸副屏**。主程序使用 Rust、Win32 和 `tiny-skia` 原生渲染 960×360 画面。没有连接副屏时，也可以预览主题和查看硬件读数。

> **稳定版** [v1.8.0](https://github.com/heymugi/PaneLite/releases/tag/v1.8.0) · [下载 Windows x64 压缩包](https://github.com/heymugi/PaneLite/releases/download/v1.8.0/PaneLite-1.8.0-win-x64.zip) · [Apache License 2.0](LICENSE)

### v1.8.0 新增功能

新增雨窗和落日系列，共 14 套主题。请先从托盘退出旧版，再完整解压新版，保留 `PaneLite.exe`、两个助手、`fan/` 和 `assets/` 的相对位置。手动启动后，先在「触控测试」预览，再点击「开始推屏」。实体触控默认关闭。

| 落日 · 座舱 | 落日 · 台沿 |
| --- | --- |
| ![哑光双表和中央公路](docs/images/sunset-cockpit.png) | ![双表和侧置时钟](docs/images/sunset-lip.png) |
| **雨窗 · 暮霓** | **雨窗 · 银翼** |
| ![雨窗时钟和独立负载曲线](docs/images/rain-dusk.png) | ![雨窗与阶梯负载曲线](docs/images/rain-wings.png) |

<details>
<summary>查看落日 · 声浪</summary>

![落日 · 声浪](docs/images/sunset-hifi.png)

</details>

以上预览使用模拟数据。开启左栏「动效」可播放背景，关闭后显示静态画面。雨窗使用 `assets/rain_glass.pclip`，落日使用 `assets/sunset_drive.pclip`。缺少文件时会显示程序绘制的背景。

### 窗口、主题和触控

拖动主窗口边缘或四角可调整大小，双击标题栏可最大化或还原。预览保持 8∶3，主题库随窗口调整列数，超宽窗口下预览和主题库左右并排。

收至托盘时释放桌面画布、缩略图和预览。再次打开时，先在后台画好目标页再显示窗口。触控和主题页会等当前副屏预览就绪，托盘右键「常驻设置」直接显示设置页。

在「主题配置」或「触控测试」顶栏点「跟随时间」即可手动选时段。手动选择后按钮显示「手动锁定」，再次点击并选「自动」可恢复跟随本机时间。每套样式分别记忆。切换只影响副屏配色与窗景，日期和时钟仍显示本机时间，桌面明暗独立控制。

刊格和精工支持白天、夜晚两种配色，自动模式在 07:00 和 19:00 切换。莫兰迪分为左窗和右窗，均支持日出、白天、正午、日落、夜晚。自动模式下太阳、月亮、天空、山色和面板底色随一天中的时间变化。时段按本机时间固定划分。开启左栏「动效」后，手动切换刊格和精工用 0.8 秒变色，莫兰迪用 1.6 秒演示时段变化。关闭动效仍按时换色，收至托盘推屏时也生效。

原莫兰迪「燕麦」及上版合并后保存的 ID 18 对应右窗，「暮灰」ID 19 对应左窗。旧配置如果选择了已移除的墨金，会打开暖瓷主题供确认。重新选择一次主题即可保存。

1. 从托盘退出旧版及原厂程序。启动 `PaneLite.exe` 后可在「触控测试」拖动预览，鼠标和实体屏都会实际调整音量、静音和副屏亮度。睡眠、重启、关机只演练确认流程。
2. 实体屏点「开始推屏」和「启用实体触控」。首次使用依次轻点副屏上的两个绿点。左滑下一套、右滑上一套，上滑打开控制中心，下滑返回。10 秒无操作收起。触控默认关闭，仅在本次运行且正常推屏时读取。若桌面也收到触摸，请关闭实体触控。
3. 校准时请点机箱副屏。等待 10 秒无触点会自动退出，也可点「回到主题」。触点变化为零时可点「重新连接触控」。界面在收到首次按压后才显示触点正常。
   - 保持左栏「动效」开启，在「触控测试」顶部切换「主题特效」。莫兰迪窗景里有流云、炊烟与萤火，精工表盘有环形掠光，星夜有旋涡星尘，荧光有扫描余辉，刊格有边缘光点。暖瓷、瑞格、白瓷无粒子特效，仍支持读数过渡。
   - 特效目标为 25 fps，传感器仍按设置采样。开启时 USB 画面流量约 17.3 MB/s。关闭「主题特效」可保留读数过渡。关闭左栏「动效」会同时停止特效和视频。视频使用独立播放节奏。
4. 在「触控测试」点「导入 MP4」，成功后切到「暖瓷 · 浅灰」。建议 960×360 或 1920×720、25 fps、H.264、8 位 YUV 4:2:0、6–8 秒无缝慢镜头，最长 10 秒。导入助手 `PaneLite-Video.exe` 只解码画面，居中裁切为 8∶3，缓存为 320×120、最高 6 fps 的静音背景。数据层保持 960×360。1/2/5 秒刷新间隔下每秒平均最多 6/3/1.2 帧。主题库中选「恢复底图」可撤下视频。
5. 为保留 1.8 测试版设置，正式版继续使用 `%LOCALAPPDATA%/VKLightRust/preferences-touch-beta.json` 和同目录的 `touch-beta.rgb` 视频缓存。首次从 1.7 升级时会读取旧偏好。常驻设置和温度服务沿用原配置。

`--touch-check reports` 用真实 HID 描述符核对内存模拟报告并查询音频可用性，不读手势、不推屏。`--touch-preview reports` 离线渲染控件。把样片命名为 `loop.mp4` 放进测试目录后可执行 `--clip-bench 测试目录` 验证解码和模拟传输开销。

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

### 历史主题预览（960 × 360 原生渲染）

下图为 1.7.0 的历史样张，包含旧版墨金。当前列表见[主题一览](#主题一览)。

![1.7.0 主题样张](docs/images/themes-showcase.png)

---

## 核心特性

- **硬件概览主页（「硬件概览」）**：原生 Win32 / SMBIOS / 注册表一次性只读采集（零 WMI、零常驻轮询），一屏呈现 CPU、显卡、主板、内存插槽、显示器与物理硬盘清单，右侧联动实时传感器与 4 路温区渐变温度监控条。
- **设备管理与主题库**支持用滚轮浏览 14 套主题。「暖瓷 · 浅灰」支持导入 PNG、JPEG、静态 WebP 或短视频背景。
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
3. 在「设备管理」点击 `Valkyrie VK03 显示设备` 进入主题配置，用鼠标滚轮浏览、左右方向键切换。顶栏可切换深色 / 米白亮色模式。左侧「屏幕输出」可切换动效、刷新间隔（1/2/5 秒）、屏幕亮度（100%–40%）、翻转 180° 或进入「屏幕调色」校准副屏偏色。
4. 在「常驻与设置」点击「只读检测设备」确认接口就绪，随后点击左下角「开始推屏」。
5. 点击「停止推屏」会立即释放设备并取消自动重连；切回官方客户端前请先完全退出本程序。

### 主题一览

雨窗系列有暮霓、银翼两套布局。落日系列有台沿、声浪、座舱三套布局。这五套主题支持 25 fps 循环背景。

| 日夜自动 | 日间 07:00 起 | 夜间 19:00 起 |
| --- | --- | --- |
| 刊格 | 暖纸 | 墨岩 |
| 精工 | 暖石 | 曜黑 |

莫兰迪左窗保留上下双仪表，右窗保留左右双仪表和下方负载波形。两套排版均固定窗景位置。

| 自动时段 | 本机时间 | 窗景与底色 |
| --- | --- | --- |
| 日出 | 05:30–07:00 | 太阳从山后升起，面板转为浅杏色 |
| 白天 | 07:00–11:00、14:00–17:00 | 蓝天、绿坡、燕麦色面板 |
| 正午 | 11:00–14:00 | 高悬太阳、明亮青蓝天空、浅薄荷色面板 |
| 日落 | 17:00–19:00 | 晚霞、屋灯、暖灰紫面板 |
| 夜晚 | 19:00–次日 05:30 | 弯月、星空、深灰蓝面板 |

固定样式有星夜 · 画室、荧光 · ES03、暖瓷 · 浅灰（一屏总览，支持自定义背景）、瑞格 · 暗岩、白瓷 · 刊物。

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
pwsh -File ./verify.ps1         # 常驻模拟、断线、休眠、阻塞及 16 种画面绘制测试
pwsh -File ./verify.ps1 -Probe  # 附加只读 USB 接口检查（不发 HID Feature、不写屏）
pwsh -File ./package.ps1        # 打包源码与 Windows x64 候选压缩包及 SHA256SUMS.txt
```

更多只读诊断命令：
- `./PaneLite.exe --frames reports` 分别测试每种画面绘制和 UYVY 打包的耗时。使用 `--bench` 和 `--eco` 在本机对比开关动效的 CPU 和内存占用。这两项使用模拟 USB 传输。
- `./PaneLite.exe --probe reports`：只读检测 USB 控制器、驱动与冲突进程。
- `./PaneLite.exe --hwinfo-dump reports`：导出当前 HWiNFO SM2 脱敏传感器清单。
- `./PaneLite.exe --identify reports`：发送 4 条只读 HID Feature 核对 MCVKC03 型号（不初始化、不写屏，需先退出原版软件）。
- `./PaneLite.exe --preview reports` 渲染 16 种基础画面和桌面主题库，另存莫兰迪左右窗各 5 张时段样图。
- `./PaneLite.exe --tray-check reports` 离线反复准备首帧并释放画布，记录触控页和主题库的首帧绘制耗时与隐藏后私有内存。仅启动绘制线程，不显示窗口或连接设备，耗时不含 Windows 合成。

---

## 后续路线图 (Roadmap)

- [ ] **更多屏显设备兼容**：扩展支持其他 `345F:9132` 尺寸变体、瓦尔基里水冷屏及通用 USB 副屏抽象层（坚持先验型号再写屏）。
- [ ] **HWiNFO SM2 社区字段完善**：结合多机型笔记本与 AMD/Intel 平台实测持续补充标签映射。
- [ ] **WinUSB 驱动适配**：降低未安装原版驱动用户的上手门槛。
- [ ] 在更多机器上验证静音背景的 CPU 和内存开销，验证 VK03 触摸屏 `374A:A401` 的手势方向、休眠恢复及桌面输入隔离。
- [ ] **社区主板只读风扇适配**：建立标准化只读验证提交流程（见 [CONTRIBUTING.md](CONTRIBUTING.md)）。

---

## 致谢与声明

- 协议与硬件参考：[syntensa/libre-panel#75](https://github.com/syntensa/libre-panel/issues/75)、[hogancv/valkyrie-240-lcd](https://github.com/hogancv/valkyrie-240-lcd)、[itsmylife44/LcdFusion](https://github.com/itsmylife44/LcdFusion)。
- 完整第三方依赖许可、签名模块源码及内置素材版权声明见 [THIRD-PARTY.txt](THIRD-PARTY.txt) 与 [third-party/pawnio/](third-party/pawnio/)。
- 更新历史见 [CHANGELOG.md](CHANGELOG.md)。
