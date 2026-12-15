// SPDX-License-Identifier: MIT OR Apache-2.0
//! The fonts layout and paint share, with the default face and size.

use crate::text::{FontId, Fonts, LayoutOptions, TextRun, TextStyle};

/// The app's [`Fonts`] with the default font and text size. Layout measures
/// with it and paint draws the same shaped runs, so widths agree exactly.
pub struct FontContext {
    fonts: Fonts,
    font: FontId,
    /// Default size as designed, before `text_scale`.
    size_px: f32,
    /// The user's text size preference (1: as designed).
    text_scale: f32,
}

impl Default for FontContext {
    fn default() -> Self {
        Self::from_fonts(Fonts::new())
    }
}

impl FontContext {
    /// `fonts`, drawing [`FontId::UI`] at 16px by default.
    pub fn from_fonts(fonts: Fonts) -> Self {
        Self {
            fonts,
            font: FontId::UI,
            size_px: 16.0,
            text_scale: 1.0,
        }
    }

    /// Draw every text size `scale` times larger (the system's text size
    /// preference). Returns whether it changed; non-finite or non-positive
    /// values are ignored.
    pub fn set_text_scale(&mut self, scale: f32) -> bool {
        if !scale.is_finite() || scale <= 0.0 || scale == self.text_scale {
            return false;
        }
        self.text_scale = scale;
        true
    }

    /// The text size preference applied to every size (1: as designed).
    pub fn text_scale(&self) -> f32 {
        self.text_scale
    }

    /// `px` with the text scale, kept within the sizes the atlas draws.
    fn scaled(&self, px: f32) -> f32 {
        if self.text_scale == 1.0 {
            px
        } else {
            (px * self.text_scale).min(128.0)
        }
    }

    /// Use a custom default font (registered as `"app"`) for layout and paint;
    /// `None` if the font cannot be used or `size_px` is outside (0, 128].
    pub fn with_font(font_bytes: &[u8], size_px: f32) -> Option<Self> {
        let mut ctx = Self::default();
        ctx.set_default_font(font_bytes, size_px).then_some(ctx)
    }

    /// Make `font_bytes` (registered as `"app"`) at `size_px` the default;
    /// `false`, changing nothing, if either cannot be used.
    pub fn set_default_font(&mut self, font_bytes: &[u8], size_px: f32) -> bool {
        if !lipos_text::font_atlas::supported_size(size_px) {
            return false;
        }
        match self.fonts.register("app", font_bytes) {
            Some(font) => {
                (self.font, self.size_px) = (font, size_px);
                true
            }
            None => false,
        }
    }

    /// Keep the default font, draw it at `size_px`; `false`, changing
    /// nothing, if the size is outside (0, 128].
    pub fn set_size_px(&mut self, size_px: f32) -> bool {
        let ok = lipos_text::font_atlas::supported_size(size_px);
        if ok {
            self.size_px = size_px;
        }
        ok
    }

    /// The default text size in pixels, text scale included.
    pub fn size_px(&self) -> f32 {
        self.scaled(self.size_px)
    }

    /// The default text size as set, before the text scale.
    pub fn base_size_px(&self) -> f32 {
        self.size_px
    }

    /// The default font.
    pub fn font_id(&self) -> FontId {
        self.font
    }

    /// The font registry.
    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// The font registry, to register fonts and fallbacks.
    pub fn fonts_mut(&mut self) -> &mut Fonts {
        &mut self.fonts
    }

    /// Line layout options for text in `style` (no width limit yet).
    pub fn options(&self, style: &TextStyle) -> LayoutOptions {
        LayoutOptions {
            letter_spacing: style.letter_spacing,
            direction: style.direction,
            ..LayoutOptions::new(
                style.font(&self.fonts),
                self.scaled(style.size.unwrap_or(self.size_px)),
            )
        }
    }

    /// `text` shaped in the default font at the default size.
    pub fn shape(&self, text: &str) -> TextRun {
        self.fonts.shape(text, self.font, self.size_px())
    }

    /// `text` shaped in the default font at `px` pixels.
    pub fn shape_at(&self, text: &str, px: f32) -> TextRun {
        self.fonts.shape(text, self.font, px)
    }

    /// Advance width of `text` at the default size.
    pub fn measure(&self, text: &str) -> f32 {
        self.fonts.measure(text, self.font, self.size_px())
    }

    /// Advance width of `text` at `px` pixels.
    pub fn measure_at(&self, text: &str, px: f32) -> f32 {
        self.fonts.measure(text, self.font, px)
    }

    /// Line height at the default size.
    pub fn line_height(&self) -> f32 {
        self.fonts.line_height(self.font, self.size_px())
    }

    /// Line height at `px` pixels.
    pub fn line_height_at(&self, px: f32) -> f32 {
        self.fonts.line_height(self.font, px)
    }

    /// Fill `positions` with each cluster boundary of `text` (UTF-8 byte
    /// offset) and its caret x, in logical order (see
    /// [`TextRun::boundaries`]: in mixed-direction text x does not only
    /// grow). Storage is reused across layouts; combining sequences
    /// (Vietnamese marks) are not split.
    pub fn cursor_positions(&self, text: &str, positions: &mut alloc::vec::Vec<(usize, f32)>) {
        self.shape(text).boundaries(text.len(), positions);
    }

    /// The cursor byte offset nearest to `x` among `positions`
    /// (from [`cursor_positions`](Self::cursor_positions)).
    pub fn hit_position(positions: &[(usize, f32)], x: f32) -> usize {
        lipos_text::run::nearest_stop(positions, x)
    }
}

#[cfg(test)]
mod tests {
    use super::FontContext;
    use crate::canvas::{Canvas, Color, FramebufferCanvas};
    use crate::layout::{Constraints, Point, Rect, Size};
    use crate::node::Node;
    use crate::signal::Signal;

    #[test]
    fn proportional_layout_updates_for_equal_byte_length_text() {
        let mut font = FontContext::default();
        let text = Signal::new(alloc::string::String::from("iii"));
        let mut label = crate::widgets::Text::new(text.clone());
        let constraints = Constraints::root(Size::new(300.0, 100.0));
        let narrow = label.layout(constraints, &mut crate::layout::LayoutCx::new(&mut font));
        text.set(alloc::string::String::from("WWW"));
        let wide = label.layout(constraints, &mut crate::layout::LayoutCx::new(&mut font));
        assert!(wide.w > narrow.w);
        assert_eq!(wide.w, font.measure("WWW"));
        assert_eq!(wide.h, font.line_height());
    }

    #[test]
    fn custom_size_layout_uses_that_fonts_metrics() {
        let mut font = FontContext::with_font(lipos_fonts::INTER_REGULAR, 24.0).unwrap();
        let text = Signal::new(alloc::string::String::from("Tiếng Việt"));
        let mut label = crate::widgets::Text::new(text);
        let size = label.layout(
            Constraints::root(Size::new(500.0, 100.0)),
            &mut crate::layout::LayoutCx::new(&mut font),
        );
        assert_eq!(size.w, font.measure("Tiếng Việt"));
        assert_eq!(size.h, font.line_height());
    }

    #[test]
    fn cursor_boundaries_match_nfc_advances_without_splitting_vietnamese_marks() {
        let font = FontContext::default();
        let mut positions = alloc::vec::Vec::new();
        let text = "e\u{0302}\u{0301} Wi";
        font.cursor_positions(text, &mut positions);
        assert_eq!(positions[1].0, "e\u{0302}\u{0301}".len());
        assert_eq!(positions[1].1, font.measure("ế"));
        assert_eq!(positions.last().unwrap().1, font.measure(text));
        for &(byte, x) in &positions {
            assert_eq!(FontContext::hit_position(&positions, x), byte);
        }
    }

    #[test]
    fn canvas_text_is_normalized_antialiased_clipped_and_bgra() {
        let font = FontContext::default();
        let mut red = alloc::vec![0; 100 * 40 * 4];
        let mut blue = red.clone();
        for (pixels, text, color) in [
            (&mut red, "ế", Color::rgb(255, 0, 0)),
            (&mut blue, "e\u{0302}\u{0301}", Color::rgb(0, 0, 255)),
        ] {
            let mut canvas = FramebufferCanvas::new(pixels, 400, 100, 40);
            let run = font.shape(text);
            canvas.push_clip(Rect::new(4.0, 0.0, 10.0, 40.0), crate::canvas::Radii::ZERO);
            canvas.draw_text_run(Point::new(2.0, 2.0), &run, color, font.fonts());
        }
        let mut partial_coverage = false;
        let mut painted = false;
        let (red_px, blue_px) = (red.as_chunks::<4>().0, blue.as_chunks::<4>().0);
        for (index, (r, b)) in red_px.iter().zip(blue_px).enumerate() {
            assert_eq!(r[3], b[3]);
            assert_eq!(r[2], b[0]);
            assert_eq!(r[0], 0);
            assert_eq!(b[2], 0);
            if index % 100 < 4 || index % 100 >= 14 {
                assert_eq!(r[3], 0);
            }
            painted |= r[3] > 0;
            partial_coverage |= r[3] > 0 && r[3] < 255;
        }
        assert!(painted && partial_coverage);
    }
}
