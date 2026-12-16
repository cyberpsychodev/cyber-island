//! Native Win32 system actions:
//! - Media Play/Pause, Next, Previous via SendInput
//! - Master Volume Up / Down / Mute via SendInput
//! - Lock Workstation (LockWorkStation)
//! - Screenshot Snip (Win+Shift+S)
//! - Launch Windows Terminal / PowerShell
//! - Native Win32 Clipboard Read & Write for Clipboard Vault

use std::mem::{size_of, zeroed};
use std::process::Command;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_LSHIFT, VK_LWIN,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_S, VK_VOLUME_DOWN,
    VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows_sys::Win32::System::Shutdown::LockWorkStation;

const CF_UNICODETEXT: u32 = 13;

fn send_key(vk: u16) {
    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: 0,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [down, up];
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32);
    }
}

pub fn media_play_pause() {
    send_key(VK_MEDIA_PLAY_PAUSE);
}

pub fn media_next() {
    send_key(VK_MEDIA_NEXT_TRACK);
}

pub fn media_prev() {
    send_key(VK_MEDIA_PREV_TRACK);
}

pub fn volume_up() {
    send_key(VK_VOLUME_UP);
}

pub fn volume_down() {
    send_key(VK_VOLUME_DOWN);
}

pub fn volume_mute() {
    send_key(VK_VOLUME_MUTE);
}

pub fn lock_workstation() {
    unsafe {
        LockWorkStation();
    }
}

pub fn trigger_screenshot_snip() {
    let mk = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let seq = [
        mk(VK_LWIN, false),
        mk(VK_LSHIFT, false),
        mk(VK_S, false),
        mk(VK_S, true),
        mk(VK_LSHIFT, true),
        mk(VK_LWIN, true),
    ];
    unsafe {
        SendInput(seq.len() as u32, seq.as_ptr(), size_of::<INPUT>() as i32);
    }
}

pub fn launch_terminal() {
    if Command::new("wt.exe").spawn().is_err() {
        let _ = Command::new("powershell.exe").spawn();
    }
}

pub fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let result = if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 4096 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle);
                Some(text)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

pub fn write_clipboard_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        CloseClipboard();
        ok
    }
}

#[allow(dead_code)]
fn _assert_zeroed_ok() {
    let _: INPUT = unsafe { zeroed() };
}
