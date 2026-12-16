<div align="center">

<img src="./assets/banner.svg" alt="cyber-island v2.0.0 banner" width="100%" />

<br /><br />

[![Rust](https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=white)](#)
[![Windows 10 & 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4?style=flat-square&logo=windows&logoColor=white)](#)
[![Zero Electron](https://img.shields.io/badge/Electron-0%25-6ee7b7?style=flat-square)](#)
[![52 Native Features](https://img.shields.io/badge/features-52%20native-f4a8bc?style=flat-square)](#52-built-in-native-features)
[![8 OLED Themes](https://img.shields.io/badge/themes-8%20OLED-5eead4?style=flat-square)](#design--performance-v210)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](./LICENSE)
[![Author](https://img.shields.io/badge/by-cyberpsychodev-a855f7?style=flat-square)](https://github.com/cyberpsychodev)

**Ultra-fast native Rust Dynamic Island HUD for Windows 10 & 11 — minimal matte-obsidian UI, 120 FPS spring physics, `Ctrl+K` command palette & calculator, live CPU/RAM/Network/Disk telemetry, Color Picker, Scratchpad, Pomodoro & Stopwatch, and 40 native Win32 features in a `< 1 MB` single `.exe` — by [cyberpsychodev](https://github.com/cyberpsychodev).**

</div>

---

## Design & Performance (v2.1.0)

No bloated 200 MB Electron shell. No noisy neon cyberpunk clutter.
**`cyber-island v2.1`** uses a **zero-allocation persistent-DIB rendering pipeline** + **off-thread Win32 telemetry worker** + **in-memory glyph cache**, delivering butter-smooth 120+ FPS springs with minimal RAM and `< 0.1%` idle CPU.

- **8 High-Contrast OLED-Matte Themes:** `Rift Rose`, `Obsidian Gold`, `Arctic Ice`, `Emerald Mist`, `Monochrome`, `Iris Dusk`, `Crimson Ash`, `Cobalt Sand`
- **Global Hotkeys:** `Ctrl+Alt+Space` (Expand/Collapse) · `Ctrl+Alt+K` (Instant Command Palette & Calculator) · `Ctrl+Alt+T` (Pin ANY Active Window Always-On-Top)
- **Live Core Audio Volume Bar (`IAudioEndpointVolume`)**, **CapsLock HUD Toast**, **Non-Blocking Live Weather**, **Quick App Launcher** (`discord`, `spotify`, `chrome`, `vscode`, `explorer`, `calc`), **Timer Presets** (`1m/5m/15m/25m/45m`), **Empty Recycle Bin**, **Local LAN IP Copy**, **Opacity Control**, and **Persistent Clipboard Vault**.

---

## 52 Built-In Native Features

### Core HUD & Motion
1. **120 FPS Critically-Damped Spring Physics** (`Compact`, `Hover`, `Toast`, `Eyedropper`, `Expanded`, `Hidden`)
2. **True Per-Pixel Alpha Layered Window** (`UpdateLayeredWindow` on Windows 10 & 11, hidden from Taskbar & Alt-Tab)
3. **Per-Monitor V2 DPI Awareness** (`SetProcessDpiAwarenessContext`) for crisp rendering at 100%–200% scaling
4. **Smart Click-Outside Auto-Collapse** — Clicking anywhere outside the expanded island smoothly collapses it back to the pill
5. **Magnetic Drag-to-Reposition** — Drag horizontally along the top edge; snaps magnetically to center within ±18px
6. **Eco Mode (30 FPS vs 120 FPS)** — Toggleable low-power refresh rate to save battery & GPU/CPU cycles
7. **5 Refined Matte-Obsidian Themes** — `Rift Rose`, `Obsidian Gold`, `Mint Slate`, `Monochrome`, `Iris Dusk`
8. **Vector Sliding Pill Toggle Switches** — Clean animated-style ON/OFF switches in the Settings panel

### Command Palette, Tools & Productivity
9. **`Ctrl+K` / `/` Command Palette** — Search and execute any tool directly from the expanded header
10. **Built-In Instant Calculator (`= <expr>`)** — Type `= (1920 * 1080) / 1000` in the search bar and press Enter to copy
11. **Starred / Pinned Quick Tools (`★`)** — Star your top 4 favorite tools to pin them directly onto the Overview strip
12. **Screen Color Picker / Eyedropper (`GetPixel`)** — Live `#RRGGBB` + RGB swatch under your cursor; click anywhere on screen to copy hex
13. **Built-In Sticky Scratchpad (`Vault → Scratchpad`)** — Click to type instant persistent notes saved to `%APPDATA%\cyber-island\notes.txt`
14. **Native Clipboard Vault (`WM_CLIPBOARDUPDATE`)** — Automatically captures your last 5 copied text snippets with 1-click restore
15. **Quick Glyphs Bar** — 1-click copy for `→`, `✓`, `★`, `•`, `—`, `⌘`, `°`, `©`
16. **Pomodoro Focus Timer** — 25m focus countdown visible even in the compact pill (`Start/Pause`, `+5m`, `Reset`)
17. **Precision Stopwatch with Lap Recorder** — `MM:SS.d` stopwatch with live lap history
18. **Keep Awake / Caffeine Mode (`SetThreadExecutionState`)** — Prevents Windows sleep & display timeout during long tasks
19. **Do Not Disturb (DND)** — Silences floating clipboard & volume toasts
20. **Quick System Power & Tool Launchers** — 1-click `Screen Snip (Win+Shift+S)`, `Terminal`, `Task Manager`, `Windows Settings`, `Sleep PC`, and `Lock Screen`

### Live System Telemetry & Media
21. **Real-Time CPU % + Smooth Area-Fill Gradient Curve** (`GetSystemTimes` 30-sample history)
22. **Real-Time Network Download / Upload Speed (`↓ MB/s · ↑ KB/s`)** via native Win32 `GetIfTable2`
23. **Real-Time RAM Usage (GB + Progress Track)** via `GlobalMemoryStatusEx`
24. **Live `C:\` Disk Free Space Monitor** via `GetDiskFreeSpaceExW`
25. **Battery % + AC Charging Status & Low-Battery Alert** via `GetSystemPowerStatus`
26. **Media Transport Controls** (`Prev`, `Play / II`, `Next`) + active media window detection (Spotify, YouTube, VLC, SoundCloud, Tidal)
27. **Live Animated Media Equalizer Bars**
28. **Mouse-Wheel Master Volume Control** (scroll directly on the pill) + **Middle-Click Mute**
29. **Active Foreground App Awareness** (`GetForegroundWindow`)
30. **World Clock / Dual Timezone Chip** (`UTC`, `London`, `Berlin`, `Istanbul`, `New York`, `Tokyo`)
31. **Precision Clock (`HH:MM` / `HH:MM:SS`), Date & Live System Uptime (`GetTickCount64`)**
32. **Session Stats Tracker** (vaulted clips & completed focus sessions)

### Windows Integration & Persistence
33. **Smart Fullscreen Gaming / Video Auto-Hide**
34. **Global Hotkey (`Ctrl + Alt + Space`)** (`RegisterHotKey`)
35. **Multi-Monitor Enumeration & Switching** (`EnumDisplayMonitors`)
36. **Windows System Tray Icon & Right-Click Menu** (`Shell_NotifyIconW`)
37. **Run at Windows Startup Toggle** (`HKCU\...\Run` Registry, no UAC admin needed)
38. **Persistent JSON Configuration** (`%APPDATA%\cyber-island\config.json`)
39. **CLI Version Flag (`--version`)** for scripting & CI verification
40. **Zero External Runtime Dependencies** — Single `< 1 MB` statically linked native `.exe`

---

## Download & Run

Download **`cyber-island-v2.1.0-win-x64.exe`** from [Releases](https://github.com/cyberpsychodev/cyber-island/releases) and double-click to launch!

Or build from source:
```bash
git clone https://github.com/cyberpsychodev/cyber-island.git
cd cyber-island
cargo test
cargo build --release
.\target\release\cyber-island.exe
```

---

## License

MIT © 2026 [cyberpsychodev](https://github.com/cyberpsychodev)
