// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`SystemAppearance`]: what the platform reports about the session's look
//! (palette, accent colour, contrast, motion, text size), and the contrast
//! guard that keeps a platform accent readable on a palette.

use super::{SystemPalette, Theme};
use crate::canvas::Color;

/// Contrast the user asked the system for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Contrast {
    /// The palette as designed.
    #[default]
    Normal,
    /// Stronger outlines and focus rings.
    High,
}

/// The session's appearance as the platform reports it with
/// [`set_system_appearance`](super::set_system_appearance).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SystemAppearance {
    /// Light, dark or paper.
    pub palette: SystemPalette,
    /// The user's accent colour; `None` keeps the palette's. A colour too
    /// close to the background is darkened or lightened until it reads.
    pub accent: Option<Color>,
    /// Normal or high contrast.
    pub contrast: Contrast,
    /// Animations jump to their end.
    pub reduced_motion: bool,
    /// Factor on every text size, 0.75 to 2 (1: as designed).
    pub text_scale: f32,
}

impl SystemAppearance {
    /// Light palette, its own accent, normal contrast, motion, text size.
    pub const DEFAULT: Self = Self {
        palette: SystemPalette::Light,
        accent: None,
        contrast: Contrast::Normal,
        reduced_motion: false,
        text_scale: 1.0,
    };

    /// Smallest and largest [`text_scale`](Self::text_scale).
    pub const TEXT_SCALE_RANGE: (f32, f32) = (0.75, 2.0);

    /// With another palette.
    pub const fn with_palette(mut self, palette: SystemPalette) -> Self {
        self.palette = palette;
        self
    }

    /// With the user's accent colour (`None`: the palette's).
    pub const fn with_accent(mut self, accent: Option<Color>) -> Self {
        self.accent = accent;
        self
    }

    /// With another contrast.
    pub const fn with_contrast(mut self, contrast: Contrast) -> Self {
        self.contrast = contrast;
        self
    }

    /// With animations reduced (`true`) or not.
    pub const fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = reduced;
        self
    }

    /// With another text scale, clamped to
    /// [`TEXT_SCALE_RANGE`](Self::TEXT_SCALE_RANGE); a non-finite one is 1.
    pub fn with_text_scale(mut self, scale: f32) -> Self {
        let (lo, hi) = Self::TEXT_SCALE_RANGE;
        self.text_scale = if scale.is_finite() {
            scale.clamp(lo, hi)
        } else {
            1.0
        };
        self
    }
}

impl Default for SystemAppearance {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// WCAG 2.1 relative luminance of an sRGB colour.
pub(crate) fn luminance(c: Color) -> f32 {
    let channel = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            libm::powf((s + 0.055) / 1.055, 2.4)
        }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG 2.1 contrast ratio of two colours (1 to 21).
pub(crate) fn contrast_ratio(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Contrast an accent needs on the background as a fill or outline.
pub(crate) const ACCENT_MIN: f32 = 3.0;
/// Contrast link text needs on the background.
pub(crate) const LINK_MIN: f32 = 5.0;

/// `accent`, moved towards black on a light `bg` (white on a dark one) in 5 %
/// steps until it has `min` contrast with `bg`; `None` if 20 steps do not
/// get there.
pub(crate) fn guard_accent(accent: Color, bg: Color, min: f32) -> Option<Color> {
    let toward = if luminance(bg) > 0.5 {
        Color::BLACK
    } else {
        Color::WHITE
    };
    (0..=20)
        .map(|step| Color::blend_over(toward.with_alpha((step * 255 / 20) as u8), accent))
        .find(|c| contrast_ratio(*c, bg) >= min)
        .map(|c| c.with_alpha(255))
}

/// The accent and link colours a palette shows for `appearance`: the user's
/// accent made readable on the palette's background, or `None` to keep the
/// palette's own.
pub(crate) fn accent_pair(
    palette: &dyn Theme,
    appearance: &SystemAppearance,
) -> Option<(Color, Color)> {
    let accent = appearance.accent?;
    let bg = palette.bg();
    Some((
        guard_accent(accent, bg, ACCENT_MIN)?,
        guard_accent(accent, bg, LINK_MIN)?,
    ))
}
