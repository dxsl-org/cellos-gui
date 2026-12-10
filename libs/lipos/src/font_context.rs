// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared scalable typography for layout and paint. GUI defaults to bundled Inter 16px.

use crate::canvas::Color;
use crate::layout::Rect;
use lipos_text::font_atlas::GlyphAtlas;

/// A loaded font face with its glyph cache. Canvases rasterize text with it
/// ([`Font::draw`]); its internals are not part of the API.
pub struct Font(GlyphAtlas);

impl Font {
    /// The bundled Inter Regular.
    pub fn inter() -> Self {
        Self(
            GlyphAtlas::from_static(lipos_fonts::INTER_REGULAR)
                .expect("bundled Inter must be a valid static TrueType font"),
        )
    }

    /// Parse a TrueType/OpenType font; `None` if it cannot be used.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        GlyphAtlas::new(bytes).map(Self)
    }

    /// Advance width of `text` at `px` pixels.
    pub fn measure(&self, text: &str, px: f32) -> f32 {
        self.0.measure(text, px)
    }

    /// Line height at `px` pixels.
    pub fn line_height(&self, px: f32) -> f32 {
        self.0.line_height(px)
    }

    /// Rasterize `text` at `px` pixels, its top-left at `pos`, into a BGRA
    /// buffer of `width` × `height` pixels and `stride` bytes per row,
    /// blending `color` over it and staying inside `clip`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        pixels: &mut [u8],
        (width, height, stride): (u32, u32, usize),
        pos: crate::layout::Point,
        text: &str,
        px: f32,
        color: Color,
        clip: Rect,
    ) {
        self.0.draw_text(
            pixels,
            width,
            height,
            stride,
            pos.x,
            pos.y,
            text,
            px,
            [color.b(), color.g(), color.r(), color.a()],
            (
                clip.x as i32,
                clip.y as i32,
                (clip.x + clip.w) as i32,
                (clip.y + clip.h) as i32,
            ),
        );
    }
}

/// The default font and text size shared by layout and paint.
pub struct FontContext {
    pub(crate) font: Font,
    size_px: f32,
}

impl Default for FontContext {
    fn default() -> Self {
        Self {
            font: Font::inter(),
            size_px: 16.0,
        }
    }
}

impl FontContext {
    /// Load a custom font used by both layout and paint; `None` if the font
    /// cannot be used or `size_px` is outside (0, 128].
    pub fn with_font(font_bytes: &[u8], size_px: f32) -> Option<Self> {
        if !lipos_text::font_atlas::supported_size(size_px) {
            return None;
        }
        Font::from_bytes(font_bytes).map(|font| Self { font, size_px })
    }

    /// The default text size in pixels.
    pub fn size_px(&self) -> f32 {
        self.size_px
    }

    /// The font, for drawing at other sizes.
    pub fn font(&mut self) -> &mut Font {
        &mut self.font
    }

    /// Advance width of `text` at the default size.
    pub fn measure(&mut self, text: &str) -> f32 {
        self.font.measure(text, self.size_px)
    }

    /// Line height at the default size.
    pub fn line_height(&self) -> f32 {
        self.font.line_height(self.size_px)
    }

    /// Populate original UTF-8 cluster boundaries with normalized, kerned pen advances.
    /// Storage is reused across layouts. Vietnamese combining sequences are indivisible.
    pub fn cursor_positions(&mut self, text: &str, positions: &mut alloc::vec::Vec<(usize, f32)>) {
        positions.clear();
        positions.push((0, 0.0));
        let mut start = 0;
        let mut pen = 0.0;
        let mut previous = None;
        for end in text
            .char_indices()
            .filter_map(|(i, ch)| {
                if i > 0 && !lipos_text::typography::is_combining_mark(ch) {
                    Some(i)
                } else {
                    None
                }
            })
            .chain(core::iter::once(text.len()))
        {
            for ch in lipos_text::typography::normalized_chars(&text[start..end]) {
                if let Some(left) = previous {
                    pen += self.font.0.kerning(left, ch, self.size_px);
                }
                pen += self.font.0.advance(ch, self.size_px);
                previous = Some(ch);
            }
            if end > 0 {
                positions.push((end, pen));
            }
            start = end;
        }
    }

    /// The cursor byte offset nearest to `x` among `positions`
    /// (from [`cursor_positions`](Self::cursor_positions)).
    pub fn hit_position(positions: &[(usize, f32)], x: f32) -> usize {
        for pair in positions.windows(2) {
            if x < (pair[0].1 + pair[1].1) * 0.5 {
                return pair[0].0;
            }
        }
        positions.last().map_or(0, |p| p.0)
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
        let mut label = crate::widgets::label::Label::new(text.clone());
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
        let mut label = crate::widgets::label::Label::new(text);
        let size = label.layout(
            Constraints::root(Size::new(500.0, 100.0)),
            &mut crate::layout::LayoutCx::new(&mut font),
        );
        assert_eq!(size.w, font.measure("Tiếng Việt"));
        assert_eq!(size.h, font.line_height());
    }

    #[test]
    fn cursor_boundaries_match_nfc_advances_without_splitting_vietnamese_marks() {
        let mut font = FontContext::default();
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
        let mut font = FontContext::default();
        let mut red = alloc::vec![0; 100 * 40 * 4];
        let mut blue = red.clone();
        for (pixels, text, color) in [
            (&mut red, "ế", Color::rgb(255, 0, 0)),
            (&mut blue, "e\u{0302}\u{0301}", Color::rgb(0, 0, 255)),
        ] {
            let mut canvas = FramebufferCanvas::new(pixels, 400, 100, 40);
            canvas.clip_push(Rect::new(4.0, 0.0, 10.0, 40.0));
            canvas.draw_text(Point::new(2.0, 2.0), text, 16.0, color, &mut font.font);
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
