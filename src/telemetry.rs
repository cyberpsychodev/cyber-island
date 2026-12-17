//! Native zero-dependency Win32 system telemetry:
//! - CPU usage % + 30-sample rolling sparkline (GetSystemTimes)
//! - RAM used / total GB + % (GlobalMemoryStatusEx)
//! - Battery % + AC charging state (GetSystemPowerStatus)
//! - Active foreground window & media player title detection (EnumWindows / GetForegroundWindow)
//! - Smart fullscreen gaming/video auto-hide detector (GetWindowRect vs GetMonitorInfoW)
//! - Multi-monitor enumeration (EnumDisplayMonitors)
//! - System clock + date + uptime (GetLocalTime / GetTickCount64)

use crate::extras::{format_world_clock, sample_disk_c, NetworkSampler};
use crate::gamemode::detect_active_game;
use std::collections::VecDeque;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::{BOOL, FILETIME, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
    IsWindowVisible, IsZoomed, GWL_STYLE, WS_CAPTION,
};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[allow(dead_code)]
impl MonitorRect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub cpu_percent: f32,
    pub cpu_history: Vec<f32>,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_free_gb: f32,
    pub disk_total_gb: f32,
    pub disk_used_pct: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub net_history: Vec<f32>,
    pub world_tz_label: String,
    pub world_tz_time: String,
    pub battery_percent: Option<u8>,
    pub is_charging: bool,
    pub time_str: String,
    pub time_sec_str: String,
    pub date_str: String,
    pub uptime_str: String,
    pub active_app: String,
    pub media_title: Option<String>,
    pub fullscreen_active: bool,
    pub active_game: Option<String>,
    pub process_count: usize,
}

pub struct TelemetryCollector {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    cpu_ring: VecDeque<f32>,
    net_ring: VecDeque<f32>,
    net_sampler: NetworkSampler,
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_window_title(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
}

unsafe extern "system" fn enum_media_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let title = read_window_title(hwnd);
    if title.is_empty() {
        return 1;
    }
    let lower = title.to_lowercase();
    let is_media = lower.contains("spotify")
        || lower.contains("youtube")
        || lower.contains("soundcloud")
        || lower.contains("vlc media")
        || lower.contains("apple music")
        || lower.contains("foobar2000")
        || lower.contains("tidal");

    if is_media {
        let out = &mut *(lparam as *mut Option<String>);
        // Strip trailing browser/app suffix for cleaner track display
        let cleaned = title
            .replace(" - YouTube - Google Chrome", "")
            .replace(" - YouTube - Microsoft Edge", "")
            .replace(" - YouTube - Brave", "")
            .replace(" - YouTube", "")
            .replace(" - VLC media player", "");
        *out = Some(cleaned);
        return 0; // stop at first detected media window
    }
    1
}

unsafe extern "system" fn enum_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam as *mut Vec<MonitorRect>);
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(hmon, &mut info) != 0 {
        list.push(MonitorRect {
            left: info.rcMonitor.left,
            top: info.rcMonitor.top,
            right: info.rcMonitor.right,
            bottom: info.rcMonitor.bottom,
        });
    }
    1
}

pub fn enumerate_monitors() -> Vec<MonitorRect> {
    let mut monitors: Vec<MonitorRect> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_monitors_proc),
            &mut monitors as *mut Vec<MonitorRect> as LPARAM,
        );
    }
    if monitors.is_empty() {
        monitors.push(MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        });
    }
    monitors
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut idle: FILETIME = unsafe { zeroed() };
        let mut kernel: FILETIME = unsafe { zeroed() };
        let mut user: FILETIME = unsafe { zeroed() };
        unsafe {
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
        }
        let mut ring = VecDeque::with_capacity(32);
        let mut net_ring = VecDeque::with_capacity(32);
        for _ in 0..30 {
            ring.push_back(0.0);
            net_ring.push_back(0.0);
        }
        Self {
            prev_idle: ft_to_u64(idle),
            prev_kernel: ft_to_u64(kernel),
            prev_user: ft_to_u64(user),
            cpu_ring: ring,
            net_ring,
            net_sampler: NetworkSampler::new(),
        }
    }

    pub fn sample(&mut self, own_hwnd: HWND, tz_index: usize) -> SystemSnapshot {
        // 1. CPU delta
        let mut idle_ft: FILETIME = unsafe { zeroed() };
        let mut kernel_ft: FILETIME = unsafe { zeroed() };
        let mut user_ft: FILETIME = unsafe { zeroed() };
        unsafe {
            GetSystemTimes(&mut idle_ft, &mut kernel_ft, &mut user_ft);
        }
        let idle = ft_to_u64(idle_ft);
        let kernel = ft_to_u64(kernel_ft);
        let user = ft_to_u64(user_ft);

        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_kernel = kernel.saturating_sub(self.prev_kernel);
        let d_user = user.saturating_sub(self.prev_user);
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;

        let total = d_kernel + d_user;
        let cpu_percent = if total > 0 {
            (((total.saturating_sub(d_idle)) as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };
        if self.cpu_ring.len() >= 30 {
            self.cpu_ring.pop_front();
        }
        self.cpu_ring.push_back(cpu_percent);

        // 2. RAM status
        let mut mem: MEMORYSTATUSEX = unsafe { zeroed() };
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        unsafe {
            GlobalMemoryStatusEx(&mut mem);
        }
        let total_gb = mem.ullTotalPhys as f32 / (1024.0 * 1024.0 * 1024.0);
        let avail_gb = mem.ullAvailPhys as f32 / (1024.0 * 1024.0 * 1024.0);
        let used_gb = (total_gb - avail_gb).max(0.0);

        // 3. Battery status
        let mut pwr: SYSTEM_POWER_STATUS = unsafe { zeroed() };
        unsafe {
            GetSystemPowerStatus(&mut pwr);
        }
        let battery_percent = if pwr.BatteryLifePercent <= 100 && pwr.BatteryFlag != 128 {
            Some(pwr.BatteryLifePercent)
        } else {
            None
        };
        let is_charging = pwr.ACLineStatus == 1;

        // 4. Local clock & uptime
        let mut st = unsafe { zeroed() };
        unsafe {
            GetLocalTime(&mut st);
        }
        let time_str = format!("{:02}:{:02}", st.wHour, st.wMinute);
        let time_sec_str = format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond);
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let mon = months.get((st.wMonth as usize).saturating_sub(1)).copied().unwrap_or("Jan");
        let date_str = format!("{} {:02}, {}", mon, st.wDay, st.wYear);

        let up_secs = unsafe { GetTickCount64() } / 1000;
        let up_h = up_secs / 3600;
        let up_m = (up_secs % 3600) / 60;
        let uptime_str = format!("{}h {:02}m", up_h, up_m);

        // 5. Foreground window + fullscreen detection
        let fg = unsafe { GetForegroundWindow() };
        let mut active_app = String::from("Desktop");
        let mut fullscreen_active = false;
        if !fg.is_null() && fg != own_hwnd {
            let title = read_window_title(fg);
            if !title.is_empty() {
                active_app = title
                    .rsplit(" - ")
                    .next()
                    .unwrap_or(&title)
                    .chars()
                    .take(26)
                    .collect();
            }
            // True fullscreen detection only (games/videos): must NOT be a normal maximized window
            // with a title bar (WS_CAPTION) or IsZoomed == 1.
            let style = unsafe { GetWindowLongW(fg, GWL_STYLE) } as u32;
            let is_maximized = unsafe { IsZoomed(fg) } != 0;
            let has_caption = (style & WS_CAPTION) == WS_CAPTION;
            if !title.is_empty() && title != "Program Manager" && !is_maximized && !has_caption {
                let mut wrect: RECT = unsafe { zeroed() };
                if unsafe { GetWindowRect(fg, &mut wrect) } != 0 {
                    let hmon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
                    let mut minfo: MONITORINFO = unsafe { zeroed() };
                    minfo.cbSize = size_of::<MONITORINFO>() as u32;
                    if unsafe { GetMonitorInfoW(hmon, &mut minfo) } != 0 {
                        let m = minfo.rcMonitor;
                        if wrect.left <= m.left
                            && wrect.top <= m.top
                            && wrect.right >= m.right
                            && wrect.bottom >= m.bottom
                        {
                            fullscreen_active = true;
                        }
                    }
                }
            }
        }

        // 6. Media window detection
        let mut media_title: Option<String> = None;
        unsafe {
            EnumWindows(
                Some(enum_media_proc),
                &mut media_title as *mut Option<String> as LPARAM,
            );
        }

        // 7. Network throughput, Disk C:\ space, and World Clock
        let (net_down_kbps, net_up_kbps) = self.net_sampler.sample();
        let net_norm = ((net_down_kbps + net_up_kbps) / 50.0).clamp(0.0, 100.0);
        if self.net_ring.len() >= 30 {
            self.net_ring.pop_front();
        }
        self.net_ring.push_back(net_norm);
        let (disk_free_gb, disk_total_gb, disk_used_pct) = sample_disk_c();
        let (world_tz_label, world_tz_time) = format_world_clock(tz_index);
        let active_game = detect_active_game(own_hwnd, fullscreen_active);

        // Live active OS process count via K32EnumProcesses
        let mut pids = [0u32; 1024];
        let mut bytes_returned: u32 = 0;
        let process_count = if unsafe {
            K32EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * size_of::<u32>()) as u32,
                &mut bytes_returned,
            )
        } != 0
        {
            (bytes_returned as usize) / size_of::<u32>()
        } else {
            0
        };

        SystemSnapshot {
            cpu_percent,
            cpu_history: self.cpu_ring.iter().copied().collect(),
            ram_percent: mem.dwMemoryLoad as f32,
            ram_used_gb: used_gb,
            ram_total_gb: total_gb,
            disk_free_gb,
            disk_total_gb,
            disk_used_pct,
            net_down_kbps,
            net_up_kbps,
            net_history: self.net_ring.iter().copied().collect(),
            world_tz_label,
            world_tz_time,
            battery_percent,
            is_charging,
            time_str,
            time_sec_str,
            date_str,
            uptime_str,
            active_app,
            media_title,
            fullscreen_active,
            active_game,
            process_count,
        }
    }
}
