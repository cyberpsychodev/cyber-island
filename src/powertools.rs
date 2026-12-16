//! v2.1.0 Power Tools:
//! - Pin ANY active window Always-On-Top (`Ctrl+Alt+T`)
//! - CapsLock live state detector (`GetKeyState`)
//! - Empty Windows Recycle Bin (`SHEmptyRecycleBinW`)
//! - Local LAN IP resolver (`UdpSocket` zero-network-traffic trick)
//! - Non-blocking background live Weather fetcher (`wttr.in`)
//! - Quick App Launchers (Discord, Chrome, Spotify, VS Code, Explorer, Calculator, Notepad)

use std::net::UdpSocket;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL};
use windows_sys::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongW, GetWindowTextW, SetWindowPos, GWL_EXSTYLE,
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_TOPMOST,
};

/// Toggle Always-On-Top for whatever window is currently focused (excluding the island itself).
/// Returns `Some((window_title, now_pinned))`.
pub fn toggle_pin_active_window(own_hwnd: HWND) -> Option<(String, bool)> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || fg == own_hwnd {
            return None;
        }
        let ex = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
        let was_top = (ex & WS_EX_TOPMOST) != 0;
        let target = if was_top { HWND_NOTOPMOST } else { HWND_TOPMOST };
        SetWindowPos(fg, target, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);

        let mut buf = [0u16; 128];
        let len = GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32);
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
                .rsplit(" - ")
                .next()
                .unwrap_or("Window")
                .trim()
                .to_string()
        } else {
            String::from("Active Window")
        };
        Some((title, !was_top))
    }
}

/// Read current Caps Lock toggle state.
pub fn is_caps_lock_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL as i32) & 1) != 0 }
}

/// Silently empty the Windows Recycle Bin.
pub fn empty_recycle_bin() -> bool {
    unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        ) == 0
    }
}

/// Resolve primary local LAN IPv4 address instantaneously without sending any packets.
pub fn local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    String::from("127.0.0.1")
}

/// Spawn a lightweight background thread that fetches concise local weather (`11°C · Clear`)
/// every 15 minutes using Windows built-in `curl.exe` (zero extra Rust crates!).
pub fn start_weather_watcher() -> Arc<Mutex<Option<String>>> {
    let slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let worker = Arc::clone(&slot);
    std::thread::spawn(move || loop {
        if let Ok(output) = Command::new("curl.exe")
            .args(["-s", "--max-time", "4", "https://wttr.in/?format=%t+%C"])
            .output()
        {
            if output.status.success() {
                let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let clean = raw
                    .replace('+', "")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !clean.is_empty() && clean.len() <= 32 && !clean.contains('<') {
                    if let Ok(mut guard) = worker.lock() {
                        *guard = Some(clean);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(900));
    });
    slot
}

pub struct QuickApp {
    pub id: &'static str,
    pub label: &'static str,
    pub sub: &'static str,
}

pub const QUICK_APPS: [QuickApp; 6] = [
    QuickApp { id: "app:explorer", label: "File Explorer", sub: "Open folders" },
    QuickApp { id: "app:chrome", label: "Browser", sub: "Open Chrome / Edge" },
    QuickApp { id: "app:discord", label: "Discord", sub: "Launch Discord" },
    QuickApp { id: "app:spotify", label: "Spotify", sub: "Launch music" },
    QuickApp { id: "app:vscode", label: "VS Code", sub: "Open code editor" },
    QuickApp { id: "app:calc", label: "Calculator", sub: "Windows Calc" },
];

pub fn launch_quick_app(id: &str) -> bool {
    match id {
        "app:explorer" => Command::new("explorer.exe").spawn().is_ok(),
        "app:calc" => Command::new("calc.exe").spawn().is_ok(),
        "app:chrome" => {
            Command::new("cmd").args(["/C", "start", "chrome"]).spawn().is_ok()
                || Command::new("cmd").args(["/C", "start", "msedge"]).spawn().is_ok()
        }
        "app:discord" => Command::new("cmd").args(["/C", "start", "discord://"]).spawn().is_ok(),
        "app:spotify" => Command::new("cmd").args(["/C", "start", "spotify:"]).spawn().is_ok(),
        "app:vscode" => Command::new("cmd").args(["/C", "start", "code"]).spawn().is_ok(),
        _ => false,
    }
}
