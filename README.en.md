# PipDesktop (Native Rust) — Picture-in-Picture Isolated Desktop

> **Zero-crate, zero-`gdiplus.dll` native Windows PiP child-session manager built directly on Direct2D 1.1, DirectWrite, Win32, and COM. Let AI agents automate an isolated background desktop while your physical mouse, keyboard, and focus stay completely yours.**

[中文说明](README.md)

---

## v2.4.0 Highlights

- **Zero External Crates & Zero `gdiplus.dll`**: UI, dialogs, app icons, and tray badges render 100% via native Direct2D 1.1, DirectWrite, and `CreateIconIndirect` (`ZeroGdiplus=true`). Compiles to a single **`600.0 KB` (`614,400 bytes`)** x64 executable.
- **Lean Runtime Footprint**: Measured **`27.41 MB`** idle WS / **`16.42 MB`** idle private RAM, **`15.35 MB`** 2-Tab peak private RAM, **`14.93 MB`** steady private RAM, and **`15 GDI / 4 USER / 349 OS`** handles.
- **Refined Light & Dark UI**: `L1 Alabaster` light default and `S3-Adaptive` dark theme, borderless 40px integrated tab-title bar, floating preferences popover, and non-activating click-through `420ms` tooltips & `2.2s` toasts.
- **Dual-Cursor Isolation & Tailscale Remote Support**:
  - Local Windows Child Session gives AI agents their own cursor, keyboard, and focus with zero VM overhead;
  - Remote card natively parses **Tailscale `IP:port` / `[IPv6]:port` / MagicDNS** and runs a **non-blocking async TCP reachability probe** (1500ms budget shared across dual-stack addresses, capped at 4 concurrent threads).
- **System Tray Control Center**: One-click minimize-to-tray (releases D2D surfaces and kills `TIMER_MINI_HUD` while hidden), synchronous right-click 280px control-center popover (Show / Mini / Read-Only / Ghost / Theme / New Tab / Restart / Exit), and `TaskbarCreated` auto-recovery after Explorer restarts.
- **Tab Ergonomics & Shortcuts**:
  - Tabs: `Ctrl+T` new, `Ctrl+W` close, `Ctrl+Shift+T` reopen & reconnect, `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle, `Ctrl+1..9` jump (protects active RDP sessions and native `EDIT` shortcuts);
  - Global hotkeys: `Ctrl+Alt+P` show/tray, `Ctrl+Alt+M` Mini PiP, `Ctrl+Alt+L` Read-Only lock, `Ctrl+Alt+G` Ghost click-through (with `MOD_NOREPEAT` and conflict-lockout guard);
  - Close-to-New-Page enabled by default: first `×` logs off asynchronously to New Page (`5 ms`), second `×` or tray Exit closes cleanly (`6 ms`).
- **Hardened Core**:
  - Case-preserving `O(log S + log K)` `IniStore` with single-handle safe reload, cross-process `Local\PipDesktopIniLock` atomic merge-save, and stale `.tmp` cleanup;
  - Non-blocking async `WTSLogoffSession` and deferred COM teardown queue;
  - Localized RDP disconnect reasons and built-in environment diagnostics.

> **Windows Home Edition Note**: Local Child Sessions require Windows 10/11 Pro, Enterprise, or Education. Home Edition users can still use PipDesktop as a client to connect to remote Pro/VM/Tailscale hosts.

---

## Companion Web Showcase

See [`..\pip-desktop-web`](../pip-desktop-web/index.html) for an offline-capable interactive showcase with a dual-cursor simulator, tray popover demo, benchmark charts, and `PipDesktop.ini` / CLI generator.

---

## Build from Source

Uses the `x86_64-pc-windows-gnu` Rust toolchain (configured in `build.ps1`) with zero third-party crates:

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

Output binary: `dist\PipDesktop.exe`.

### CLI Usage & Self-Test

```powershell
# Launch a saved profile or remote Tailscale host:port directly
.\dist\PipDesktop.exe --profile VM1 --autoconnect --mini
.\dist\PipDesktop.exe --host 100.88.12.34:13389 --user alice --res 3 --autoconnect

# Run automated offline self-test
.\dist\PipDesktop.exe --self-test selftest.log
```

---

## License

[MIT License](LICENSE)
