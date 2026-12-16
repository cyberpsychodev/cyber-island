//! Pure-Rust 120 FPS frosted-glass Cyberpsychosis renderer (`tiny-skia` + `fontdue`).
//! Produces premultiplied BGRA buffers directly consumable by Win32 `UpdateLayeredWindow`.

use crate::config::AppConfig;
use crate::physics::{IslandMode, IslandPhysics};
use crate::pomodoro::PomodoroTimer;
use crate::telemetry::SystemSnapshot;
use crate::theme::ThemePalette;
use fontdue::{Font, FontSettings};
use std::collections::VecDeque;
use std::fs;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Pixmap,
    Point, Rect, SpreadMode, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandedTab {
    Hud,
    Clipboard,
    Pomodoro,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    SwitchTab(ExpandedTab),
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    PomodoroToggle,
    PomodoroPlus5,
    PomodoroReset,
    QuickSnip,
    QuickTerminal,
    QuickMute,
    QuickLock,
    ToggleFullscreenHide,
    ToggleStartup,
    CycleTheme,
    CycleMonitor,
    ToggleSeconds,
    SnapCenter,
    Collapse,
    CopyClip(usize),
}

#[derive(Debug, Clone, Copy)]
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

pub struct RenderState<'a> {
    pub mode: IslandMode,
    pub tab: ExpandedTab,
    pub physics: &'a IslandPhysics,
    pub telemetry: &'a SystemSnapshot,
    pub pomodoro: &'a PomodoroTimer,
    pub config: &'a AppConfig,
    pub clipboard_history: &'a VecDeque<String>,
    pub toast_title: Option<&'a str>,
    pub toast_sub: Option<&'a str>,
    pub anim_time: f32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub monitor_count: usize,
}

pub struct IslandRenderer {
    font_reg: Font,
    font_bold: Font,
    font_mono: Font,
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
    pub fn new() -> Self {
        let font_reg = load_windows_font(&[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
        ]);
        let font_bold = load_windows_font(&[
            "C:\\Windows\\Fonts\\segoeuib.ttf",
            "C:\\Windows\\Fonts\\arialbd.ttf",
            "C:\\Windows\\Fonts\\segoeui.ttf",
        ]);
        let font_mono = load_windows_font(&[
            "C:\\Windows\\Fonts\\consolab.ttf",
            "C:\\Windows\\Fonts\\consola.ttf",
            "C:\\Windows\\Fonts\\segoeui.ttf",
        ]);
        Self {
            font_reg,
            font_bold,
            font_mono,
        }
    }

    /// Render the Dynamic Island into a fixed canvas Pixmap and return clickable HitBoxes.
    /// Also converts RGBA premultiplied pixels in-place to BGRA for Win32 UpdateLayeredWindow.
    pub fn render(
        &self,
        canvas_w: u32,
        canvas_h: u32,
        state: &RenderState<'_>,
    ) -> (Vec<u8>, Vec<HitBox>) {
        let mut pixmap = Pixmap::new(canvas_w, canvas_h).expect("valid pixmap size");
        let mut hits: Vec<HitBox> = Vec::with_capacity(24);
        let alpha_scale = state.physics.opacity.value.clamp(0.0, 1.0);
        if alpha_scale <= 0.01 {
            return (vec![0u8; (canvas_w * canvas_h * 4) as usize], hits);
        }

        let pal = state.config.theme.palette();
        let w = state.physics.width.value.clamp(36.0, canvas_w as f32 - 20.0);
        let h = state.physics.height.value.clamp(4.0, canvas_h as f32 - 20.0);
        let r = state.physics.radius.value.min(h * 0.5).min(w * 0.5);
        let ox = ((canvas_w as f32) - w) * 0.5;
        let oy = 8.0;

        // 1. Soft multi-layer shadow halo
        for (expand, a) in [(7.0, 26u8), (4.0, 44u8), (1.5, 65u8)] {
            let mut sp = Paint::default();
            sp.set_color(Color::from_rgba8(0, 0, 0, (a as f32 * alpha_scale) as u8));
            sp.anti_alias = true;
            if let Some(p) = rounded_rect_path(ox - expand, oy - expand * 0.3 + 3.0, w + expand * 2.0, h + expand * 1.4, r + expand) {
                pixmap.fill_path(&p, &sp, FillRule::Winding, Transform::identity(), None);
            }
        }

        // 2. Main frosted obsidian glass body
        if let Some(body_path) = rounded_rect_path(ox, oy, w, h, r) {
            let mut grad_paint = Paint::default();
            grad_paint.anti_alias = true;
            grad_paint.shader = LinearGradient::new(
                Point::from_xy(ox, oy),
                Point::from_xy(ox, oy + h),
                vec![
                    GradientStop::new(0.0, scale_alpha(pal.bg_top, alpha_scale)),
                    GradientStop::new(1.0, scale_alpha(pal.bg_bottom, alpha_scale)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
            .unwrap();
            pixmap.fill_path(&body_path, &grad_paint, FillRule::Winding, Transform::identity(), None);

            // Subtle specular glass border gradient (cyan -> crimson)
            let mut stroke_paint = Paint::default();
            stroke_paint.anti_alias = true;
            stroke_paint.shader = LinearGradient::new(
                Point::from_xy(ox, oy),
                Point::from_xy(ox + w, oy + h),
                vec![
                    GradientStop::new(0.0, scale_alpha(pal.border_hi, alpha_scale)),
                    GradientStop::new(0.5, scale_alpha(Color::from_rgba8(255, 255, 255, 34), alpha_scale)),
                    GradientStop::new(1.0, scale_alpha(pal.border_lo, alpha_scale)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
            .unwrap();
            let stroke = Stroke {
                width: 1.35,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&body_path, &stroke_paint, &stroke, Transform::identity(), None);
        }

        // 3. Content layer depending on morphed height
        if h >= 175.0 && state.mode == IslandMode::Expanded {
            self.draw_expanded(&mut pixmap, ox, oy, w, h, &pal, state, &mut hits);
        } else if state.mode == IslandMode::Toast && h >= 44.0 {
            self.draw_toast(&mut pixmap, ox, oy, w, h, &pal, state);
        } else if h >= 28.0 {
            self.draw_compact_or_hover(&mut pixmap, ox, oy, w, h, &pal, state);
        }

        // Convert RGBA premultiplied -> BGRA premultiplied for Win32 UpdateLayeredWindow
        let mut bytes = pixmap.take();
        for px in bytes.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        (bytes, hits)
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

        // Left: animated spectrum bars if media detected, else pulsing Cyberpsychosis telemetry dot
        if state.telemetry.media_title.is_some() {
            for i in 0..5 {
                let phase = state.anim_time * 5.2 + (i as f32) * 1.15;
                let bar_h = 5.0 + ((phase.sin() * 0.5 + 0.5) * 11.0);
                let bx = ox + 15.0 + (i as f32) * 4.2;
                let col = if i % 2 == 0 { pal.accent } else { pal.accent_alt };
                fill_rrect(pixmap, bx, cy - bar_h * 0.5, 2.5, bar_h, 1.2, col);
            }
        } else {
            let pulse = (state.anim_time * 2.8).sin() * 0.5 + 0.5;
            let dot_col = if state.pomodoro.running {
                pal.accent_alt
            } else if state.telemetry.cpu_percent > 80.0 {
                pal.warn
            } else {
                pal.ok
            };
            fill_rrect(
                pixmap,
                ox + 15.0,
                cy - 4.0,
                8.0,
                8.0,
                4.0,
                scale_alpha(dot_col, 0.55 + pulse * 0.45),
            );
        }

        // Left-center status label (Pomodoro if running, else CPU %)
        let left_txt = if state.pomodoro.running {
            state.pomodoro.formatted()
        } else {
            format!("{:.0}%", state.telemetry.cpu_percent)
        };
        self.draw_text(
            pixmap,
            &self.font_mono,
            11.5,
            ox + 42.0,
            cy - 6.0,
            &left_txt,
            if state.pomodoro.running { pal.accent_alt } else { pal.accent },
        );

        // Center crisp clock
        let clock = if state.config.show_seconds {
            &state.telemetry.time_sec_str
        } else {
            &state.telemetry.time_str
        };
        let cw = self.measure_text(&self.font_bold, 13.5, clock);
        self.draw_text(
            pixmap,
            &self.font_bold,
            13.5,
            ox + (w - cw) * 0.5,
            cy - 7.0,
            clock,
            pal.text,
        );

        // Right telemetry pill: Battery % (laptop) or RAM % (desktop)
        let (right_txt, right_col) = if let Some(bat) = state.telemetry.battery_percent {
            let bolt = if state.telemetry.is_charging { "+" } else { "" };
            let col = if bat <= 20 && !state.telemetry.is_charging {
                pal.accent_alt
            } else {
                pal.ok
            };
            (format!("{}{}%", bolt, bat), col)
        } else {
            (format!("R{:.0}%", state.telemetry.ram_percent), pal.muted)
        };
        let rw = self.measure_text(&self.font_mono, 11.5, &right_txt);
        self.draw_text(
            pixmap,
            &self.font_mono,
            11.5,
            ox + w - rw - 16.0,
            cy - 6.0,
            &right_txt,
            right_col,
        );

        // Extra hover glance subtle subtitle if widened
        if state.mode == IslandMode::Hover && w > 265.0 {
            let sub = state
                .telemetry
                .media_title
                .as_deref()
                .unwrap_or(&state.telemetry.active_app);
            let clipped = truncate_str(sub, 28);
            let sw = self.measure_text(&self.font_reg, 9.5, &clipped);
            self.draw_text(
                pixmap,
                &self.font_reg,
                9.5,
                ox + (w - sw) * 0.5,
                oy + h - 11.5,
                &clipped,
                pal.muted,
            );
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
        // Glowing left accent pill bar
        fill_rrect(pixmap, ox + 14.0, oy + 12.0, 4.0, h - 24.0, 2.0, pal.accent);
        let title = state.toast_title.unwrap_or("CYBER ISLAND");
        let sub = state.toast_sub.unwrap_or("");
        self.draw_text(pixmap, &self.font_bold, 13.0, ox + 28.0, oy + 11.0, title, pal.text);
        self.draw_text(
            pixmap,
            &self.font_mono,
            11.0,
            ox + 28.0,
            oy + 29.0,
            &truncate_str(sub, 38),
            pal.accent,
        );
        let badge = "HUD";
        let bw = self.measure_text(&self.font_mono, 10.0, badge);
        self.draw_text(pixmap, &self.font_mono, 10.0, ox + w - bw - 18.0, oy + 19.0, badge, pal.muted);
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
        // Header row
        self.draw_text(pixmap, &self.font_bold, 13.0, ox + 18.0, oy + 14.0, "CYBER ISLAND", pal.text);
        self.draw_text(
            pixmap,
            &self.font_mono,
            10.0,
            ox + 118.0,
            oy + 16.0,
            state.config.theme.name(),
            pal.accent_alt,
        );

        let date_clock = format!("{}  {}", state.telemetry.date_str, state.telemetry.time_sec_str);
        let dcw = self.measure_text(&self.font_mono, 10.5, &date_clock);
        self.draw_text(
            pixmap,
            &self.font_mono,
            10.5,
            ox + w - dcw - 42.0,
            oy + 16.0,
            &date_clock,
            pal.muted,
        );

        // Close button (top-right)
        self.draw_button(pixmap, ox + w - 34.0, oy + 11.0, 22.0, 22.0, "x", false, pal, state, UiAction::Collapse, hits);

        // Tab bar
        let tabs = [
            ("HUD", ExpandedTab::Hud),
            ("CLIPBOARD", ExpandedTab::Clipboard),
            ("POMODORO", ExpandedTab::Pomodoro),
            ("SYSTEM", ExpandedTab::System),
        ];
        let mut tx = ox + 18.0;
        let ty = oy + 40.0;
        for (label, tab_id) in tabs {
            let tw = 88.0;
            let active = state.tab == tab_id;
            self.draw_button(pixmap, tx, ty, tw, 24.0, label, active, pal, state, UiAction::SwitchTab(tab_id), hits);
            tx += tw + 8.0;
        }

        // Theme quick button on tab row right
        self.draw_button(pixmap, ox + w - 74.0, ty, 56.0, 24.0, "THEME", false, pal, state, UiAction::CycleTheme, hits);

        // Content area starts at oy + 74
        let body_y = oy + 74.0;
        match state.tab {
            ExpandedTab::Hud => {
                // Left Card: Media Deck
                let card_w = (w - 46.0) * 0.5;
                let card_h = 104.0;
                fill_rrect(pixmap, ox + 18.0, body_y, card_w, card_h, 14.0, pal.card);

                self.draw_text(pixmap, &self.font_mono, 9.5, ox + 28.0, body_y + 10.0, "MEDIA DECK", pal.accent);

                // Animated 7-bar spectrum on right of Media Deck header
                for i in 0..7 {
                    let phase = state.anim_time * 5.0 + (i as f32) * 0.9;
                    let bh = if state.telemetry.media_title.is_some() {
                        4.0 + (phase.sin() * 0.5 + 0.5) * 11.0
                    } else {
                        4.0
                    };
                    fill_rrect(
                        pixmap,
                        ox + 18.0 + card_w - 44.0 + (i as f32) * 4.5,
                        body_y + 22.0 - bh,
                        2.6,
                        bh,
                        1.3,
                        if i % 2 == 0 { pal.accent } else { pal.accent_alt },
                    );
                }

                let track = state
                    .telemetry
                    .media_title
                    .as_deref()
                    .unwrap_or("No active media — ready");
                self.draw_text(
                    pixmap,
                    &self.font_bold,
                    12.0,
                    ox + 28.0,
                    body_y + 28.0,
                    &truncate_str(track, 24),
                    pal.text,
                );
                self.draw_text(
                    pixmap,
                    &self.font_reg,
                    10.0,
                    ox + 28.0,
                    body_y + 46.0,
                    &format!("Focus: {}", truncate_str(&state.telemetry.active_app, 22)),
                    pal.muted,
                );

                // Media control buttons
                let by = body_y + 68.0;
                self.draw_button(pixmap, ox + 28.0, by, 54.0, 26.0, "<<", false, pal, state, UiAction::MediaPrev, hits);
                self.draw_button(pixmap, ox + 88.0, by, 68.0, 26.0, "PLAY/II", true, pal, state, UiAction::MediaPlayPause, hits);
                self.draw_button(pixmap, ox + 162.0, by, 54.0, 26.0, ">>", false, pal, state, UiAction::MediaNext, hits);

                // Right Card: Live CPU Sparkline + RAM + Battery
                let rx = ox + 28.0 + card_w;
                fill_rrect(pixmap, rx, body_y, card_w, card_h, 14.0, pal.card);
                self.draw_text(
                    pixmap,
                    &self.font_mono,
                    9.5,
                    rx + 12.0,
                    body_y + 10.0,
                    &format!("CPU {:.0}%", state.telemetry.cpu_percent),
                    pal.accent,
                );
                self.draw_text(
                    pixmap,
                    &self.font_mono,
                    9.5,
                    rx + card_w - 86.0,
                    body_y + 10.0,
                    &format!("RAM {:.1}/{:.0}G", state.telemetry.ram_used_gb, state.telemetry.ram_total_gb),
                    pal.ok,
                );

                // CPU 30-sample glowing sparkline
                self.draw_sparkline(
                    pixmap,
                    rx + 12.0,
                    body_y + 28.0,
                    card_w - 24.0,
                    38.0,
                    &state.telemetry.cpu_history,
                    pal.accent,
                );

                // RAM bar
                fill_rrect(pixmap, rx + 12.0, body_y + 74.0, card_w - 24.0, 6.0, 3.0, Color::from_rgba8(255, 255, 255, 20));
                let ram_fill = ((card_w - 24.0) * (state.telemetry.ram_percent / 100.0)).max(4.0);
                fill_rrect(pixmap, rx + 12.0, body_y + 74.0, ram_fill, 6.0, 3.0, pal.ok);

                let pwr_str = match state.telemetry.battery_percent {
                    Some(b) => format!("BAT {}% {}  ·  UP {}", b, if state.telemetry.is_charging { "CHG" } else { "DC" }, state.telemetry.uptime_str),
                    None => format!("AC POWER  ·  UP {}", state.telemetry.uptime_str),
                };
                self.draw_text(pixmap, &self.font_mono, 9.5, rx + 12.0, body_y + 86.0, &pwr_str, pal.muted);

                // Bottom Quick Action Dock (6 instant buttons)
                let dock_y = body_y + card_h + 12.0;
                let dock_items = [
                    (if state.pomodoro.running { "PAUSE" } else { "FOCUS" }, UiAction::PomodoroToggle),
                    ("SNIP", UiAction::QuickSnip),
                    ("TERM", UiAction::QuickTerminal),
                    ("MUTE", UiAction::QuickMute),
                    ("LOCK", UiAction::QuickLock),
                    ("MON", UiAction::CycleMonitor),
                ];
                let bw = (w - 36.0 - 5.0 * 7.0) / 6.0;
                for (idx, (lbl, act)) in dock_items.iter().enumerate() {
                    let bx = ox + 18.0 + (idx as f32) * (bw + 7.0);
                    self.draw_button(pixmap, bx, dock_y, bw, 28.0, lbl, false, pal, state, *act, hits);
                }
            }
            ExpandedTab::Clipboard => {
                self.draw_text(
                    pixmap,
                    &self.font_mono,
                    10.0,
                    ox + 18.0,
                    body_y,
                    "CLIPBOARD VAULT — CLICK ANY ITEM TO RE-COPY",
                    pal.accent,
                );
                if state.clipboard_history.is_empty() {
                    self.draw_text(
                        pixmap,
                        &self.font_reg,
                        12.0,
                        ox + 18.0,
                        body_y + 28.0,
                        "Copy any text in Windows (Ctrl+C) and it appears here instantly.",
                        pal.muted,
                    );
                } else {
                    for (idx, item) in state.clipboard_history.iter().take(5).enumerate() {
                        let iy = body_y + 20.0 + (idx as f32) * 26.0;
                        let cleaned = item.replace('\n', " ").replace('\r', "");
                        let label = format!("#{}  {}", idx + 1, truncate_str(&cleaned, 52));
                        self.draw_button(
                            pixmap,
                            ox + 18.0,
                            iy,
                            w - 36.0,
                            22.0,
                            &label,
                            false,
                            pal,
                            state,
                            UiAction::CopyClip(idx),
                            hits,
                        );
                    }
                }
            }
            ExpandedTab::Pomodoro => {
                fill_rrect(pixmap, ox + 18.0, body_y, w - 36.0, 144.0, 16.0, pal.card);
                let timer_str = state.pomodoro.formatted();
                let tw = self.measure_text(&self.font_mono, 42.0, &timer_str);
                self.draw_text(
                    pixmap,
                    &self.font_mono,
                    42.0,
                    ox + (w - tw) * 0.5,
                    body_y + 18.0,
                    &timer_str,
                    if state.pomodoro.running { pal.accent } else { pal.text },
                );

                // Progress bar
                let bar_w = w - 96.0;
                fill_rrect(pixmap, ox + 48.0, body_y + 76.0, bar_w, 7.0, 3.5, Color::from_rgba8(255, 255, 255, 20));
                fill_rrect(
                    pixmap,
                    ox + 48.0,
                    body_y + 76.0,
                    (bar_w * state.pomodoro.progress()).max(4.0),
                    7.0,
                    3.5,
                    pal.accent_alt,
                );

                let btn_y = body_y + 98.0;
                let start_lbl = if state.pomodoro.running { "PAUSE" } else { "START FOCUS" };
                self.draw_button(pixmap, ox + 64.0, btn_y, 128.0, 30.0, start_lbl, true, pal, state, UiAction::PomodoroToggle, hits);
                self.draw_button(pixmap, ox + 204.0, btn_y, 92.0, 30.0, "+5 MIN", false, pal, state, UiAction::PomodoroPlus5, hits);
                self.draw_button(pixmap, ox + 308.0, btn_y, 92.0, 30.0, "RESET", false, pal, state, UiAction::PomodoroReset, hits);
            }
            ExpandedTab::System => {
                let row1 = body_y + 4.0;
                let bw = (w - 46.0) * 0.5;
                let fs_lbl = if state.config.fullscreen_auto_hide {
                    "FULLSCREEN AUTO-HIDE: ON"
                } else {
                    "FULLSCREEN AUTO-HIDE: OFF"
                };
                self.draw_button(pixmap, ox + 18.0, row1, bw, 32.0, fs_lbl, state.config.fullscreen_auto_hide, pal, state, UiAction::ToggleFullscreenHide, hits);

                let st_lbl = if state.config.run_at_startup {
                    "WINDOWS STARTUP: ON"
                } else {
                    "WINDOWS STARTUP: OFF"
                };
                self.draw_button(pixmap, ox + 28.0 + bw, row1, bw, 32.0, st_lbl, state.config.run_at_startup, pal, state, UiAction::ToggleStartup, hits);

                let row2 = row1 + 42.0;
                let mon_lbl = format!("MONITOR: {}/{}", state.config.monitor_index + 1, state.monitor_count.max(1));
                self.draw_button(pixmap, ox + 18.0, row2, bw, 32.0, &mon_lbl, false, pal, state, UiAction::CycleMonitor, hits);

                let sec_lbl = if state.config.show_seconds {
                    "CLOCK SECONDS: ON"
                } else {
                    "CLOCK SECONDS: OFF"
                };
                self.draw_button(pixmap, ox + 28.0 + bw, row2, bw, 32.0, sec_lbl, state.config.show_seconds, pal, state, UiAction::ToggleSeconds, hits);

                let row3 = row2 + 42.0;
                self.draw_button(pixmap, ox + 18.0, row3, bw, 32.0, "SNAP TO CENTER", false, pal, state, UiAction::SnapCenter, hits);
                self.draw_button(pixmap, ox + 28.0 + bw, row3, bw, 32.0, "NEXT THEME", false, pal, state, UiAction::CycleTheme, hits);

                self.draw_text(
                    pixmap,
                    &self.font_mono,
                    9.5,
                    ox + 18.0,
                    oy + h - 18.0,
                    "HOTKEY: CTRL+ALT+SPACE · SCROLL: VOLUME · CYBERPSYCHOSIS BY CYBERPSYCHODEV",
                    pal.muted,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_button(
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
            scale_alpha(pal.accent, 0.24)
        } else if hovered {
            pal.card_hover
        } else {
            pal.card
        };
        fill_rrect(pixmap, x, y, w, h, 8.0, bg);
        if active || hovered {
            stroke_rrect(pixmap, x, y, w, h, 8.0, 1.0, scale_alpha(pal.accent, 0.65));
        }

        let tw = self.measure_text(&self.font_mono, 10.5, label);
        let tx = x + ((w - tw) * 0.5).max(6.0);
        let ty = y + (h - 10.5) * 0.5;
        self.draw_text(
            pixmap,
            &self.font_mono,
            10.5,
            tx,
            ty,
            label,
            if active { pal.accent } else { pal.text },
        );
        hits.push(hb);
    }

    fn draw_sparkline(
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
        let mut pb = PathBuilder::new();
        let step = w / (values.len() - 1) as f32;
        for (i, &val) in values.iter().enumerate() {
            let px = x + (i as f32) * step;
            let py = y + h - (val.clamp(0.0, 100.0) / 100.0) * h;
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.8,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    fn measure_text(&self, font: &Font, px: f32, text: &str) -> f32 {
        let mut width = 0.0f32;
        for ch in text.chars() {
            let (metrics, _) = font.rasterize(ch, px);
            width += metrics.advance_width;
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
            let (metrics, bitmap) = font.rasterize(ch, px);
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
                    // Premultiplied alpha src-over blend
                    data[idx] = (cr * cov + data[idx] as f32 * inv).min(255.0) as u8;
                    data[idx + 1] = (cg * cov + data[idx + 1] as f32 * inv).min(255.0) as u8;
                    data[idx + 2] = (cb * cov + data[idx + 2] as f32 * inv).min(255.0) as u8;
                    data[idx + 3] = (255.0 * cov + data[idx + 3] as f32 * inv).min(255.0) as u8;
                }
            }
            cursor_x += metrics.advance_width;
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
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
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
