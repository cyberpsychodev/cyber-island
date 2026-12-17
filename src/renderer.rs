//! Pure-Rust minimal matte-obsidian renderer inspired by Riftroam V3 / Linear / Raycast.
//! Features smooth area-fill telemetry curves, vector sliding pill toggles,
//! Ctrl+K command search + live calculator, starred quick tools, and premultiplied BGRA output.

use crate::config::AppConfig;
use crate::extras::{eval_math, format_rate, Stopwatch, QUICK_SYMBOLS};
use crate::media::{format_media_time, MediaArtwork, MediaSnapshot};
use crate::physics::{IslandMode, IslandPhysics};
use crate::pomodoro::PomodoroTimer;
use crate::powertools::QUICK_APPS;
use crate::telemetry::SystemSnapshot;
use crate::theme::{ThemeKind, ThemePalette};
use fontdue::{Font, FontSettings, Metrics};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Pixmap,
    Point, Rect, SpreadMode, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandedTab {
    Overview,
    Media,
    Tools,
    Timers,
    Vault,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusField {
    None,
    Search,
    Notes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    SwitchTab(ExpandedTab),
    FocusSearch,
    FocusNotes,
    ClearSearch,
    CopyMathResult(String),
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeekRel(i64),
    MediaSeekRatio(u8), // 0..=100 percentage
    SetVolume(u8),
    ToggleMute,
    ToggleMicMute,
    PomodoroToggle,
    PomodoroPlus5,
    PomodoroReset,
    PomodoroPreset(u64),
    StopwatchToggle,
    StopwatchLap,
    StopwatchReset,
    RunTool(String),
    ToggleStar(String),
    CopySymbol(String),
    CopyClip(usize),
    ClearClipboard,
    SelectNoteSlot(usize),
    CopyNotes,
    ClearNotes,
    ToggleGameSleep,
    ToggleMinimalPill,
    ToggleFullscreenHide,
    ToggleKeepAwake,
    ToggleDnd,
    ToggleEcoMode,
    ToggleSeconds,
    ToggleStartup,
    CycleOpacity,
    SetTheme(ThemeKind),
    CycleMonitor,
    CycleTimezone,
    SnapCenter,
    Collapse,
}

#[derive(Debug, Clone)]
pub struct HitBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: UiAction,
}

impl HitBox {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct ToolDef {
    pub id: &'static str,
    pub label: &'static str,
    pub sub: &'static str,
}

pub const ALL_TOOLS: [ToolDef; 10] = [
    ToolDef { id: "pin", label: "Pin Window", sub: "Always on top" },
    ToolDef { id: "mic", label: "Mic Mute", sub: "Ctrl + Alt + M" },
    ToolDef { id: "snap", label: "Snap PNG", sub: "Save to Desktop" },
    ToolDef { id: "snip", label: "Screen Snip", sub: "Win + Shift + S" },
    ToolDef { id: "picker", label: "Color Picker", sub: "Sample hex pixel" },
    ToolDef { id: "terminal", label: "Terminal", sub: "Open shell" },
    ToolDef { id: "awake", label: "Keep Awake", sub: "Prevent sleep" },
    ToolDef { id: "ip", label: "Copy Local IP", sub: "LAN IPv4 address" },
    ToolDef { id: "recycle", label: "Empty Trash", sub: "Clear recycle bin" },
    ToolDef { id: "lock", label: "Lock Screen", sub: "Secure desktop" },
];

pub struct RenderState<'a> {
    pub mode: IslandMode,
    pub tab: ExpandedTab,
    pub focus: FocusField,
    pub search_query: &'a str,
    pub notes_text: &'a str,
    pub physics: &'a IslandPhysics,
    pub telemetry: &'a SystemSnapshot,
    pub media: &'a MediaSnapshot,
    pub pomodoro: &'a PomodoroTimer,
    pub stopwatch: &'a Stopwatch,
    pub config: &'a AppConfig,
    pub clipboard_history: &'a VecDeque<String>,
    pub toast_title: Option<&'a str>,
    pub toast_sub: Option<&'a str>,
    pub toast_progress: Option<f32>,
    pub toast_swatch: Option<(u8, u8, u8)>,
    pub volume_pct: u8,
    pub volume_muted: bool,
    pub mic_muted: bool,
    pub ping_ms: Option<u32>,
    pub weather_str: Option<&'a str>,
    pub local_ip: &'a str,
    pub eyedropper_rgb: (u8, u8, u8),
    pub eyedropper_hex: &'a str,
    pub anim_time: f32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub monitor_count: usize,
}

pub struct IslandRenderer {
    font_reg: Font,
    font_bold: Font,
    font_mono: Font,
    glyph_cache: RefCell<HashMap<(u8, char, u16), (Metrics, Vec<u8>)>>,
    pixmap: RefCell<Pixmap>,
}

fn load_windows_font(candidates: &[&str]) -> Font {
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return font;
            }
        }
    }
    panic!("No Windows system TTF font found under C:\\Windows\\Fonts");
}

impl IslandRenderer {
    pub fn new(canvas_w: u32, canvas_h: u32) -> Self {
        let font_reg = load_windows_font(&[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
        ]);
        let font_bold = load_windows_font(&[
            "C:\\Windows\\Fonts\\seguisb.ttf",
            "C:\\Windows\\Fonts\\segoeuib.ttf",
            "C:\\Windows\\Fonts\\arialbd.ttf",
        ]);
        let font_mono = load_windows_font(&[
            "C:\\Windows\\Fonts\\consola.ttf",
            "C:\\Windows\\Fonts\\segoeui.ttf",
        ]);
        Self {
            font_reg,
            font_bold,
            font_mono,
            glyph_cache: RefCell::new(HashMap::with_capacity(512)),
            pixmap: RefCell::new(Pixmap::new(canvas_w, canvas_h).expect("valid pixmap")),
        }
    }

    fn font_id(&self, font: &Font) -> u8 {
        if std::ptr::eq(font, &self.font_reg) {
            0
        } else if std::ptr::eq(font, &self.font_bold) {
            1
        } else {
            2
        }
    }

    fn with_glyph<F>(&self, font: &Font, ch: char, px: f32, mut f: F)
    where
        F: FnMut(&Metrics, &[u8]),
    {
        let key = (self.font_id(font), ch, (px * 10.0).round() as u16);
        let mut cache = self.glyph_cache.borrow_mut();
        let entry = cache.entry(key).or_insert_with(|| font.rasterize(ch, px));
        f(&entry.0, &entry.1);
    }

    /// Zero-allocation render directly into reusable Pixmap, then swizzle RGBA -> BGRA
    /// directly into caller's persistent Win32 DIB buffer (`dst_bgra`).
    pub fn render_into(
        &self,
        dst_bgra: &mut [u8],
        state: &RenderState<'_>,
    ) -> Vec<HitBox> {
        let mut pixmap = self.pixmap.borrow_mut();
        let canvas_w = pixmap.width();
        let canvas_h = pixmap.height();
        pixmap.fill(Color::TRANSPARENT);

        let mut hits: Vec<HitBox> = Vec::with_capacity(48);
        let alpha_scale = (state.physics.opacity.value * state.config.opacity_factor()).clamp(0.0, 1.0);
        if alpha_scale <= 0.01 {
            dst_bgra.fill(0);
            return hits;
        }

        let pal = state.config.theme.palette();
        let w = state.physics.width.value.clamp(36.0, canvas_w as f32 - 20.0);
        let h = state.physics.height.value.clamp(4.0, canvas_h as f32 - 20.0);
        let r = state.physics.radius.value.min(h * 0.5).min(w * 0.5);
        let ox = ((canvas_w as f32) - w) * 0.5;
        let oy = 8.0;

        // 1. Clean diffused ambient shadow
        for (expand, a) in [(8.0, 22u8), (4.0, 42u8), (1.5, 62u8)] {
            fill_rrect(
                &mut pixmap,
                ox - expand,
                oy - expand * 0.25 + 3.5,
                w + expand * 2.0,
                h + expand * 1.4,
                r + expand,
                Color::from_rgba8(0, 0, 0, (a as f32 * alpha_scale) as u8),
            );
        }

        // 2. Deep OLED matte shell with crisp hairline rim
        fill_rrect(&mut pixmap, ox, oy, w, h, r, scale_alpha(pal.surface_0, alpha_scale));
        stroke_rrect(&mut pixmap, ox, oy, w, h, r, 1.0, scale_alpha(pal.border, alpha_scale));

        // 3. Content layer
        if h >= 220.0 && state.mode == IslandMode::Expanded {
            self.draw_expanded(&mut pixmap, ox, oy, w, h, &pal, state, &mut hits);
        } else if state.mode == IslandMode::Eyedropper && h >= 38.0 {
            self.draw_eyedropper(&mut pixmap, ox, oy, w, h, &pal, state);
        } else if state.mode == IslandMode::Toast && h >= 44.0 {
            self.draw_toast(&mut pixmap, ox, oy, w, h, &pal, state);
        } else if h >= 28.0 {
            self.draw_compact_or_hover(&mut pixmap, ox, oy, w, h, &pal, state);
        }

        // Fast RGBA -> BGRA copy directly into persistent Win32 DIB memory (zero heap alloc!)
        let src = pixmap.data();
        for (s, d) in src.chunks_exact(4).zip(dst_bgra.chunks_exact_mut(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
        hits
    }

    fn draw_compact_or_hover(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        oy: f32,
        w: f32,
        h: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
    ) {
        let cy = oy + h * 0.5;

        // Ultra-minimal pill mode option
        if state.config.minimal_pill && state.mode == IslandMode::Compact {
            let dot_col = if state.mic_muted {
                pal.danger
            } else if state.media.active && state.media.is_playing {
                pal.accent
            } else {
                pal.positive
            };
            fill_rrect(pixmap, ox + 16.0, cy - 3.5, 7.0, 7.0, 3.5, dot_col);
            let clock = if state.config.show_seconds { &state.telemetry.time_sec_str } else { &state.telemetry.time_str };
            let cw = self.measure_text(&self.font_bold, 13.5, clock);
            self.draw_text(pixmap, &self.font_bold, 13.5, ox + (w - cw) * 0.5, cy - 7.0, clock, pal.text);
            if state.mic_muted {
                let mw = self.measure_text(&self.font_mono, 10.0, "MIC");
                self.draw_text(pixmap, &self.font_mono, 10.0, ox + w - mw - 16.0, cy - 5.0, "MIC", pal.danger);
            }
            return;
        }

        // Left: real mini album art / live video thumbnail if active media has visuals, else spectrum / dot
        let active_thumb = if state.media.active {
            if state.media.is_video {
                state.media.live_video_frame.as_ref().or(state.media.artwork.as_ref())
            } else {
                state.media.artwork.as_ref()
            }
        } else {
            None
        };

        if let Some(art) = active_thumb {
            blit_rounded_rgba(pixmap, art, (ox + 11.0) as i32, (cy - 11.0) as i32, 22, 22, 6.0);
        } else if state.media.active && state.media.is_playing {
            for i in 0..4 {
                let phase = state.anim_time * 4.4 + (i as f32) * 1.1;
                let bh = 4.0 + (phase.sin() * 0.5 + 0.5) * 9.0;
                fill_rrect(pixmap, ox + 15.0 + (i as f32) * 4.0, cy - bh * 0.5, 2.2, bh, 1.1, pal.accent);
            }
        } else {
            let dot_col = if state.mic_muted {
                pal.danger
            } else if state.config.dnd_mode {
                pal.text_dim
            } else if state.pomodoro.running || state.stopwatch.running {
                pal.accent
            } else if state.config.keep_awake {
                pal.warning
            } else {
                pal.positive
            };
            fill_rrect(pixmap, ox + 15.0, cy - 3.5, 7.0, 7.0, 3.5, dot_col);
        }

        // Left metric (Pomodoro > Stopwatch > Mic Muted > CPU%)
        let (left_txt, left_col) = if state.pomodoro.running {
            (state.pomodoro.formatted(), pal.accent)
        } else if state.stopwatch.running {
            (state.stopwatch.formatted(), pal.accent)
        } else if state.mic_muted {
            ("MIC OFF".to_string(), pal.danger)
        } else {
            (format!("{:.0}%", state.telemetry.cpu_percent), pal.text_sub)
        };
        self.draw_text(pixmap, &self.font_mono, 10.5, ox + 39.0, cy - 5.5, &left_txt, left_col);

        // Center crisp clock
        let clock = if state.config.show_seconds {
            &state.telemetry.time_sec_str
        } else {
            &state.telemetry.time_str
        };
        let cw = self.measure_text(&self.font_bold, 13.5, clock);
        self.draw_text(pixmap, &self.font_bold, 13.5, ox + (w - cw) * 0.5, cy - 7.0, clock, pal.text);

        // Right metric (Battery % > Live Ping ms > Net > RAM %)
        let (right_txt, right_col) = if let Some(bat) = state.telemetry.battery_percent {
            let col = if bat <= 20 && !state.telemetry.is_charging { pal.danger } else { pal.positive };
            (format!("{}{}%", if state.telemetry.is_charging { "+" } else { "" }, bat), col)
        } else if let Some(ms) = state.ping_ms {
            let col = if ms > 120 { pal.warning } else { pal.positive };
            (format!("{}ms", ms), col)
        } else {
            (format!("{:.0}%", state.telemetry.ram_percent), pal.text_sub)
        };
        let rw = self.measure_text(&self.font_mono, 10.5, &right_txt);
        self.draw_text(pixmap, &self.font_mono, 10.5, ox + w - rw - 15.0, cy - 5.5, &right_txt, right_col);

        if state.mode == IslandMode::Hover && w > 270.0 {
            let sub = if state.media.active {
                state.media.title.as_str()
            } else {
                state.telemetry.active_app.as_str()
            };
            let clipped = truncate_str(sub, 32);
            let sw = self.measure_text(&self.font_reg, 9.5, &clipped);
            self.draw_text(pixmap, &self.font_reg, 9.5, ox + (w - sw) * 0.5, oy + h - 11.5, &clipped, pal.text_dim);
        }
    }

    fn draw_toast(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        oy: f32,
        w: f32,
        h: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
    ) {
        let mut text_x = ox + 26.0;
        if let Some((sr, sg, sb)) = state.toast_swatch {
            fill_rrect(pixmap, ox + 14.0, oy + 12.0, 26.0, h - 24.0, 7.0, Color::from_rgba8(sr, sg, sb, 255));
            stroke_rrect(pixmap, ox + 14.0, oy + 12.0, 26.0, h - 24.0, 7.0, 1.0, pal.border_strong);
            text_x = ox + 48.0;
        } else {
            fill_rrect(pixmap, ox + 14.0, oy + 14.0, 3.0, h - 28.0, 1.5, pal.accent);
        }
        let title = state.toast_title.unwrap_or("Notice");
        let sub = state.toast_sub.unwrap_or("");
        self.draw_text(pixmap, &self.font_bold, 12.5, text_x, oy + 10.0, title, pal.text);
        if let Some(pct) = state.toast_progress {
            let bw = w - 88.0;
            fill_rrect(pixmap, text_x, oy + 32.0, bw, 6.0, 3.0, pal.surface_2);
            fill_rrect(pixmap, text_x, oy + 32.0, (bw * pct.clamp(0.0, 1.0)).max(4.0), 6.0, 3.0, pal.accent);
            self.draw_text(pixmap, &self.font_mono, 11.0, ox + w - 52.0, oy + 27.0, sub, pal.accent);
        } else {
            self.draw_text(pixmap, &self.font_reg, 11.0, text_x, oy + 29.0, &truncate_str(sub, 42), pal.text_sub);
        }
    }

    fn draw_eyedropper(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        oy: f32,
        _w: f32,
        h: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
    ) {
        let (r, g, b) = state.eyedropper_rgb;
        fill_rrect(pixmap, ox + 14.0, oy + 10.0, 28.0, h - 20.0, 8.0, Color::from_rgba8(r, g, b, 255));
        stroke_rrect(pixmap, ox + 14.0, oy + 10.0, 28.0, h - 20.0, 8.0, 1.0, pal.border_strong);
        self.draw_text(pixmap, &self.font_mono, 13.5, ox + 52.0, oy + 10.0, state.eyedropper_hex, pal.text);
        self.draw_text(
            pixmap,
            &self.font_reg,
            10.0,
            ox + 52.0,
            oy + 28.0,
            &format!("RGB({}, {}, {}) · Click to copy", r, g, b),
            pal.text_sub,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_expanded(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        oy: f32,
        w: f32,
        h: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        // 1. Minimal Riftroam-style Top Header with inline Search Bar (Ctrl+K)
        fill_rrect(pixmap, ox + 18.0, oy + 18.0, 8.0, 8.0, 4.0, pal.accent);
        self.draw_text(pixmap, &self.font_bold, 13.0, ox + 32.0, oy + 15.0, "cyber-island", pal.text);

        // Search input box
        let sx = ox + 132.0;
        let sy = oy + 11.0;
        let sw = w - 180.0;
        let sh = 26.0;
        let search_focused = state.focus == FocusField::Search;
        fill_rrect(pixmap, sx, sy, sw, sh, 9.0, pal.surface_1);
        stroke_rrect(
            pixmap,
            sx,
            sy,
            sw,
            sh,
            9.0,
            1.0,
            if search_focused { pal.accent } else { pal.border },
        );
        if state.search_query.is_empty() {
            self.draw_text(
                pixmap,
                &self.font_reg,
                11.0,
                sx + 10.0,
                sy + 6.5,
                if search_focused { "Type tool name or =2+2..." } else { "Search tools, =math..." },
                pal.text_dim,
            );
            fill_rrect(pixmap, sx + sw - 42.0, sy + 5.0, 34.0, 16.0, 5.0, pal.surface_2);
            self.draw_text(pixmap, &self.font_mono, 9.0, sx + sw - 37.0, sy + 7.5, "Ctrl+K", pal.text_sub);
        } else {
            let shown = format!("{}{}", truncate_str(state.search_query, 34), if search_focused { "|" } else { "" });
            self.draw_text(pixmap, &self.font_mono, 11.0, sx + 10.0, sy + 6.5, &shown, pal.text);
        }
        hits.push(HitBox { x: sx, y: sy, w: sw, h: sh, action: UiAction::FocusSearch });

        // Close button
        self.draw_pill_btn(pixmap, ox + w - 38.0, oy + 11.0, 24.0, 26.0, "×", false, pal, state, UiAction::Collapse, hits);

        // If user typed in Search bar -> show live Command Palette / Calculator overlay!
        if !state.search_query.trim().is_empty() {
            self.draw_search_results(pixmap, ox, oy + 48.0, w, h - 62.0, pal, state, hits);
            return;
        }

        // 2. Clean Segmented Tab Bar (6 tabs including dedicated Media Studio!)
        let tabs = [
            ("Overview", ExpandedTab::Overview, 68.0),
            ("Media", ExpandedTab::Media, 56.0),
            ("Tools", ExpandedTab::Tools, 54.0),
            ("Timers", ExpandedTab::Timers, 58.0),
            ("Vault", ExpandedTab::Vault, 52.0),
            ("Settings", ExpandedTab::Settings, 64.0),
        ];
        let tab_y = oy + 46.0;
        let mut tx = ox + 16.0;
        for (lbl, id, tw) in tabs {
            let active = state.tab == id;
            self.draw_pill_btn(pixmap, tx, tab_y, tw, 24.0, lbl, active, pal, state, UiAction::SwitchTab(id), hits);
            tx += tw + 5.0;
        }

        // Subtle right-aligned live date + clock
        let dt_lbl = format!("{} · {}", state.telemetry.date_str, state.telemetry.time_str);
        let dtw = self.measure_text(&self.font_mono, 10.0, &dt_lbl);
        self.draw_text(pixmap, &self.font_mono, 10.0, ox + w - dtw - 16.0, tab_y + 6.5, &dt_lbl, pal.text_dim);

        // Subtle divider line
        fill_rrect(pixmap, ox + 16.0, oy + 77.0, w - 32.0, 1.0, 0.5, pal.border);

        let body_y = oy + 86.0;
        match state.tab {
            ExpandedTab::Overview => self.draw_tab_overview(pixmap, ox, body_y, w, pal, state, hits),
            ExpandedTab::Media => self.draw_tab_media(pixmap, ox, body_y, w, pal, state, hits),
            ExpandedTab::Tools => self.draw_tab_tools(pixmap, ox, body_y, w, pal, state, hits),
            ExpandedTab::Timers => self.draw_tab_timers(pixmap, ox, body_y, w, pal, state, hits),
            ExpandedTab::Vault => self.draw_tab_vault(pixmap, ox, body_y, w, pal, state, hits),
            ExpandedTab::Settings => self.draw_tab_settings(pixmap, ox, body_y, w, h, pal, state, hits),
        }
    }

    fn draw_search_results(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        _h: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        let q = state.search_query.trim();
        let mut cy = y + 4.0;

        // Instant calculator mode (`= 1920 * 1080`)
        if let Some(res) = eval_math(q) {
            fill_rrect(pixmap, ox + 18.0, cy, w - 36.0, 62.0, 14.0, pal.surface_1);
            stroke_rrect(pixmap, ox + 18.0, cy, w - 36.0, 62.0, 14.0, 1.0, pal.accent);
            self.draw_text(pixmap, &self.font_reg, 10.5, ox + 30.0, cy + 10.0, "Instant Calculator · Press Enter or click to copy", pal.text_sub);
            self.draw_text(pixmap, &self.font_mono, 22.0, ox + 30.0, cy + 28.0, &format!("= {}", res), pal.accent);
            hits.push(HitBox {
                x: ox + 18.0,
                y: cy,
                w: w - 36.0,
                h: 62.0,
                action: UiAction::CopyMathResult(res),
            });
            return;
        }

        // Filter tools + quick apps
        let ql = q.to_lowercase();
        let mut shown = 0usize;
        for tool in ALL_TOOLS.iter() {
            if tool.label.to_lowercase().contains(&ql) || tool.sub.to_lowercase().contains(&ql) || tool.id.contains(&ql) {
                let row_h = 34.0;
                let hb = HitBox {
                    x: ox + 18.0,
                    y: cy,
                    w: w - 36.0,
                    h: row_h,
                    action: UiAction::RunTool(tool.id.to_string()),
                };
                let hov = hb.contains(state.mouse_x, state.mouse_y);
                fill_rrect(pixmap, hb.x, hb.y, hb.w, hb.h, 10.0, if hov { pal.surface_hover } else { pal.surface_1 });
                self.draw_text(pixmap, &self.font_bold, 12.0, hb.x + 12.0, hb.y + 9.0, tool.label, pal.text);
                self.draw_text(pixmap, &self.font_reg, 10.5, hb.x + 150.0, hb.y + 10.0, tool.sub, pal.text_sub);
                hits.push(hb);
                cy += row_h + 6.0;
                shown += 1;
                if shown >= 5 {
                    break;
                }
            }
        }
        if shown < 5 {
            for app in QUICK_APPS.iter() {
                if app.label.to_lowercase().contains(&ql) || app.sub.to_lowercase().contains(&ql) || app.id.contains(&ql) {
                    let row_h = 34.0;
                    let hb = HitBox {
                        x: ox + 18.0,
                        y: cy,
                        w: w - 36.0,
                        h: row_h,
                        action: UiAction::RunTool(app.id.to_string()),
                    };
                    let hov = hb.contains(state.mouse_x, state.mouse_y);
                    fill_rrect(pixmap, hb.x, hb.y, hb.w, hb.h, 10.0, if hov { pal.surface_hover } else { pal.surface_1 });
                    self.draw_text(pixmap, &self.font_bold, 12.0, hb.x + 12.0, hb.y + 9.0, app.label, pal.accent);
                    self.draw_text(pixmap, &self.font_reg, 10.5, hb.x + 150.0, hb.y + 10.0, app.sub, pal.text_sub);
                    hits.push(hb);
                    cy += row_h + 6.0;
                    shown += 1;
                    if shown >= 5 {
                        break;
                    }
                }
            }
        }

        if shown == 0 {
            self.draw_text(
                pixmap,
                &self.font_reg,
                12.0,
                ox + 22.0,
                cy + 10.0,
                "No matching tools. Try typing '= 256 * 4' or 'snip', 'picker', 'awake'...",
                pal.text_sub,
            );
        }

        self.draw_pill_btn(pixmap, ox + w - 92.0, y + 210.0, 74.0, 24.0, "Clear Esc", false, pal, state, UiAction::ClearSearch, hits);
    }

    fn draw_tab_overview(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        let gap = 12.0;
        let card_w = (w - 32.0 - gap) * 0.5;
        let card_h = 136.0;

        // Left Card: Active Media Preview (Live Video PiP or Album Cover Art!)
        let lx = ox + 16.0;
        fill_rrect(pixmap, lx, y, card_w, card_h, 14.0, pal.surface_1);
        stroke_rrect(pixmap, lx, y, card_w, card_h, 14.0, 1.0, pal.border);

        let preview_art = if state.media.active {
            if state.media.is_video {
                state.media.live_video_frame.as_ref().or(state.media.artwork.as_ref())
            } else {
                state.media.artwork.as_ref()
            }
        } else {
            None
        };

        let mut text_left = lx + 14.0;
        if let Some(art) = preview_art {
            let (aw, ah) = if state.media.is_video { (66, 40) } else { (44, 44) };
            blit_rounded_rgba(pixmap, art, (lx + 12.0) as i32, (y + 12.0) as i32, aw, ah, 8.0);
            stroke_rrect(pixmap, lx + 12.0, y + 12.0, aw as f32, ah as f32, 8.0, 1.0, pal.border_strong);
            hits.push(HitBox { x: lx + 12.0, y: y + 12.0, w: aw as f32, h: ah as f32, action: UiAction::SwitchTab(ExpandedTab::Media) });
            text_left = lx + 18.0 + aw as f32;
        }

        let badge = if state.media.active {
            if state.media.is_video {
                format!("VIDEO · {}", state.media.source_app)
            } else {
                format!("MUSIC · {}", state.media.source_app)
            }
        } else {
            "Media Idle".to_string()
        };
        self.draw_text(pixmap, &self.font_mono, 9.0, text_left, y + 12.0, &badge, pal.accent);

        let track = if state.media.active {
            state.media.title.as_str()
        } else {
            state.telemetry.media_title.as_deref().unwrap_or("Nothing playing")
        };
        let max_ch = if preview_art.is_some() { 18 } else { 26 };
        self.draw_text(pixmap, &self.font_bold, 12.0, text_left, y + 26.0, &truncate_str(track, max_ch), pal.text);

        let sub_line = if state.media.active && !state.media.artist.is_empty() {
            state.media.artist.as_str()
        } else {
            state.telemetry.active_app.as_str()
        };
        self.draw_text(pixmap, &self.font_reg, 10.0, text_left, y + 43.0, &truncate_str(sub_line, max_ch + 2), pal.text_dim);

        // World Clock + Live Weather inline chips
        let tz_txt = format!("{} {}", state.telemetry.world_tz_label, state.telemetry.world_tz_time);
        self.draw_pill_btn(pixmap, lx + 12.0, y + 65.0, 102.0, 19.0, &tz_txt, false, pal, state, UiAction::CycleTimezone, hits);
        if let Some(wstr) = state.weather_str {
            self.draw_text(pixmap, &self.font_mono, 9.5, lx + 120.0, y + 70.0, &truncate_str(wstr, 16), pal.text_sub);
        }

        // Clickable Master Volume Slider (0-100% live Core Audio!)
        let vol_y = y + 90.0;
        let vol_lbl = if state.volume_muted { "MUTE".to_string() } else { format!("{}%", state.volume_pct) };
        self.draw_pill_btn(pixmap, lx + 12.0, vol_y - 2.0, 40.0, 16.0, &vol_lbl, state.volume_muted, pal, state, UiAction::ToggleMute, hits);
        let vbar_x = lx + 58.0;
        let vbar_w = card_w - 72.0;
        fill_rrect(pixmap, vbar_x, vol_y + 3.0, vbar_w, 5.5, 2.75, pal.surface_2);
        fill_rrect(
            pixmap,
            vbar_x,
            vol_y + 3.0,
            (vbar_w * (state.volume_pct as f32 / 100.0)).max(3.0),
            5.5,
            2.75,
            if state.volume_muted { pal.text_dim } else { pal.accent },
        );
        for step in 0..10u8 {
            let sw = vbar_w / 10.0;
            let target_pct = ((step + 1) * 10).min(100);
            hits.push(HitBox {
                x: vbar_x + (step as f32) * sw,
                y: vol_y - 4.0,
                w: sw,
                h: 18.0,
                action: UiAction::SetVolume(target_pct),
            });
        }

        // Compact Media Transport Row (-10s | Prev | Play | Next | +10s)
        let my = y + 109.0;
        self.draw_pill_btn(pixmap, lx + 12.0, my, 36.0, 21.0, "-10", false, pal, state, UiAction::MediaSeekRel(-10), hits);
        self.draw_pill_btn(pixmap, lx + 52.0, my, 36.0, 21.0, "<<", false, pal, state, UiAction::MediaPrev, hits);
        self.draw_pill_btn(
            pixmap,
            lx + 92.0,
            my,
            60.0,
            21.0,
            if state.media.is_playing { "Pause" } else { "Play" },
            true,
            pal,
            state,
            UiAction::MediaPlayPause,
            hits,
        );
        self.draw_pill_btn(pixmap, lx + 156.0, my, 36.0, 21.0, ">>", false, pal, state, UiAction::MediaNext, hits);
        self.draw_pill_btn(pixmap, lx + 196.0, my, 36.0, 21.0, "+10", false, pal, state, UiAction::MediaSeekRel(10), hits);

        // Right Card: Live Telemetry with Area-Fill Curve + Ping + Processes
        let rx = lx + card_w + gap;
        fill_rrect(pixmap, rx, y, card_w, card_h, 14.0, pal.surface_1);
        stroke_rrect(pixmap, rx, y, card_w, card_h, 14.0, 1.0, pal.border);

        let ping_badge = state.ping_ms.map(|m| format!(" · {}ms", m)).unwrap_or_default();
        self.draw_text(
            pixmap,
            &self.font_bold,
            10.5,
            rx + 14.0,
            y + 11.0,
            &format!("CPU {:.0}%{}", state.telemetry.cpu_percent, ping_badge),
            pal.text,
        );
        let net_txt = format!("↓ {}  ↑ {}", format_rate(state.telemetry.net_down_kbps), format_rate(state.telemetry.net_up_kbps));
        let nw = self.measure_text(&self.font_mono, 9.0, &net_txt);
        self.draw_text(pixmap, &self.font_mono, 9.0, rx + card_w - nw - 12.0, y + 12.5, &net_txt, pal.accent);

        self.draw_area_curve(
            pixmap,
            rx + 14.0,
            y + 30.0,
            card_w - 28.0,
            40.0,
            &state.telemetry.cpu_history,
            pal.accent,
        );

        let ram_y = y + 80.0;
        self.draw_text(
            pixmap,
            &self.font_mono,
            9.5,
            rx + 14.0,
            ram_y,
            &format!("RAM {:.1}/{:.0} GB  ·  {} procs", state.telemetry.ram_used_gb, state.telemetry.ram_total_gb, state.telemetry.process_count),
            pal.text_sub,
        );
        fill_rrect(pixmap, rx + 14.0, ram_y + 14.0, card_w - 28.0, 5.0, 2.5, pal.surface_2);
        fill_rrect(
            pixmap,
            rx + 14.0,
            ram_y + 14.0,
            ((card_w - 28.0) * (state.telemetry.ram_percent / 100.0)).max(4.0),
            5.0,
            2.5,
            pal.positive,
        );

        let disk_y = y + 106.0;
        self.draw_text(
            pixmap,
            &self.font_mono,
            9.5,
            rx + 14.0,
            disk_y,
            &format!("C:\\ {:.0} GB free  ·  Up {}", state.telemetry.disk_free_gb, state.telemetry.uptime_str),
            pal.text_dim,
        );
        fill_rrect(pixmap, rx + 14.0, disk_y + 14.0, card_w - 28.0, 5.0, 2.5, pal.surface_2);
        fill_rrect(
            pixmap,
            rx + 14.0,
            disk_y + 14.0,
            ((card_w - 28.0) * (state.telemetry.disk_used_pct / 100.0)).max(4.0),
            5.0,
            2.5,
            pal.warning,
        );

        // Bottom Starred Quick Access Strip ("Hızlı Erişim" inspired by Riftroam V3!)
        let qy = y + card_h + 14.0;
        self.draw_text(pixmap, &self.font_reg, 10.0, ox + 16.0, qy, "★ Pinned Tools", pal.text_sub);
        let btn_y = qy + 18.0;
        let count = state.config.starred_tools.len().clamp(1, 4);
        let bw = (w - 32.0 - ((count - 1) as f32) * 8.0) / (count as f32);
        for (i, id) in state.config.starred_tools.iter().take(4).enumerate() {
            let label = ALL_TOOLS.iter().find(|t| t.id == id).map(|t| t.label).unwrap_or(id.as_str());
            let active = (id == "awake" && state.config.keep_awake) || (id == "mic" && state.mic_muted);
            self.draw_pill_btn(
                pixmap,
                ox + 16.0 + (i as f32) * (bw + 8.0),
                btn_y,
                bw,
                32.0,
                label,
                active,
                pal,
                state,
                UiAction::RunTool(id.clone()),
                hits,
            );
        }
    }

    /// Dedicated Active Media Studio Tab:
    /// - Shows LIVE Mini-Video PiP (118x68) for videos or High-Res Album Art (88x88) for music
    /// - Dynamic border tint extracted from the active artwork's dominant color
    /// - Clickable 20-step Scrubbing Seekbar (jump to any exact timestamp!)
    /// - Full Transport Deck: -30s | -10s | Prev | Play/Pause | Next | +10s | +30s
    /// - Integrated Volume Slider + Mic Mute toggle
    fn draw_tab_media(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        let card_x = ox + 16.0;
        let card_w = w - 32.0;
        let card_h = 198.0;

        let visual = if state.media.is_video {
            state.media.live_video_frame.as_ref().or(state.media.artwork.as_ref())
        } else {
            state.media.artwork.as_ref()
        };

        let border_col = if let Some(art) = visual {
            let (dr, dg, db) = art.dominant_rgb;
            Color::from_rgba8(dr, dg, db, 110)
        } else {
            pal.border
        };

        fill_rrect(pixmap, card_x, y, card_w, card_h, 16.0, pal.surface_1);
        stroke_rrect(pixmap, card_x, y, card_w, card_h, 16.0, 1.2, border_col);

        // Visual Preview Slot (Video 118x68 PiP OR Music 82x82 Album Cover)
        let (vis_w, vis_h): (u32, u32) = if state.media.is_video { (124, 72) } else { (80, 80) };
        let vx = card_x + 16.0;
        let vy = y + 16.0;

        if let Some(art) = visual {
            blit_rounded_rgba(pixmap, art, vx as i32, vy as i32, vis_w, vis_h, 11.0);
            stroke_rrect(pixmap, vx, vy, vis_w as f32, vis_h as f32, 11.0, 1.0, pal.border_strong);
            if state.media.is_video && state.media.live_video_frame.is_some() {
                fill_rrect(pixmap, vx + 6.0, vy + 6.0, 34.0, 14.0, 5.0, Color::from_rgba8(12, 12, 16, 210));
                fill_rrect(pixmap, vx + 10.0, vy + 10.5, 5.0, 5.0, 2.5, pal.danger);
                self.draw_text(pixmap, &self.font_mono, 8.5, vx + 18.0, vy + 8.5, "LIVE", pal.text);
            }
        } else {
            fill_rrect(pixmap, vx, vy, vis_w as f32, vis_h as f32, 11.0, pal.surface_2);
            stroke_rrect(pixmap, vx, vy, vis_w as f32, vis_h as f32, 11.0, 1.0, pal.border);
            let ph = if state.media.is_video { "VIDEO" } else { "AUDIO" };
            let pw = self.measure_text(&self.font_mono, 11.0, ph);
            self.draw_text(
                pixmap,
                &self.font_mono,
                11.0,
                vx + (vis_w as f32 - pw) * 0.5,
                vy + (vis_h as f32 - 11.0) * 0.5,
                ph,
                pal.text_dim,
            );
        }

        // Track Metadata
        let mx = vx + vis_w as f32 + 16.0;
        let type_badge = if state.media.active {
            if state.media.is_video {
                format!("LIVE VIDEO  ·  {}", state.media.source_app)
            } else {
                format!("NOW PLAYING  ·  {}", state.media.source_app)
            }
        } else {
            "NO ACTIVE MEDIA SESSION".to_string()
        };
        self.draw_text(pixmap, &self.font_mono, 9.5, mx, vy + 2.0, &type_badge, pal.accent);

        let title = if state.media.active {
            state.media.title.as_str()
        } else {
            "Play Spotify, YouTube, or VLC"
        };
        self.draw_text(pixmap, &self.font_bold, 15.0, mx, vy + 20.0, &truncate_str(title, 34), pal.text);

        let artist = if state.media.active && !state.media.artist.is_empty() {
            state.media.artist.as_str()
        } else if state.media.active {
            "Click timeline below to scrub anywhere"
        } else {
            "Album art & live mini-video appear automatically"
        };
        self.draw_text(pixmap, &self.font_reg, 11.5, mx, vy + 43.0, &truncate_str(artist, 40), pal.text_sub);

        // Live Elapsed / Total Duration + Clickable Scrubbing Timeline Bar
        let cur_secs = state.media.current_position_secs();
        let dur_secs = state.media.duration_secs;
        let pct = state.media.progress();

        let scrub_y = y + 108.0;
        let cur_txt = format_media_time(cur_secs);
        let dur_txt = if dur_secs > 0.0 { format_media_time(dur_secs) } else { "--:--".to_string() };
        self.draw_text(pixmap, &self.font_mono, 10.0, card_x + 16.0, scrub_y - 4.0, &cur_txt, pal.text_sub);
        let dw = self.measure_text(&self.font_mono, 10.0, &dur_txt);
        self.draw_text(pixmap, &self.font_mono, 10.0, card_x + card_w - dw - 16.0, scrub_y - 4.0, &dur_txt, pal.text_dim);

        let bar_x = card_x + 62.0;
        let bar_w = card_w - 124.0;
        fill_rrect(pixmap, bar_x, scrub_y, bar_w, 7.0, 3.5, pal.surface_2);
        let fill_w = (bar_w * pct).max(6.0);
        fill_rrect(pixmap, bar_x, scrub_y, fill_w, 7.0, 3.5, pal.accent);
        // Scrub thumb dot
        fill_rrect(pixmap, (bar_x + fill_w - 5.5).clamp(bar_x, bar_x + bar_w - 11.0), scrub_y - 2.0, 11.0, 11.0, 5.5, pal.text);

        // 20 fine-grained clickable scrub zones (jump to any exact time!)
        for step in 0..20u8 {
            let sw = bar_w / 20.0;
            let target_pct = ((step as u16 * 100 + 50) / 20).min(100) as u8;
            hits.push(HitBox {
                x: bar_x + (step as f32) * sw,
                y: scrub_y - 7.0,
                w: sw,
                h: 22.0,
                action: UiAction::MediaSeekRatio(target_pct),
            });
        }

        // Full Transport Deck: -30s | -10s | Prev | Play/Pause | Next | +10s | +30s
        let ty = y + 128.0;
        let btns: [(&str, f32, bool, UiAction); 7] = [
            ("-30s", 54.0, false, UiAction::MediaSeekRel(-30)),
            ("-10s", 54.0, false, UiAction::MediaSeekRel(-10)),
            ("Prev", 54.0, false, UiAction::MediaPrev),
            (if state.media.is_playing { "Pause" } else { "Play" }, 92.0, true, UiAction::MediaPlayPause),
            ("Next", 54.0, false, UiAction::MediaNext),
            ("+10s", 54.0, false, UiAction::MediaSeekRel(10)),
            ("+30s", 54.0, false, UiAction::MediaSeekRel(30)),
        ];
        let total_bw: f32 = btns.iter().map(|b| b.1).sum::<f32>() + 6.0 * 7.0;
        let mut bx = card_x + (card_w - total_bw) * 0.5;
        for (lbl, bw, act_style, act) in btns {
            self.draw_pill_btn(pixmap, bx, ty, bw, 27.0, lbl, act_style, pal, state, act, hits);
            bx += bw + 7.0;
        }

        // Bottom Audio Row: Volume Slider + Mic Mute Toggle
        let ay = y + 168.0;
        let vol_lbl = if state.volume_muted { "MUTED".to_string() } else { format!("Vol {}%", state.volume_pct) };
        self.draw_pill_btn(pixmap, card_x + 16.0, ay - 3.0, 66.0, 21.0, &vol_lbl, state.volume_muted, pal, state, UiAction::ToggleMute, hits);
        let vx2 = card_x + 90.0;
        let vw2 = card_w - 208.0;
        fill_rrect(pixmap, vx2, ay + 4.0, vw2, 6.0, 3.0, pal.surface_2);
        fill_rrect(pixmap, vx2, ay + 4.0, (vw2 * (state.volume_pct as f32 / 100.0)).max(4.0), 6.0, 3.0, pal.accent);
        for step in 0..10u8 {
            let sw = vw2 / 10.0;
            hits.push(HitBox {
                x: vx2 + (step as f32) * sw,
                y: ay - 3.0,
                w: sw,
                h: 20.0,
                action: UiAction::SetVolume(((step + 1) * 10).min(100)),
            });
        }
        let mic_lbl = if state.mic_muted { "Mic: MUTED" } else { "Mic: LIVE" };
        self.draw_pill_btn(pixmap, card_x + card_w - 108.0, ay - 3.0, 92.0, 21.0, mic_lbl, state.mic_muted, pal, state, UiAction::ToggleMicMute, hits);
    }

    fn draw_tab_tools(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        let gap = 7.0;
        let cols = 5;
        let cw = (w - 32.0 - gap * (cols - 1) as f32) / cols as f32;
        let ch = 64.0;

        for (idx, tool) in ALL_TOOLS.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let x = ox + 16.0 + (col as f32) * (cw + gap);
            let ty = y + (row as f32) * (ch + gap);

            let main_hb = HitBox { x, y: ty, w: cw, h: ch, action: UiAction::RunTool(tool.id.to_string()) };
            let hov = main_hb.contains(state.mouse_x, state.mouse_y);
            let is_on = tool.id == "awake" && state.config.keep_awake;

            fill_rrect(pixmap, x, ty, cw, ch, 12.0, if hov { pal.surface_hover } else { pal.surface_1 });
            stroke_rrect(pixmap, x, ty, cw, ch, 12.0, 1.0, if is_on { pal.accent } else { pal.border });

            self.draw_text(pixmap, &self.font_bold, 10.5, x + 8.0, ty + 14.0, tool.label, pal.text);
            self.draw_text(pixmap, &self.font_reg, 9.0, x + 8.0, ty + 34.0, tool.sub, pal.text_dim);

            let starred = state.config.is_starred(tool.id);
            let sx = x + cw - 19.0;
            let sy = ty + 4.0;
            let star_hb = HitBox { x: sx, y: sy, w: 16.0, h: 16.0, action: UiAction::ToggleStar(tool.id.to_string()) };
            self.draw_text(
                pixmap,
                &self.font_bold,
                11.0,
                sx + 2.0,
                sy + 1.0,
                if starred { "★" } else { "☆" },
                if starred { pal.accent } else { pal.text_dim },
            );
            hits.push(star_hb);
            hits.push(main_hb);
        }

        // Quick Symbol Copy Strip + Local IP badge
        let sym_y = y + 146.0;
        self.draw_text(
            pixmap,
            &self.font_reg,
            10.0,
            ox + 16.0,
            sym_y,
            &format!("Quick Glyphs · LAN {}", state.local_ip),
            pal.text_sub,
        );
        let sw = (w - 32.0 - 7.0 * 6.0) / 8.0;
        for (i, (_name, sym)) in QUICK_SYMBOLS.iter().enumerate() {
            self.draw_pill_btn(
                pixmap,
                ox + 16.0 + (i as f32) * (sw + 6.0),
                sym_y + 18.0,
                sw,
                28.0,
                sym,
                false,
                pal,
                state,
                UiAction::CopySymbol((*sym).to_string()),
                hits,
            );
        }
    }

    fn draw_tab_timers(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        let gap = 12.0;
        let cw = (w - 32.0 - gap) * 0.5;
        let ch = 196.0;

        // Left: Pomodoro Focus Timer
        let lx = ox + 16.0;
        fill_rrect(pixmap, lx, y, cw, ch, 14.0, pal.surface_1);
        stroke_rrect(pixmap, lx, y, cw, ch, 14.0, 1.0, pal.border);
        self.draw_text(pixmap, &self.font_reg, 10.5, lx + 14.0, y + 12.0, "Focus Timer", pal.text_sub);
        self.draw_text(
            pixmap,
            &self.font_mono,
            9.5,
            lx + cw - 74.0,
            y + 13.0,
            &format!("{} done", state.config.stats_focus_sessions),
            pal.text_dim,
        );

        let pt = state.pomodoro.formatted();
        let ptw = self.measure_text(&self.font_mono, 36.0, &pt);
        self.draw_text(
            pixmap,
            &self.font_mono,
            36.0,
            lx + (cw - ptw) * 0.5,
            y + 44.0,
            &pt,
            if state.pomodoro.running { pal.accent } else { pal.text },
        );

        fill_rrect(pixmap, lx + 18.0, y + 92.0, cw - 36.0, 5.0, 2.5, pal.surface_2);
        fill_rrect(
            pixmap,
            lx + 18.0,
            y + 92.0,
            ((cw - 36.0) * state.pomodoro.progress()).max(4.0),
            5.0,
            2.5,
            pal.accent,
        );

        // Quick timer presets (1m / 5m / 15m / 25m / 45m)
        let presets: [u64; 5] = [1, 5, 15, 25, 45];
        let pw = (cw - 32.0 - 4.0 * 4.0) / 5.0;
        for (i, mins) in presets.iter().enumerate() {
            self.draw_pill_btn(
                pixmap,
                lx + 16.0 + (i as f32) * (pw + 4.0),
                y + 104.0,
                pw,
                18.0,
                &format!("{}m", mins),
                false,
                pal,
                state,
                UiAction::PomodoroPreset(*mins),
                hits,
            );
        }

        let by = y + 128.0;
        self.draw_pill_btn(
            pixmap,
            lx + 16.0,
            by,
            cw - 32.0,
            26.0,
            if state.pomodoro.running { "Pause" } else { "Start Focus" },
            true,
            pal,
            state,
            UiAction::PomodoroToggle,
            hits,
        );
        self.draw_pill_btn(pixmap, lx + 16.0, by + 32.0, (cw - 38.0) * 0.5, 24.0, "+5 min", false, pal, state, UiAction::PomodoroPlus5, hits);
        self.draw_pill_btn(pixmap, lx + 22.0 + (cw - 38.0) * 0.5, by + 32.0, (cw - 38.0) * 0.5, 24.0, "Reset", false, pal, state, UiAction::PomodoroReset, hits);

        // Right: Precision Stopwatch with Laps
        let rx = lx + cw + gap;
        fill_rrect(pixmap, rx, y, cw, ch, 14.0, pal.surface_1);
        stroke_rrect(pixmap, rx, y, cw, ch, 14.0, 1.0, pal.border);
        self.draw_text(pixmap, &self.font_reg, 10.5, rx + 14.0, y + 12.0, "Stopwatch", pal.text_sub);

        let st = state.stopwatch.formatted();
        let stw = self.measure_text(&self.font_mono, 32.0, &st);
        self.draw_text(
            pixmap,
            &self.font_mono,
            32.0,
            rx + (cw - stw) * 0.5,
            y + 42.0,
            &st,
            if state.stopwatch.running { pal.positive } else { pal.text },
        );

        // Laps preview
        for (i, lap) in state.stopwatch.laps.iter().take(2).enumerate() {
            self.draw_text(
                pixmap,
                &self.font_mono,
                10.0,
                rx + 18.0,
                y + 88.0 + (i as f32) * 15.0,
                &format!("Lap {}   {}", state.stopwatch.laps.len() - i, lap),
                pal.text_sub,
            );
        }

        self.draw_pill_btn(
            pixmap,
            rx + 16.0,
            by,
            cw - 32.0,
            26.0,
            if state.stopwatch.running { "Pause" } else { "Start" },
            state.stopwatch.running,
            pal,
            state,
            UiAction::StopwatchToggle,
            hits,
        );
        self.draw_pill_btn(pixmap, rx + 16.0, by + 32.0, (cw - 38.0) * 0.5, 24.0, "Lap", false, pal, state, UiAction::StopwatchLap, hits);
        self.draw_pill_btn(pixmap, rx + 22.0 + (cw - 38.0) * 0.5, by + 32.0, (cw - 38.0) * 0.5, 24.0, "Reset", false, pal, state, UiAction::StopwatchReset, hits);
    }

    fn draw_tab_vault(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        let gap = 12.0;
        let cw = (w - 32.0 - gap) * 0.5;
        let ch = 196.0;

        // Left: Clipboard History
        let lx = ox + 16.0;
        fill_rrect(pixmap, lx, y, cw, ch, 14.0, pal.surface_1);
        stroke_rrect(pixmap, lx, y, cw, ch, 14.0, 1.0, pal.border);
        self.draw_text(pixmap, &self.font_bold, 11.5, lx + 14.0, y + 12.0, "Clipboard Vault", pal.text);
        self.draw_pill_btn(pixmap, lx + cw - 56.0, y + 10.0, 44.0, 18.0, "Clear", false, pal, state, UiAction::ClearClipboard, hits);

        if state.clipboard_history.is_empty() {
            self.draw_text(pixmap, &self.font_reg, 11.0, lx + 14.0, y + 42.0, "Copy text (Ctrl+C) to store.", pal.text_dim);
        } else {
            for (idx, item) in state.clipboard_history.iter().take(5).enumerate() {
                let clean = item.replace('\n', " ").replace('\r', "");
                let lbl = truncate_str(&clean, 26);
                self.draw_pill_btn(
                    pixmap,
                    lx + 12.0,
                    y + 36.0 + (idx as f32) * 30.0,
                    cw - 24.0,
                    25.0,
                    &lbl,
                    false,
                    pal,
                    state,
                    UiAction::CopyClip(idx),
                    hits,
                );
            }
        }

        // Right: Live 3-Slot Sticky Scratchpad
        let rx = lx + cw + gap;
        let notes_focused = state.focus == FocusField::Notes;
        fill_rrect(pixmap, rx, y, cw, ch, 14.0, pal.surface_1);
        stroke_rrect(pixmap, rx, y, cw, ch, 14.0, 1.0, if notes_focused { pal.accent } else { pal.border });
        self.draw_text(
            pixmap,
            &self.font_bold,
            11.0,
            rx + 12.0,
            y + 12.0,
            if notes_focused { "Typing..." } else { "Notes" },
            if notes_focused { pal.accent } else { pal.text },
        );
        for slot in 0..3usize {
            let sx = rx + cw - 114.0 + (slot as f32) * 35.0;
            self.draw_pill_btn(
                pixmap,
                sx,
                y + 9.0,
                31.0,
                18.0,
                &format!("N{}", slot + 1),
                state.config.active_note_slot % 3 == slot,
                pal,
                state,
                UiAction::SelectNoteSlot(slot),
                hits,
            );
        }

        // Render wrapped lines of scratchpad
        let mut cursor_y = y + 36.0;
        let display_notes = if notes_focused {
            format!("{}|", state.notes_text)
        } else {
            state.notes_text.to_string()
        };
        for line in wrap_text(&display_notes, 30).iter().take(7) {
            self.draw_text(pixmap, &self.font_reg, 11.0, rx + 14.0, cursor_y, line, pal.text_sub);
            cursor_y += 16.0;
        }
        hits.push(HitBox { x: rx, y: y + 32.0, w: cw, h: 124.0, action: UiAction::FocusNotes });

        self.draw_pill_btn(pixmap, rx + 14.0, y + ch - 34.0, (cw - 36.0) * 0.5, 24.0, "Copy Note", false, pal, state, UiAction::CopyNotes, hits);
        self.draw_pill_btn(pixmap, rx + 22.0 + (cw - 36.0) * 0.5, y + ch - 34.0, (cw - 36.0) * 0.5, 24.0, "Clear", false, pal, state, UiAction::ClearNotes, hits);
    }

    fn draw_tab_settings(
        &self,
        pixmap: &mut Pixmap,
        ox: f32,
        y: f32,
        w: f32,
        h: f32,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        hits: &mut Vec<HitBox>,
    ) {
        // 6 Riftroam-style Toggle Cards (2 columns × 3 rows)
        let toggles: [(&str, &str, bool, UiAction); 6] = [
            ("Game Sleep Mode", "0% CPU sleep while gaming", state.config.game_sleep_mode, UiAction::ToggleGameSleep),
            ("Minimal Pill", "Ultra-clean compact clock", state.config.minimal_pill, UiAction::ToggleMinimalPill),
            ("Keep Awake", "Prevent display sleep", state.config.keep_awake, UiAction::ToggleKeepAwake),
            ("Do Not Disturb", "Silence floating toasts", state.config.dnd_mode, UiAction::ToggleDnd),
            ("Eco Mode (30 FPS)", "Lower idle GPU/CPU", state.config.eco_mode, UiAction::ToggleEcoMode),
            ("Run at Startup", "Launch with Windows", state.config.run_at_startup, UiAction::ToggleStartup),
        ];

        let gap = 8.0;
        let cw = (w - 32.0 - gap) * 0.5;
        let ch = 40.0;

        for (idx, (title, sub, is_on, act)) in toggles.into_iter().enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let x = ox + 16.0 + (col as f32) * (cw + gap);
            let ty = y + (row as f32) * (ch + 6.0);

            let hb = HitBox { x, y: ty, w: cw, h: ch, action: act };
            let hov = hb.contains(state.mouse_x, state.mouse_y);
            fill_rrect(pixmap, x, ty, cw, ch, 11.0, if hov { pal.surface_hover } else { pal.surface_1 });
            stroke_rrect(pixmap, x, ty, cw, ch, 11.0, 1.0, pal.border);

            self.draw_text(pixmap, &self.font_bold, 11.0, x + 12.0, ty + 8.0, title, pal.text);
            self.draw_text(pixmap, &self.font_reg, 9.5, x + 12.0, ty + 23.0, sub, pal.text_dim);

            // Vector Pill Toggle Switch (Riftroam V3 signature element!)
            self.draw_toggle_switch(pixmap, x + cw - 42.0, ty + 11.0, is_on, pal);
            hits.push(hb);
        }

        // 8 Theme Swatches + Active Theme Name + Opacity + Display actions row
        let row_y = y + 142.0;
        self.draw_text(
            pixmap,
            &self.font_bold,
            10.0,
            ox + 16.0,
            row_y + 1.0,
            state.config.theme.name(),
            pal.accent,
        );
        let mut sx = ox + 104.0;
        for t in ThemeKind::ALL {
            let selected = state.config.theme == t;
            let p = t.palette();
            let hb = HitBox { x: sx, y: row_y - 2.0, w: 19.0, h: 19.0, action: UiAction::SetTheme(t) };
            fill_rrect(pixmap, sx, row_y - 2.0, 19.0, 19.0, 6.0, p.accent);
            if selected {
                stroke_rrect(pixmap, sx - 2.0, row_y - 4.0, 23.0, 23.0, 8.0, 1.6, pal.text);
            }
            hits.push(hb);
            sx += 24.0;
        }

        let op_lbl = format!("{}%", (state.config.opacity_factor() * 100.0).round() as u8);
        self.draw_pill_btn(pixmap, ox + w - 216.0, row_y - 4.0, 46.0, 23.0, &op_lbl, false, pal, state, UiAction::CycleOpacity, hits);
        let mon_lbl = format!("Mon {}/{}", state.config.monitor_index + 1, state.monitor_count.max(1));
        self.draw_pill_btn(pixmap, ox + w - 164.0, row_y - 4.0, 68.0, 23.0, &mon_lbl, false, pal, state, UiAction::CycleMonitor, hits);
        self.draw_pill_btn(pixmap, ox + w - 90.0, row_y - 4.0, 74.0, 23.0, "Center", false, pal, state, UiAction::SnapCenter, hits);

        // Minimal editorial footer
        self.draw_text(
            pixmap,
            &self.font_mono,
            9.5,
            ox + 16.0,
            y + h - 106.0,
            "v3.0.0 · Ctrl+Alt+Space · +K Search · +T Pin · +M Mic · cyberpsychodev",
            pal.text_dim,
        );
    }

    fn draw_toggle_switch(&self, pixmap: &mut Pixmap, x: f32, y: f32, on: bool, pal: &ThemePalette) {
        let tw = 32.0;
        let th = 18.0;
        let track_col = if on { pal.accent } else { pal.surface_2 };
        fill_rrect(pixmap, x, y, tw, th, 9.0, track_col);
        if !on {
            stroke_rrect(pixmap, x, y, tw, th, 9.0, 1.0, pal.border_strong);
        }
        let knob_x = if on { x + tw - 15.5 } else { x + 2.5 };
        let knob_col = if on { pal.accent_text } else { pal.text_sub };
        fill_rrect(pixmap, knob_x, y + 2.5, 13.0, 13.0, 6.5, knob_col);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill_btn(
        &self,
        pixmap: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        pal: &ThemePalette,
        state: &RenderState<'_>,
        action: UiAction,
        hits: &mut Vec<HitBox>,
    ) {
        let hb = HitBox { x, y, w, h, action };
        let hovered = hb.contains(state.mouse_x, state.mouse_y);
        let bg = if active {
            pal.accent_soft
        } else if hovered {
            pal.surface_hover
        } else {
            pal.surface_2
        };
        fill_rrect(pixmap, x, y, w, h, 8.0, bg);
        if active {
            stroke_rrect(pixmap, x, y, w, h, 8.0, 1.0, scale_alpha(pal.accent, 0.55));
        } else if hovered {
            stroke_rrect(pixmap, x, y, w, h, 8.0, 1.0, pal.border_strong);
        }

        let tw = self.measure_text(&self.font_reg, 10.5, label);
        let tx = x + ((w - tw) * 0.5).max(6.0);
        let ty = y + (h - 11.0) * 0.5;
        self.draw_text(
            pixmap,
            if active { &self.font_bold } else { &self.font_reg },
            10.5,
            tx,
            ty,
            label,
            if active { pal.accent } else { pal.text },
        );
        hits.push(hb);
    }

    fn draw_area_curve(
        &self,
        pixmap: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        values: &[f32],
        color: Color,
    ) {
        if values.len() < 2 {
            return;
        }
        let step = w / (values.len() - 1) as f32;
        let mut line_pb = PathBuilder::new();
        let mut area_pb = PathBuilder::new();

        for (i, &val) in values.iter().enumerate() {
            let px = x + (i as f32) * step;
            let py = y + h - (val.clamp(0.0, 100.0) / 100.0) * h;
            if i == 0 {
                line_pb.move_to(px, py);
                area_pb.move_to(px, y + h);
                area_pb.line_to(px, py);
            } else {
                line_pb.line_to(px, py);
                area_pb.line_to(px, py);
            }
        }
        area_pb.line_to(x + w, y + h);
        area_pb.close();

        if let Some(area_path) = area_pb.finish() {
            let mut ap = Paint::default();
            ap.anti_alias = true;
            ap.shader = LinearGradient::new(
                Point::from_xy(x, y),
                Point::from_xy(x, y + h),
                vec![
                    GradientStop::new(0.0, scale_alpha(color, 0.28)),
                    GradientStop::new(1.0, scale_alpha(color, 0.0)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
            .unwrap();
            pixmap.fill_path(&area_path, &ap, FillRule::Winding, Transform::identity(), None);
        }

        if let Some(line_path) = line_pb.finish() {
            let mut lp = Paint::default();
            lp.set_color(color);
            lp.anti_alias = true;
            let stroke = Stroke {
                width: 1.75,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&line_path, &lp, &stroke, Transform::identity(), None);
        }
    }

    fn measure_text(&self, font: &Font, px: f32, text: &str) -> f32 {
        let mut width = 0.0f32;
        for ch in text.chars() {
            self.with_glyph(font, ch, px, |metrics, _| {
                width += metrics.advance_width;
            });
        }
        width
    }

    fn draw_text(
        &self,
        pixmap: &mut Pixmap,
        font: &Font,
        px: f32,
        start_x: f32,
        start_y: f32,
        text: &str,
        color: Color,
    ) {
        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let data = pixmap.data_mut();

        let cr = (color.red() * 255.0) as f32;
        let cg = (color.green() * 255.0) as f32;
        let cb = (color.blue() * 255.0) as f32;
        let ca = color.alpha();

        let baseline = start_y + px * 0.82;
        let mut cursor_x = start_x;

        for ch in text.chars() {
            self.with_glyph(font, ch, px, |metrics, bitmap| {
                let gx0 = (cursor_x.round() as i32) + metrics.xmin;
                let gy0 = (baseline.round() as i32) - (metrics.height as i32) - metrics.ymin;

                for row in 0..metrics.height {
                    let dy = gy0 + row as i32;
                    if dy < 0 || dy >= ph {
                        continue;
                    }
                    for col in 0..metrics.width {
                        let dx = gx0 + col as i32;
                        if dx < 0 || dx >= pw {
                            continue;
                        }
                        let cov = (bitmap[row * metrics.width + col] as f32 / 255.0) * ca;
                        if cov <= 0.004 {
                            continue;
                        }
                        let idx = ((dy * pw + dx) * 4) as usize;
                        let inv = 1.0 - cov;
                        data[idx] = (cr * cov + data[idx] as f32 * inv).min(255.0) as u8;
                        data[idx + 1] = (cg * cov + data[idx + 1] as f32 * inv).min(255.0) as u8;
                        data[idx + 2] = (cb * cov + data[idx + 2] as f32 * inv).min(255.0) as u8;
                        data[idx + 3] = (255.0 * cov + data[idx + 3] as f32 * inv).min(255.0) as u8;
                    }
                }
                cursor_x += metrics.advance_width;
            });
        }
    }
}

fn scale_alpha(c: Color, factor: f32) -> Color {
    Color::from_rgba(c.red(), c.green(), c.blue(), (c.alpha() * factor).clamp(0.0, 1.0)).unwrap()
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.1 {
        let rect = Rect::from_xywh(x, y, w, h)?;
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        return pb.finish();
    }
    let k = 0.55228475 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn fill_rrect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    if let Some(p) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_rrect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Color) {
    if let Some(p) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke { width, ..Stroke::default() };
        pixmap.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", taken)
    } else {
        taken
    }
}

fn wrap_text(s: &str, max_cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw_line in s.split('\n') {
        let mut cur = String::new();
        for ch in raw_line.chars() {
            if cur.chars().count() >= max_cols {
                out.push(cur);
                cur = String::new();
            }
            cur.push(ch);
        }
        out.push(cur);
    }
    out
}

/// Blit premultiplied RGBA artwork/video into a tiny-skia Pixmap with smooth rounded corners.
fn blit_rounded_rgba(
    pixmap: &mut Pixmap,
    art: &MediaArtwork,
    dst_x: i32,
    dst_y: i32,
    dst_w: u32,
    dst_h: u32,
    radius: f32,
) {
    if art.width == 0 || art.height == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();
    let r = radius.min(dst_w as f32 * 0.5).min(dst_h as f32 * 0.5);
    let r2 = r * r;

    for y in 0..dst_h {
        let py = dst_y + y as i32;
        if py < 0 || py >= ph {
            continue;
        }
        let sy = ((y as u64 * art.height as u64) / dst_h as u64).min(art.height as u64 - 1) as u32;
        for x in 0..dst_w {
            let px = dst_x + x as i32;
            if px < 0 || px >= pw {
                continue;
            }
            // Fast analytic rounded-rect corner clip
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = if fx < r {
                r - fx
            } else if fx > dst_w as f32 - r {
                fx - (dst_w as f32 - r)
            } else {
                0.0
            };
            let dy = if fy < r {
                r - fy
            } else if fy > dst_h as f32 - r {
                fy - (dst_h as f32 - r)
            } else {
                0.0
            };
            if dx > 0.0 && dy > 0.0 && (dx * dx + dy * dy) > r2 {
                continue;
            }

            let sx = ((x as u64 * art.width as u64) / dst_w as u64).min(art.width as u64 - 1) as u32;
            let sidx = ((sy * art.width + sx) * 4) as usize;
            let didx = ((py * pw + px) * 4) as usize;
            if sidx + 3 < art.rgba.len() && didx + 3 < data.len() {
                data[didx] = art.rgba[sidx];
                data[didx + 1] = art.rgba[sidx + 1];
                data[didx + 2] = art.rgba[sidx + 2];
                data[didx + 3] = 255;
            }
        }
    }
}
