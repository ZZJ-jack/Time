<div align="center">

<img src="https://raw.githubusercontent.com/ZZJ-jack/Time/main/docs/brand/time-brand.png" alt="Time — 把时间，留在屏幕上" width="100%">

<br><br>

**把时间，留在屏幕上。**

原生全屏时钟 · Windows 10 / 11

</div>

---

## 一块屏幕，三块数字

Time 不是又一个塞满功能的桌面小组件。

它只做一件事：在你需要的时候，把时间铺满整块屏幕。没有浏览器内核，没有后台服务，没有需要学习的面板。时、分、秒，三块方形数字牌，安安静静地走完每一秒。

按下 `Esc`，它退回托盘，继续做一个不打扰你的后台程序。

## 这一版带来

- **原生，所以轻** — 纯 Rust + Win32 + Direct2D，没有 WebView、Electron 或 .NET 运行时。
- **三块方形数字** — 时 / 分 / 秒各自成牌，自动适配显示器与 DPI。
- **托盘即入口** — 左键打开时钟，右键打开自绘托盘菜单：打开时钟 / 设置 / 退出。
- **深浅由你** — 跟随系统、浅色、深色，切换即时生效。
- **安静地开机** — 开机自启默认关闭，只在用户主动开启时写入当前用户启动项。
- **一键更新** — 在设置里检查 GitHub Release，有新版本时自动切换加速镜像完成下载、替换与重启。
- **极低占用** — 常驻私有工作集约 **2 MB**；托盘静置不保留 GPU 表面，不运行动画帧循环。

## 交互

| 操作 | 结果 |
| --- | --- |
| 左键托盘图标 | 打开全屏时钟 |
| 右键托盘图标 | 打开托盘菜单 |
| `Esc` | 隐藏全屏，回到托盘 |
| 鼠标悬停卡片 | 对应卡片轻微抬起，出现柔和阴影 |

## 下载

**Windows 10 / 11 · x64 · 单文件免安装**

[**下载 Time.exe**](https://github.com/ZZJ-jack/Time/releases/download/v1.0.0/Time.exe)

第一次运行后，Time 会安静地驻留系统托盘，不主动弹出窗口。配置保存在 `%APPDATA%\Time\settings.ini`；除主动开启开机自启外，不写注册表。

> Time 不常驻联网。除手动检查更新外，不发起任何网络请求，也不会上传任何数据。

---

<div align="center">

**把时间，留在屏幕上。**

如果 Time 让你的桌面安静了一点，欢迎点一个 ⭐。

[项目主页](https://github.com/ZZJ-jack/Time) · [反馈问题](https://github.com/ZZJ-jack/Time/issues)

</div>
