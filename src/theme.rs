//! 5 built-in frosted-glass & Cyberpsychosis themes for cyber-island.

use serde::{Deserialize, Serialize};
use tiny_skia::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    Cyberpsychosis,
    ObsidianGlass,
    EmeraldMatrix,
    SolarAmber,
    GlacialViolet,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 5] = [
        ThemeKind::Cyberpsychosis,
        ThemeKind::ObsidianGlass,
        ThemeKind::EmeraldMatrix,
        ThemeKind::SolarAmber,
        ThemeKind::GlacialViolet,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::Cyberpsychosis => "CYBERPSYCHOSIS",
            ThemeKind::ObsidianGlass => "OBSIDIAN",
            ThemeKind::EmeraldMatrix => "EMERALD",
            ThemeKind::SolarAmber => "SOLAR AMBER",
            ThemeKind::GlacialViolet => "GLACIAL VIOLET",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            ThemeKind::Cyberpsychosis => ThemePalette {
                bg_top: Color::from_rgba8(9, 13, 24, 236),
                bg_bottom: Color::from_rgba8(4, 6, 13, 244),
                border_hi: Color::from_rgba8(0, 240, 255, 110),
                border_lo: Color::from_rgba8(255, 42, 109, 95),
                accent: Color::from_rgba8(0, 240, 255, 255),
                accent_alt: Color::from_rgba8(255, 42, 109, 255),
                ok: Color::from_rgba8(5, 255, 161, 255),
                warn: Color::from_rgba8(250, 204, 21, 255),
                card: Color::from_rgba8(255, 255, 255, 16),
                card_hover: Color::from_rgba8(0, 240, 255, 36),
                text: Color::from_rgba8(240, 246, 252, 255),
                muted: Color::from_rgba8(142, 158, 180, 255),
            },
            ThemeKind::ObsidianGlass => ThemePalette {
                bg_top: Color::from_rgba8(14, 14, 18, 240),
                bg_bottom: Color::from_rgba8(6, 6, 9, 248),
                border_hi: Color::from_rgba8(255, 255, 255, 68),
                border_lo: Color::from_rgba8(255, 255, 255, 22),
                accent: Color::from_rgba8(255, 255, 255, 255),
                accent_alt: Color::from_rgba8(160, 174, 192, 255),
                ok: Color::from_rgba8(52, 211, 153, 255),
                warn: Color::from_rgba8(251, 191, 36, 255),
                card: Color::from_rgba8(255, 255, 255, 15),
                card_hover: Color::from_rgba8(255, 255, 255, 34),
                text: Color::from_rgba8(248, 250, 252, 255),
                muted: Color::from_rgba8(148, 163, 184, 255),
            },
            ThemeKind::EmeraldMatrix => ThemePalette {
                bg_top: Color::from_rgba8(6, 18, 14, 238),
                bg_bottom: Color::from_rgba8(3, 9, 7, 246),
                border_hi: Color::from_rgba8(5, 255, 161, 110),
                border_lo: Color::from_rgba8(16, 185, 129, 55),
                accent: Color::from_rgba8(5, 255, 161, 255),
                accent_alt: Color::from_rgba8(56, 189, 248, 255),
                ok: Color::from_rgba8(5, 255, 161, 255),
                warn: Color::from_rgba8(250, 204, 21, 255),
                card: Color::from_rgba8(5, 255, 161, 16),
                card_hover: Color::from_rgba8(5, 255, 161, 36),
                text: Color::from_rgba8(236, 253, 245, 255),
                muted: Color::from_rgba8(120, 170, 150, 255),
            },
            ThemeKind::SolarAmber => ThemePalette {
                bg_top: Color::from_rgba8(20, 14, 8, 238),
                bg_bottom: Color::from_rgba8(10, 7, 4, 246),
                border_hi: Color::from_rgba8(251, 191, 36, 115),
                border_lo: Color::from_rgba8(249, 115, 22, 70),
                accent: Color::from_rgba8(251, 191, 36, 255),
                accent_alt: Color::from_rgba8(251, 113, 133, 255),
                ok: Color::from_rgba8(52, 211, 153, 255),
                warn: Color::from_rgba8(251, 191, 36, 255),
                card: Color::from_rgba8(251, 191, 36, 16),
                card_hover: Color::from_rgba8(251, 191, 36, 36),
                text: Color::from_rgba8(255, 251, 235, 255),
                muted: Color::from_rgba8(184, 156, 120, 255),
            },
            ThemeKind::GlacialViolet => ThemePalette {
                bg_top: Color::from_rgba8(14, 11, 28, 238),
                bg_bottom: Color::from_rgba8(7, 5, 16, 246),
                border_hi: Color::from_rgba8(167, 139, 250, 120),
                border_lo: Color::from_rgba8(56, 189, 248, 70),
                accent: Color::from_rgba8(167, 139, 250, 255),
                accent_alt: Color::from_rgba8(56, 189, 248, 255),
                ok: Color::from_rgba8(52, 211, 153, 255),
                warn: Color::from_rgba8(250, 204, 21, 255),
                card: Color::from_rgba8(167, 139, 250, 18),
                card_hover: Color::from_rgba8(167, 139, 250, 40),
                text: Color::from_rgba8(245, 243, 255, 255),
                muted: Color::from_rgba8(154, 146, 186, 255),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_top: Color,
    pub bg_bottom: Color,
    pub border_hi: Color,
    pub border_lo: Color,
    pub accent: Color,
    pub accent_alt: Color,
    pub ok: Color,
    pub warn: Color,
    pub card: Color,
    pub card_hover: Color,
    pub text: Color,
    pub muted: Color,
}
