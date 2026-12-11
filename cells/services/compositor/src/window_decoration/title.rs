//! Cell Tab title text (ADR-0027: a tab shows the application's name).

use display_proto::Rect;
use lipos_fonts::INTER_SEMIBOLD;
use lipos_raster::Bgra;
use lipos_text::fonts::{FontId, Fonts};

const TITLE_PX: f32 = 13.0;
const ELLIPSIS: &str = "\u{2026}";
const FACE: FontId = FontId::UI_SEMIBOLD;

/// Inter SemiBold, loaded on first use. Only this face is linked into the
/// compositor (`Fonts::new` would link every bundled face).
pub struct TitleFont {
    fonts: Option<Fonts>,
}

impl TitleFont {
    pub const fn new() -> Self {
        Self { fonts: None }
    }

    fn fonts(&mut self) -> &Fonts {
        self.fonts.get_or_insert_with(|| {
            Fonts::with_faces(&[(FACE, INTER_SEMIBOLD)]).expect("bundled font")
        })
    }

    /// Width `text` takes when drawn.
    pub(super) fn measure(&mut self, text: &str) -> u32 {
        (self.fonts().measure(text, FACE, TITLE_PX) + 0.5) as u32
    }

    /// Draw `text` left-aligned and vertically centred in `area`, clipped to
    /// `area ∩ dirty`. A title wider than `area` is cut at a character
    /// boundary and ends with an ellipsis instead of a half glyph.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        pixels: &mut [u8],
        width: u32,
        height: u32,
        area: Rect,
        dirty: Rect,
        text: &str,
        color: Bgra,
    ) {
        if text.is_empty() || area.w == 0 || area.h == 0 {
            return;
        }
        let Some(clip) = intersect(area, dirty) else {
            return;
        };
        let fonts = self.fonts();
        let width_of = |s: &str| fonts.measure(s, FACE, TITLE_PX);
        let available = area.w as f32;
        let fits = width_of(text) <= available;
        let shown = if fits {
            text
        } else {
            let room = available - width_of(ELLIPSIS);
            let end = text
                .char_indices()
                .map(|(at, c)| at + c.len_utf8())
                .take_while(|&end| width_of(&text[..end]) <= room)
                .last()
                .unwrap_or(0);
            &text[..end]
        };
        // Whole-pixel line top keeps glyph rows identical wherever the tab sits.
        let line_h = fonts.line_height(FACE, TITLE_PX);
        let offset = (((area.h as f32 - line_h) * 0.5).max(0.0) + 0.5) as i32;
        let y = area.y.saturating_add(offset) as f32;
        let clip = (
            clip.x,
            clip.y,
            clip.x + clip.w as i32,
            clip.y + clip.h as i32,
        );
        let size = (width, height, width as usize * 4);
        let pen = area.x as f32;
        let run = fonts.shape(shown, FACE, TITLE_PX);
        fonts.draw_run(pixels, size, (pen, y), &run, color, clip);
        if !fits {
            let ellipsis = fonts.shape(ELLIPSIS, FACE, TITLE_PX);
            fonts.draw_run(pixels, size, (pen + run.width, y), &ellipsis, color, clip);
        }
    }
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = super::end(a.x, a.w).min(super::end(b.x, b.w));
    let bottom = super::end(a.y, a.h).min(super::end(b.y, b.h));
    (right > x && bottom > y).then(|| Rect {
        x,
        y,
        w: (right - x) as u32,
        h: (bottom - y) as u32,
    })
}
