//! 8 high-contrast OLED-matte editorial themes inspired by Riftroam V3 / Linear / Raycast.
//! Deeper obsidian base, crisp surface separation, and refined single-accent hierarchy.

use serde::{Deserialize, Serialize};
use tiny_skia::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    /// Deep OLED charcoal + luminous soft rose blush
    RiftRose,
    /// Deep onyx + warm champagne gold
    ObsidianGold,
    /// Midnight slate + crisp arctic glacier cyan
    ArcticIce,
    /// Deep forest black + vivid calm emerald
    EmeraldMist,
    /// True OLED black + crisp pure white
    MonochromePro,
    /// Deep velvet obsidian + crisp periwinkle iris
    IrisDusk,
    /// Deep charcoal + refined coral crimson
    CrimsonAsh,
    /// Deep navy charcoal + electric cobalt blue
    CobaltSand,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 8] = [
        ThemeKind::RiftRose,
        ThemeKind::ObsidianGold,
        ThemeKind::ArcticIce,
        ThemeKind::EmeraldMist,
        ThemeKind::MonochromePro,
        ThemeKind::IrisDusk,
        ThemeKind::CrimsonAsh,
        ThemeKind::CobaltSand,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::RiftRose => "Rift Rose",
            ThemeKind::ObsidianGold => "Obsidian Gold",
            ThemeKind::ArcticIce => "Arctic Ice",
            ThemeKind::EmeraldMist => "Emerald Mist",
            ThemeKind::MonochromePro => "Monochrome",
            ThemeKind::IrisDusk => "Iris Dusk",
            ThemeKind::CrimsonAsh => "Crimson Ash",
            ThemeKind::CobaltSand => "Cobalt Sand",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            ThemeKind::RiftRose => ThemePalette {
                surface_0: Color::from_rgba8(8, 8, 11, 248),
                surface_1: Color::from_rgba8(17, 17, 22, 252),
                surface_2: Color::from_rgba8(26, 26, 33, 255),
                surface_hover: Color::from_rgba8(38, 38, 48, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(255, 255, 255, 52),
                accent: Color::from_rgba8(244, 168, 188, 255),
                accent_soft: Color::from_rgba8(244, 168, 188, 38),
                accent_text: Color::from_rgba8(14, 10, 12, 255),
                positive: Color::from_rgba8(94, 234, 212, 255),
                warning: Color::from_rgba8(251, 207, 118, 255),
                danger: Color::from_rgba8(251, 113, 133, 255),
                text: Color::from_rgba8(248, 249, 251, 255),
                text_sub: Color::from_rgba8(170, 174, 186, 255),
                text_dim: Color::from_rgba8(114, 118, 132, 255),
            },
            ThemeKind::ObsidianGold => ThemePalette {
                surface_0: Color::from_rgba8(8, 9, 11, 248),
                surface_1: Color::from_rgba8(17, 18, 22, 252),
                surface_2: Color::from_rgba8(26, 28, 34, 255),
                surface_hover: Color::from_rgba8(39, 41, 49, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(255, 255, 255, 52),
                accent: Color::from_rgba8(240, 198, 116, 255),
                accent_soft: Color::from_rgba8(240, 198, 116, 38),
                accent_text: Color::from_rgba8(16, 13, 8, 255),
                positive: Color::from_rgba8(74, 222, 128, 255),
                warning: Color::from_rgba8(251, 191, 36, 255),
                danger: Color::from_rgba8(248, 113, 113, 255),
                text: Color::from_rgba8(250, 249, 246, 255),
                text_sub: Color::from_rgba8(172, 174, 184, 255),
                text_dim: Color::from_rgba8(115, 118, 128, 255),
            },
            ThemeKind::ArcticIce => ThemePalette {
                surface_0: Color::from_rgba8(6, 9, 14, 248),
                surface_1: Color::from_rgba8(14, 19, 27, 252),
                surface_2: Color::from_rgba8(22, 30, 41, 255),
                surface_hover: Color::from_rgba8(33, 44, 59, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(103, 232, 249, 64),
                accent: Color::from_rgba8(103, 232, 249, 255),
                accent_soft: Color::from_rgba8(103, 232, 249, 36),
                accent_text: Color::from_rgba8(6, 14, 20, 255),
                positive: Color::from_rgba8(52, 211, 153, 255),
                warning: Color::from_rgba8(251, 191, 36, 255),
                danger: Color::from_rgba8(251, 113, 133, 255),
                text: Color::from_rgba8(244, 249, 255, 255),
                text_sub: Color::from_rgba8(160, 178, 196, 255),
                text_dim: Color::from_rgba8(104, 122, 140, 255),
            },
            ThemeKind::EmeraldMist => ThemePalette {
                surface_0: Color::from_rgba8(6, 11, 9, 248),
                surface_1: Color::from_rgba8(14, 22, 19, 252),
                surface_2: Color::from_rgba8(22, 33, 28, 255),
                surface_hover: Color::from_rgba8(32, 47, 41, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(74, 222, 128, 62),
                accent: Color::from_rgba8(74, 222, 128, 255),
                accent_soft: Color::from_rgba8(74, 222, 128, 36),
                accent_text: Color::from_rgba8(6, 18, 12, 255),
                positive: Color::from_rgba8(52, 211, 153, 255),
                warning: Color::from_rgba8(250, 204, 21, 255),
                danger: Color::from_rgba8(248, 113, 113, 255),
                text: Color::from_rgba8(242, 252, 247, 255),
                text_sub: Color::from_rgba8(156, 184, 172, 255),
                text_dim: Color::from_rgba8(102, 128, 118, 255),
            },
            ThemeKind::MonochromePro => ThemePalette {
                surface_0: Color::from_rgba8(6, 6, 8, 250),
                surface_1: Color::from_rgba8(16, 16, 19, 252),
                surface_2: Color::from_rgba8(26, 26, 30, 255),
                surface_hover: Color::from_rgba8(40, 40, 46, 255),
                border: Color::from_rgba8(255, 255, 255, 26),
                border_strong: Color::from_rgba8(255, 255, 255, 64),
                accent: Color::from_rgba8(250, 250, 250, 255),
                accent_soft: Color::from_rgba8(255, 255, 255, 32),
                accent_text: Color::from_rgba8(8, 8, 10, 255),
                positive: Color::from_rgba8(134, 239, 172, 255),
                warning: Color::from_rgba8(253, 224, 71, 255),
                danger: Color::from_rgba8(252, 165, 165, 255),
                text: Color::from_rgba8(252, 252, 254, 255),
                text_sub: Color::from_rgba8(170, 170, 180, 255),
                text_dim: Color::from_rgba8(116, 116, 126, 255),
            },
            ThemeKind::IrisDusk => ThemePalette {
                surface_0: Color::from_rgba8(9, 8, 16, 248),
                surface_1: Color::from_rgba8(18, 17, 28, 252),
                surface_2: Color::from_rgba8(27, 26, 41, 255),
                surface_hover: Color::from_rgba8(40, 38, 59, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(183, 148, 244, 68),
                accent: Color::from_rgba8(196, 168, 255, 255),
                accent_soft: Color::from_rgba8(196, 168, 255, 38),
                accent_text: Color::from_rgba8(14, 11, 24, 255),
                positive: Color::from_rgba8(94, 234, 212, 255),
                warning: Color::from_rgba8(251, 191, 36, 255),
                danger: Color::from_rgba8(251, 113, 133, 255),
                text: Color::from_rgba8(246, 245, 252, 255),
                text_sub: Color::from_rgba8(168, 164, 192, 255),
                text_dim: Color::from_rgba8(112, 108, 136, 255),
            },
            ThemeKind::CrimsonAsh => ThemePalette {
                surface_0: Color::from_rgba8(11, 7, 9, 248),
                surface_1: Color::from_rgba8(21, 15, 18, 252),
                surface_2: Color::from_rgba8(32, 23, 27, 255),
                surface_hover: Color::from_rgba8(46, 33, 39, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(251, 113, 133, 66),
                accent: Color::from_rgba8(251, 113, 133, 255),
                accent_soft: Color::from_rgba8(251, 113, 133, 38),
                accent_text: Color::from_rgba8(18, 8, 10, 255),
                positive: Color::from_rgba8(110, 231, 183, 255),
                warning: Color::from_rgba8(251, 191, 36, 255),
                danger: Color::from_rgba8(251, 113, 133, 255),
                text: Color::from_rgba8(252, 245, 246, 255),
                text_sub: Color::from_rgba8(184, 162, 168, 255),
                text_dim: Color::from_rgba8(126, 106, 112, 255),
            },
            ThemeKind::CobaltSand => ThemePalette {
                surface_0: Color::from_rgba8(7, 10, 17, 248),
                surface_1: Color::from_rgba8(15, 20, 31, 252),
                surface_2: Color::from_rgba8(24, 31, 46, 255),
                surface_hover: Color::from_rgba8(35, 45, 66, 255),
                border: Color::from_rgba8(255, 255, 255, 24),
                border_strong: Color::from_rgba8(96, 165, 250, 68),
                accent: Color::from_rgba8(96, 165, 250, 255),
                accent_soft: Color::from_rgba8(96, 165, 250, 38),
                accent_text: Color::from_rgba8(8, 14, 24, 255),
                positive: Color::from_rgba8(74, 222, 128, 255),
                warning: Color::from_rgba8(245, 208, 132, 255),
                danger: Color::from_rgba8(248, 113, 113, 255),
                text: Color::from_rgba8(245, 248, 255, 255),
                text_sub: Color::from_rgba8(162, 176, 200, 255),
                text_dim: Color::from_rgba8(106, 120, 144, 255),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub surface_0: Color,
    pub surface_1: Color,
    pub surface_2: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub border_strong: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub positive: Color,
    pub warning: Color,
    pub danger: Color,
    pub text: Color,
    pub text_sub: Color,
    pub text_dim: Color,
}
