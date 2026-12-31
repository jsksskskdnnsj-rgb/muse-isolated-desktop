# PipDesktop (Rust 原生版) — AI 画中画独立桌面工作窗

> **零外部 Crate、零 `gdiplus.dll` 的纯 Direct2D 1.1 + DirectWrite + Win32/COM 原生 Windows 画中画子桌面管理器。让 AI 智能体在独立小窗桌面上自动操作电脑，同时完全不干扰主桌面鼠标、键盘与焦点，无 .NET / Electron 运行时开销。**

[English README](README.en.md)

---

## v2.4.0 核心亮点

- **零外部 Crate & 零 `gdiplus.dll`**：全部界面、弹窗、图标与托盘徽章均使用系统原生 Direct2D 1.1 + DirectWrite + `CreateIconIndirect` 绘制（运行时 `ZeroGdiplus=true`），编译为单文件 x64 可执行程序 **`605.5 KB`（`620,032` 字节）**。
- **轻快内存与句柄占用**：实测待机工作集 **`27.13 MB`** / 私有内存 **`14.68 MB`**，2-Tab 峰值私有内存 **`23.84 MB`**，最终稳态私有内存 **`20.40 MB`**，系统句柄仅 **`13 GDI / 4 USER / 353 OS`**。
- **明朗双主题与细腻交互**：默认 `L1 Alabaster` 浅色与 `S3-Adaptive` 深色主题、40px 无边框单行标签标题栏、浮动圆角偏好设置弹窗、非激活穿透式 `420ms` Tooltip 与 `2.2s` Toast 提示。
- **双光标隔离 & Tailscale 远程直连**：
  - 本机子会话（Child Session）提供独立光标、键盘与焦点，免装虚拟机；
  - 远程卡片原生解析 **Tailscale `IP:端口` / `[IPv6]:端口` / MagicDNS**，内置 **异步非阻塞 TCP 端口探测**（`1500ms` 多栈均分超时，最多 4 并发）。
- **系统托盘控制中心**：一键最小化驻留托盘（自动释放 D2D 表面并停止 `TIMER_MINI_HUD` 空转），右键同步呼出 280px 控制中心弹窗（恢复 / 迷你 / 只读 / 穿透 / 主题 / 新建 / 重启 / 彻底退出），支持 Explorer 重启后的 `TaskbarCreated` 自动恢复。
- **标签页人体工学 & 快捷键**：
  - 标签页：`Ctrl+T` 新建、`Ctrl+W` 关闭、`Ctrl+Shift+T` 恢复已关闭并自动连接、`Ctrl+Tab` / `Ctrl+Shift+Tab` 切页、`Ctrl+1..9` 直达，支持 **右键标签页菜单**、**溢出 `▾` 全部标签页选择器** 与 **窄窗（`<720px`）紧凑会话菜单**（自动保护活跃 RDP 会话与输入框原生 `Ctrl` 编辑快捷键）；
  - 全局热键：`Ctrl+Alt+P` 显隐/托盘、`Ctrl+Alt+M` 迷你画中画、`Ctrl+Alt+L` 只读防误触、`Ctrl+Alt+G` 幽灵鼠标穿透（带 `MOD_NOREPEAT` 与热键冲突防锁死保护）；
  - 关窗回新建页默认开启，首次点 `×` 异步释放会话回新建页（`5 ms`），再次关闭或托盘彻底退出（`2 ms`）。
- **可靠底层架构**：
  - `O(log S + log K)` 零分配大小写无关 `IniStore`，支持单句柄安全重载、跨进程命名互斥锁 `Local\PipDesktopIniLock` 原子合并写入与遗留 `.tmp` 自动清理；
  - 后台异步 `WTSLogoffSession` 与延迟释放队列，彻底避免关窗卡顿或未响应；
  - 本地化 RDP 断线原因映射（区分 Toast 轻提示与告警弹窗）与内置环境诊断。

> **关于 Windows 家庭版**：本机“子会话（Child Session）”需要 Windows 10/11 专业版 / 企业版 / 教育版（受系统 RDP Host 限制）。家庭版用户仍可正常启动本程序，作为客户端连接另一台专业版电脑、虚拟机或 Tailscale 远程主机。

---

## 配套 Web 交互展示站

相邻目录 [`..\pip-desktop-web`](../pip-desktop-web/index.html) 提供零外部 CDN 的交互式展示站，支持双光标模拟、托盘控制中心预览、`PipDesktop.ini` / CLI 配置生成、中英双语与明暗主题切换。

---

## 从源码构建

本项目使用 `x86_64-pc-windows-gnu` Rust 工具链（`build.ps1` 中默认配置了 `G:\rustup` 与 `G:\cargo` 路径，可按本机环境调整），无需第三方 crate：

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

编译产物位于 `dist\PipDesktop.exe`。

### 命令行参数与自检

```powershell
# 指定预设或目标直接连接（支持 Tailscale IP:端口）
.\dist\PipDesktop.exe --profile VM1 --autoconnect --mini
.\dist\PipDesktop.exe --host 100.88.12.34:13389 --user alice --res 3 --autoconnect

# 运行离线自动化自检并输出日志
.\dist\PipDesktop.exe --self-test selftest.log
```

---

## 开源协议

[MIT License](LICENSE)
