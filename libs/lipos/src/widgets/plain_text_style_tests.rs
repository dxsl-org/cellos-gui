// SPDX-License-Identifier: MIT OR Apache-2.0
//! Styled text: sizes match what is drawn, alignment, wrapping, elision and
//! font fallback.

use super::Text;
use crate::font_context::FontContext;
use crate::layout::{Constraints, LayoutCx, Size};
use crate::node::Node;
use crate::prelude::*;
use crate::testing::render;

fn size_of(text: &mut Text, max: Size) -> Size {
    let mut font = FontContext::default();
    text.layout(Constraints::root(max), &mut LayoutCx::new(&mut font))
}

/// Columns `(first, last)` that differ from the background in a frame.
fn inked_columns(frame: &[u8], width: u32) -> (u32, u32) {
    let bg = &frame[..4];
    let (mut first, mut last) = (u32::MAX, 0);
    for (i, px) in frame.as_chunks::<4>().0.iter().enumerate() {
        if px[..] != *bg {
            let x = i as u32 % width;
            (first, last) = (first.min(x), last.max(x));
        }
    }
    (first, last)
}

#[test]
fn a_style_measures_what_it_draws() {
    let font = FontContext::default();
    let style = TextStyle {
        size: Some(22.0),
        weight: FontWeight::SemiBold,
        letter_spacing: 1.5,
        ..TextStyle::default()
    };
    let o = font.options(&style);
    let run = font
        .fonts()
        .shape_spaced("Tiếng Việt", o.font, o.px, o.letter_spacing);
    let size = size_of(
        &mut Text::new("Tiếng Việt").style(style),
        Size::new(500.0, 100.0),
    );
    assert_eq!(size, Size::new(run.width, run.line_height));
    assert!(
        run.width > font.measure("Tiếng Việt"),
        "bigger, bolder and spaced"
    );
}

#[test]
fn alignment_places_the_text_in_its_box() {
    let label = |align| {
        Text::new("ok")
            .width(200.0)
            .horizontal_alignment(align)
            .color(Color::BLACK)
    };
    let (l0, _) = inked_columns(&render(label(HorizontalAlignment::Left), (240, 40)), 240);
    let (c0, c1) = inked_columns(&render(label(HorizontalAlignment::Center), (240, 40)), 240);
    let (_, r1) = inked_columns(&render(label(HorizontalAlignment::Right), (240, 40)), 240);
    assert!(l0 < 4, "left: {l0}");
    assert!(r1 > 194 && r1 < 200, "right: {r1}");
    let mid = (c0 + c1) / 2;
    assert!((95..=105).contains(&mid), "center: {mid}");
}

#[test]
fn a_right_to_left_paragraph_starts_at_the_right_unless_aligned() {
    // The bundled font draws Hebrew as missing-glyph boxes: still ink.
    let label = |text: &str| {
        Text::new(alloc::string::String::from(text))
            .width(200.0)
            .color(Color::BLACK)
    };
    let (l0, _) = inked_columns(&render(label("abc"), (240, 40)), 240);
    let (_, r1) = inked_columns(&render(label("שלום abc"), (240, 40)), 240);
    let forced = label("abc").direction(TextDirection::RightToLeft);
    let (_, f1) = inked_columns(&render(forced, (240, 40)), 240);
    let left = label("שלום").horizontal_alignment(HorizontalAlignment::Left);
    let (a0, _) = inked_columns(&render(left, (240, 40)), 240);
    assert!(l0 < 4, "left to right: {l0}");
    assert!(r1 > 190 && r1 < 200, "right to left: {r1}");
    assert!(f1 > 190 && f1 < 200, "forced: {f1}");
    assert!(a0 < 4, "explicit left: {a0}");
}

#[test]
fn wrapping_grows_the_box_down_and_elision_keeps_one_line() {
    let note = "one two three four five six seven";
    let mut wrapped = Text::new(note).wrap(TextWrap::WordWrap);
    let mut elided = Text::new(note).overflow(TextOverflow::Elide);
    let mut plain = Text::new(note);
    let narrow = Size::new(80.0, 400.0);
    let line = FontContext::default().line_height();
    assert!(size_of(&mut wrapped, narrow).h >= line * 3.0);
    assert!(size_of(&mut wrapped, narrow).w <= 80.0);
    assert_eq!(size_of(&mut elided, narrow).h, line);
    assert_eq!(size_of(&mut plain, narrow).h, line);
    assert_eq!(size_of(&mut Text::new("a\nb\nc"), narrow).h, line * 3.0);
}

#[test]
fn a_registered_fallback_font_draws_what_the_ui_font_lacks() {
    // JetBrains Mono stands in for a CJK font: it has box drawing, Inter has not.
    let mut font = FontContext::default();
    let missing = font.shape("│");
    assert_eq!(missing.glyphs[0].glyph, 0);
    let mono = font
        .fonts_mut()
        .register_static("box", lipos_fonts::JETBRAINS_MONO_REGULAR)
        .unwrap();
    font.fonts_mut().add_fallback(mono);
    let found = font.shape("│");
    assert_eq!(found.glyphs[0].font, mono);
    assert_ne!(found.glyphs[0].glyph, 0);
}
