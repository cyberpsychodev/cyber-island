//! v2.0.0 Native Power Modules:
//! - Instant math expression evaluator (`= 1920 * 1080`)
//! - Precision Stopwatch with lap history
//! - World Clock secondary timezone helper
//! - Native Win32 Screen Color Picker / Eyedropper (`GetPixel`)
//! - Native Win32 Keep-Awake / Caffeine (`SetThreadExecutionState`)
//! - Native Win32 Disk Free Space (`GetDiskFreeSpaceExW`)
//! - Native Win32 Network Throughput (`GetIfTable2` via iphlpapi)
//! - Quick System Launchers (Task Manager, Windows Settings, Sleep)

use std::mem::zeroed;
use std::process::Command;
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTime;

/// World clock preset zones: (Label, UTC offset in hours).
pub const WORLD_ZONES: [(&str, i32); 6] = [
    ("UTC", 0),
    ("London", 0),
    ("Berlin", 1),
    ("Istanbul", 3),
    ("New York", -5),
    ("Tokyo", 9),
];

pub fn format_world_clock(tz_index: usize) -> (String, String) {
    let (label, offset) = WORLD_ZONES[tz_index % WORLD_ZONES.len()];
    let mut st = unsafe { zeroed() };
    unsafe {
        GetSystemTime(&mut st);
    }
    let total_mins = (st.wHour as i32) * 60 + (st.wMinute as i32) + offset * 60;
    let wrapped = total_mins.rem_euclid(24 * 60);
    let h = wrapped / 60;
    let m = wrapped % 60;
    (label.to_string(), format!("{:02}:{:02}", h, m))
}

/// Enable or disable Windows Keep-Awake (Caffeine mode).
pub fn apply_keep_awake(enable: bool) {
    unsafe {
        if enable {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        } else {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

/// Read live RGB pixel under screen coordinates (x, y) -> (r, g, b, "#RRGGBB").
pub fn sample_screen_color(x: i32, y: i32) -> (u8, u8, u8, String) {
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let colorref = GetPixel(dc, x, y);
        ReleaseDC(std::ptr::null_mut(), dc);
        let r = (colorref & 0xFF) as u8;
        let g = ((colorref >> 8) & 0xFF) as u8;
        let b = ((colorref >> 16) & 0xFF) as u8;
        (r, g, b, format!("#{:02X}{:02X}{:02X}", r, g, b))
    }
}

/// Query free and total GB on the primary `C:\` drive natively.
pub fn sample_disk_c() -> (f32, f32, f32) {
    let wide: Vec<u16> = "C:\\\0".encode_utf16().collect();
    let mut avail: u64 = 0;
    let mut total: u64 = 0;
    let mut free: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok == 0 || total == 0 {
        return (0.0, 0.0, 0.0);
    }
    let gb = 1024.0 * 1024.0 * 1024.0;
    let total_gb = total as f32 / gb;
    let free_gb = avail as f32 / gb;
    let used_pct = ((total.saturating_sub(avail)) as f64 / total as f64 * 100.0) as f32;
    (free_gb, total_gb, used_pct)
}

/// Native Win32 network throughput sampler using `GetIfTable2`.
pub struct NetworkSampler {
    prev_in: u64,
    prev_out: u64,
    prev_time: Instant,
}

impl NetworkSampler {
    pub fn new() -> Self {
        let (rx, tx) = read_total_net_bytes();
        Self {
            prev_in: rx,
            prev_out: tx,
            prev_time: Instant::now(),
        }
    }

    /// Returns `(down_kbps, up_kbps)`.
    pub fn sample(&mut self) -> (f32, f32) {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.1);
        let (rx, tx) = read_total_net_bytes();
        let d_rx = rx.saturating_sub(self.prev_in);
        let d_tx = tx.saturating_sub(self.prev_out);
        self.prev_in = rx;
        self.prev_out = tx;
        self.prev_time = now;

        let down_kbps = (d_rx as f64 / 1024.0 / dt) as f32;
        let up_kbps = (d_tx as f64 / 1024.0 / dt) as f32;
        (down_kbps, up_kbps)
    }
}

fn read_total_net_bytes() -> (u64, u64) {
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr) != 0 || table_ptr.is_null() {
            return (0, 0);
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows_ptr = (*table_ptr).Table.as_ptr();
        let mut total_in: u64 = 0;
        let mut total_out: u64 = 0;
        for i in 0..count {
            let row = &*rows_ptr.add(i);
            // Skip software loopback (Type 24) and disconnected adapters (OperStatus != 1)
            if row.Type != 24 && row.OperStatus == 1 {
                total_in = total_in.saturating_add(row.InOctets);
                total_out = total_out.saturating_add(row.OutOctets);
            }
        }
        FreeMibTable(table_ptr as *const core::ffi::c_void);
        (total_in, total_out)
    }
}

pub fn format_rate(kbps: f32) -> String {
    if kbps >= 1024.0 {
        format!("{:.1} MB/s", kbps / 1024.0)
    } else if kbps >= 1.0 {
        format!("{:.0} KB/s", kbps)
    } else {
        String::from("0 KB/s")
    }
}

/// Precision Stopwatch with lap recording.
#[derive(Debug, Clone)]
pub struct Stopwatch {
    pub running: bool,
    accumulated: Duration,
    started_at: Option<Instant>,
    pub laps: Vec<String>,
}

impl Stopwatch {
    pub fn new() -> Self {
        Self {
            running: false,
            accumulated: Duration::ZERO,
            started_at: None,
            laps: Vec::new(),
        }
    }

    pub fn toggle(&mut self) {
        if self.running {
            if let Some(st) = self.started_at.take() {
                self.accumulated += st.elapsed();
            }
            self.running = false;
        } else {
            self.started_at = Some(Instant::now());
            self.running = true;
        }
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.accumulated = Duration::ZERO;
        self.started_at = None;
        self.laps.clear();
    }

    pub fn lap(&mut self) {
        let formatted = self.formatted();
        self.laps.insert(0, formatted);
        if self.laps.len() > 4 {
            self.laps.truncate(4);
        }
    }

    pub fn elapsed(&self) -> Duration {
        match self.started_at {
            Some(st) if self.running => self.accumulated + st.elapsed(),
            _ => self.accumulated,
        }
    }

    pub fn formatted(&self) -> String {
        let ms = self.elapsed().as_millis();
        let mins = ms / 60_000;
        let secs = (ms / 1000) % 60;
        let tenths = (ms / 100) % 10;
        format!("{:02}:{:02}.{}", mins, secs, tenths)
    }
}

/// Launch Windows Task Manager.
pub fn launch_task_manager() {
    let _ = Command::new("taskmgr.exe").spawn();
}

/// Launch Windows Settings.
pub fn launch_windows_settings() {
    let _ = Command::new("cmd").args(["/C", "start", "ms-settings:"]).spawn();
}

/// Trigger Windows Sleep (modern standby / suspend).
pub fn trigger_sleep() {
    let _ = Command::new("rundll32.exe")
        .args(["powrprof.dll,SetSuspendState", "0,1,0"])
        .spawn();
}

/// Quick developer/design glyphs for 1-click copy.
pub const QUICK_SYMBOLS: [(&str, &str); 8] = [
    ("->", "→"),
    ("ok", "✓"),
    ("star", "★"),
    ("dot", "•"),
    ("dash", "—"),
    ("cmd", "⌘"),
    ("deg", "°"),
    ("copy", "©"),
];

/// Safe recursive-descent math evaluator for `= <expr>` inside the Command Palette.
/// Supports `+`, `-`, `*`, `/`, `%`, `^`, parentheses, and decimals.
pub fn eval_math(input: &str) -> Option<String> {
    let expr = input.trim().strip_prefix('=')?.trim();
    if expr.is_empty() {
        return None;
    }
    let bytes = expr.as_bytes();
    let mut pos = 0usize;
    let val = parse_add_sub(bytes, &mut pos)?;
    skip_ws(bytes, &mut pos);
    if pos != bytes.len() || !val.is_finite() {
        return None;
    }
    if (val - val.round()).abs() < 1e-9 && val.abs() < 1e15 {
        Some(format!("{}", val.round() as i64))
    } else {
        Some(format!("{:.4}", val)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string())
    }
}

fn skip_ws(b: &[u8], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_add_sub(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_mul_div(b, pos)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'+' => {
                *pos += 1;
                lhs += parse_mul_div(b, pos)?;
            }
            b'-' => {
                *pos += 1;
                lhs -= parse_mul_div(b, pos)?;
            }
            _ => break,
        }
    }
    Some(lhs)
}

fn parse_mul_div(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_pow(b, pos)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'*' => {
                *pos += 1;
                lhs *= parse_pow(b, pos)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_pow(b, pos)?;
                if rhs == 0.0 {
                    return None;
                }
                lhs /= rhs;
            }
            b'%' => {
                *pos += 1;
                let rhs = parse_pow(b, pos)?;
                if rhs == 0.0 {
                    return None;
                }
                lhs %= rhs;
            }
            _ => break,
        }
    }
    Some(lhs)
}

fn parse_pow(b: &[u8], pos: &mut usize) -> Option<f64> {
    let base = parse_unary(b, pos)?;
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'^' {
        *pos += 1;
        let exp = parse_pow(b, pos)?;
        return Some(base.powf(exp));
    }
    Some(base)
}

fn parse_unary(b: &[u8], pos: &mut usize) -> Option<f64> {
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'-' {
        *pos += 1;
        return Some(-parse_unary(b, pos)?);
    }
    if *pos < b.len() && b[*pos] == b'+' {
        *pos += 1;
        return parse_unary(b, pos);
    }
    parse_primary(b, pos)
}

fn parse_primary(b: &[u8], pos: &mut usize) -> Option<f64> {
    skip_ws(b, pos);
    if *pos >= b.len() {
        return None;
    }
    if b[*pos] == b'(' {
        *pos += 1;
        let v = parse_add_sub(b, pos)?;
        skip_ws(b, pos);
        if *pos < b.len() && b[*pos] == b')' {
            *pos += 1;
            return Some(v);
        }
        return None;
    }
    let start = *pos;
    let mut dot = false;
    while *pos < b.len() {
        let ch = b[*pos];
        if ch.is_ascii_digit() {
            *pos += 1;
        } else if ch == b'.' && !dot {
            dot = true;
            *pos += 1;
        } else {
            break;
        }
    }
    if *pos == start {
        return None;
    }
    std::str::from_utf8(&b[start..*pos]).ok()?.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_evaluator_handles_precedence_and_parens() {
        assert_eq!(eval_math("= 2 + 3 * 4"), Some("14".to_string()));
        assert_eq!(eval_math("= (1920 * 1080) / 1000"), Some("2073.6".to_string()));
        assert_eq!(eval_math("= 2^10"), Some("1024".to_string()));
        assert_eq!(eval_math("not math"), None);
    }

    #[test]
    fn stopwatch_formats_cleanly() {
        let mut sw = Stopwatch::new();
        assert_eq!(sw.formatted(), "00:00.0");
        sw.lap();
        assert_eq!(sw.laps.len(), 1);
        sw.reset();
        assert!(sw.laps.is_empty());
    }
}
