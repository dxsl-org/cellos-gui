// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! Fonts in `tests/fonts` (see `make_color_fonts.py`): `emoji-cbdt.ttf` is a
//! Noto Color Emoji subset; `colr0.ttf`/`colr1.ttf` are drawn there: U+1F7E5
//! is a red square with a blue one inside (v0) or a red→blue linear gradient
//! (v1), U+1F7E6 a radial gradient (red centre, blue rim), U+1F7E7 a sweep.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::*;
use crate::fallback::{FallbackSource, FontData};
use crate::fonts::{FontId, Fonts};
use crate::run::TextRun;

const CBDT: &[u8] = include_bytes!("../tests/fonts/emoji-cbdt.ttf");
const COLR0: &[u8] = include_bytes!("../tests/fonts/colr0.ttf");
const COLR1: &[u8] = include_bytes!("../tests/fonts/colr1.ttf");
const HOSTILE: &[u8] = include_bytes!("../tests/fonts/colr-hostile.ttf");

struct Only(&'static [u8]);

impl FallbackSource for Only {
    fn font_for(&self, _: char) -> Option<FontData> {
        Some(FontData {
            bytes: self.0,
            index: 0,
        })
    }
}

fn fonts(emoji: &'static [u8]) -> Fonts {
    let mut fonts = Fonts::new();
    fonts.set_fallback_source(Box::new(Only(emoji)));
    fonts
}

fn colour_glyphs(run: &TextRun) -> usize {
    run.glyphs.iter().filter(|g| g.color).count()
}

const SIZE: (u32, u32) = (64, 48);

/// `text` drawn at 32 px on white in `color`, as BGRA.
fn draw(fonts: &Fonts, text: &str, color: [u8; 4]) -> Vec<u8> {
    let (w, h) = SIZE;
    let mut pixels = vec![255; (w * h * 4) as usize];
    let run = fonts.shape(text, FontId::UI, 32.0);
    let size = (w, h, (w * 4) as usize);
    fonts.draw_run(
        &mut pixels,
        size,
        (4.0, 4.0),
        &run,
        color,
        (0, 0, w as i32, h as i32),
    );
    pixels
}

/// The BGR of the pixel at (`x`, `y`).
fn at(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

#[test]
fn the_status_line_has_two_colour_glyphs() {
    let fonts = fonts(CBDT);
    let run = fonts.shape("Đã xong 🔥 👨‍💻", FontId::UI, 16.0);
    assert_eq!(colour_glyphs(&run), 2, "{:?}", run.glyphs);
}

#[test]
fn a_flag_and_a_skin_tone_are_one_glyph_each() {
    let fonts = fonts(CBDT);
    for text in ["🇻🇳", "👍🏽"] {
        let run = fonts.shape(text, FontId::UI, 16.0);
        assert_eq!(run.glyphs.len(), 1, "{text}: {:?}", run.glyphs);
        assert!(run.glyphs[0].color, "{text}");
    }
}

#[test]
fn a_bitmap_emoji_draws_in_its_own_colours() {
    let fonts = fonts(CBDT);
    let (red, blue) = (
        draw(&fonts, "🔥", [0, 0, 255, 255]),
        draw(&fonts, "🔥", [255, 0, 0, 255]),
    );
    assert_eq!(red, blue, "the text colour does not tint it");
    // The flame is orange: more red than blue somewhere.
    assert!(red
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[2] > 200 && p[0] < 100));
    let faint = draw(&fonts, "🔥", [0, 0, 0, 128]);
    assert_ne!(faint, red, "opacity applies");
    assert!(
        faint.as_chunks::<4>().0.iter().all(|p| p[0] >= 60),
        "half opacity over white stays light"
    );
}

#[test]
fn colr_v0_draws_its_layers_in_palette_colours() {
    let fonts = fonts(COLR0);
    let pixels = draw(&fonts, "\u{1F7E5}", [0, 0, 0, 255]);
    // 32 px square from (4, 4): red rim, blue middle (BGR).
    assert_eq!(at(&pixels, 6, 6), [0, 0, 255]);
    assert_eq!(at(&pixels, 20, 20), [255, 0, 0]);
}

#[test]
fn colr_v1_gradients_run_from_red_to_blue() {
    let fonts = fonts(COLR1);
    let linear = draw(&fonts, "\u{1F7E5}", [0, 0, 0, 255]);
    let (left, right) = (at(&linear, 5, 20), at(&linear, 34, 20));
    assert!(left[2] > 220 && left[0] < 35, "left is red: {left:?}");
    assert!(right[0] > 220 && right[2] < 35, "right is blue: {right:?}");
    let radial = draw(&fonts, "\u{1F7E6}", [0, 0, 0, 255]);
    let (centre, rim) = (at(&radial, 20, 20), at(&radial, 20, 5));
    assert!(centre[2] > 220, "centre is red: {centre:?}");
    assert!(rim[0] > 200, "rim is blue: {rim:?}");
    let sweep = draw(&fonts, "\u{1F7E7}", [0, 0, 0, 255]);
    assert_ne!(at(&sweep, 30, 20), at(&sweep, 10, 20), "the sweep turns");
}

#[test]
fn the_colour_cache_stays_within_its_budget() {
    let face = harfrust::Font::new(CBDT, 0).unwrap();
    let glyph = fonts(CBDT).shape("🔥", FontId::UI, 16.0).glyphs[0].glyph;
    let mut cache = ColorCache::default();
    for px in 8..=128 {
        assert!(cache.image(&face, glyph, px as f32).is_some());
        assert!(cache.bytes <= BUDGET);
    }
}

#[test]
fn the_emoji_selector_takes_the_colour_face_over_a_text_font() {
    let fonts = fonts(CBDT);
    let text = fonts.shape("\u{2764}", FontId::UI, 16.0);
    assert!(
        text.glyphs[0].glyph != 0 && !text.glyphs[0].color,
        "Inter draws a text heart"
    );
    let emoji = fonts.shape("\u{2764}\u{FE0F}", FontId::UI, 16.0);
    assert_eq!(colour_glyphs(&emoji), 1, "{:?}", emoji.glyphs);
}

#[test]
fn a_hostile_paint_graph_draws_nothing_and_stops() {
    let face = harfrust::Font::new(HOSTILE, 0).unwrap();
    let fonts = fonts(HOSTILE);
    for c in ['\u{1F7E5}', '\u{1F7E6}'] {
        let mut text = [0; 4];
        let run = fonts.shape(c.encode_utf8(&mut text), FontId::UI, 16.0);
        let glyph = run.glyphs[0].glyph;
        assert!(run.glyphs[0].color, "{c:?} is a colour glyph");
        // Nested 32767× transforms: coordinates out of range. 5000 layers at
        // 128 px: over the work budget.
        assert!(render(&face, glyph, 128.0).is_none(), "{c:?}");
    }
}
