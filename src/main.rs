//! cyber-island v2.0.0 — Ultra-fast native Rust Dynamic Island for Windows 10 & 11.
//! Minimal matte-obsidian editorial design inspired by Riftroam V3 / Linear / Raycast.
//! Crafted by cyberpsychodev.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod config;
mod extras;
mod physics;
mod pomodoro;
mod renderer;
mod telemetry;
mod theme;

use crate::config::{set_startup_enabled, AppConfig};
use crate::extras::{
    apply_keep_awake, eval_math, launch_task_manager, launch_windows_settings, sample_screen_color,
    trigger_sleep, Stopwatch, WORLD_ZONES,
};
use crate::physics::{IslandMode, IslandPhysics};
use crate::pomodoro::PomodoroTimer;
use crate::renderer::{
    ExpandedTab, FocusField, HitBox, IslandRenderer, RenderState, UiAction, ALL_TOOLS,
};
use crate::telemetry::{enumerate_monitors, MonitorRect, SystemSnapshot, TelemetryCollector};
use std::collections::VecDeque;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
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
    VK_ESCAPE, VK_K, VK_LBUTTON, VK_RETURN, VK_SPACE,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetWindowLongPtrW, LoadCursorW, LoadIconW, PeekMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION, MF_SEPARATOR, MF_STRING,
    MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, ULW_ALPHA, WM_APP, WM_CHAR, WM_CLIPBOARDUPDATE, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

const CANVAS_W: u32 = 576;
const CANVAS_H: u32 = 340;
const TIMER_FRAME: usize = 1;
const TIMER_TELEMETRY: usize = 2;
const HOTKEY_TOGGLE_ID: i32 = 0xC7B3;
const WM_TRAY_ICON: u32 = WM_APP + 1;

const MENU_TOGGLE: usize = 1001;
const MENU_THEME: usize = 1002;
const MENU_AWAKE: usize = 1003;
const MENU_DND: usize = 1004;
const MENU_AUTOHIDE: usize = 1005;
const MENU_STARTUP: usize = 1006;
const MENU_CENTER: usize = 1007;
const MENU_EXIT: usize = 1008;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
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
    telemetry_collector: TelemetryCollector,
    snapshot: SystemSnapshot,
    pomodoro: PomodoroTimer,
    stopwatch: Stopwatch,
    renderer: IslandRenderer,
    monitors: Vec<MonitorRect>,
    clipboard_history: VecDeque<String>,
    hit_boxes: Vec<HitBox>,
    toast_title: Option<String>,
    toast_sub: Option<String>,
    toast_until: Option<Instant>,
    eyedropper_rgb: (u8, u8, u8),
    eyedropper_hex: String,
    eyedropper_armed_at: Option<Instant>,
    expanded_at: Option<Instant>,
    last_frame: Instant,
    start_time: Instant,
    mouse_x: f32,
    mouse_y: f32,
    hovered_pill: bool,
    dragging: bool,
    drag_start_cursor_x: i32,
    drag_start_offset_x: i32,
    drag_moved: bool,
    last_clip_ignore: Option<String>,
}

impl AppState {
    fn show_toast(&mut self, title: impl Into<String>, sub: impl Into<String>, secs: u64) {
        if self.config.dnd_mode {
            return;
        }
        self.toast_title = Some(title.into());
        self.toast_sub = Some(sub.into());
        self.toast_until = Some(Instant::now() + Duration::from_secs(secs));
        if self.mode != IslandMode::Expanded && self.mode != IslandMode::Eyedropper {
            self.set_mode(IslandMode::Toast);
        }
    }

    fn set_mode(&mut self, mode: IslandMode) {
        if self.mode != mode {
            self.mode = mode;
            self.physics.set_mode(mode);
            if mode == IslandMode::Expanded {
                self.expanded_at = Some(Instant::now());
            } else {
                self.focus = FocusField::None;
                self.search_query.clear();
            }
        }
    }

    fn sync_frame_timer(&self) {
        let interval = if self.config.eco_mode { 33 } else { 8 };
        unsafe {
            SetTimer(self.hwnd, TIMER_FRAME, interval, None);
        }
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

    fn telemetry_media_active(&self) -> bool {
        self.snapshot.media_title.is_some()
    }

    fn render_and_present(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        // Expire temporary toasts
        if let Some(until) = self.toast_until {
            if now >= until {
                self.toast_until = None;
                self.toast_title = None;
                self.toast_sub = None;
                if self.mode == IslandMode::Toast {
                    self.set_mode(if self.hovered_pill {
                        IslandMode::Hover
                    } else {
                        IslandMode::Compact
                    });
                }
            }
        }

        // Tick Pomodoro
        if self.pomodoro.tick() {
            self.config.stats_focus_sessions += 1;
            self.config.save();
            self.show_toast("Focus session complete", "Nice work — take a short break.", 5);
        }

        // Cursor position relative to island canvas
        let mut pt = POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut pt);
        }
        let idx = self.config.monitor_index % self.monitors.len().max(1);
        let mon = self.monitors[idx];
        let win_x = mon.left + (mon.width() - CANVAS_W as i32) / 2 + self.config.offset_x;
        let win_y = mon.top + self.config.top_margin;
        self.mouse_x = (pt.x - win_x) as f32;
        self.mouse_y = (pt.y - win_y) as f32;

        // Eyedropper live color sampling & global click capture
        if self.mode == IslandMode::Eyedropper {
            let (r, g, b, hex) = sample_screen_color(pt.x, pt.y);
            self.eyedropper_rgb = (r, g, b);
            self.eyedropper_hex = hex.clone();
            let armed_ok = self
                .eyedropper_armed_at
                .map(|t| now.duration_since(t) > Duration::from_millis(320))
                .unwrap_or(true);
            if armed_ok && (unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } & (0x8000u16 as i16)) != 0 {
                self.last_clip_ignore = Some(hex.clone());
                actions::write_clipboard_text(&hex);
                self.set_mode(IslandMode::Compact);
                self.show_toast("Color copied", format!("{}  ·  RGB({}, {}, {})", hex, r, g, b), 3);
            }
        }

        // Also reveal instantly if user moves mouse to the top edge of the monitor
        if self.mode == IslandMode::Hidden && pt.y <= mon.top + 6 {
            self.set_mode(IslandMode::Compact);
        }

        // Smart click-outside auto-collapse when Expanded (Spotlight/Raycast feel)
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
            if self.mode == IslandMode::Compact && inside {
                self.set_mode(IslandMode::Hover);
            } else if self.mode == IslandMode::Hover && !inside {
                self.set_mode(IslandMode::Compact);
            }
        }

        let active_anim = self.physics.step(dt);
        let needs_present = active_anim
            || self.mode == IslandMode::Eyedropper
            || self.stopwatch.running
            || self.telemetry_media_active()
            || self.hovered_pill
            || self.mode == IslandMode::Expanded
            || self.mode == IslandMode::Toast
            || (now.duration_since(self.start_time).as_millis() % 250 < 20);
        if !needs_present {
            return;
        }

        let anim_time = now.duration_since(self.start_time).as_secs_f32();
        let render_state = RenderState {
            mode: self.mode,
            tab: self.tab,
            focus: self.focus,
            search_query: &self.search_query,
            notes_text: &self.notes_text,
            physics: &self.physics,
            telemetry: &self.snapshot,
            pomodoro: &self.pomodoro,
            stopwatch: &self.stopwatch,
            config: &self.config,
            clipboard_history: &self.clipboard_history,
            toast_title: self.toast_title.as_deref(),
            toast_sub: self.toast_sub.as_deref(),
            eyedropper_rgb: self.eyedropper_rgb,
            eyedropper_hex: &self.eyedropper_hex,
            anim_time,
            mouse_x: self.mouse_x,
            mouse_y: self.mouse_y,
            monitor_count: self.monitors.len(),
        };

        let (bgra, hits) = self.renderer.render(CANVAS_W, CANVAS_H, &render_state);
        self.hit_boxes = hits;
        present_layered_window(self.hwnd, CANVAS_W as i32, CANVAS_H as i32, &bgra);
    }

    fn run_tool_by_id(&mut self, id: &str) {
        self.search_query.clear();
        self.focus = FocusField::None;
        match id {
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
                    if self.config.keep_awake { "Display sleep prevented" } else { "Normal power schedule restored" },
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
            "lock" => {
                actions::lock_workstation();
            }
            _ => {}
        }
    }

    fn handle_ui_action(&mut self, action: UiAction) {
        match action {
            UiAction::SwitchTab(t) => {
                self.tab = t;
                self.focus = FocusField::None;
            }
            UiAction::FocusSearch => {
                self.focus = FocusField::Search;
                unsafe {
                    SetForegroundWindow(self.hwnd);
                }
            }
            UiAction::FocusNotes => {
                self.focus = FocusField::Notes;
                unsafe {
                    SetForegroundWindow(self.hwnd);
                }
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
                self.show_toast("Copied result", val, 2);
            }
            UiAction::MediaPrev => actions::media_prev(),
            UiAction::MediaPlayPause => actions::media_play_pause(),
            UiAction::MediaNext => actions::media_next(),
            UiAction::PomodoroToggle => self.pomodoro.toggle(),
            UiAction::PomodoroPlus5 => self.pomodoro.add_five_minutes(),
            UiAction::PomodoroReset => self.pomodoro.reset(),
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
                self.show_toast("Copied glyph", sym, 2);
            }
            UiAction::CopyClip(idx) => {
                if let Some(txt) = self.clipboard_history.get(idx).cloned() {
                    self.last_clip_ignore = Some(txt.clone());
                    actions::write_clipboard_text(&txt);
                    self.set_mode(IslandMode::Compact);
                    self.show_toast("Restored from Vault", txt, 2);
                }
            }
            UiAction::CopyNotes => {
                let txt = self.notes_text.clone();
                self.last_clip_ignore = Some(txt.clone());
                actions::write_clipboard_text(&txt);
                self.show_toast("Scratchpad copied", "Note copied to clipboard", 2);
            }
            UiAction::ClearNotes => {
                self.notes_text.clear();
                AppConfig::save_notes(&self.notes_text);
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
                self.config.save();
                self.snapshot = self.telemetry_collector.sample(self.hwnd, self.config.tz_index);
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

fn present_layered_window(hwnd: HWND, w: i32, h: i32, bgra: &[u8]) {
    unsafe {
        let screen_dc = GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);

        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };

        let mut bits: *mut core::ffi::c_void = null_mut();
        let hbitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !hbitmap.is_null() && !bits.is_null() {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
            let old = SelectObject(mem_dc, hbitmap);

            let size = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            UpdateLayeredWindow(hwnd, screen_dc, null(), &size, mem_dc, &pt_src, 0, &blend, ULW_ALPHA);
            SelectObject(mem_dc, old);
            DeleteObject(hbitmap);
        }

        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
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
        let tip = to_wide("cyber-island v2.0 — Dynamic Island (cyberpsychodev)");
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
        append(MENU_THEME, &format!("Theme: {}", state.config.theme.name()));
        append(MENU_AWAKE, if state.config.keep_awake { "Keep Awake: ON" } else { "Keep Awake: OFF" });
        append(MENU_DND, if state.config.dnd_mode { "Do Not Disturb: ON" } else { "Do Not Disturb: OFF" });
        append(MENU_AUTOHIDE, if state.config.fullscreen_auto_hide { "Fullscreen Auto-Hide: ON" } else { "Fullscreen Auto-Hide: OFF" });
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
            } else if wparam == TIMER_TELEMETRY {
                state.snapshot = state.telemetry_collector.sample(hwnd, state.config.tz_index);
                if state.config.fullscreen_auto_hide && state.mode != IslandMode::Eyedropper {
                    if state.snapshot.fullscreen_active && state.mode != IslandMode::Hidden {
                        state.set_mode(IslandMode::Hidden);
                    } else if !state.snapshot.fullscreen_active && state.mode == IslandMode::Hidden {
                        state.set_mode(IslandMode::Compact);
                    }
                }
            }
            0
        }
        WM_KEYDOWN => {
            let vk = (wparam & 0xFFFF) as u16;
            let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) & (0x8000u16 as i16)) != 0;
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
                    AppConfig::save_notes(&state.notes_text);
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
                        }
                    }
                } else if state.focus == FocusField::Notes {
                    state.notes_text.push('\n');
                    AppConfig::save_notes(&state.notes_text);
                }
            }
            0
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32) {
                if !ch.is_control() {
                    if state.focus == FocusField::Search {
                        if state.search_query.len() < 48 {
                            state.search_query.push(ch);
                        }
                    } else if state.focus == FocusField::Notes {
                        if state.notes_text.len() < 400 {
                            state.notes_text.push(ch);
                            AppConfig::save_notes(&state.notes_text);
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
            actions::volume_mute();
            state.show_toast("Audio", "Toggled system mute", 2);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16;
            if delta > 0 {
                actions::volume_up();
                state.show_toast("Volume Up", "System master volume increased", 2);
            } else {
                actions::volume_down();
                state.show_toast("Volume Down", "System master volume decreased", 2);
            }
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_TOGGLE_ID {
                if state.mode == IslandMode::Expanded {
                    state.set_mode(IslandMode::Compact);
                } else {
                    state.set_mode(IslandMode::Expanded);
                    SetForegroundWindow(hwnd);
                }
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
                        state.show_toast("Saved to Vault", trimmed, 2);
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
                    if state.mode == IslandMode::Expanded {
                        state.set_mode(IslandMode::Compact);
                    } else {
                        state.set_mode(IslandMode::Expanded);
                        SetForegroundWindow(hwnd);
                    }
                }
                MENU_THEME => {
                    let next = state.config.theme.next();
                    state.handle_ui_action(UiAction::SetTheme(next));
                }
                MENU_AWAKE => state.handle_ui_action(UiAction::ToggleKeepAwake),
                MENU_DND => state.handle_ui_action(UiAction::ToggleDnd),
                MENU_AUTOHIDE => state.handle_ui_action(UiAction::ToggleFullscreenHide),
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
            apply_keep_awake(false);
            RemoveClipboardFormatListener(hwnd);
            UnregisterHotKey(hwnd, HOTKEY_TOGGLE_ID);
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
        // Native Per-Monitor V2 DPI Awareness for sharp rendering on 100-200% Windows 10/11 displays
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("CyberIslandWindowClassV2");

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
        let notes_text = AppConfig::load_notes();
        let monitors = enumerate_monitors();
        let mut collector = TelemetryCollector::new();
        let snapshot = collector.sample(hwnd, config.tz_index);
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
            telemetry_collector: collector,
            snapshot,
            pomodoro,
            stopwatch: Stopwatch::new(),
            renderer: IslandRenderer::new(),
            monitors,
            clipboard_history: VecDeque::with_capacity(6),
            hit_boxes: Vec::new(),
            toast_title: None,
            toast_sub: None,
            toast_until: None,
            eyedropper_rgb: (0, 0, 0),
            eyedropper_hex: String::from("#000000"),
            eyedropper_armed_at: None,
            expanded_at: None,
            last_frame: now,
            start_time: now,
            mouse_x: -1.0,
            mouse_y: -1.0,
            hovered_pill: false,
            dragging: false,
            drag_start_cursor_x: 0,
            drag_start_offset_x: 0,
            drag_moved: false,
            last_clip_ignore: None,
        });

        app.reposition_window();
        app.show_toast("cyber-island v2.0", "Press Ctrl+Alt+Space or click to expand", 3);
        app.render_and_present();
        app.sync_frame_timer();

        let app_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        add_tray_icon(hwnd);
        RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, VK_SPACE as u32);
        AddClipboardFormatListener(hwnd);

        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, TIMER_TELEMETRY, 1000, None);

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
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}
