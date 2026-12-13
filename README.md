<div align="center">

<img src="assets/time.png" width="88" alt="Time logo">

# Time

**一块安静的全屏时钟。原生、轻、只在需要时出现。**

Windows 10 / 11 · Rust · Win32 · Direct2D · 无 WebView · 无 Electron

[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-18191B?style=flat-square)](https://github.com/ZZJ-jack/Time)
[![Rust](https://img.shields.io/badge/built%20with-Rust-DEA584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Renderer](https://img.shields.io/badge/render-Direct2D%20%2B%20DirectWrite-FF5A36?style=flat-square)](#架构)
[![Memory](https://img.shields.io/badge/private%20working%20set-~2--4%20MB-0EA5E9?style=flat-square)](#性能)

<img src="docs/brand/time-brand.png" alt="Time — 把时间，留在屏幕上" width="100%">

</div>

---

## 它是什么

Time 是一个常驻 Windows 托盘的原生全屏时钟。

左键点击托盘图标进入全屏，`Esc` 淡出回到托盘；右键打开设置，切换浅色 / 深色 / 跟随系统，或开启开机自启。没有网页运行时，没有后台服务，没有网络请求。

它把时间做成三块方形的「翻页牌」：**小时、分钟、秒**。数字到点直接切换，没有动画帧循环，也没有悬停特效。

## 核心特性

| | |
| --- | --- |
| **极致轻量** | 纯 Rust + Win32 + Direct2D。没有 WebView / Electron / .NET 运行时。托盘静置时不保留 GPU 表面、不跑动画定时器。 |
| **原生托盘** | 通过 `Shell_NotifyIcon` 注册托盘图标；Explorer 重启后监听 `TaskbarCreated` 并自动恢复。左键打开时钟，右键打开设置。 |
| **全屏与退出** | 在鼠标所在显示器无边框全屏显示，覆盖任务栏；`Esc` 淡出回托盘。支持多显示器与 Per-Monitor V2 DPI。 |
| **三种主题** | 跟随系统 / 浅色 / 深色。切换时颜色平滑过渡，并同步到设置窗口和托盘菜单。 |
| **开机自启** | 默认关闭。在设置中显式开启后写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，仅保存当前 `Time.exe` 路径。 |
| **直接切数** | 数字到点直接更新，不运行 60 fps 动画帧，不产生持续 GPU/CPU 负担。 |
| **单实例** | 重复启动只会唤起已有窗口，不会产生第二个托盘图标。 |
| **无网络** | 除手动点击「检查更新」外不发起任何网络请求，不上传任何数据。 |

## 预览

| 浅色 | 深色 |
| --- | --- |
| <img src="docs/screenshots/light.png" alt="Light clock" width="480"> | <img src="docs/screenshots/dark.png" alt="Dark clock" width="480"> |

## 使用

<img src="docs/screenshots/menu.png" alt="Time tray menu" width="300">

1. 运行 `Time.exe`，程序驻留系统托盘。
2. **左键**托盘图标：打开全屏时钟。
3. 按 `Esc`：淡出全屏，回到托盘。
4. **右键**托盘图标：打开原生托盘菜单（打开时钟 / 设置 / 退出）。
5. 在设置中切换外观或开启开机自启。

> 托盘图标由 `Shell_NotifyIcon` 注册，不是普通窗口伪装的图标。若资源管理器重启，Time 会自动重新注册托盘图标。

## 设置

<img src="docs/screenshots/settings.png" alt="Time settings" width="440">

- **外观**：跟随系统、浅色、深色；即时预览、即时生效。
- **开机自启**：默认关闭；只在用户主动开启时写注册表。从 `E:\Time` 等目录移动程序后，下一次启动会自动修正启动项路径（仅当此前已开启）。
- **退出 Time**：移除托盘图标并结束进程。

外观配置保存在 `%APPDATA%\Time\settings.ini`，体积只有一行：

```ini
theme=system
```

## 一键更新

设置窗口底部内置「软件更新」：

- 点击「检查更新」会通过 GitHub Releases API 获取最新版本。
- 检查与下载都优先官方 GitHub，超时后自动切换 `edgeone.gh-proxy.org` / `gh-proxy.org` 加速镜像。
- 有新版时按钮变为「一键更新」；点击后由隐藏的 PowerShell 辅助进程下载 `Time.exe`、替换当前程序并自动重启。
- 没有新版时显示当前版本已是最新。
- 更新只接受 `github.com` 的发布资源地址，下载失败会保留旧版本，不会破坏当前可执行文件。

发布新版本时，只需在 GitHub 创建 Release、上传名为 **Time.exe** 的资产，并把 tag 写成 `vX.Y.Z`；旧版本会按语义版本号比较并提示更新。

## 快捷键与交互

| 操作 | 结果 |
| --- | --- |
| 托盘左键 | 打开全屏时钟（在鼠标所在显示器） |
| 托盘右键 | 打开自绘托盘菜单：打开时钟 / 设置 / 退出 Time |
| `Esc` | 时钟淡出并回到托盘 |
| 设置窗口 `Esc` / 右上角 × | 关闭设置 |
| 设置中「退出 Time」 | 退出程序并移除托盘图标 |

## 架构

```
Win32 message loop (single UI thread)
├── Time.Host      hidden top-level window, owns Shell_NotifyIcon,
│                  TaskbarCreated recovery and app-level messages
├── Time.Clock     borderless topmost fullscreen window
│                  · Direct2D HwndRenderTarget / DirectWrite, created on show
│                  · surface + text formats dropped on hide
│                  · one cached brush per window, no per-frame allocations
│                  · 1 Hz wall-clock timer; no animation frame loop
└── Time.Settings  lazily created, custom Direct2D chrome, destroyed on close
```

**为什么轻：**

- 不启动 WebView、浏览器内核或脚本运行时；
- 托盘状态没有绘制目标、没有帧定时器，不占 GPU；
- 显示时钟时只在整秒边界唤醒（约 1 次/秒），不运行动画帧循环；
- 一张窗口只缓存一支 SolidColorBrush，避免反复创建 GPU 资源；
- 隐藏窗口时释放 Direct2D 表面、文本格式，并调用 `EmptyWorkingSet` 归还工作集；
- 全屏绘制完成后也会归还工作集，避免 DWM/Direct2D 共享页面长期驻留；
- 设置窗口在关闭时直接销毁，不常驻。

### 静态渲染

- 数字到点直接切换，无补间动画。
- 全屏可见时仅保留 1 Hz 墙钟定时器；没有 60 fps 帧循环。
- 主题切换即时生效。
- 每次绘制结束后归还工作集，避免 Direct2D/DWM 的共享页面长期驻留。

## 性能

在 1920×1080、Windows 11、系统电源模式的实机采样：

| 场景 | 私有工作集 | CPU | GPU |
| --- | ---: | ---: | ---: |
| 托盘静置 / 时钟隐藏 | **≈ 2.6 MB** | 0.0% | 0.0% |
| 全屏时钟静置（每秒一帧） | **≈ 2–3 MB 私有 / ≈ 5.5 MB 总工作集** | < 0.1% | 0% |

> Windows 任务管理器的「内存」通常对应私有工作集；总工作集还会包含系统共享 DLL 页面。Time 的目标是私有工作集长期 ≤ 5 MB，托盘静置不持有 GPU 资源，也不运行动画定时器。

## 构建

环境要求：

- Windows 10 / 11 x64
- Rust MSVC toolchain：`stable-x86_64-pc-windows-msvc`
- Visual Studio Build Tools（C++ 工作负载）与 Windows SDK

```powershell
cargo build --release --locked
# 产物：target\release\Time.exe
```

### 一条命令打包

```powershell
.\build.ps1
```

输出到 `publish\`：

| 文件 | 说明 |
| --- | --- |
| `publish\Time.exe` | 便携版单文件 |
| `publish\SHA256SUMS.txt` | SHA-256 校验和 |
| `publish\BUILD_INFO.txt` | 版本、体积、构建时间与 profile |
| `publish\README.md` / `LICENSE` | 随包文档 |

可选参数：

```powershell
.\build.ps1 -Clean                 # 先 cargo clean 再构建
.\build.ps1 -Zip                   # 额外生成 Time-v1.0.0-win64.zip
.\build.ps1 -Deploy                # 构建并部署到 E:\Time
.\build.ps1 -Deploy -StopRunning   # 若 Time 正在运行，先结束再替换
.\build.ps1 -Deploy -StopRunning -Launch  # 部署后启动
.\build.ps1 -SkipBuild             # 只打包已有 target\release\Time.exe
```

部署默认目录为 `E:\Time`，可通过 `-DeployPath "D:\Apps\Time"` 修改。部署只复制程序与文档，**不会修改开机自启状态**。

## 仓库结构

```
Time/
├── src/
│   ├── main.rs        # 入口、单实例、消息循环
│   ├── app.rs         # 托盘 / 窗口 / 主题 / 开机自启协调
│   ├── clock.rs       # 全屏时钟、静态切数、Direct2D 渲染
│   ├── settings.rs    # 惰性设置窗口
│   ├── tray.rs        # Shell_NotifyIcon 封装
│   ├── gfx.rs         # Direct2D / DirectWrite / 内存回收
│   ├── config.rs      # 主题持久化
│   └── startup.rs     # HKCU Run 开机自启
├── brand/             # 品牌源文件（HTML / SVG / 导入导出）
├── assets/            # 最终图标、PNG
├── docs/brand/        # README 用品牌展示图
├── docs/screenshots/  # 界面截图
├── build.ps1          # 打包 / 部署
└── Cargo.toml
```

### 品牌源文件

- 品牌展示页：`brand/logo.html`
- 透明图标：`brand/icon.html`
- 透明组合标：`brand/lockup.html`
- 已渲染资源：`docs/brand/time-brand.png`、`docs/brand/time-lockup.png`、`brand/release.html`、`assets/time.png`、`assets/time.ico`

品牌色：**Ink `#18191B`** / **Paper `#F2F3F5`** / **Signal `#FF5A36`** / **Fog `#898C93`**。

## 开发参数

```powershell
Time.exe --show                       # 启动后直接展示时钟
Time.exe --settings                   # 启动后直接打开设置
Time.exe --theme light                # 本次运行覆盖主题（不写入配置）
Time.exe --theme dark
Time.exe --tray                       # 静默驻留托盘（默认行为）
```

## License

[MIT](LICENSE) © 2026 ZZJ-JACK

Time 是一个独立实现的原生 Windows 应用。界面字体使用系统字体（Arial Black / Segoe UI / Microsoft YaHei UI），不随仓库分发字体文件。
