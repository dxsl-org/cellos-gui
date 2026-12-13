// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Theme` trait and built-in theme implementations.
//!
//! Widgets read colors/spacing from `cx.theme` instead of hardcoding values.

use crate::canvas::{BoxShadow, Color};

mod appearance;
mod backdrop;
mod design;
#[cfg(test)]
mod design_tests;
#[cfg(test)]
mod field_tests;
pub(crate) mod look;
mod system;
mod tokens;
#[cfg(test)]
mod tokens_tests;
pub use appearance::{Contrast, SystemAppearance};
pub(crate) use backdrop::window_fill;
pub use backdrop::Backdrop;
pub use design::Design;
pub use look::{basic, BasicLook, ControlKind, Look, FOCUS_RING_REACH};
pub(crate) use system::reduced_motion;
pub use system::{
    serial as system_serial, set_system_appearance, system, system_appearance, system_palette,
    SystemTheme,
};
pub(crate) use tokens::draw_elevation;
pub use tokens::{Elevation, FocusRing, Metrics, Shape, StateLayer};

// ─── Theme trait ───────────────────────────────────────────────────────────

/// Design tokens (colours, spacing, font sizes) that widgets read through `cx.theme`.
pub trait Theme: 'static {
    // Surface colours
    /// Window background.
    fn bg(&self) -> Color;
    /// Card and panel background.
    fn surface(&self) -> Color; // card / panel background
    /// Borders and dividers.
    fn border(&self) -> Color;

    // Text colours
    /// Main text.
    fn text_primary(&self) -> Color;
    /// Secondary, de-emphasised text.
    fn text_secondary(&self) -> Color;

    // Interactive colours
    /// Accent for highlights and selection.
    fn accent(&self) -> Color;
    /// Button fill at rest.
    fn button_normal(&self) -> Color;
    /// Button fill under the pointer.
    fn button_hovered(&self) -> Color;
    /// Button fill while pressed.
    fn button_pressed(&self) -> Color;
    /// Text input background.
    fn input_bg(&self) -> Color;
    /// Text input background while focused.
    fn input_focused_bg(&self) -> Color;
    /// Text input border while focused.
    fn input_focused_border(&self) -> Color;

    // Spacing
    /// Small padding in pixels.
    fn padding_sm(&self) -> f32 {
        4.0
    }
    /// Medium padding in pixels.
    fn padding_md(&self) -> f32 {
        8.0
    }
    /// Large padding in pixels.
    fn padding_lg(&self) -> f32 {
        16.0
    }

    // Font sizes (px). 0 inherits the GUI FontContext size (Inter 16px by default).
    /// Body font size in pixels; 0 inherits the font context size.
    fn font_size_body(&self) -> u16 {
        0
    }
    /// Heading font size in pixels; 0 inherits the font context size.
    fn font_size_heading(&self) -> u16 {
        0
    }

    // ─── Widget-specific tokens (default impls derive from base tokens) ────

    /// Fill color for the ProgressBar filled region.
    fn progress_fill(&self) -> Color {
        self.accent()
    }

    /// Track (rail) background color for Slider.
    fn slider_track(&self) -> Color {
        self.border()
    }

    /// Background highlight for a selected ListView row.
    ///
    /// Uses a semi-transparent version of `accent()` so the row text remains
    /// readable regardless of background color.
    fn list_selected_bg(&self) -> Color {
        self.accent().with_alpha(60)
    }

    /// Foreground (text) color for a selected ListView row.
    fn list_selected_fg(&self) -> Color {
        self.text_primary()
    }

    /// Check-mark color inside a Checkbox.
    fn check_color(&self) -> Color {
        self.accent()
    }

    /// Horizontal/vertical divider line color.
    fn divider(&self) -> Color {
        self.border()
    }

    // ─── Shape, state, focus and elevation ──────────────────────────────────

    /// Corner radii and outline width of controls and panels.
    fn shape(&self) -> Shape {
        Shape::DEFAULT
    }

    /// Sizes of controls (padding, rows, indicators, scroll bars).
    fn metrics(&self) -> Metrics {
        Metrics::DEFAULT
    }

    /// Tint strength of hovered and pressed filled controls.
    fn state_layer(&self) -> StateLayer {
        StateLayer::DEFAULT
    }

    /// How long the pointer rests on a widget before its
    /// [`Tooltip`](crate::widgets::Tooltip) shows, in milliseconds (default
    /// 500).
    fn tooltip_delay_ms(&self) -> u32 {
        500
    }

    /// How long an overlay (menu, popup, dialog) takes to fade and grow in,
    /// and to fade out when it closes, in milliseconds (default 0: no
    /// transition).
    fn overlay_transition_ms(&self) -> u32 {
        0
    }

    /// The ring around the widget with the keyboard focus (default: a square
    /// 2 px ring in the accent colour).
    fn focus_ring(&self) -> FocusRing {
        FocusRing::new(self.accent())
    }

    /// The shadow under a surface floating at `level`; `None` draws it flat
    /// (the default).
    fn elevation(&self, _level: Elevation) -> Option<BoxShadow> {
        None
    }

    /// The window material behind every widget (default: none, `bg()`).
    /// Shown as that material's solid fallback colour.
    fn window_backdrop(&self) -> Backdrop {
        Backdrop::None
    }

    /// How the theme paints the standard controls (default: the basic look).
    /// A design's themes return their own [`Look`].
    fn look(&self) -> &dyn Look {
        &BasicLook
    }

    // ─── Status tokens ──────────────────────────────────────────────────────

    /// Unsaved/dirty document badge color.
    fn badge_dirty(&self) -> Color {
        Color::rgb(217, 119, 6)
    }

    /// Attention/notification badge color.
    fn badge_attention(&self) -> Color {
        Color::rgb(37, 99, 235)
    }

    /// Error badge or refusal highlight color.
    fn badge_error(&self) -> Color {
        Color::rgb(220, 38, 38)
    }

    /// Success/completed status color.
    fn badge_success(&self) -> Color {
        Color::rgb(22, 128, 61)
    }

    /// Colour of links in text.
    fn link(&self) -> Color {
        self.accent()
    }
}

// ─── DarkTheme ───────────────────────────────────────────────────────────────

/// Dark theme with a blue accent.
pub struct DarkTheme;

impl Theme for DarkTheme {
    fn bg(&self) -> Color {
        Color::rgb(18, 18, 24)
    }
    fn surface(&self) -> Color {
        Color::rgb(28, 28, 38)
    }
    fn border(&self) -> Color {
        Color::rgb(55, 55, 75)
    }

    fn text_primary(&self) -> Color {
        Color::rgb(245, 245, 250)
    }
    fn text_secondary(&self) -> Color {
        Color::rgb(155, 160, 175)
    }

    fn accent(&self) -> Color {
        Color::rgb(80, 130, 240)
    }
    fn button_normal(&self) -> Color {
        Color::rgb(42, 42, 56)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(58, 58, 76)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(72, 72, 95)
    }
    fn input_bg(&self) -> Color {
        Color::rgb(22, 22, 30)
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(18, 22, 45)
    }
    fn input_focused_border(&self) -> Color {
        Color::rgb(80, 130, 240)
    }
    fn link(&self) -> Color {
        Color::rgb(90, 145, 255)
    }
}

// ─── LightTheme ──────────────────────────────────────────────────────────────

/// Light theme on a near-white background.
pub struct LightTheme;

impl Theme for LightTheme {
    fn bg(&self) -> Color {
        Color::rgb(245, 245, 248)
    }
    fn surface(&self) -> Color {
        Color::WHITE
    }
    fn border(&self) -> Color {
        Color::rgb(215, 218, 224)
    }

    fn text_primary(&self) -> Color {
        Color::rgb(20, 20, 28)
    }
    fn text_secondary(&self) -> Color {
        Color::rgb(95, 100, 115)
    }

    fn accent(&self) -> Color {
        Color::rgb(35, 90, 215)
    }
    fn button_normal(&self) -> Color {
        Color::rgb(230, 232, 238)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(218, 222, 230)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(200, 205, 218)
    }
    fn input_bg(&self) -> Color {
        Color::WHITE
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(242, 246, 255)
    }
    fn input_focused_border(&self) -> Color {
        Color::rgb(35, 90, 215)
    }
    fn link(&self) -> Color {
        Color::rgb(30, 80, 200)
    }
}

// ─── KioskTheme ──────────────────────────────────────────────────────────────
//
// High contrast, large touch targets (≥44×44px), minimum font size 16px.

/// High-contrast kiosk theme with large touch targets.
pub struct KioskTheme;

impl Theme for KioskTheme {
    fn bg(&self) -> Color {
        Color::BLACK
    }
    fn surface(&self) -> Color {
        Color::rgb(20, 20, 20)
    }
    fn border(&self) -> Color {
        Color::WHITE
    }

    fn text_primary(&self) -> Color {
        Color::WHITE
    }
    fn text_secondary(&self) -> Color {
        Color::GRAY
    }

    fn accent(&self) -> Color {
        Color::YELLOW
    }
    fn button_normal(&self) -> Color {
        Color::rgb(40, 40, 40)
    }
    fn button_hovered(&self) -> Color {
        Color::GRAY
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(180, 160, 0)
    }
    fn input_bg(&self) -> Color {
        Color::rgb(10, 10, 10)
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(0, 0, 30)
    }
    fn input_focused_border(&self) -> Color {
        Color::YELLOW
    }

    fn padding_sm(&self) -> f32 {
        8.0
    }
    fn padding_md(&self) -> f32 {
        16.0
    }
    fn padding_lg(&self) -> f32 {
        24.0
    }

    // Kiosk mode requires minimum 16 px body text for readability at distance.
    fn font_size_body(&self) -> u16 {
        18
    }
    fn font_size_heading(&self) -> u16 {
        22
    }

    // High-contrast green fill for progress (more visible than accent yellow).
    fn progress_fill(&self) -> Color {
        Color::rgb(0, 200, 100)
    }

    // Solid blue selection highlight (opaque for maximum contrast on kiosk displays).
    fn list_selected_bg(&self) -> Color {
        Color::rgb(0, 100, 200)
    }

    // Touch targets of at least 48 px (above the 44 px guideline).
    fn metrics(&self) -> Metrics {
        Metrics::DEFAULT
            .with_control_pad(16.0, 12.0)
            .with_control_min_height(48.0)
            .with_row_height(48.0)
            .with_indicator(28.0, 3.0)
            .with_label_gap(12.0)
            .with_slider(8.0, 14.0)
            .with_scrollbar(12.0, 48.0)
            .with_rows(56.0, 48.0, 8.0)
            .with_field(48.0, 8.0)
    }
}

// ─── RobotTheme ──────────────────────────────────────────────────────────────
//
// Industrial dark theme for embedded robot dashboards.
// Designed for low-ambient-light environments with blue accent.

/// Industrial dark theme for low-light robot dashboards.
pub struct RobotTheme;

impl Theme for RobotTheme {
    fn bg(&self) -> Color {
        Color::rgb(10, 12, 15)
    }
    fn surface(&self) -> Color {
        Color::rgb(22, 26, 30)
    }
    fn border(&self) -> Color {
        Color::rgb(80, 90, 100)
    }

    fn text_primary(&self) -> Color {
        Color::rgb(220, 225, 230)
    }
    fn text_secondary(&self) -> Color {
        Color::rgb(140, 150, 160)
    }

    fn accent(&self) -> Color {
        Color::rgb(0, 160, 255)
    }
    fn button_normal(&self) -> Color {
        Color::rgb(35, 40, 48)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(50, 60, 72)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(0, 120, 200)
    }
    fn input_bg(&self) -> Color {
        Color::rgb(15, 18, 22)
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(10, 15, 40)
    }
    fn input_focused_border(&self) -> Color {
        Color::rgb(0, 160, 255)
    }

    fn padding_sm(&self) -> f32 {
        6.0
    }
    fn padding_md(&self) -> f32 {
        12.0
    }
    fn padding_lg(&self) -> f32 {
        20.0
    }

    fn font_size_body(&self) -> u16 {
        16
    }
    fn font_size_heading(&self) -> u16 {
        20
    }
}

// ─── Default theme instance ──────────────────────────────────────────────────

/// Default dark theme instance.
pub static DARK_THEME: DarkTheme = DarkTheme;

/// Default light theme instance.
pub static LIGHT_THEME: LightTheme = LightTheme;

// ─── PaperTheme ─────────────────────────────────────────────────────────────

/// Warm sepia palette inspired by book-print ink and cream paper (#F6F3EB).
/// Reduces eye strain for long reading and writing sessions.
#[derive(Debug, Clone, Copy, Default)]
pub struct PaperTheme;

impl Theme for PaperTheme {
    fn bg(&self) -> Color {
        Color::rgb(246, 243, 235) // #F6F3EB
    }
    fn surface(&self) -> Color {
        Color::rgb(239, 236, 227) // #EFECE3
    }
    fn border(&self) -> Color {
        Color::rgb(218, 213, 200) // #DAD5C8
    }

    fn text_primary(&self) -> Color {
        Color::rgb(43, 43, 42) // #2B2B2A - high contrast
    }
    fn text_secondary(&self) -> Color {
        Color::rgb(96, 94, 90) // #605E5A
    }

    fn accent(&self) -> Color {
        Color::rgb(156, 91, 40) // #9C5B28 (warm terracotta)
    }
    fn button_normal(&self) -> Color {
        Color::rgb(232, 228, 218)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(223, 218, 207)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(212, 206, 193)
    }
    fn input_bg(&self) -> Color {
        Color::rgb(250, 248, 243)
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(255, 254, 250)
    }
    fn input_focused_border(&self) -> Color {
        Color::rgb(156, 91, 40)
    }

    fn badge_dirty(&self) -> Color {
        Color::rgb(180, 83, 9)
    }
    fn badge_attention(&self) -> Color {
        Color::rgb(29, 78, 216)
    }
    fn badge_error(&self) -> Color {
        Color::rgb(185, 28, 28)
    }

    fn link(&self) -> Color {
        Color::rgb(140, 75, 25)
    }
}

/// Default paper theme instance.
pub static PAPER_THEME: PaperTheme = PaperTheme;

// ─── SystemPalette ──────────────────────────────────────────────────────────

/// Standard system appearance palettes.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SystemPalette {
    #[default]
    /// Light background, dark text.
    Light = 0,
    /// Dark background, light text.
    Dark = 1,
    /// Paper-like theme.
    Paper = 2,
}

impl SystemPalette {
    /// Palette for a stored byte; unknown values map to `Light`.
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Dark,
            2 => Self::Paper,
            _ => Self::Light,
        }
    }

    /// Stable byte encoding, inverse of `from_u8`.
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// The next palette in the Light -> Dark -> Paper cycle.
    pub const fn next(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Paper,
            Self::Paper => Self::Light,
        }
    }

    /// Human-readable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Paper => "Paper",
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// Calculate WCAG 2.1 relative luminance for an sRGB Color.
    fn luminance(c: Color) -> f64 {
        let channel = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    /// Calculate WCAG 2.1 contrast ratio between two colors.
    fn contrast_ratio(c1: Color, c2: Color) -> f64 {
        let l1 = luminance(c1);
        let l2 = luminance(c2);
        let lighter = l1.max(l2);
        let darker = l1.min(l2);
        (lighter + 0.05) / (darker + 0.05)
    }

    #[test]
    fn test_wcag_contrast_ratios_across_all_palettes() {
        let themes = [
            ("Light", SystemPalette::Light.theme()),
            ("Dark", SystemPalette::Dark.theme()),
            ("Paper", SystemPalette::Paper.theme()),
        ];

        for (name, theme) in &themes {
            // Text on Background
            let bg_contrast = contrast_ratio(theme.text_primary(), theme.bg());
            assert!(
                bg_contrast >= 4.5,
                "{name} theme text_primary on bg contrast {bg_contrast:.2} < 4.5"
            );

            // Text on Surface
            let surface_contrast = contrast_ratio(theme.text_primary(), theme.surface());
            assert!(
                surface_contrast >= 4.5,
                "{name} theme text_primary on surface contrast {surface_contrast:.2} < 4.5"
            );

            // Secondary text on Surface
            let sec_surface_contrast = contrast_ratio(theme.text_secondary(), theme.surface());
            assert!(
                sec_surface_contrast >= 4.5,
                "{name} theme text_secondary on surface contrast {sec_surface_contrast:.2} < 4.5"
            );

            // Links on Background (strictly >= 5.0:1)
            let link_contrast = contrast_ratio(theme.link(), theme.bg());
            assert!(
                link_contrast >= 5.0,
                "{name} theme link contrast {link_contrast:.2} < 5.0"
            );

            // Success status colour on Surface (non-text UI element, >= 3:1)
            let success_contrast = contrast_ratio(theme.badge_success(), theme.surface());
            assert!(
                success_contrast >= 3.0,
                "{name} theme badge_success on surface contrast {success_contrast:.2} < 3.0"
            );
        }
    }

    #[test]
    fn test_palette_distinct_colors_and_roundtrip() {
        for val in 0..3u8 {
            let p = SystemPalette::from_u8(val);
            assert_eq!(p.as_u8(), val);
        }
        assert_eq!(SystemPalette::from_u8(99), SystemPalette::Light);

        let light = LightTheme;
        let dark = DarkTheme;
        let paper = PaperTheme;
        assert_ne!(light.bg(), dark.bg());
        assert_ne!(light.bg(), paper.bg());
        assert_ne!(dark.bg(), paper.bg());
    }
}
