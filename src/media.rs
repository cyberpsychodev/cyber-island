//! Windows Runtime SMTC Media Engine + Live Mini-Video PiP Capture + Album Art Decoder.
//!
//! Features:
//! - Reads active system media session (Spotify, Chrome/Edge YouTube, VLC, Apple Music, Tidal, etc.)
//! - Extracts Title, Artist, Source App, Playing/Paused state, Video vs Music detection
//! - Real timeline position & duration + exact seeking (`-30s`, `-10s`, `+10s`, `+30s`, or scrub to %!)
//! - Decodes real SMTC album cover art into premultiplied RGBA + extracts dominant accent color!
//! - When playing Video (YouTube/Twitch/VLC/Browser), captures a live mini-video frame via `PrintWindow`!

use image::imageops::FilterType;
use std::mem::{size_of, zeroed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowTextW, IsIconic, IsWindowVisible,
};

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdcblt: HDC, nflags: u32) -> BOOL;
}

const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
const TICKS_PER_SEC: i64 = 10_000_000;

#[derive(Debug, Clone)]
pub struct MediaArtwork {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 pixels ready for direct blitting into tiny-skia Pixmap
    pub rgba: Vec<u8>,
    pub dominant_rgb: (u8, u8, u8),
}

#[derive(Debug, Clone)]
pub struct MediaSnapshot {
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub is_playing: bool,
    pub is_video: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub sampled_at: Instant,
    pub artwork: Option<MediaArtwork>,
    pub live_video_frame: Option<MediaArtwork>,
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            title: String::new(),
            artist: String::new(),
            source_app: String::new(),
            is_playing: false,
            is_video: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            sampled_at: Instant::now(),
            artwork: None,
            live_video_frame: None,
        }
    }
}

impl MediaSnapshot {
    /// Interpolated real-time playback position (smoothly ticks between 1Hz SMTC polls!).
    pub fn current_position_secs(&self) -> f64 {
        if !self.active {
            return 0.0;
        }
        let base = if self.is_playing {
            self.position_secs + self.sampled_at.elapsed().as_secs_f64()
        } else {
            self.position_secs
        };
        if self.duration_secs > 0.0 {
            base.clamp(0.0, self.duration_secs)
        } else {
            base.max(0.0)
        }
    }

    pub fn progress(&self) -> f32 {
        if self.duration_secs <= 0.1 {
            return 0.0;
        }
        (self.current_position_secs() / self.duration_secs).clamp(0.0, 1.0) as f32
    }
}

pub enum MediaCommand {
    PlayPause,
    Next,
    Prev,
    SeekRelativeSecs(i64),
    SeekToRatio(f64),
}

pub struct MediaController {
    pub snapshot: Arc<Mutex<MediaSnapshot>>,
    tx: Sender<MediaCommand>,
}

impl MediaController {
    pub fn start() -> Self {
        let snapshot = Arc::new(Mutex::new(MediaSnapshot::default()));
        let (tx, rx): (Sender<MediaCommand>, Receiver<MediaCommand>) = mpsc::channel();
        let bg_snap = Arc::clone(&snapshot);

        std::thread::spawn(move || {
            media_worker_loop(bg_snap, rx);
        });

        Self { snapshot, tx }
    }

    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn get_snapshot(&self) -> MediaSnapshot {
        self.snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

fn format_mmss(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

pub fn format_media_time(secs: f64) -> String {
    format_mmss(secs)
}

fn media_worker_loop(shared: Arc<Mutex<MediaSnapshot>>, rx: Receiver<MediaCommand>) {
    let mut last_art_key = String::new();
    let mut cached_artwork: Option<MediaArtwork> = None;
    let mut last_poll = Instant::now() - Duration::from_secs(10);
    let mut last_video_cap = Instant::now() - Duration::from_secs(10);

    loop {
        // 1. Drain commands immediately for instant seek/play responsiveness
        let mut did_cmd = false;
        while let Ok(cmd) = rx.try_recv() {
            did_cmd = true;
            execute_smtc_command(cmd);
        }

        let now = Instant::now();
        let need_poll = did_cmd || now.duration_since(last_poll) >= Duration::from_millis(650);

        if need_poll {
            last_poll = now;
            if let Some((mut snap, art_key, raw_art)) = poll_smtc(&last_art_key) {
                if art_key != last_art_key {
                    last_art_key = art_key;
                    cached_artwork = raw_art.and_then(|bytes| decode_artwork(&bytes, 88, 88));
                }
                snap.artwork = cached_artwork.clone();

                // If video is playing, capture a live mini-video frame (~4 FPS)
                if snap.is_video && now.duration_since(last_video_cap) >= Duration::from_millis(240) {
                    last_video_cap = now;
                    snap.live_video_frame = capture_live_video_preview(&snap.title, &snap.source_app, 118, 68);
                } else if let Ok(prev) = shared.lock() {
                    if snap.is_video {
                        snap.live_video_frame = prev.live_video_frame.clone();
                    }
                }

                if let Ok(mut guard) = shared.lock() {
                    *guard = snap;
                }
            } else if let Ok(mut guard) = shared.lock() {
                if guard.active {
                    *guard = MediaSnapshot::default();
                }
            }
        } else {
            // Even between SMTC polls, refresh live mini-video preview at ~5 FPS when video is active!
            let (is_vid, title, source) = shared
                .lock()
                .map(|g| (g.active && g.is_video, g.title.clone(), g.source_app.clone()))
                .unwrap_or((false, String::new(), String::new()));

            if is_vid && now.duration_since(last_video_cap) >= Duration::from_millis(200) {
                last_video_cap = now;
                if let Some(frame) = capture_live_video_preview(&title, &source, 118, 68) {
                    if let Ok(mut guard) = shared.lock() {
                        guard.live_video_frame = Some(frame);
                    }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(45));
    }
}

fn execute_smtc_command(cmd: MediaCommand) {
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else { return };
    let Ok(mgr) = op.get() else { return };
    let Ok(session) = mgr.GetCurrentSession() else { return };

    match cmd {
        MediaCommand::PlayPause => {
            if let Ok(op) = session.TryTogglePlayPauseAsync() {
                let _ = op.get();
            }
        }
        MediaCommand::Next => {
            if let Ok(op) = session.TrySkipNextAsync() {
                let _ = op.get();
            }
        }
        MediaCommand::Prev => {
            if let Ok(op) = session.TrySkipPreviousAsync() {
                let _ = op.get();
            }
        }
        MediaCommand::SeekRelativeSecs(delta_secs) => {
            if let Ok(tl) = session.GetTimelineProperties() {
                if let (Ok(pos), Ok(start), Ok(end)) = (tl.Position(), tl.StartTime(), tl.EndTime()) {
                    let target = (pos.Duration + delta_secs * TICKS_PER_SEC)
                        .clamp(start.Duration, end.Duration.max(start.Duration));
                    if let Ok(op) = session.TryChangePlaybackPositionAsync(target) {
                        let _ = op.get();
                    }
                }
            }
        }
        MediaCommand::SeekToRatio(ratio) => {
            if let Ok(tl) = session.GetTimelineProperties() {
                if let (Ok(start), Ok(end)) = (tl.StartTime(), tl.EndTime()) {
                    let span = (end.Duration - start.Duration).max(0);
                    let target = start.Duration + ((span as f64) * ratio.clamp(0.0, 1.0)) as i64;
                    if let Ok(op) = session.TryChangePlaybackPositionAsync(target) {
                        let _ = op.get();
                    }
                }
            }
        }
    }
}

fn poll_smtc(last_art_key: &str) -> Option<(MediaSnapshot, String, Option<Vec<u8>>)> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let session = mgr.GetCurrentSession().ok()?;

    let source_raw = session
        .SourceAppUserModelId()
        .map(|h| h.to_string())
        .unwrap_or_default();
    let source_app = pretty_source_name(&source_raw);

    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().map(|h| h.to_string()).unwrap_or_default();
    let artist = props.Artist().map(|h| h.to_string()).unwrap_or_default();
    if title.is_empty() && artist.is_empty() {
        return None;
    }

    let playback = session.GetPlaybackInfo().ok();
    let is_playing = playback
        .as_ref()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);

    // Detect Video vs Music accurately (WinRT PlaybackType == 2 is Video, plus browser/VLC heuristic)
    let pb_type_video = playback
        .as_ref()
        .and_then(|p| p.PlaybackType().ok())
        .and_then(|r| r.Value().ok())
        .map(|t| t.0 == 2)
        .unwrap_or(false);
    let src_l = source_raw.to_lowercase();
    let is_music_app = src_l.contains("spotify")
        || src_l.contains("applemusic")
        || src_l.contains("tidal")
        || src_l.contains("foobar")
        || src_l.contains("deezer");
    let is_video_app = src_l.contains("vlc")
        || src_l.contains("mpv")
        || src_l.contains("potplayer")
        || src_l.contains("chrome")
        || src_l.contains("msedge")
        || src_l.contains("brave")
        || src_l.contains("opera")
        || src_l.contains("firefox");
    let is_video = (pb_type_video || (is_video_app && !title.to_lowercase().contains("music"))) && !is_music_app;

    let (position_secs, duration_secs) = session
        .GetTimelineProperties()
        .ok()
        .map(|tl| {
            let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
            let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
            let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
            let dur = ((end - start).max(0) as f64) / (TICKS_PER_SEC as f64);
            let rel = ((pos - start).max(0) as f64) / (TICKS_PER_SEC as f64);
            (rel, dur)
        })
        .unwrap_or((0.0, 0.0));

    let art_key = format!("{}|{}|{}", source_raw, title, artist);
    let mut raw_art = None;
    if art_key != last_art_key {
        if let Ok(thumb_ref) = props.Thumbnail() {
            if let Ok(stream_op) = thumb_ref.OpenReadAsync() {
                if let Ok(stream) = stream_op.get() {
                    if let Ok(size) = stream.Size() {
                        let size_u32 = (size as u32).min(4 * 1024 * 1024);
                        if size_u32 > 0 {
                            if let Ok(reader) = DataReader::CreateDataReader(&stream) {
                                let _ = reader.SetInputStreamOptions(InputStreamOptions::ReadAhead);
                                if let Ok(load_op) = reader.LoadAsync(size_u32) {
                                    if let Ok(loaded) = load_op.get() {
                                        let mut buf = vec![0u8; loaded as usize];
                                        if reader.ReadBytes(&mut buf).is_ok() {
                                            raw_art = Some(buf);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let snap = MediaSnapshot {
        active: true,
        title,
        artist,
        source_app,
        is_playing,
        is_video,
        position_secs,
        duration_secs,
        sampled_at: Instant::now(),
        artwork: None,
        live_video_frame: None,
    };

    Some((snap, art_key, raw_art))
}

fn pretty_source_name(raw: &str) -> String {
    let l = raw.to_lowercase();
    if l.contains("spotify") {
        "Spotify".into()
    } else if l.contains("chrome") {
        "Chrome".into()
    } else if l.contains("msedge") {
        "Edge".into()
    } else if l.contains("brave") {
        "Brave".into()
    } else if l.contains("firefox") {
        "Firefox".into()
    } else if l.contains("opera") {
        "Opera".into()
    } else if l.contains("vlc") {
        "VLC".into()
    } else if l.contains("apple") {
        "Apple Music".into()
    } else if l.contains("mpv") {
        "mpv".into()
    } else {
        raw.split('!')
            .next()
            .unwrap_or("Media")
            .trim_end_matches(".exe")
            .chars()
            .take(14)
            .collect()
    }
}

fn decode_artwork(bytes: &[u8], target_w: u32, target_h: u32) -> Option<MediaArtwork> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = img.resize_to_fill(target_w, target_h, FilterType::Triangle).to_rgba8();
    let (w, h) = resized.dimensions();
    let mut premul = Vec::with_capacity((w * h * 4) as usize);

    let mut sum_r: u64 = 0;
    let mut sum_g: u64 = 0;
    let mut sum_b: u64 = 0;
    let mut weight: u64 = 0;

    for px in resized.pixels() {
        let r = px[0];
        let g = px[1];
        let b = px[2];
        let a = px[3];
        let af = a as f32 / 255.0;
        premul.push((r as f32 * af) as u8);
        premul.push((g as f32 * af) as u8);
        premul.push((b as f32 * af) as u8);
        premul.push(a);

        // Weight saturated mid-bright pixels for tasteful album-art accent tint
        let max_c = r.max(g).max(b) as i32;
        let min_c = r.min(g).min(b) as i32;
        let sat = (max_c - min_c) as u64;
        if max_c > 50 && sat > 20 {
            let wgt = sat + 1;
            sum_r += (r as u64) * wgt;
            sum_g += (g as u64) * wgt;
            sum_b += (b as u64) * wgt;
            weight += wgt;
        }
    }

    let dominant_rgb = if weight > 0 {
        (
            ((sum_r / weight).clamp(80, 245)) as u8,
            ((sum_g / weight).clamp(80, 245)) as u8,
            ((sum_b / weight).clamp(80, 245)) as u8,
        )
    } else {
        (232, 160, 178)
    };

    Some(MediaArtwork {
        width: w,
        height: h,
        rgba: premul,
        dominant_rgb,
    })
}

struct FindVideoCtx {
    needle_title: String,
    needle_source: String,
    found: HWND,
}

unsafe extern "system" fn find_video_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let mut buf = [0u16; 256];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
    let ctx = &mut *(lparam as *mut FindVideoCtx);

    if (!ctx.needle_title.is_empty() && title.contains(&ctx.needle_title))
        || title.contains("youtube")
        || title.contains("twitch")
        || title.contains("vlc media")
        || (!ctx.needle_source.is_empty() && title.contains(&ctx.needle_source))
    {
        ctx.found = hwnd;
        return 0;
    }
    1
}

/// Capture a live scaled mini-video preview from the playing video window (`PrintWindow`).
fn capture_live_video_preview(
    media_title: &str,
    source_app: &str,
    dst_w: u32,
    dst_h: u32,
) -> Option<MediaArtwork> {
    let needle_title: String = media_title.chars().take(16).collect::<String>().to_lowercase();
    let needle_source = source_app.to_lowercase();
    let mut ctx = FindVideoCtx {
        needle_title,
        needle_source,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(
            Some(find_video_window_proc),
            &mut ctx as *mut FindVideoCtx as LPARAM,
        );
    }
    if ctx.found.is_null() {
        return None;
    }

    unsafe {
        let mut rect: RECT = zeroed();
        if GetClientRect(ctx.found, &mut rect) == 0 {
            return None;
        }
        let src_w = rect.right - rect.left;
        let src_h = rect.bottom - rect.top;
        if src_w < 160 || src_h < 120 {
            return None;
        }

        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let hbm = CreateCompatibleBitmap(screen_dc, src_w, src_h);
        let old = SelectObject(mem_dc, hbm);

        let ok = PrintWindow(ctx.found, mem_dc, PW_RENDERFULLCONTENT) != 0;

        let mut result = None;
        if ok {
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: src_w,
                biHeight: -src_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bgra = vec![0u8; (src_w * src_h * 4) as usize];
            if GetDIBits(
                mem_dc,
                hbm,
                0,
                src_h as u32,
                bgra.as_mut_ptr() as *mut core::ffi::c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            ) != 0
            {
                // Crop center/top-left video player region (skipping browser top chrome ~110px)
                let crop_y = if src_h > 420 { (src_h as f32 * 0.12) as i32 } else { 0 };
                let crop_x = if src_w > 700 { (src_w as f32 * 0.04) as i32 } else { 0 };
                let crop_w = (src_w - crop_x * 2).max(16);
                let crop_h = ((src_h - crop_y) as f32 * 0.72).max(16.0) as i32;

                let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
                let mut sum_r: u64 = 0;
                let mut sum_g: u64 = 0;
                let mut sum_b: u64 = 0;

                for dy in 0..dst_h {
                    let sy = (crop_y + ((dy as i32 * crop_h) / dst_h as i32)).clamp(0, src_h - 1);
                    for dx in 0..dst_w {
                        let sx = (crop_x + ((dx as i32 * crop_w) / dst_w as i32)).clamp(0, src_w - 1);
                        let sidx = ((sy * src_w + sx) * 4) as usize;
                        let didx = ((dy * dst_w + dx) * 4) as usize;
                        let b = bgra[sidx];
                        let g = bgra[sidx + 1];
                        let r = bgra[sidx + 2];
                        out[didx] = r;
                        out[didx + 1] = g;
                        out[didx + 2] = b;
                        out[didx + 3] = 255;
                        sum_r += r as u64;
                        sum_g += g as u64;
                        sum_b += b as u64;
                    }
                }
                let n = (dst_w * dst_h) as u64;
                result = Some(MediaArtwork {
                    width: dst_w,
                    height: dst_h,
                    rgba: out,
                    dominant_rgb: (
                        ((sum_r / n).clamp(80, 240)) as u8,
                        ((sum_g / n).clamp(80, 240)) as u8,
                        ((sum_b / n).clamp(80, 240)) as u8,
                    ),
                });
            }
        }

        SelectObject(mem_dc, old);
        DeleteObject(hbm);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        result
    }
}
