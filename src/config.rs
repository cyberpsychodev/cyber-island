//! Persistent JSON configuration (%APPDATA%\cyber-island\config.json),
//! sticky scratchpad persistence, and native Windows HKCU Run-at-Startup Registry management.

use crate::theme::ThemeKind;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeKind,
    pub monitor_index: usize,
    pub top_margin: i32,
    pub offset_x: i32,
    pub fullscreen_auto_hide: bool,
    pub game_sleep_mode: bool,
    pub minimal_pill: bool,
    pub active_note_slot: usize,
    pub show_seconds: bool,
    pub pomodoro_minutes: u64,
    pub run_at_startup: bool,
    // v2.0.0 additions
    pub keep_awake: bool,
    pub dnd_mode: bool,
    pub eco_mode: bool,
    pub opacity_level: u8, // 0 = 100%, 1 = 92%, 2 = 82%
    pub tz_index: usize,
    pub starred_tools: Vec<String>,
    pub stats_clips: u64,
    pub stats_focus_sessions: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeKind::RiftRose,
            monitor_index: 0,
            top_margin: 10,
            offset_x: 0,
            fullscreen_auto_hide: true,
            game_sleep_mode: true,
            minimal_pill: false,
            active_note_slot: 0,
            show_seconds: false,
            pomodoro_minutes: 25,
            run_at_startup: false,
            keep_awake: false,
            dnd_mode: false,
            eco_mode: false,
            opacity_level: 0,
            tz_index: 0,
            starred_tools: vec![
                "pin".to_string(),
                "snip".to_string(),
                "picker".to_string(),
                "terminal".to_string(),
            ],
            stats_clips: 0,
            stats_focus_sessions: 0,
        }
    }
}

impl AppConfig {
    pub fn app_dir() -> PathBuf {
        let base = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("cyber-island")
    }

    pub fn config_path() -> PathBuf {
        Self::app_dir().join("config.json")
    }

    pub fn notes_path() -> PathBuf {
        Self::app_dir().join("notes.txt")
    }

    pub fn clipboard_path() -> PathBuf {
        Self::app_dir().join("clipboard.json")
    }

    pub fn opacity_factor(&self) -> f32 {
        match self.opacity_level % 3 {
            1 => 0.92,
            2 => 0.82,
            _ => 1.0,
        }
    }

    pub fn load_clipboard() -> Vec<String> {
        fs::read_to_string(Self::clipboard_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_clipboard(items: &[String]) {
        let path = Self::clipboard_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(items) {
            let _ = fs::write(path, json);
        }
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&raw) {
                cfg.run_at_startup = is_startup_enabled();
                return cfg;
            }
        }
        let mut def = Self::default();
        def.run_at_startup = is_startup_enabled();
        def
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn toggle_star(&mut self, tool_id: &str) -> bool {
        if let Some(pos) = self.starred_tools.iter().position(|s| s == tool_id) {
            self.starred_tools.remove(pos);
            self.save();
            false
        } else {
            if self.starred_tools.len() >= 4 {
                self.starred_tools.remove(0);
            }
            self.starred_tools.push(tool_id.to_string());
            self.save();
            true
        }
    }

    pub fn is_starred(&self, tool_id: &str) -> bool {
        self.starred_tools.iter().any(|s| s == tool_id)
    }

    pub fn notes_slot_path(slot: usize) -> PathBuf {
        let idx = slot % 3;
        if idx == 0 {
            Self::app_dir().join("notes.txt")
        } else {
            Self::app_dir().join(format!("notes_{}.txt", idx + 1))
        }
    }

    pub fn load_note_slot(slot: usize) -> String {
        fs::read_to_string(Self::notes_slot_path(slot))
            .unwrap_or_else(|_| format!("Note {} — click here to type.", (slot % 3) + 1))
    }

    pub fn save_note_slot(slot: usize, content: &str) {
        let path = Self::notes_slot_path(slot);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, content);
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "CyberIsland";

pub fn is_startup_enabled() -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let name = to_wide(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut len: u32 = 0;
        let exists = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut len,
        ) == 0;
        RegCloseKey(hkey);
        exists
    }
}

pub fn set_startup_enabled(enable: bool) -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let name = to_wide(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) != 0 {
            return false;
        }
        let ok = if enable {
            let exe = std::env::current_exe()
                .ok()
                .and_then(|p| p.to_str().map(|s| format!("\"{}\"", s)))
                .unwrap_or_default();
            if exe.is_empty() {
                false
            } else {
                let wide_val = to_wide(&exe);
                RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    wide_val.as_ptr() as *const u8,
                    (wide_val.len() * 2) as u32,
                ) == 0
            }
        } else {
            RegDeleteValueW(hkey, name.as_ptr()) == 0
        };
        RegCloseKey(hkey);
        ok
    }
}
