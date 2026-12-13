// SPDX-License-Identifier: MIT OR Apache-2.0
use super::paragraph::Paragraph;
use super::TextSpan;
use crate::font_context::FontContext;
use crate::text::FontId;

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
fn a_hyphenated_word_breaks_after_the_hyphen() {
    let font = FontContext::default();
    let width = font.fonts().measure("well-known", FontId::UI, 16.0) - 1.0;
    let para = lay(&[TextSpan::plain("well-known")], width);
    assert_eq!(para.lines.len(), 2);
    assert_eq!((para.runs[0].start, para.runs[0].end), (0, 5));
}
