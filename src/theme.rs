//! 5 refined minimal matte-obsidian themes inspired by Riftroam V3 / Linear / Raycast.
//! Calm surface elevation, 1px neutral hairlines, and a single restrained accent per theme.

use serde::{Deserialize, Serialize};
use tiny_skia::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    /// Matte charcoal with warm champagne gold accent
    Obsidian,
    /// Riftroam-inspired charcoal with soft rose-blush accent
    RiftRose,
    /// Deep neutral slate with calm mint accent
    MintSlate,
    /// Pure monochrome graphite & crisp off-white
    Monochrome,
    /// Muted dusk charcoal with soft lavender accent
    IrisDusk,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 5] = [
        ThemeKind::RiftRose,
        ThemeKind::Obsidian,
        ThemeKind::MintSlate,
        ThemeKind::Monochrome,
        ThemeKind::IrisDusk,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            ThemeKind::RiftRose => "Rift Rose",
            ThemeKind::Obsidian => "Obsidian Gold",
            ThemeKind::MintSlate => "Mint Slate",
            ThemeKind::Monochrome => "Monochrome",
            ThemeKind::IrisDusk => "Iris Dusk",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            ThemeKind::RiftRose => ThemePalette {
                surface_0: Color::from_rgba8(13, 13, 16, 244),
                surface_1: Color::from_rgba8(20, 20, 25, 250),
                surface_2: Color::from_rgba8(28, 28, 34, 255),
                surface_hover: Color::from_rgba8(38, 38, 46, 255),
                border: Color::from_rgba8(255, 255, 255, 20),
                border_strong: Color::from_rgba8(255, 255, 255, 42),
                accent: Color::from_rgba8(232, 160, 178, 255),     // Soft Rose Blush
                accent_soft: Color::from_rgba8(232, 160, 178, 34),
                accent_text: Color::from_rgba8(18, 14, 16, 255),
                positive: Color::from_rgba8(110, 231, 183, 255),   // Calm Mint
                warning: Color::from_rgba8(243, 198, 119, 255),    // Warm Amber
                danger: Color::from_rgba8(244, 114, 128, 255),
                text: Color::from_rgba8(242, 243, 245, 255),
                text_sub: Color::from_rgba8(152, 156, 168, 255),
                text_dim: Color::from_rgba8(102, 106, 118, 255),
            },
            ThemeKind::Obsidian => ThemePalette {
                surface_0: Color::from_rgba8(12, 13, 16, 244),
                surface_1: Color::from_rgba8(19, 20, 24, 250),
                surface_2: Color::from_rgba8(27, 29, 35, 255),
                surface_hover: Color::from_rgba8(37, 39, 47, 255),
                border: Color::from_rgba8(255, 255, 255, 20),
                border_strong: Color::from_rgba8(255, 255, 255, 42),
                accent: Color::from_rgba8(229, 192, 123, 255),     // Warm Champagne
                accent_soft: Color::from_rgba8(229, 192, 123, 34),
                accent_text: Color::from_rgba8(16, 14, 10, 255),
                positive: Color::from_rgba8(110, 231, 183, 255),
                warning: Color::from_rgba8(245, 194, 107, 255),
                danger: Color::from_rgba8(244, 114, 128, 255),
                text: Color::from_rgba8(244, 244, 246, 255),
                text_sub: Color::from_rgba8(154, 158, 170, 255),
                text_dim: Color::from_rgba8(104, 108, 120, 255),
            },
            ThemeKind::MintSlate => ThemePalette {
                surface_0: Color::from_rgba8(11, 14, 15, 244),
                surface_1: Color::from_rgba8(18, 22, 24, 250),
                surface_2: Color::from_rgba8(25, 31, 34, 255),
                surface_hover: Color::from_rgba8(34, 42, 46, 255),
                border: Color::from_rgba8(255, 255, 255, 20),
                border_strong: Color::from_rgba8(255, 255, 255, 42),
                accent: Color::from_rgba8(110, 231, 183, 255),     // Calm Mint
                accent_soft: Color::from_rgba8(110, 231, 183, 32),
                accent_text: Color::from_rgba8(10, 18, 15, 255),
                positive: Color::from_rgba8(110, 231, 183, 255),
                warning: Color::from_rgba8(245, 194, 107, 255),
                danger: Color::from_rgba8(244, 114, 128, 255),
                text: Color::from_rgba8(240, 245, 244, 255),
                text_sub: Color::from_rgba8(146, 162, 160, 255),
                text_dim: Color::from_rgba8(98, 112, 110, 255),
            },
            ThemeKind::Monochrome => ThemePalette {
                surface_0: Color::from_rgba8(11, 11, 13, 246),
                surface_1: Color::from_rgba8(18, 18, 21, 250),
                surface_2: Color::from_rgba8(26, 26, 30, 255),
                surface_hover: Color::from_rgba8(38, 38, 44, 255),
                border: Color::from_rgba8(255, 255, 255, 22),
                border_strong: Color::from_rgba8(255, 255, 255, 48),
                accent: Color::from_rgba8(244, 244, 245, 255),     // Crisp Off-White
                accent_soft: Color::from_rgba8(255, 255, 255, 26),
                accent_text: Color::from_rgba8(12, 12, 14, 255),
                positive: Color::from_rgba8(134, 239, 172, 255),
                warning: Color::from_rgba8(253, 224, 71, 255),
                danger: Color::from_rgba8(252, 165, 165, 255),
                text: Color::from_rgba8(248, 248, 250, 255),
                text_sub: Color::from_rgba8(156, 156, 166, 255),
                text_dim: Color::from_rgba8(106, 106, 116, 255),
            },
            ThemeKind::IrisDusk => ThemePalette {
                surface_0: Color::from_rgba8(13, 13, 18, 244),
                surface_1: Color::from_rgba8(20, 20, 28, 250),
                surface_2: Color::from_rgba8(28, 28, 39, 255),
                surface_hover: Color::from_rgba8(39, 39, 54, 255),
                border: Color::from_rgba8(255, 255, 255, 20),
                border_strong: Color::from_rgba8(255, 255, 255, 42),
                accent: Color::from_rgba8(196, 181, 253, 255),     // Soft Lavender
                accent_soft: Color::from_rgba8(196, 181, 253, 34),
                accent_text: Color::from_rgba8(16, 14, 24, 255),
                positive: Color::from_rgba8(110, 231, 183, 255),
                warning: Color::from_rgba8(245, 194, 107, 255),
                danger: Color::from_rgba8(244, 114, 128, 255),
                text: Color::from_rgba8(243, 242, 248, 255),
                text_sub: Color::from_rgba8(154, 152, 174, 255),
                text_dim: Color::from_rgba8(104, 102, 124, 255),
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
