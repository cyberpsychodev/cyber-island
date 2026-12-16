//! cyber-island — Ultra-fast native Rust Dynamic Island for Windows 10 & 11.
//! Crafted by cyberpsychodev.
//!
//! Architecture:
//! - True per-pixel alpha Win32 layered window (`WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`)
//! - 120 FPS critically-damped spring physics + pure-Rust tiny-skia/fontdue rendering
//! - Global hotkey (`Ctrl+Alt+Space`), System Tray icon & menu, Clipboard listener,
//!   Scroll-wheel volume control, Drag-to-reposition, Fullscreen auto-hide, and 20 native features.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod config;
mod physics;
mod pomodoro;
mod renderer;
mod telemetry;
mod theme;

use crate::config::{set_startup_enabled, AppConfig};
use crate::physics::{IslandMode, IslandPhysics};
use crate::pomodoro::PomodoroTimer;
use crate::renderer::{ExpandedTab, HitBox, IslandRenderer, RenderState, UiAction};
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
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, VK_SPACE,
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
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, ULW_ALPHA, WM_APP, WM_CLIPBOARDUPDATE, WM_COMMAND, WM_DESTROY,
    WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_QUIT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

const CANVAS_W: u32 = 520;
const CANVAS_H: u32 = 270;
const TIMER_FRAME: usize = 1;
const TIMER_TELEMETRY: usize = 2;
const HOTKEY_TOGGLE_ID: i32 = 0xC7B3;
const WM_TRAY_ICON: u32 = WM_APP + 1;

const MENU_TOGGLE: usize = 1001;
const MENU_THEME: usize = 1002;
const MENU_AUTOHIDE: usize = 1003;
const MENU_STARTUP: usize = 1004;
const MENU_CENTER: usize = 1005;
const MENU_EXIT: usize = 1006;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct AppState {
    hwnd: HWND,
    config: AppConfig,
    mode: IslandMode,
    tab: ExpandedTab,
    physics: IslandPhysics,
    telemetry_collector: TelemetryCollector,
    snapshot: SystemSnapshot,
    pomodoro: PomodoroTimer,
    renderer: IslandRenderer,
    monitors: Vec<MonitorRect>,
    clipboard_history: VecDeque<String>,
    hit_boxes: Vec<HitBox>,
    toast_title: Option<String>,
    toast_sub: Option<String>,
    toast_until: Option<Instant>,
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
        self.toast_title = Some(title.into());
        self.toast_sub = Some(sub.into());
        self.toast_until = Some(Instant::now() + Duration::from_secs(secs));
        if self.mode != IslandMode::Expanded {
            self.set_mode(IslandMode::Toast);
        }
    }

    fn set_mode(&mut self, mode: IslandMode) {
        if self.mode != mode {
            self.mode = mode;
            self.physics.set_mode(mode);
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
            self.show_toast("FOCUS COMPLETE", "Pomodoro session finished — take a break!", 5);
        }

        // Track cursor hover & auto-collapse if mouse leaves expanded area? (Keep expanded until click outside or X)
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

        let inside = self.is_point_inside_pill(self.mouse_x, self.mouse_y);
        if inside != self.hovered_pill {
            self.hovered_pill = inside;
            if self.mode == IslandMode::Compact && inside {
                self.set_mode(IslandMode::Hover);
            } else if self.mode == IslandMode::Hover && !inside {
                self.set_mode(IslandMode::Compact);
            }
        }

        // Step spring physics
        self.physics.step(dt);

        let anim_time = now.duration_since(self.start_time).as_secs_f32();
        let render_state = RenderState {
            mode: self.mode,
            tab: self.tab,
            physics: &self.physics,
            telemetry: &self.snapshot,
            pomodoro: &self.pomodoro,
            config: &self.config,
            clipboard_history: &self.clipboard_history,
            toast_title: self.toast_title.as_deref(),
            toast_sub: self.toast_sub.as_deref(),
            anim_time,
            mouse_x: self.mouse_x,
            mouse_y: self.mouse_y,
            monitor_count: self.monitors.len(),
        };

        let (bgra, hits) = self.renderer.render(CANVAS_W, CANVAS_H, &render_state);
        self.hit_boxes = hits;
        present_layered_window(self.hwnd, CANVAS_W as i32, CANVAS_H as i32, &bgra);
    }

    fn handle_ui_action(&mut self, action: UiAction) {
        match action {
            UiAction::SwitchTab(t) => self.tab = t,
            UiAction::MediaPrev => {
                actions::media_prev();
                self.show_toast("MEDIA", "Previous Track", 2);
            }
            UiAction::MediaPlayPause => {
                actions::media_play_pause();
            }
            UiAction::MediaNext => {
                actions::media_next();
                self.show_toast("MEDIA", "Next Track", 2);
            }
            UiAction::PomodoroToggle => {
                self.pomodoro.toggle();
            }
            UiAction::PomodoroPlus5 => {
                self.pomodoro.add_five_minutes();
            }
            UiAction::PomodoroReset => {
                self.pomodoro.reset();
            }
            UiAction::QuickSnip => {
                self.set_mode(IslandMode::Compact);
                actions::trigger_screenshot_snip();
            }
            UiAction::QuickTerminal => {
                actions::launch_terminal();
            }
            UiAction::QuickMute => {
                actions::volume_mute();
                self.show_toast("AUDIO", "Toggled System Mute", 2);
            }
            UiAction::QuickLock => {
                actions::lock_workstation();
            }
            UiAction::ToggleFullscreenHide => {
                self.config.fullscreen_auto_hide = !self.config.fullscreen_auto_hide;
                self.config.save();
            }
            UiAction::ToggleStartup => {
                let next = !self.config.run_at_startup;
                if set_startup_enabled(next) {
                    self.config.run_at_startup = next;
                    self.config.save();
                }
            }
            UiAction::CycleTheme => {
                self.config.theme = self.config.theme.next();
                self.config.save();
                let name = self.config.theme.name();
                self.show_toast("THEME", name, 2);
            }
            UiAction::CycleMonitor => {
                self.monitors = enumerate_monitors();
                self.config.monitor_index = (self.config.monitor_index + 1) % self.monitors.len().max(1);
                self.config.offset_x = 0;
                self.config.save();
                self.reposition_window();
            }
            UiAction::ToggleSeconds => {
                self.config.show_seconds = !self.config.show_seconds;
                self.config.save();
            }
            UiAction::SnapCenter => {
                self.config.offset_x = 0;
                self.config.save();
                self.reposition_window();
            }
            UiAction::Collapse => {
                self.set_mode(IslandMode::Compact);
            }
            UiAction::CopyClip(idx) => {
                if let Some(txt) = self.clipboard_history.get(idx).cloned() {
                    self.last_clip_ignore = Some(txt.clone());
                    actions::write_clipboard_text(&txt);
                    self.set_mode(IslandMode::Compact);
                    self.show_toast("CLIPBOARD VAULT", "Restored snippet to clipboard!", 2);
                }
            }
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
            biHeight: -h, // top-down DIB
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

            UpdateLayeredWindow(
                hwnd,
                screen_dc,
                null(),
                &size,
                mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );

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
        let tip = to_wide("cyber-island — Dynamic Island (cyberpsychodev)");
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
        append(
            MENU_TOGGLE,
            if state.mode == IslandMode::Expanded {
                "Collapse Island (Ctrl+Alt+Space)"
            } else {
                "Expand Island (Ctrl+Alt+Space)"
            },
        );
        append(MENU_THEME, &format!("Switch Theme ({})", state.config.theme.name()));
        append(
            MENU_AUTOHIDE,
            if state.config.fullscreen_auto_hide {
                "Fullscreen Auto-Hide: ON"
            } else {
                "Fullscreen Auto-Hide: OFF"
            },
        );
        append(
            MENU_STARTUP,
            if state.config.run_at_startup {
                "Run at Windows Startup: ON"
            } else {
                "Run at Windows Startup: OFF"
            },
        );
        append(MENU_CENTER, "Snap to Top-Center");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(MENU_EXIT, "Exit cyber-island");

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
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
                state.snapshot = state.telemetry_collector.sample(hwnd);
                if state.config.fullscreen_auto_hide {
                    if state.snapshot.fullscreen_active && state.mode != IslandMode::Hidden {
                        state.set_mode(IslandMode::Hidden);
                    } else if !state.snapshot.fullscreen_active && state.mode == IslandMode::Hidden {
                        state.set_mode(IslandMode::Compact);
                    }
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            if state.mode == IslandMode::Expanded {
                // Check interactive buttons first
                if let Some(hit) = state.hit_boxes.iter().find(|h| h.contains(lx, ly)).copied() {
                    state.handle_ui_action(hit.action);
                    return 0;
                }
            }
            // Start horizontal drag-to-reposition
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
                    // Magnetic snap to center within +-18px
                    state.config.offset_x = if raw.abs() < 18 { 0 } else { raw.clamp(-600, 600) };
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
            } else if state.mode != IslandMode::Expanded {
                state.set_mode(IslandMode::Expanded);
            }
            0
        }
        WM_RBUTTONUP => {
            show_tray_menu(hwnd, state);
            0
        }
        WM_MBUTTONDOWN => {
            actions::volume_mute();
            state.show_toast("VOLUME", "Muted / Unmuted", 2);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16;
            if delta > 0 {
                actions::volume_up();
                state.show_toast("VOLUME UP", "Master system volume increased", 2);
            } else {
                actions::volume_down();
                state.show_toast("VOLUME DOWN", "Master system volume decreased", 2);
            }
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_TOGGLE_ID {
                if state.mode == IslandMode::Expanded {
                    state.set_mode(IslandMode::Compact);
                } else {
                    state.set_mode(IslandMode::Expanded);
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
                        state.show_toast("COPIED TO VAULT", trimmed, 2);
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
                    }
                }
                MENU_THEME => state.handle_ui_action(UiAction::CycleTheme),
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
    // CLI smoke-test flags (`--version`, `--help`) for CI verification
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-v") {
        println!("cyber-island v{} by cyberpsychodev", env!("CARGO_PKG_VERSION"));
        return;
    }

    unsafe {
        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("CyberIslandWindowClass");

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

        let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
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
        let monitors = enumerate_monitors();
        let mut collector = TelemetryCollector::new();
        let snapshot = collector.sample(hwnd);
        let pomodoro = PomodoroTimer::new(config.pomodoro_minutes);
        let now = Instant::now();

        let mut app = Box::new(AppState {
            hwnd,
            config,
            mode: IslandMode::Compact,
            tab: ExpandedTab::Hud,
            physics: IslandPhysics::new(IslandMode::Compact),
            telemetry_collector: collector,
            snapshot,
            pomodoro,
            renderer: IslandRenderer::new(),
            monitors,
            clipboard_history: VecDeque::with_capacity(6),
            hit_boxes: Vec::new(),
            toast_title: None,
            toast_sub: None,
            toast_until: None,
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
        app.show_toast("CYBER ISLAND ONLINE", "Ctrl+Alt+Space · Scroll for Volume", 3);
        app.render_and_present();

        let app_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);

        add_tray_icon(hwnd);
        RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, VK_SPACE as u32);
        AddClipboardFormatListener(hwnd);

        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        // ~120 FPS animation timer (8ms) + 1Hz system telemetry timer (1000ms)
        SetTimer(hwnd, TIMER_FRAME, 8, None);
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
