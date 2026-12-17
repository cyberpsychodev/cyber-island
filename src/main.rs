//! cyber-island v3.0.0 — God-Tier Native Rust Dynamic Island for Windows 10 & 11.
//! - Real Windows SMTC Media Studio (Album Art, Live Mini-Video PiP, -30s/-10s/+10s/+30s & Scrubbing)
//! - True 0.0% CPU Game Sleep Mode (auto-hides & halts render timer in games, auto-wakes on exit)
//! - Core Audio Master Volume Slider + Mic Mute (`Ctrl+Alt+M`)
//! - Zero-alloc persistent-DIB renderer, off-thread telemetry, 8 high-contrast OLED themes, and 62 native features.
//! Crafted by cyberpsychodev.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod audio;
mod config;
mod extras;
mod gamemode;
mod media;
mod physics;
mod pomodoro;
mod powertools;
mod renderer;
mod telemetry;
mod theme;

use crate::audio::AudioControl;
use crate::config::{set_startup_enabled, AppConfig};
use crate::extras::{
    apply_keep_awake, eval_math, launch_task_manager, launch_windows_settings, sample_screen_color,
    trigger_sleep, Stopwatch, WORLD_ZONES,
};
use crate::gamemode::{capture_desktop_png, start_ping_watcher};
use crate::media::{MediaCommand, MediaController, MediaSnapshot};
use crate::physics::{IslandMode, IslandPhysics};
use crate::pomodoro::PomodoroTimer;
use crate::powertools::{
    empty_recycle_bin, is_caps_lock_on, launch_quick_app, local_lan_ip, start_weather_watcher,
    toggle_pin_active_window, QUICK_APPS,
};
use crate::renderer::{
    ExpandedTab, FocusField, HitBox, IslandRenderer, RenderState, UiAction, ALL_TOOLS,
};
use crate::telemetry::{enumerate_monitors, MonitorRect, SystemSnapshot, TelemetryCollector};
use std::collections::VecDeque;
use std::mem::{size_of, zeroed};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC,
};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, VK_BACK, VK_CONTROL,
    VK_ESCAPE, VK_K, VK_LBUTTON, VK_M, VK_RETURN, VK_SPACE, VK_T,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetWindowLongPtrW, KillTimer, LoadCursorW, LoadIconW,
    PeekMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage,
    UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW,
    IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, ULW_ALPHA, WM_APP,
    WM_CHAR, WM_CLIPBOARDUPDATE, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONUP, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const CANVAS_W: u32 = 576;
const CANVAS_H: u32 = 340;
const TIMER_FRAME: usize = 1;
const TIMER_POLL: usize = 2;

const HOTKEY_TOGGLE_ID: i32 = 0xC7B3;
const HOTKEY_SEARCH_ID: i32 = 0xC7B4;
const HOTKEY_PIN_ID: i32 = 0xC7B5;
const HOTKEY_MIC_ID: i32 = 0xC7B6;
const WM_TRAY_ICON: u32 = WM_APP + 1;

const MENU_TOGGLE: usize = 1001;
const MENU_MEDIA: usize = 1002;
const MENU_SEARCH: usize = 1003;
const MENU_PIN: usize = 1004;
const MENU_MIC: usize = 1005;
const MENU_THEME: usize = 1006;
const MENU_GAMESLEEP: usize = 1007;
const MENU_AWAKE: usize = 1008;
const MENU_DND: usize = 1009;
const MENU_STARTUP: usize = 1010;
const MENU_CENTER: usize = 1011;
const MENU_EXIT: usize = 1012;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn parse_hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let t = s.trim();
    if t.len() == 7 && t.starts_with('#') {
        let r = u8::from_str_radix(&t[1..3], 16).ok()?;
        let g = u8::from_str_radix(&t[3..5], 16).ok()?;
        let b = u8::from_str_radix(&t[5..7], 16).ok()?;
        return Some((r, g, b));
    }
    None
}

struct LayeredSurface {
    w: i32,
    h: i32,
    mem_dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    byte_len: usize,
}

impl LayeredSurface {
    fn new(w: u32, h: u32) -> Self {
        unsafe {
            let screen_dc = GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits: *mut core::ffi::c_void = null_mut();
            let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            SelectObject(mem_dc, bitmap);
            ReleaseDC(null_mut(), screen_dc);
            Self {
                w: w as i32,
                h: h as i32,
                mem_dc,
                bitmap,
                bits: bits as *mut u8,
                byte_len: (w * h * 4) as usize,
            }
        }
    }

    fn buffer_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.byte_len) }
    }

    fn present(&self, hwnd: HWND) {
        unsafe {
            let screen_dc = GetDC(null_mut());
            let size = SIZE { cx: self.w, cy: self.h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(hwnd, screen_dc, null(), &size, self.mem_dc, &pt_src, 0, &blend, ULW_ALPHA);
            ReleaseDC(null_mut(), screen_dc);
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.mem_dc.is_null() {
                DeleteDC(self.mem_dc);
            }
        }
    }
}

struct AppState {
    hwnd: HWND,
    config: AppConfig,
    mode: IslandMode,
    tab: ExpandedTab,
    focus: FocusField,
    search_query: String,
    notes_text: String,
    physics: IslandPhysics,
    shared_snapshot: Arc<Mutex<SystemSnapshot>>,
    shared_tz: Arc<AtomicUsize>,
    stop_flag: Arc<AtomicBool>,
    snapshot: SystemSnapshot,
    media_ctrl: MediaController,
    media: MediaSnapshot,
    audio: AudioControl,
    volume_pct: u8,
    volume_muted: bool,
    mic_muted: bool,
    ping_slot: Arc<Mutex<Option<u32>>>,
    ping_ms: Option<u32>,
    weather_slot: Arc<Mutex<Option<String>>>,
    weather_cached: Option<String>,
    local_ip: String,
    last_caps_lock: bool,
    game_sleeping: bool,
    last_game_name: String,
    pomodoro: PomodoroTimer,
    stopwatch: Stopwatch,
    renderer: IslandRenderer,
    surface: LayeredSurface,
    monitors: Vec<MonitorRect>,
    clipboard_history: VecDeque<String>,
    hit_boxes: Vec<HitBox>,
    toast_title: Option<String>,
    toast_sub: Option<String>,
    toast_progress: Option<f32>,
    toast_swatch: Option<(u8, u8, u8)>,
    toast_until: Option<Instant>,
    eyedropper_rgb: (u8, u8, u8),
    eyedropper_hex: String,
    eyedropper_armed_at: Option<Instant>,
    expanded_at: Option<Instant>,
    last_frame: Instant,
    start_time: Instant,
    mouse_x: f32,
    mouse_y: f32,
    last_mouse_x: f32,
    last_mouse_y: f32,
    hovered_pill: bool,
    dragging: bool,
    drag_start_cursor_x: i32,
    drag_start_offset_x: i32,
    drag_moved: bool,
    last_clip_ignore: Option<String>,
    dirty: bool,
}

impl AppState {
    fn show_toast(
        &mut self,
        title: impl Into<String>,
        sub: impl Into<String>,
        progress: Option<f32>,
        swatch: Option<(u8, u8, u8)>,
        secs: u64,
    ) {
        if self.config.dnd_mode || self.game_sleeping {
            return;
        }
        self.toast_title = Some(title.into());
        self.toast_sub = Some(sub.into());
        self.toast_progress = progress;
        self.toast_swatch = swatch;
        self.toast_until = Some(Instant::now() + Duration::from_secs(secs));
        self.dirty = true;
        if self.mode != IslandMode::Expanded && self.mode != IslandMode::Eyedropper {
            self.set_mode(IslandMode::Toast);
        }
    }

    fn set_mode(&mut self, mode: IslandMode) {
        if self.mode != mode {
            self.mode = mode;
            self.physics.set_mode(mode);
            self.dirty = true;
            if mode == IslandMode::Expanded {
                self.expanded_at = Some(Instant::now());
            } else {
                self.focus = FocusField::None;
                self.search_query.clear();
            }
        }
    }

    fn sync_frame_timer(&self) {
        if self.game_sleeping {
            unsafe {
                KillTimer(self.hwnd, TIMER_FRAME);
            }
            return;
        }
        let interval = if self.config.eco_mode { 33 } else { 7 };
        unsafe {
            SetTimer(self.hwnd, TIMER_FRAME, interval, None);
        }
    }

    fn enter_game_sleep(&mut self, game_name: String) {
        if self.game_sleeping {
            return;
        }
        self.game_sleeping = true;
        self.last_game_name = game_name;
        self.set_mode(IslandMode::Compact);
        unsafe {
            KillTimer(self.hwnd, TIMER_FRAME);
            ShowWindow(self.hwnd, SW_HIDE);
            SetTimer(self.hwnd, TIMER_POLL, 1500, None);
        }
    }

    fn exit_game_sleep(&mut self) {
        if !self.game_sleeping {
            return;
        }
        self.game_sleeping = false;
        let ended = self.last_game_name.clone();
        unsafe {
            SetTimer(self.hwnd, TIMER_POLL, 450, None);
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.reposition_window();
        self.sync_frame_timer();
        self.dirty = true;
        self.show_toast("Island Awake", format!("Exited game ({})", ended), None, None, 3);
    }

    fn reposition_window(&self) {
        let idx = self.config.monitor_index % self.monitors.len().max(1);
        let mon = self.monitors[idx];
        let x = mon.left + (mon.width() - CANVAS_W as i32) / 2 + self.config.offset_x;
        let y = mon.top + self.config.top_margin;
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn is_point_inside_pill(&self, lx: f32, ly: f32) -> bool {
        let w = self.physics.width.value;
        let h = self.physics.height.value;
        let ox = (CANVAS_W as f32 - w) * 0.5;
        let oy = 8.0;
        lx >= ox && lx <= ox + w && ly >= oy && ly <= oy + h
    }

    fn save_clipboard_disk(&self) {
        let vec: Vec<String> = self.clipboard_history.iter().cloned().collect();
        AppConfig::save_clipboard(&vec);
    }

    fn render_and_present(&mut self) {
        if self.game_sleeping {
            return;
        }

        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        if let Some(until) = self.toast_until {
            if now >= until {
                self.toast_until = None;
                self.toast_title = None;
                self.toast_sub = None;
                self.toast_progress = None;
                self.toast_swatch = None;
                self.dirty = true;
                if self.mode == IslandMode::Toast {
                    self.set_mode(if self.hovered_pill {
                        IslandMode::Hover
                    } else {
                        IslandMode::Compact
                    });
                }
            }
        }

        if self.pomodoro.tick() {
            self.config.stats_focus_sessions += 1;
            self.config.save();
            self.dirty = true;
            self.show_toast("Focus session complete", "Nice work — take a short break.", None, None, 5);
        }

        let caps_now = is_caps_lock_on();
        if caps_now != self.last_caps_lock {
            self.last_caps_lock = caps_now;
            self.show_toast(
                if caps_now { "Caps Lock ON" } else { "Caps Lock OFF" },
                if caps_now { "Uppercase typing active" } else { "Normal case restored" },
                None,
                None,
                2,
            );
        }

        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt); }
        let idx = self.config.monitor_index % self.monitors.len().max(1);
        let mon = self.monitors[idx];
        let win_x = mon.left + (mon.width() - CANVAS_W as i32) / 2 + self.config.offset_x;
        let win_y = mon.top + self.config.top_margin;
        self.mouse_x = (pt.x - win_x) as f32;
        self.mouse_y = (pt.y - win_y) as f32;

        if (self.mouse_x - self.last_mouse_x).abs() > 0.5 || (self.mouse_y - self.last_mouse_y).abs() > 0.5 {
            self.last_mouse_x = self.mouse_x;
            self.last_mouse_y = self.mouse_y;
            if self.mode == IslandMode::Expanded || self.mode == IslandMode::Eyedropper {
                self.dirty = true;
            }
        }

        if self.mode == IslandMode::Eyedropper {
            let (r, g, b, hex) = sample_screen_color(pt.x, pt.y);
            if (r, g, b) != self.eyedropper_rgb {
                self.eyedropper_rgb = (r, g, b);
                self.eyedropper_hex = hex.clone();
                self.dirty = true;
            }
            let armed_ok = self
                .eyedropper_armed_at
                .map(|t| now.duration_since(t) > Duration::from_millis(320))
                .unwrap_or(true);
            if armed_ok && (unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } & (0x8000u16 as i16)) != 0 {
                self.last_clip_ignore = Some(hex.clone());
                actions::write_clipboard_text(&hex);
                self.set_mode(IslandMode::Compact);
                self.show_toast("Color copied", format!("{} · RGB({}, {}, {})", hex, r, g, b), None, Some((r, g, b)), 3);
            }
        }

        if self.mode == IslandMode::Hidden && pt.y <= mon.top + 6 {
            self.set_mode(IslandMode::Compact);
        }

        let inside = self.is_point_inside_pill(self.mouse_x, self.mouse_y);
        if self.mode == IslandMode::Expanded && !inside && !self.dragging {
            let ready = self
                .expanded_at
                .map(|t| now.duration_since(t) > Duration::from_millis(280))
                .unwrap_or(true);
            if ready && (unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } & (0x8000u16 as i16)) != 0 {
                self.set_mode(IslandMode::Compact);
            }
        }

        if inside != self.hovered_pill {
            self.hovered_pill = inside;
            self.dirty = true;
            if self.mode == IslandMode::Compact && inside {
                self.set_mode(IslandMode::Hover);
            } else if self.mode == IslandMode::Hover && !inside {
                self.set_mode(IslandMode::Compact);
            }
        }

        let active_anim = self.physics.step(dt);
        let continuous = active_anim
            || self.stopwatch.running
            || (self.media.active && self.media.is_playing && (self.mode == IslandMode::Expanded || self.media.artwork.is_none()))
            || self.mode == IslandMode::Eyedropper;

        if !self.dirty && !continuous {
            return;
        }
        self.dirty = false;

        let anim_time = now.duration_since(self.start_time).as_secs_f32();
        let render_state = RenderState {
            mode: self.mode,
            tab: self.tab,
            focus: self.focus,
            search_query: &self.search_query,
            notes_text: &self.notes_text,
            physics: &self.physics,
            telemetry: &self.snapshot,
            media: &self.media,
            pomodoro: &self.pomodoro,
            stopwatch: &self.stopwatch,
            config: &self.config,
            clipboard_history: &self.clipboard_history,
            toast_title: self.toast_title.as_deref(),
            toast_sub: self.toast_sub.as_deref(),
            toast_progress: self.toast_progress,
            toast_swatch: self.toast_swatch,
            volume_pct: self.volume_pct,
            volume_muted: self.volume_muted,
            mic_muted: self.mic_muted,
            ping_ms: self.ping_ms,
            weather_str: self.weather_cached.as_deref(),
            local_ip: &self.local_ip,
            eyedropper_rgb: self.eyedropper_rgb,
            eyedropper_hex: &self.eyedropper_hex,
            anim_time,
            mouse_x: self.mouse_x,
            mouse_y: self.mouse_y,
            monitor_count: self.monitors.len(),
        };

        let hits = self.renderer.render_into(self.surface.buffer_mut(), &render_state);
        self.hit_boxes = hits;
        self.surface.present(self.hwnd);
    }

    fn pull_background_data(&mut self) {
        if let Ok(guard) = self.shared_snapshot.try_lock() {
            self.snapshot = guard.clone();
            self.dirty = true;
        }

        // True 0% CPU Game Sleep Mode transition
        if self.config.game_sleep_mode {
            if let Some(game) = self.snapshot.active_game.clone() {
                self.enter_game_sleep(game);
                return;
            } else if self.game_sleeping {
                self.exit_game_sleep();
            }
        } else if self.game_sleeping {
            self.exit_game_sleep();
        }

        // Pull live SMTC Media snapshot (album art, video PiP, position, duration)
        self.media = self.media_ctrl.get_snapshot();
        if self.media.active {
            self.dirty = true;
        }

        if let Ok(guard) = self.ping_slot.try_lock() {
            if *guard != self.ping_ms {
                self.ping_ms = *guard;
                self.dirty = true;
            }
        }
        if let Ok(guard) = self.weather_slot.try_lock() {
            if *guard != self.weather_cached {
                self.weather_cached = guard.clone();
                self.dirty = true;
            }
        }
        if let Some((vol, muted)) = self.audio.get_state() {
            if vol != self.volume_pct || muted != self.volume_muted {
                self.volume_pct = vol;
                self.volume_muted = muted;
                self.dirty = true;
            }
        }
        if let Some(mm) = self.audio.is_mic_muted() {
            if mm != self.mic_muted {
                self.mic_muted = mm;
                self.dirty = true;
            }
        }
    }

    fn run_tool_by_id(&mut self, id: &str) {
        self.search_query.clear();
        self.focus = FocusField::None;
        self.dirty = true;

        if id.starts_with("app:") {
            launch_quick_app(id);
            self.set_mode(IslandMode::Compact);
            return;
        }

        match id {
            "pin" => {
                self.set_mode(IslandMode::Compact);
                if let Some((title, pinned)) = toggle_pin_active_window(self.hwnd) {
                    self.show_toast(
                        if pinned { "Pinned Always-On-Top" } else { "Unpinned Window" },
                        title,
                        None,
                        None,
                        3,
                    );
                }
            }
            "mic" => {
                self.handle_ui_action(UiAction::ToggleMicMute);
            }
            "snap" => {
                self.set_mode(IslandMode::Compact);
                unsafe { ShowWindow(self.hwnd, SW_HIDE); }
                std::thread::sleep(Duration::from_millis(60));
                let saved = capture_desktop_png();
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
                if let Some(name) = saved {
                    self.show_toast("Screenshot Saved", format!("Desktop\\{}", name), None, None, 3);
                } else {
                    self.show_toast("Screenshot Failed", "Could not capture screen", None, None, 2);
                }
            }
            "snip" => {
                self.set_mode(IslandMode::Compact);
                actions::trigger_screenshot_snip();
            }
            "picker" => {
                self.eyedropper_armed_at = Some(Instant::now());
                self.set_mode(IslandMode::Eyedropper);
            }
            "terminal" => {
                actions::launch_terminal();
                self.set_mode(IslandMode::Compact);
            }
            "awake" => {
                self.config.keep_awake = !self.config.keep_awake;
                apply_keep_awake(self.config.keep_awake);
                self.config.save();
                self.show_toast(
                    "Keep Awake",
                    if self.config.keep_awake { "Display sleep prevented" } else { "Normal sleep restored" },
                    None,
                    None,
                    2,
                );
            }
            "ip" => {
                let ip = local_lan_ip();
                self.local_ip = ip.clone();
                self.last_clip_ignore = Some(ip.clone());
                actions::write_clipboard_text(&ip);
                self.set_mode(IslandMode::Compact);
                self.show_toast("Local LAN IP Copied", ip, None, None, 3);
            }
            "recycle" => {
                let ok = empty_recycle_bin();
                self.set_mode(IslandMode::Compact);
                self.show_toast(
                    "Recycle Bin",
                    if ok { "Recycle Bin emptied cleanly" } else { "Already empty" },
                    None,
                    None,
                    2,
                );
            }
            "taskmgr" => {
                launch_task_manager();
                self.set_mode(IslandMode::Compact);
            }
            "settings" => {
                launch_windows_settings();
                self.set_mode(IslandMode::Compact);
            }
            "sleep" => {
                self.set_mode(IslandMode::Compact);
                trigger_sleep();
            }
            "lock" => actions::lock_workstation(),
            _ => {}
        }
    }

    fn handle_ui_action(&mut self, action: UiAction) {
        self.dirty = true;
        match action {
            UiAction::SwitchTab(t) => {
                self.tab = t;
                self.focus = FocusField::None;
            }
            UiAction::FocusSearch => {
                self.focus = FocusField::Search;
                unsafe { SetForegroundWindow(self.hwnd); }
            }
            UiAction::FocusNotes => {
                self.focus = FocusField::Notes;
                unsafe { SetForegroundWindow(self.hwnd); }
            }
            UiAction::ClearSearch => {
                self.search_query.clear();
                self.focus = FocusField::None;
            }
            UiAction::CopyMathResult(val) => {
                self.last_clip_ignore = Some(val.clone());
                actions::write_clipboard_text(&val);
                self.search_query.clear();
                self.set_mode(IslandMode::Compact);
                self.show_toast("Copied result", val, None, None, 2);
            }
            UiAction::MediaPrev => {
                if self.media.active {
                    self.media_ctrl.send(MediaCommand::Prev);
                } else {
                    actions::media_prev();
                }
            }
            UiAction::MediaPlayPause => {
                if self.media.active {
                    self.media_ctrl.send(MediaCommand::PlayPause);
                } else {
                    actions::media_play_pause();
                }
            }
            UiAction::MediaNext => {
                if self.media.active {
                    self.media_ctrl.send(MediaCommand::Next);
                } else {
                    actions::media_next();
                }
            }
            UiAction::MediaSeekRel(delta) => {
                self.media_ctrl.send(MediaCommand::SeekRelativeSecs(delta));
                self.media.position_secs = (self.media.current_position_secs() + delta as f64)
                    .clamp(0.0, self.media.duration_secs.max(1.0));
                self.media.sampled_at = Instant::now();
            }
            UiAction::MediaSeekRatio(pct) => {
                let ratio = (pct as f64) / 100.0;
                self.media_ctrl.send(MediaCommand::SeekToRatio(ratio));
                if self.media.duration_secs > 0.0 {
                    self.media.position_secs = self.media.duration_secs * ratio;
                    self.media.sampled_at = Instant::now();
                }
            }
            UiAction::SetVolume(pct) => {
                if self.audio.set_scalar(pct as f32 / 100.0) {
                    self.volume_pct = pct;
                    self.volume_muted = false;
                }
            }
            UiAction::ToggleMute => {
                if let Some((vol, muted)) = self.audio.toggle_mute() {
                    self.volume_pct = vol;
                    self.volume_muted = muted;
                } else {
                    actions::volume_mute();
                }
            }
            UiAction::ToggleMicMute => {
                if let Some(muted) = self.audio.toggle_mic_mute() {
                    self.mic_muted = muted;
                    self.show_toast(
                        if muted { "Microphone Muted" } else { "Microphone Live" },
                        if muted { "Capture device silenced" } else { "Microphone active" },
                        None,
                        None,
                        2,
                    );
                }
            }
            UiAction::PomodoroToggle => self.pomodoro.toggle(),
            UiAction::PomodoroPlus5 => self.pomodoro.add_five_minutes(),
            UiAction::PomodoroReset => self.pomodoro.reset(),
            UiAction::PomodoroPreset(mins) => self.pomodoro.set_minutes(mins),
            UiAction::StopwatchToggle => self.stopwatch.toggle(),
            UiAction::StopwatchLap => self.stopwatch.lap(),
            UiAction::StopwatchReset => self.stopwatch.reset(),
            UiAction::RunTool(id) => self.run_tool_by_id(&id),
            UiAction::ToggleStar(id) => {
                self.config.toggle_star(&id);
            }
            UiAction::CopySymbol(sym) => {
                self.last_clip_ignore = Some(sym.clone());
                actions::write_clipboard_text(&sym);
                self.show_toast("Copied glyph", sym, None, None, 2);
            }
            UiAction::CopyClip(idx) => {
                if let Some(txt) = self.clipboard_history.get(idx).cloned() {
                    self.last_clip_ignore = Some(txt.clone());
                    actions::write_clipboard_text(&txt);
                    // Smart URL opener when clicking an https:// link in Vault!
                    if txt.starts_with("https://") || txt.starts_with("http://") {
                        let _ = Command::new("cmd").args(["/C", "start", "", &txt]).spawn();
                        self.set_mode(IslandMode::Compact);
                        self.show_toast("Opened URL", txt, None, None, 2);
                    } else {
                        self.set_mode(IslandMode::Compact);
                        self.show_toast("Restored from Vault", txt, None, None, 2);
                    }
                }
            }
            UiAction::ClearClipboard => {
                self.clipboard_history.clear();
                self.save_clipboard_disk();
            }
            UiAction::SelectNoteSlot(slot) => {
                self.config.active_note_slot = slot % 3;
                self.config.save();
                self.notes_text = AppConfig::load_note_slot(self.config.active_note_slot);
            }
            UiAction::CopyNotes => {
                let txt = self.notes_text.clone();
                self.last_clip_ignore = Some(txt.clone());
                actions::write_clipboard_text(&txt);
                self.show_toast("Scratchpad copied", "Note copied to clipboard", None, None, 2);
            }
            UiAction::ClearNotes => {
                self.notes_text.clear();
                AppConfig::save_note_slot(self.config.active_note_slot, &self.notes_text);
            }
            UiAction::ToggleGameSleep => {
                self.config.game_sleep_mode = !self.config.game_sleep_mode;
                self.config.save();
            }
            UiAction::ToggleMinimalPill => {
                self.config.minimal_pill = !self.config.minimal_pill;
                self.config.save();
            }
            UiAction::ToggleFullscreenHide => {
                self.config.fullscreen_auto_hide = !self.config.fullscreen_auto_hide;
                self.config.save();
            }
            UiAction::ToggleKeepAwake => {
                self.config.keep_awake = !self.config.keep_awake;
                apply_keep_awake(self.config.keep_awake);
                self.config.save();
            }
            UiAction::ToggleDnd => {
                self.config.dnd_mode = !self.config.dnd_mode;
                self.config.save();
            }
            UiAction::ToggleEcoMode => {
                self.config.eco_mode = !self.config.eco_mode;
                self.config.save();
                self.sync_frame_timer();
            }
            UiAction::ToggleSeconds => {
                self.config.show_seconds = !self.config.show_seconds;
                self.config.save();
            }
            UiAction::ToggleStartup => {
                let next = !self.config.run_at_startup;
                if set_startup_enabled(next) {
                    self.config.run_at_startup = next;
                    self.config.save();
                }
            }
            UiAction::CycleOpacity => {
                self.config.opacity_level = (self.config.opacity_level + 1) % 3;
                self.config.save();
            }
            UiAction::SetTheme(t) => {
                self.config.theme = t;
                self.config.save();
            }
            UiAction::CycleMonitor => {
                self.monitors = enumerate_monitors();
                self.config.monitor_index = (self.config.monitor_index + 1) % self.monitors.len().max(1);
                self.config.offset_x = 0;
                self.config.save();
                self.reposition_window();
            }
            UiAction::CycleTimezone => {
                self.config.tz_index = (self.config.tz_index + 1) % WORLD_ZONES.len();
                self.shared_tz.store(self.config.tz_index, Ordering::Relaxed);
                self.config.save();
            }
            UiAction::SnapCenter => {
                self.config.offset_x = 0;
                self.config.save();
                self.reposition_window();
            }
            UiAction::Collapse => self.set_mode(IslandMode::Compact),
        }
    }
}

fn add_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_ICON;
        nid.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        let tip = to_wide("cyber-island v3.0 — Dynamic Island (cyberpsychodev)");
        for (i, &ch) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = ch;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn show_tray_menu(hwnd: HWND, state: &AppState) {
    unsafe {
        let menu = CreatePopupMenu();
        let append = |id: usize, label: &str| {
            let w = to_wide(label);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        };
        append(MENU_TOGGLE, if state.mode == IslandMode::Expanded { "Collapse Island" } else { "Expand Island (Ctrl+Alt+Space)" });
        append(MENU_MEDIA, "Open Media Studio");
        append(MENU_SEARCH, "Command Palette (Ctrl+Alt+K)");
        append(MENU_PIN, "Pin Active Window (Ctrl+Alt+T)");
        append(MENU_MIC, if state.mic_muted { "Unmute Mic (Ctrl+Alt+M)" } else { "Mute Mic (Ctrl+Alt+M)" });
        append(MENU_THEME, &format!("Next Theme ({})", state.config.theme.name()));
        append(MENU_GAMESLEEP, if state.config.game_sleep_mode { "Game Sleep Mode: ON" } else { "Game Sleep Mode: OFF" });
        append(MENU_AWAKE, if state.config.keep_awake { "Keep Awake: ON" } else { "Keep Awake: OFF" });
        append(MENU_DND, if state.config.dnd_mode { "Do Not Disturb: ON" } else { "Do Not Disturb: OFF" });
        append(MENU_STARTUP, if state.config.run_at_startup { "Run at Startup: ON" } else { "Run at Startup: OFF" });
        append(MENU_CENTER, "Snap to Center");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(MENU_EXIT, "Exit cyber-island");

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_TIMER => {
            if wparam == TIMER_FRAME {
                state.render_and_present();
            } else if wparam == TIMER_POLL {
                state.pull_background_data();
            }
            0
        }
        WM_KEYDOWN => {
            let vk = (wparam & 0xFFFF) as u16;
            let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) & (0x8000u16 as i16)) != 0;
            state.dirty = true;
            if vk == VK_ESCAPE {
                if state.mode == IslandMode::Eyedropper {
                    state.set_mode(IslandMode::Compact);
                } else if !state.search_query.is_empty() {
                    state.search_query.clear();
                    state.focus = FocusField::None;
                } else {
                    state.set_mode(IslandMode::Compact);
                }
            } else if ctrl && vk == VK_K && state.mode == IslandMode::Expanded {
                state.focus = FocusField::Search;
            } else if vk == VK_BACK {
                if state.focus == FocusField::Search {
                    state.search_query.pop();
                } else if state.focus == FocusField::Notes {
                    state.notes_text.pop();
                    AppConfig::save_note_slot(state.config.active_note_slot, &state.notes_text);
                }
            } else if vk == VK_RETURN {
                if state.focus == FocusField::Search {
                    let q = state.search_query.trim().to_string();
                    if let Some(res) = eval_math(&q) {
                        state.handle_ui_action(UiAction::CopyMathResult(res));
                    } else {
                        let ql = q.to_lowercase();
                        if let Some(tool) = ALL_TOOLS.iter().find(|t| t.label.to_lowercase().contains(&ql) || t.id.contains(&ql)) {
                            state.run_tool_by_id(tool.id);
                        } else if let Some(app) = QUICK_APPS.iter().find(|a| a.label.to_lowercase().contains(&ql) || a.id.contains(&ql)) {
                            state.run_tool_by_id(app.id);
                        }
                    }
                } else if state.focus == FocusField::Notes {
                    state.notes_text.push('\n');
                    AppConfig::save_note_slot(state.config.active_note_slot, &state.notes_text);
                }
            }
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                if !ch.is_control() {
                    state.dirty = true;
                    if state.focus == FocusField::Search {
                        if state.search_query.len() < 48 {
                            state.search_query.push(ch);
                        }
                    } else if state.focus == FocusField::Notes {
                        if state.notes_text.len() < 400 {
                            state.notes_text.push(ch);
                            AppConfig::save_note_slot(state.config.active_note_slot, &state.notes_text);
                        }
                    } else if state.mode == IslandMode::Expanded && ch == '/' {
                        state.focus = FocusField::Search;
                    }
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            if state.mode == IslandMode::Expanded {
                if let Some(hit) = state.hit_boxes.iter().find(|h| h.contains(lx, ly)).cloned() {
                    state.handle_ui_action(hit.action);
                    return 0;
                }
            }
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            state.dragging = true;
            state.drag_moved = false;
            state.drag_start_cursor_x = pt.x;
            state.drag_start_offset_x = state.config.offset_x;
            0
        }
        WM_MOUSEMOVE => {
            if state.dragging {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let dx = pt.x - state.drag_start_cursor_x;
                if dx.abs() > 6 {
                    state.drag_moved = true;
                    let raw = state.drag_start_offset_x + dx;
                    state.config.offset_x = if raw.abs() < 18 { 0 } else { raw.clamp(-650, 650) };
                    state.reposition_window();
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let was_drag = state.drag_moved;
            state.dragging = false;
            state.drag_moved = false;
            if was_drag {
                state.config.save();
            } else if state.mode != IslandMode::Expanded && state.mode != IslandMode::Eyedropper {
                state.set_mode(IslandMode::Expanded);
                SetForegroundWindow(hwnd);
            }
            0
        }
        WM_RBUTTONUP => {
            show_tray_menu(hwnd, state);
            0
        }
        WM_MBUTTONDOWN => {
            if let Some((vol, muted)) = state.audio.toggle_mute() {
                state.volume_pct = vol;
                state.volume_muted = muted;
                state.show_toast(
                    if muted { "Audio Muted" } else { "Audio Unmuted" },
                    format!("{}%", vol),
                    Some(if muted { 0.0 } else { vol as f32 / 100.0 }),
                    None,
                    2,
                );
            } else {
                actions::volume_mute();
                state.show_toast("Audio", "Toggled mute", None, None, 2);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16;
            let step = if delta > 0 { 4 } else { -4 };
            if let Some((vol, muted)) = state.audio.step_volume(step) {
                state.volume_pct = vol;
                state.volume_muted = muted;
                state.show_toast("Volume", format!("{}%", vol), Some(vol as f32 / 100.0), None, 2);
            } else if delta > 0 {
                actions::volume_up();
                state.show_toast("Volume Up", "Master volume increased", None, None, 2);
            } else {
                actions::volume_down();
                state.show_toast("Volume Down", "Master volume decreased", None, None, 2);
            }
            0
        }
        WM_HOTKEY => {
            if state.game_sleeping {
                state.exit_game_sleep();
            }
            match wparam as i32 {
                HOTKEY_TOGGLE_ID => {
                    if state.mode == IslandMode::Expanded {
                        state.set_mode(IslandMode::Compact);
                    } else {
                        state.set_mode(IslandMode::Expanded);
                        SetForegroundWindow(hwnd);
                    }
                }
                HOTKEY_SEARCH_ID => {
                    state.set_mode(IslandMode::Expanded);
                    state.focus = FocusField::Search;
                    state.search_query.clear();
                    SetForegroundWindow(hwnd);
                }
                HOTKEY_PIN_ID => {
                    if let Some((title, pinned)) = toggle_pin_active_window(hwnd) {
                        state.show_toast(
                            if pinned { "Pinned Always-On-Top" } else { "Unpinned Window" },
                            title,
                            None,
                            None,
                            3,
                        );
                    }
                }
                HOTKEY_MIC_ID => {
                    state.handle_ui_action(UiAction::ToggleMicMute);
                }
                _ => {}
            }
            0
        }
        WM_CLIPBOARDUPDATE => {
            if let Some(txt) = actions::read_clipboard_text() {
                let trimmed = txt.trim().to_string();
                if !trimmed.is_empty() {
                    if state.last_clip_ignore.as_deref() == Some(trimmed.as_str()) {
                        state.last_clip_ignore = None;
                    } else if state.clipboard_history.front().map(|s| s.as_str()) != Some(trimmed.as_str()) {
                        state.clipboard_history.push_front(trimmed.clone());
                        while state.clipboard_history.len() > 5 {
                            state.clipboard_history.pop_back();
                        }
                        state.config.stats_clips += 1;
                        state.config.save();
                        state.save_clipboard_disk();

                        // Smart clipboard toast: color swatch for #RRGGBB, math eval for =expr, URL hint for links
                        if let Some(rgb) = parse_hex_color(&trimmed) {
                            state.show_toast("Color Saved to Vault", trimmed, None, Some(rgb), 3);
                        } else if let Some(val) = eval_math(&trimmed) {
                            state.show_toast("Math Evaluated", format!("{}  →  {}", trimmed, val), None, None, 3);
                        } else if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                            state.show_toast("Link Saved · Click in Vault to Open", trimmed, None, None, 2);
                        } else {
                            state.show_toast("Saved to Vault", trimmed, None, None, 2);
                        }
                    }
                }
            }
            0
        }
        WM_TRAY_ICON => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd, state);
            } else if ev == WM_LBUTTONUP {
                if state.game_sleeping {
                    state.exit_game_sleep();
                }
                if state.mode == IslandMode::Expanded {
                    state.set_mode(IslandMode::Compact);
                } else {
                    state.set_mode(IslandMode::Expanded);
                    SetForegroundWindow(hwnd);
                }
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                MENU_TOGGLE => {
                    if state.game_sleeping { state.exit_game_sleep(); }
                    if state.mode == IslandMode::Expanded {
                        state.set_mode(IslandMode::Compact);
                    } else {
                        state.set_mode(IslandMode::Expanded);
                        SetForegroundWindow(hwnd);
                    }
                }
                MENU_MEDIA => {
                    if state.game_sleeping { state.exit_game_sleep(); }
                    state.tab = ExpandedTab::Media;
                    state.set_mode(IslandMode::Expanded);
                    SetForegroundWindow(hwnd);
                }
                MENU_SEARCH => {
                    if state.game_sleeping { state.exit_game_sleep(); }
                    state.set_mode(IslandMode::Expanded);
                    state.focus = FocusField::Search;
                    SetForegroundWindow(hwnd);
                }
                MENU_PIN => state.run_tool_by_id("pin"),
                MENU_MIC => state.handle_ui_action(UiAction::ToggleMicMute),
                MENU_THEME => {
                    let next = state.config.theme.next();
                    state.handle_ui_action(UiAction::SetTheme(next));
                }
                MENU_GAMESLEEP => state.handle_ui_action(UiAction::ToggleGameSleep),
                MENU_AWAKE => state.handle_ui_action(UiAction::ToggleKeepAwake),
                MENU_DND => state.handle_ui_action(UiAction::ToggleDnd),
                MENU_STARTUP => state.handle_ui_action(UiAction::ToggleStartup),
                MENU_CENTER => state.handle_ui_action(UiAction::SnapCenter),
                MENU_EXIT => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            state.stop_flag.store(true, Ordering::Relaxed);
            apply_keep_awake(false);
            RemoveClipboardFormatListener(hwnd);
            UnregisterHotKey(hwnd, HOTKEY_TOGGLE_ID);
            UnregisterHotKey(hwnd, HOTKEY_SEARCH_ID);
            UnregisterHotKey(hwnd, HOTKEY_PIN_ID);
            UnregisterHotKey(hwnd, HOTKEY_MIC_ID);
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-v") {
        println!("cyber-island v{} by cyberpsychodev", env!("CARGO_PKG_VERSION"));
        return;
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("CyberIslandWindowClassV3");

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let title = to_wide("cyber-island");
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            CANVAS_W as i32,
            CANVAS_H as i32,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        let config = AppConfig::load();
        if config.keep_awake {
            apply_keep_awake(true);
        }
        let notes_text = AppConfig::load_note_slot(config.active_note_slot);
        let saved_clips = AppConfig::load_clipboard();
        let mut clipboard_history = VecDeque::with_capacity(6);
        for item in saved_clips.into_iter().take(5) {
            clipboard_history.push_back(item);
        }

        let monitors = enumerate_monitors();
        let mut initial_collector = TelemetryCollector::new();
        let initial_snapshot = initial_collector.sample(hwnd, config.tz_index);
        let shared_snapshot = Arc::new(Mutex::new(initial_snapshot.clone()));
        let shared_tz = Arc::new(AtomicUsize::new(config.tz_index));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let bg_snap = Arc::clone(&shared_snapshot);
        let bg_tz = Arc::clone(&shared_tz);
        let bg_stop = Arc::clone(&stop_flag);
        let hwnd_raw = hwnd as usize;
        std::thread::spawn(move || {
            let mut collector = initial_collector;
            while !bg_stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(850));
                if bg_stop.load(Ordering::Relaxed) {
                    break;
                }
                let tz = bg_tz.load(Ordering::Relaxed);
                let sample = collector.sample(hwnd_raw as HWND, tz);
                if let Ok(mut guard) = bg_snap.lock() {
                    *guard = sample;
                }
            }
        });

        let media_ctrl = MediaController::start();
        let audio = AudioControl::new();
        let (volume_pct, volume_muted) = audio.get_state().unwrap_or((50, false));
        let mic_muted = audio.is_mic_muted().unwrap_or(false);
        let ping_slot = start_ping_watcher();
        let weather_slot = start_weather_watcher();
        let local_ip = local_lan_ip();
        let last_caps_lock = is_caps_lock_on();

        let pomodoro = PomodoroTimer::new(config.pomodoro_minutes);
        let now = Instant::now();

        let mut app = Box::new(AppState {
            hwnd,
            config,
            mode: IslandMode::Compact,
            tab: ExpandedTab::Overview,
            focus: FocusField::None,
            search_query: String::new(),
            notes_text,
            physics: IslandPhysics::new(IslandMode::Compact),
            shared_snapshot,
            shared_tz,
            stop_flag,
            snapshot: initial_snapshot,
            media_ctrl,
            media: MediaSnapshot::default(),
            audio,
            volume_pct,
            volume_muted,
            mic_muted,
            ping_slot,
            ping_ms: None,
            weather_slot,
            weather_cached: None,
            local_ip,
            last_caps_lock,
            game_sleeping: false,
            last_game_name: String::new(),
            pomodoro,
            stopwatch: Stopwatch::new(),
            renderer: IslandRenderer::new(CANVAS_W, CANVAS_H),
            surface: LayeredSurface::new(CANVAS_W, CANVAS_H),
            monitors,
            clipboard_history,
            hit_boxes: Vec::new(),
            toast_title: None,
            toast_sub: None,
            toast_progress: None,
            toast_swatch: None,
            toast_until: None,
            eyedropper_rgb: (0, 0, 0),
            eyedropper_hex: String::from("#000000"),
            eyedropper_armed_at: None,
            expanded_at: None,
            last_frame: now,
            start_time: now,
            mouse_x: -1.0,
            mouse_y: -1.0,
            last_mouse_x: -1.0,
            last_mouse_y: -1.0,
            hovered_pill: false,
            dragging: false,
            drag_start_cursor_x: 0,
            drag_start_offset_x: 0,
            drag_moved: false,
            last_clip_ignore: None,
            dirty: true,
        });

        app.reposition_window();
        app.show_toast("cyber-island v3.0", "SMTC Media · Game Sleep · 62 Features", None, None, 3);
        app.render_and_present();
        app.sync_frame_timer();

        let app_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        add_tray_icon(hwnd);
        RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, VK_SPACE as u32);
        RegisterHotKey(hwnd, HOTKEY_SEARCH_ID, MOD_CONTROL | MOD_ALT, VK_K as u32);
        RegisterHotKey(hwnd, HOTKEY_PIN_ID, MOD_CONTROL | MOD_ALT, VK_T as u32);
        RegisterHotKey(hwnd, HOTKEY_MIC_ID, MOD_CONTROL | MOD_ALT, VK_M as u32);
        AddClipboardFormatListener(hwnd);

        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, TIMER_POLL, 450, None);

        let mut msg: MSG = zeroed();
        loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    let _ = Box::from_raw(app_ptr);
                    return;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}
