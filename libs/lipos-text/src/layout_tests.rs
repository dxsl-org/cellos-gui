// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

fn shown(text: &str, layout: &TextLayout) -> Vec<String> {
    layout
        .lines
        .iter()
        .map(|l| String::from(text[l.range.clone()].trim_end()))
        .collect()
}

fn options(max_width: f32) -> LayoutOptions {
    LayoutOptions {
        max_width,
        ..LayoutOptions::new(FontId::UI, 16.0)
    }
}

#[test]
fn newlines_always_break_and_nothing_else_does_by_default() {
    let fonts = Fonts::new();
    let text = "one two\nthree";
    let layout = fonts.layout(text, &options(10.0));
    assert_eq!(shown(text, &layout), ["one two", "three"]);
    assert_eq!(layout.height, layout.line_height * 2.0);
    assert_eq!(layout.width, fonts.measure("one two", FontId::UI, 16.0));
}

#[test]
fn wrapping_breaks_at_spaces_and_every_line_fits() {
    let fonts = Fonts::new();
    let text = "the quick brown fox jumps over the lazy dog";
    let max = fonts.measure("the quick brown", FontId::UI, 16.0) + 1.0;
    let layout = fonts.layout(
        text,
        &LayoutOptions {
            wrap: true,
            ..options(max)
        },
    );
    assert_eq!(
        shown(text, &layout),
        ["the quick brown", "fox jumps over", "the lazy dog"]
    );
    for line in &layout.lines {
        assert!(line.run.width <= max, "{} > {max}", line.run.width);
    }
}

#[test]
fn a_word_wider_than_the_line_breaks_between_characters() {
    let fonts = Fonts::new();
    let text = "abcdefghijklmnop";
    let max = fonts.measure("abcde", FontId::UI, 16.0) + 0.5;
    let layout = fonts.layout(
        text,
        &LayoutOptions {
            wrap: true,
            ..options(max)
        },
    );
    assert!(layout.lines.len() >= 3);
    assert_eq!(shown(text, &layout).concat(), text, "no character lost");
    assert!(layout.lines.iter().all(|l| l.run.width <= max));
}

#[test]
fn elision_cuts_to_fit_and_ends_with_an_ellipsis() {
    let fonts = Fonts::new();
    let text = "Tiếng Việt is wider than this";
    let max = fonts.measure("Tiếng Việt", FontId::UI, 16.0);
    let layout = fonts.layout(
        text,
        &LayoutOptions {
            elide: true,
            ..options(max)
        },
    );
    assert_eq!(layout.lines.len(), 1);
    let line = &layout.lines[0];
    assert!(line.run.width <= max);
    let kept = &text[line.range.clone()];
    assert!(text.starts_with(kept) && kept.len() < text.len());
    let expected = fonts.shape(&format!("{}{ELLIPSIS}", kept.trim_end()), FontId::UI, 16.0);
    assert_eq!(line.run, expected);
    let short = fonts.layout(
        "ok",
        &LayoutOptions {
            elide: true,
            ..options(max)
        },
    );
    assert_eq!(
        short.lines[0].run,
        fonts.shape("ok", FontId::UI, 16.0),
        "text that fits is kept"
    );
}

#[test]
fn letter_spacing_widens_every_glyph() {
    let fonts = Fonts::new();
    let plain = fonts.shape("abc", FontId::UI, 16.0);
    let spaced = fonts.shape_spaced("abc", FontId::UI, 16.0, 2.0);
    assert_eq!(spaced.width, plain.width + 6.0);
    assert_eq!(spaced.glyphs[2].x, plain.glyphs[2].x + 4.0);
}

#[test]
fn wrapping_follows_unicode_line_breaks() {
    let fonts = Fonts::new();
    let wrap = |text: &str, width: f32| {
        let o = LayoutOptions {
            wrap: true,
            ..options(width)
        };
        shown(text, &fonts.layout(text, &o))
    };
    // After a hyphen, not inside the word.
    let narrow = fonts.measure("well-known", FontId::UI, 16.0) - 1.0;
    assert_eq!(wrap("well-known", narrow), ["well-", "known"]);
    // Between ideographs, with no spaces: each line fits.
    let text = "漢字仮名交じり文の行分割を試験する文章です";
    let width = fonts.measure("漢字仮名交", FontId::UI, 16.0) + 1.0;
    let o = LayoutOptions {
        wrap: true,
        ..options(width)
    };
    let layout = fonts.layout(text, &o);
    assert!(layout.lines.len() >= 4, "{}", layout.lines.len());
    assert!(layout.lines.iter().all(|l| l.run.width <= width));
    assert_eq!(shown(text, &layout).concat(), text);
}

#[test]
fn mixed_direction_text_wraps_by_logical_width_and_keeps_every_byte() {
    let fonts = Fonts::new();
    let text = "abc שלום def עולם ghi אחד jkl";
    let width = fonts.measure("abc שלום", FontId::UI, 16.0) + 1.0;
    let o = LayoutOptions {
        wrap: true,
        ..options(width)
    };
    let layout = fonts.layout(text, &o);
    assert!(layout.lines.len() >= 3, "{}", layout.lines.len());
    assert!(layout.lines.iter().all(|l| l.run.width <= width));
    assert!(
        layout.lines.iter().all(|l| !l.run.is_rtl()),
        "an LTR paragraph"
    );
    let joined: String = layout
        .lines
        .iter()
        .map(|l| &text[l.range.clone()])
        .collect();
    assert_eq!(joined, text);
}

#[test]
fn a_right_to_left_line_elides_at_its_end_on_the_left() {
    let fonts = Fonts::new();
    let text = "שלום עולם גדול ויפה";
    let o = LayoutOptions {
        elide: true,
        ..options(fonts.measure("שלום עולם", FontId::UI, 16.0) + 2.0)
    };
    let layout = fonts.layout(text, &o);
    let line = &layout.lines[0];
    assert!(line.run.is_rtl() && line.run.width <= o.max_width);
    assert_eq!(line.range.start, 0);
    // The ellipsis follows the kept text: on screen, at its left.
    let kept = text[line.range.clone()].trim_end().len() as u32;
    assert_eq!(line.run.glyphs[0].cluster, kept);
    assert_eq!(line.run.glyphs.last().unwrap().cluster, 0);
}
