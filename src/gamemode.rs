//! Smart Game Sleep Mode Detector + Live Network Ping + Direct Desktop PNG Screenshot.
//!
//! Game Sleep Detector combines:
//! 1) Windows Shell `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN`)
//! 2) Foreground process executable path check (Steam, Riot Games, Epic, Valorant, LoL, CS2, GTA, etc.)
//! 3) True borderless fullscreen detection (excluding normal maximized windows & browsers/IDEs)
//!
//! When a game is active, cyber-island hides completely and halts its render timer for 0.0% FPS/CPU impact,
//! then automatically wakes up the moment you exit or Alt-Tab out of the game!

use image::{ImageBuffer, Rgba};
use std::mem::{size_of, zeroed};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, SM_CXSCREEN, SM_CYSCREEN,
};

const GAME_PATH_MARKERS: [&str; 16] = [
    "\\steamapps\\common\\",
    "\\riot games\\",
    "\\epic games\\",
    "\\ubisoft game launcher\\",
    "\\ea games\\",
    "\\battlenet\\",
    "valorant",
    "league of legends",
    "cs2.exe",
    "csgo.exe",
    "fortniteclient",
    "r5apex",
    "gta5",
    "cyberpunk2077",
    "eldenring",
    "overwatch",
];

const NON_GAME_PROCESSES: [&str; 10] = [
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "code.exe",
    "discord.exe",
    "spotify.exe",
    "explorer.exe",
    "cyber-island.exe",
];

/// Read executable full path of a window's owning process.
pub fn foreground_process_path(hwnd: HWND) -> Option<String> {
    if hwnd.is_null() {
        return None;
    }
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok != 0 && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

/// Detect whether the user is currently inside an active game.
/// Returns `Some(game_name)` if gaming, `None` otherwise.
pub fn detect_active_game(own_hwnd: HWND, borderless_fullscreen: bool) -> Option<String> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() || fg == own_hwnd {
        return None;
    }

    let proc_path = foreground_process_path(fg).unwrap_or_default();
    let lower_path = proc_path.to_lowercase();
    let exe_name = lower_path
        .rsplit('\\')
        .next()
        .unwrap_or("")
        .to_string();

    if NON_GAME_PROCESSES.iter().any(|&p| p == exe_name) {
        return None;
    }

    // 1. Direct3D exclusive fullscreen via official Windows Shell API
    let mut state: i32 = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } == 0
        && state == QUNS_RUNNING_D3D_FULL_SCREEN
    {
        return Some(clean_exe_label(&exe_name));
    }

    // 2. Known game install path / executable match (catches Borderless Windowed games too!)
    if GAME_PATH_MARKERS.iter().any(|&m| lower_path.contains(m)) {
        return Some(clean_exe_label(&exe_name));
    }

    // 3. Borderless fullscreen non-browser app + QUNS_BUSY
    if borderless_fullscreen && state == QUNS_BUSY && !exe_name.is_empty() {
        return Some(clean_exe_label(&exe_name));
    }

    None
}

fn clean_exe_label(exe: &str) -> String {
    let base = exe.trim_end_matches(".exe");
    if base.is_empty() {
        "Game".to_string()
    } else {
        base.to_string()
    }
}

/// Background non-blocking network latency (Ping RTT to 1.1.1.1:443) watcher.
pub fn start_ping_watcher() -> Arc<Mutex<Option<u32>>> {
    let slot: Arc<Mutex<Option<u32>>> = Arc::new(Mutex::new(None));
    let worker = Arc::clone(&slot);
    std::thread::spawn(move || {
        let addr: SocketAddr = "1.1.1.1:443".parse().unwrap();
        loop {
            let t0 = Instant::now();
            let rtt = match TcpStream::connect_timeout(&addr, Duration::from_millis(1200)) {
                Ok(_) => Some(t0.elapsed().as_millis().clamp(1, 999) as u32),
                Err(_) => None,
            };
            if let Ok(mut guard) = worker.lock() {
                *guard = rtt;
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
    slot
}

/// Capture the entire primary monitor directly to `Desktop\cyber-snap-YYYYMMDD-HHMMSS.png`.
pub fn capture_desktop_png() -> Option<String> {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let hbm = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, hbm);
        BitBlt(mem_dc, 0, 0, w, h, screen_dc, 0, 0, SRCCOPY);

        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let ok = GetDIBits(
            mem_dc,
            hbm,
            0,
            h as u32,
            bgra.as_mut_ptr() as *mut core::ffi::c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        ) != 0;

        SelectObject(mem_dc, old);
        DeleteObject(hbm);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if !ok {
            return None;
        }

        // Convert BGRA -> RGBA
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }

        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w as u32, h as u32, bgra)?;
        let mut st = zeroed();
        GetLocalTime(&mut st);
        let filename = format!(
            "cyber-snap-{:04}{:02}{:02}-{:02}{:02}{:02}.png",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        );
        let desktop = std::env::var("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Desktop"))
            .unwrap_or_else(|_| std::env::temp_dir());
        let out_path = desktop.join(&filename);
        img.save(&out_path).ok()?;
        Some(filename)
    }
}
