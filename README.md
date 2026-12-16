<div align="center">

<img src="./assets/banner.svg" alt="cyber-island banner" width="100%" />

<br /><br />

[![Rust](https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=white)](#)
[![Windows 10 & 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4?style=flat-square&logo=windows&logoColor=white)](#)
[![Zero Electron](https://img.shields.io/badge/Electron-0%25-05ffa1?style=flat-square)](#)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](./LICENSE)
[![Author](https://img.shields.io/badge/by-cyberpsychodev-ff2a6d?style=flat-square)](https://github.com/cyberpsychodev)

**Ultra-fast native Rust Dynamic Island HUD for Windows 10 & 11 — 120 FPS spring physics, true per-pixel alpha glassmorphism, zero Electron, and 20 built-in power features — by [cyberpsychodev](https://github.com/cyberpsychodev).**

</div>

---

## Why cyber-island?

Most desktop HUDs bundle a 200 MB Electron/Chromium runtime that eats 300 MB of RAM in the background. **`cyber-island`** is written in **100% native Rust** directly against the Win32 Layered Window API (`UpdateLayeredWindow` + `tiny-skia` + `fontdue`):

- **Tiny single `.exe`** (~1–2 MB, zero DLLs, zero runtime installers)
- **< 10ms cold start** and **< 1% idle CPU**
- **True per-pixel alpha transparency** on **Windows 10 AND Windows 11**
- **120 FPS critically-damped harmonic spring physics** for authentic elastic morphing

---

## 20 Built-In Features

1. **120 FPS Critically-Damped Spring Physics** — Silky elastic morphing between `Compact`, `Hover`, `Toast`, `Expanded`, and `Hidden` states.
2. **True Per-Pixel Alpha Layered Window** — Borderless always-on-top rounded glass pill (`WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`), hidden from Taskbar & Alt-Tab.
3. **Media Playback Controls** — Native Win32 Play/Pause, Next, and Previous track controls + automatic media window title detection (Spotify, YouTube, VLC, SoundCloud, Tidal).
4. **Live Animated Audio Spectrum Visualizer** — Reactive equalizer bars inside both the compact pill and expanded Media Deck.
5. **Real-Time CPU Telemetry & 30-Sample Sparkline** — Native Win32 `GetSystemTimes` delta tracking with a live glowing sparkline graph.
6. **Real-Time RAM Telemetry & Usage Bar** — Native `GlobalMemoryStatusEx` displaying used/total GB and live load bar.
7. **Battery & AC Charging Indicator** — Native `GetSystemPowerStatus` showing battery %, charging indicator (`+`), low-battery alert color, and desktop AC mode.
8. **Mouse-Wheel Volume Control & Mute** — Scroll directly over the island to raise/lower Windows master volume, or middle-click to mute with instant Toast OSD.
9. **Active Foreground App Awareness** — Detects your currently focused window cleanly.
10. **Smart Fullscreen Auto-Hide (Gaming / Video Mode)** — Automatically hides the island whenever a fullscreen game or video covers the monitor.
11. **Built-In Pomodoro / Focus Timer** — Start/Pause/`+5m`/Reset 25-minute focus sessions; live countdown stays visible right inside the compact pill.
12. **Native Clipboard Vault (`WM_CLIPBOARDUPDATE`)** — Automatically captures your last 5 copied text snippets with a live `"Copied to Vault"` toast and 1-click re-copy.
13. **Quick Action Dock** — 1-click `Focus`, `Snip (Win+Shift+S)`, `Terminal`, `Mute`, `Lock Screen`, and `Monitor Switch`.
14. **Global Hotkey (`Ctrl + Alt + Space`)** — Expand or collapse the island from anywhere in Windows.
15. **Precision Clock, Date & System Uptime** — Toggleable `HH:MM` / `HH:MM:SS` clock plus live `GetTickCount64` system uptime.
16. **Multi-Monitor Support (`EnumDisplayMonitors`)** — Move the island across any connected display with 1 click.
17. **5 Built-In Frosted-Glass Themes** — `Cyberpsychosis` (Cyan/Crimson), `Obsidian Glass`, `Emerald Matrix`, `Solar Amber`, and `Glacial Violet`.
18. **Windows System Tray Icon & Context Menu** — Full tray integration (`Shell_NotifyIconW`) for quick toggling and clean exit.
19. **Run at Windows Startup Toggle** — Native `HKCU\...\Run` Registry integration (no admin/UAC required).
20. **Persistent Config & Magnetic Drag-to-Reposition** — Drag the island horizontally (magnetically snaps back to top-center within ±18px) and auto-saves settings to `%APPDATA%\cyber-island\config.json`.

---

## Quick Start

### Download Pre-Built Windows `.exe`
Download **`cyber-island-v1.0.0-win-x64.exe`** from [Releases](https://github.com/cyberpsychodev/cyber-island/releases) and double-click to launch!

### Build From Source
```bash
git clone https://github.com/cyberpsychodev/cyber-island.git
cd cyber-island
cargo test
cargo build --release
.\target\release\cyber-island.exe
```

### Controls
| Input | Action |
|---|---|
| **Hover** | Subtle elastic glance expansion |
| **Left Click** | Expand interactive HUD |
| **Drag Horizontally** | Reposition along top edge (snaps to center) |
| **Mouse Wheel** | Master Volume Up / Down |
| **Middle Click** | Mute / Unmute Audio |
| **Right Click** | Quick Context Menu |
| **`Ctrl + Alt + Space`** | Global Expand / Collapse Hotkey |

---

## License

MIT © 2026 [cyberpsychodev](https://github.com/cyberpsychodev)
