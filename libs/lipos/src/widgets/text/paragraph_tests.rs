// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use super::paragraph::Paragraph;
use super::TextSpan;
use crate::font_context::FontContext;
use crate::text::FontId;
use alloc::vec::Vec;

fn lay(spans: &[TextSpan], width: f32) -> Paragraph {
    Paragraph::new(spans, width, 4.0, 16.0, FontContext::default().fonts())
}

#[test]
fn a_line_is_shaped_whole_so_kerning_crosses_words() {
    let font = FontContext::default();
    let para = lay(&[TextSpan::plain("AV AV")], 400.0);
    assert_eq!(para.runs.len(), 1, "one span, one line: one run");
    let whole = font.fonts().measure("AV AV", FontId::UI, 16.0);
    assert_eq!(para.runs[0].run.width, whole);
    assert_eq!(para.size.w, whole);
}

#[test]
fn ideographs_break_inside_a_run_and_every_line_fits() {
    let font = FontContext::default();
    let text = "漢字仮名交じり文の行分割を試験する文章です";
    let width = font.fonts().measure("漢字仮名交", FontId::UI, 16.0) + 1.0;
    let para = lay(&[TextSpan::plain(text)], width);
    assert!(para.lines.len() >= 4, "{}", para.lines.len());
    assert!(para.runs.iter().all(|r| r.run.width <= width));
}

#[test]
fn a_word_wider_than_the_line_breaks_between_characters() {
    let word = "a".repeat(60);
    let para = lay(&[TextSpan::plain(word.as_str())], 100.0);
    assert!(para.lines.len() > 2);
    assert!(para.runs.iter().all(|r| r.run.width <= 100.0));
    let kept: usize = para.runs.iter().map(|r| (r.end - r.start) as usize).sum();
    assert_eq!(kept, word.len(), "no character lost");
}

#[test]
fn a_line_is_as_tall_as_its_tallest_span() {
    let para = lay(
        &[TextSpan::plain("small "), TextSpan::plain("Big").size(32.0)],
        400.0,
    );
    assert_eq!(para.lines.len(), 1);
    let (line, small, big) = (&para.lines[0], &para.runs[0].run, &para.runs[1].run);
    // The shared baseline sits at the big run's ascent; the small run is
    // drawn lower by the difference.
    assert_eq!(line.ascent, big.ascent);
    assert!(small.ascent < big.ascent);
    assert_eq!(line.height, big.line_height);
}

#[test]
fn a_superscript_is_smaller_and_raised_and_its_line_makes_room() {
    let plain = lay(&[TextSpan::plain("x")], 400.0);
    let para = lay(
        &[TextSpan::plain("x"), TextSpan::plain("1").superscript()],
        400.0,
    );
    let (base, sup) = (&para.runs[0], &para.runs[1]);
    assert!(sup.run.ascent < base.run.ascent, "drawn smaller");
    assert!(sup.rise > 0.0);
    // Its top sits above the plain text's; the shared baseline moves down
    // so it stays inside the line.
    let line = &para.lines[0];
    assert!(sup.run.ascent + sup.rise > base.run.ascent);
    assert_eq!(line.ascent, sup.run.ascent + sup.rise);
    assert!(line.height > plain.lines[0].height);
}

#[test]
fn a_hyphenated_word_breaks_after_the_hyphen() {
    let font = FontContext::default();
    let width = font.fonts().measure("well-known", FontId::UI, 16.0) - 1.0;
    let para = lay(&[TextSpan::plain("well-known")], width);
    assert_eq!(para.lines.len(), 2);
    assert_eq!((para.runs[0].start, para.runs[0].end), (0, 5));
}

#[test]
fn a_mixed_line_places_its_pieces_in_visual_order() {
    // "abc " | "שלום" (bold, right to left) | " def"
    let spans = [
        TextSpan::plain("abc "),
        TextSpan::bold("שלום"),
        TextSpan::plain(" def"),
    ];
    let para = lay(&spans, 400.0);
    let placed: Vec<(u32, u32, u32)> = para.runs.iter().map(|r| (r.span, r.start, r.end)).collect();
    assert_eq!(placed, [(0, 0, 4), (1, 0, 8), (2, 0, 4)]);
    let hebrew = &para.runs[1].run;
    assert!(hebrew.is_rtl());
    let clusters: Vec<u32> = hebrew.glyphs.iter().map(|g| g.cluster).collect();
    assert_eq!(clusters, [6, 4, 2, 0], "right to left");
    assert!(para
        .runs
        .windows(2)
        .all(|w| w[0].x + w[0].run.width == w[1].x));
    assert_eq!(para.lines[0].level, 0, "starts with Latin: left to right");
}

#[test]
fn a_right_to_left_paragraph_sits_at_the_right_with_latin_inside_it() {
    let para = lay(&[TextSpan::plain("שלום abc עולם")], 300.0);
    assert_eq!(para.lines[0].level, 1);
    assert_eq!(para.size.w, 300.0, "claims the width it aligns to");
    // Visual order from the left: " עולם", "abc", "שלום "; Latin stays LTR.
    let pieces: Vec<(u32, u32, u8)> = para
        .runs
        .iter()
        .map(|r| (r.start, r.end, r.run.level))
        .collect();
    assert_eq!(pieces, [(12, 21, 1), (9, 12, 0), (0, 9, 1)]);
    let last = para.runs.last().unwrap();
    assert_eq!(last.x + last.run.width, 300.0, "flush right");
}

#[test]
fn hits_and_selections_follow_the_visual_order() {
    let font = FontContext::default();
    // Every caret position of a line, as one run puts it, maps back to its
    // offset: the Hebrew word's edges included, also where it ends the line.
    for text in ["abc שלום def", "abc שלום", "שלום עולם 2024"] {
        let para = lay(&[TextSpan::plain(text)], f32::INFINITY);
        let line = font.fonts().shape(text, FontId::UI, 16.0);
        let mut stops = Vec::new();
        line.boundaries(text.len(), &mut stops);
        for (at, x) in stops {
            let hit = para.hit(crate::layout::Point::new(x, 2.0));
            assert_eq!(hit, at, "{text}: x {x}");
        }
        // Past the line's end side: its end.
        let past = if line.is_rtl() {
            -5.0
        } else {
            line.width + 5.0
        };
        let hit = para.hit(crate::layout::Point::new(past, 2.0));
        assert_eq!(hit, text.len(), "{text}");
    }
    let text = "abc שלום def";
    let para = lay(&[TextSpan::plain(text)], 400.0);
    // Dragging from the word's left edge to its right selects it.
    let word = &para.runs[1];
    let left = para.hit(crate::layout::Point::new(word.x, 2.0));
    let right = para.hit(crate::layout::Point::new(word.x + word.run.width, 2.0));
    assert_eq!((left, right), (4, 12));
    // "c " and "של": two boxes, apart.
    let mut boxes = Vec::new();
    para.selection_rects(2..8, &mut boxes);
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    assert!(boxes[0].x + boxes[0].w < boxes[1].x);
}

#[test]
fn wrapped_lines_take_their_levels_from_the_whole_paragraph() {
    // Digits after Arabic stay Arabic numbers on the next line: "123 456"
    // there reads as "456 123".
    let font = FontContext::default();
    let text = "abc مرحبا 123 456";
    let width = font.fonts().measure("abc مرحبا", FontId::UI, 16.0) + 1.0;
    let para = lay(&[TextSpan::plain(text)], width);
    assert_eq!(para.lines.len(), 2);
    let second: Vec<(u32, u32)> = para
        .runs
        .iter()
        .filter(|r| r.line == 1)
        .map(|r| (r.start, r.end))
        .collect();
    assert_eq!(second, [(19, 22), (18, 19), (15, 18)]);
}
